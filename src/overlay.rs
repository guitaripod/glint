use anyhow::Result;
use gtk::cairo;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct Selection {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor: Option<String>,
    pub scale: i32,
    pub origin_x: i32,
    pub origin_y: i32,
}

#[derive(Clone, Copy, Default)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn from_corners(x0: f64, y0: f64, x1: f64, y1: f64, bounds: (f64, f64)) -> Self {
        let left = x0.min(x1).clamp(0.0, bounds.0);
        let top = y0.min(y1).clamp(0.0, bounds.1);
        let right = x0.max(x1).clamp(0.0, bounds.0);
        let bottom = y0.max(y1).clamp(0.0, bounds.1);
        Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }

    fn is_usable(&self) -> bool {
        self.width >= 2.0 && self.height >= 2.0
    }

    fn is_empty(&self) -> bool {
        !self.is_usable()
    }
}

struct Screen {
    area: gtk::DrawingArea,
    origin: (i32, i32),
    logical_size: (i32, i32),
    connector: Option<String>,
    scale: i32,
    rect: Cell<Rect>,
    cursor: Cell<(f64, f64)>,
    cursor_seen: Cell<bool>,
}

struct Shared {
    application: gtk::Application,
    outcome: RefCell<Option<Selection>>,
    finished: Cell<bool>,
}

pub fn select(application_id: &str) -> Result<Option<Selection>> {
    let application = gtk::Application::builder()
        .application_id(application_id)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let shared = Rc::new(Shared {
        application: application.clone(),
        outcome: RefCell::new(None),
        finished: Cell::new(false),
    });

    let shared_for_activate = shared.clone();
    application.connect_activate(move |application| {
        let display = gtk::gdk::Display::default().expect("no display");
        install_styles(&display);
        for monitor in monitors(&display) {
            build_screen(application, &shared_for_activate, &monitor);
        }
    });

    let _ = application.run_with_args::<&str>(&[]);

    let selection = shared.outcome.borrow_mut().take();
    Ok(selection)
}

fn monitors(display: &gtk::gdk::Display) -> Vec<gtk::gdk::Monitor> {
    let model = display.monitors();
    (0..model.n_items())
        .filter_map(|index| model.item(index))
        .filter_map(|object| object.downcast::<gtk::gdk::Monitor>().ok())
        .collect()
}

fn install_styles(display: &gtk::gdk::Display) {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        "window.glint-overlay { background-color: transparent; }
         window.glint-overlay drawingarea { background-color: transparent; }",
    );
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn build_screen(application: &gtk::Application, shared: &Rc<Shared>, monitor: &gtk::gdk::Monitor) {
    let window = gtk::ApplicationWindow::builder()
        .application(application)
        .decorated(false)
        .resizable(false)
        .can_focus(true)
        .build();
    window.add_css_class("glint-overlay");
    window.set_cursor_from_name(Some("crosshair"));

    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    window.set_child(Some(&area));

    let geometry = monitor.geometry();
    let screen = Rc::new(Screen {
        area: area.clone(),
        origin: (geometry.x(), geometry.y()),
        logical_size: (geometry.width(), geometry.height()),
        connector: monitor.connector().map(|name| name.to_string()),
        scale: monitor.scale_factor(),
        rect: Cell::new(Rect::default()),
        cursor: Cell::new((0.0, 0.0)),
        cursor_seen: Cell::new(false),
    });

    let screen_for_draw = screen.clone();
    area.set_draw_func(move |_, context, width, height| {
        paint(&screen_for_draw, context, width, height);
    });

    wire_pointer(&screen, shared);
    wire_keyboard(&window, &screen, shared);

    window.fullscreen_on_monitor(monitor);
    window.set_default_size(geometry.width(), geometry.height());
    arm_scripted_selection(&screen, shared);
    window.present();
    window.fullscreen_on_monitor(monitor);
}

fn arm_scripted_selection(screen: &Rc<Screen>, shared: &Rc<Shared>) {
    let Ok(spec) = std::env::var("GLINT_SELECT") else {
        return;
    };

    if shared.finished.get() {
        return;
    }
    let mut parts = spec.split(',').filter_map(|part| part.trim().parse::<f64>().ok());
    let (Some(x), Some(y), Some(width), Some(height)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    let local = Rect {
        x: x - screen.origin.0 as f64,
        y: y - screen.origin.1 as f64,
        width,
        height,
    };
    let (screen_width, screen_height) = (
        screen.logical_size.0 as f64,
        screen.logical_size.1 as f64,
    );
    if local.x + local.width <= 0.0
        || local.y + local.height <= 0.0
        || local.x >= screen_width
        || local.y >= screen_height
    {
        return;
    }
    let screen = screen.clone();
    let shared = shared.clone();
    let screen_for_map = screen.clone();
    let shared_for_map = shared.clone();
    screen.area.connect_map(move |_| {
        trace("scripted selection firing on map");
        screen_for_map.rect.set(local);
        screen_for_map.area.queue_draw();
        accept(&screen_for_map, &shared_for_map, local);
    });
}

fn wire_pointer(screen: &Rc<Screen>, shared: &Rc<Shared>) {
    let motion = gtk::EventControllerMotion::new();
    let screen_for_motion = screen.clone();
    motion.connect_motion(move |_, x, y| {
        screen_for_motion.cursor.set((x, y));
        screen_for_motion.cursor_seen.set(true);
        if screen_for_motion.rect.get().is_empty() {
            screen_for_motion.area.queue_draw();
        }
    });
    screen.area.add_controller(motion);

    let right_click = gtk::GestureClick::new();
    right_click.set_button(3);
    let shared_for_right = shared.clone();
    right_click.connect_pressed(move |_, _, _, _| {
        shared_for_right.application.quit();
    });
    screen.area.add_controller(right_click);

    let drag = gtk::GestureDrag::new();
    let screen_for_update = screen.clone();
    drag.connect_drag_update(move |gesture, offset_x, offset_y| {
        let (start_x, start_y) = gesture.start_point().unwrap_or((0.0, 0.0));
        let bounds = screen_bounds(&screen_for_update);
        screen_for_update.rect.set(Rect::from_corners(
            start_x,
            start_y,
            start_x + offset_x,
            start_y + offset_y,
            bounds,
        ));
        screen_for_update.area.queue_draw();
    });

    let screen_for_end = screen.clone();
    let shared_for_end = shared.clone();
    drag.connect_drag_end(move |gesture, offset_x, offset_y| {
        let (start_x, start_y) = gesture.start_point().unwrap_or((0.0, 0.0));
        let bounds = screen_bounds(&screen_for_end);
        let rect = Rect::from_corners(
            start_x,
            start_y,
            start_x + offset_x,
            start_y + offset_y,
            bounds,
        );
        screen_for_end.rect.set(rect);
        if rect.is_usable() {
            accept(&screen_for_end, &shared_for_end, rect);
        } else {
            screen_for_end.area.queue_draw();
        }
    });
    screen.area.add_controller(drag);
}

fn wire_keyboard(window: &gtk::ApplicationWindow, screen: &Rc<Screen>, shared: &Rc<Shared>) {
    let keys = gtk::EventControllerKey::new();
    let screen_for_keys = screen.clone();
    let shared_for_keys = shared.clone();
    keys.connect_key_pressed(move |_, key, _, _| match key {
        gtk::gdk::Key::Escape => {
            shared_for_keys.application.quit();
            gtk::glib::Propagation::Stop
        }
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
            let rect = screen_for_keys.rect.get();
            if rect.is_usable() {
                accept(&screen_for_keys, &shared_for_keys, rect);
                gtk::glib::Propagation::Stop
            } else {
                gtk::glib::Propagation::Proceed
            }
        }
        _ => gtk::glib::Propagation::Proceed,
    });
    window.add_controller(keys);
}

fn screen_bounds(screen: &Screen) -> (f64, f64) {
    (
        screen.area.width().max(1) as f64,
        screen.area.height().max(1) as f64,
    )
}

fn accept(screen: &Rc<Screen>, shared: &Rc<Shared>, rect: Rect) {
    if shared.finished.replace(true) {
        return;
    }
    let selection = Selection {
        x: screen.origin.0 + rect.x.round() as i32,
        y: screen.origin.1 + rect.y.round() as i32,
        width: rect.width.round().max(1.0) as u32,
        height: rect.height.round().max(1.0) as u32,
        monitor: screen.connector.clone(),
        scale: screen.scale,
        origin_x: screen.origin.0,
        origin_y: screen.origin.1,
    };

    *shared.outcome.borrow_mut() = Some(selection);
    shared.application.quit();
}

fn paint(screen: &Screen, context: &cairo::Context, width: i32, height: i32) {
    trace_first_frame();
    let width = width as f64;
    let height = height as f64;

    context.set_source_rgba(0.0, 0.0, 0.0, 0.35);
    context.paint().ok();

    let rect = screen.rect.get();
    if rect.is_usable() {
        punch_hole(context, rect);
        paint_border(context, rect);
        paint_handles(context, rect);
        paint_size_label(context, rect, width);
    } else {
        if screen.cursor_seen.get() {
            paint_crosshair(context, screen, width, height);
        }
        paint_hint(context, width, height);
    }
}

fn trace(message: &str) {
    if std::env::var_os("GLINT_TRACE").is_some() {
        eprintln!("glint: {message}");
    }
}

fn trace_first_frame() {
    if std::env::var_os("GLINT_TRACE").is_none() {
        return;
    }
    if std::sync::atomic::AtomicBool::swap(&FIRST_FRAME, true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if let Some(start) = crate::PROCESS_START.get() {
        eprintln!(
            "glint: first overlay frame after {} ms",
            start.elapsed().as_millis()
        );
    }
}

static FIRST_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn punch_hole(context: &cairo::Context, rect: Rect) {
    context.save().ok();
    context.set_operator(cairo::Operator::Clear);
    context.rectangle(rect.x, rect.y, rect.width, rect.height);
    context.fill().ok();
    context.restore().ok();
}

fn paint_border(context: &cairo::Context, rect: Rect) {
    context.save().ok();
    context.set_line_width(1.0);
    context.set_source_rgba(0.0, 0.0, 0.0, 0.45);
    context.rectangle(
        rect.x - 0.5,
        rect.y - 0.5,
        rect.width + 1.0,
        rect.height + 1.0,
    );
    context.stroke().ok();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.95);
    context.rectangle(rect.x, rect.y, rect.width, rect.height);
    context.stroke().ok();
    context.restore().ok();
}

fn paint_handles(context: &cairo::Context, rect: Rect) {
    if rect.width < 28.0 || rect.height < 28.0 {
        return;
    }
    let corners = [
        (rect.x, rect.y),
        (rect.x + rect.width, rect.y),
        (rect.x, rect.y + rect.height),
        (rect.x + rect.width, rect.y + rect.height),
    ];
    context.save().ok();
    for (x, y) in corners {
        context.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        context.rectangle(x - 3.0, y - 3.0, 6.0, 6.0);
        context.fill().ok();
        context.set_source_rgba(0.0, 0.0, 0.0, 0.55);
        context.set_line_width(1.0);
        context.rectangle(x - 3.5, y - 3.5, 7.0, 7.0);
        context.stroke().ok();
    }
    context.restore().ok();
}

fn paint_size_label(context: &cairo::Context, rect: Rect, width: f64) {
    let scale_hint = if rect.width > 0.0 {
        format!("{} × {}", rect.width.round() as i64, rect.height.round() as i64)
    } else {
        String::new()
    };
    if scale_hint.is_empty() {
        return;
    }
    let x = rect.x.clamp(6.0, (width - 96.0).max(6.0));
    let y = if rect.y > 30.0 { rect.y - 26.0 } else { rect.y + 8.0 };
    draw_chip(context, &scale_hint, x, y);
}

fn paint_crosshair(context: &cairo::Context, screen: &Screen, width: f64, height: f64) {
    let (x, y) = screen.cursor.get();
    context.save().ok();
    context.set_line_width(1.0);
    context.set_source_rgba(1.0, 1.0, 1.0, 0.55);
    context.move_to(x.round() + 0.5, 0.0);
    context.line_to(x.round() + 0.5, height);
    context.move_to(0.0, y.round() + 0.5);
    context.line_to(width, y.round() + 0.5);
    context.stroke().ok();
    context.restore().ok();
}

fn paint_hint(context: &cairo::Context, width: f64, height: f64) {
    let text = "drag to select   ·   Esc to cancel";
    context.save().ok();
    context.select_font_face(
        "Inter",
        cairo::FontSlant::Normal,
        cairo::FontWeight::Bold,
    );
    context.set_font_size(13.0);
    if let Ok(extents) = context.text_extents(text) {
        let x = (width - extents.width()) / 2.0;
        let y = height - 48.0;
        draw_chip(context, text, x, y);
    }
    context.restore().ok();
}

fn draw_chip(context: &cairo::Context, text: &str, x: f64, y: f64) {
    context.save().ok();
    context.select_font_face(
        "Inter",
        cairo::FontSlant::Normal,
        cairo::FontWeight::Bold,
    );
    context.set_font_size(13.0);
    if let Ok(extents) = context.text_extents(text) {
        let padding_x = 7.0;
        let padding_y = 4.0;
        context.set_source_rgba(0.09, 0.09, 0.11, 0.88);
        context.rectangle(
            x,
            y,
            extents.width() + padding_x * 2.0,
            extents.height() + padding_y * 2.0 + 2.0,
        );
        context.fill().ok();
        context.set_source_rgba(1.0, 1.0, 1.0, 0.95);
        context.move_to(
            x + padding_x - extents.x_bearing(),
            y + padding_y - extents.y_bearing(),
        );
        context.show_text(text).ok();
    }
    context.restore().ok();
}

#[cfg(test)]
mod tests {
    use super::Rect;

    #[test]
    fn corners_normalise_in_any_direction() {
        let bounds = (100.0, 100.0);
        let forward = Rect::from_corners(10.0, 20.0, 60.0, 80.0, bounds);
        let backward = Rect::from_corners(60.0, 80.0, 10.0, 20.0, bounds);
        assert_eq!(forward.x, backward.x);
        assert_eq!(forward.y, backward.y);
        assert_eq!(forward.width, backward.width);
        assert_eq!(forward.height, backward.height);
    }

    #[test]
    fn selection_clamps_to_the_output() {
        let bounds = (100.0, 50.0);
        let rect = Rect::from_corners(-20.0, -10.0, 400.0, 400.0, bounds);
        assert_eq!(rect.x, 0.0);
        assert_eq!(rect.y, 0.0);
        assert_eq!(rect.width, 100.0);
        assert_eq!(rect.height, 50.0);
    }

    #[test]
    fn tiny_drags_are_not_usable() {
        let rect = Rect::from_corners(10.0, 10.0, 10.5, 11.0, (100.0, 100.0));
        assert!(rect.is_empty());
    }
}
