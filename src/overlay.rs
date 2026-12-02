use anyhow::Result;
use gtk::cairo;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy)]
pub struct Selection {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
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

pub struct Frame {
    pub surface: cairo::ImageSurface,
}

pub struct DisplayFrame {
    pub data: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
}

pub struct Prepared {
    pub connector: String,
    pub image: crate::kwin::Image,
    pub display: DisplayFrame,
}

pub fn prepare(image: crate::kwin::Image) -> Result<Prepared> {
    let connector = image
        .screen
        .clone()
        .ok_or_else(|| anyhow::anyhow!("KWin did not name the output it captured"))?;
    let display = display_frame(&image);
    Ok(Prepared {
        connector,
        image,
        display,
    })
}

fn display_frame(image: &crate::kwin::Image) -> DisplayFrame {
    let factor = if image.scale > 0.0 { image.scale } else { 1.0 };
    let width = (image.width as f64 / factor).round().max(1.0) as u32;
    let height = (image.height as f64 / factor).round().max(1.0) as u32;
    let stride = width as usize * 4;
    let mut data = vec![0u8; stride * height as usize];
    let step_x = image.width as f64 / width as f64;
    let step_y = image.height as f64 / height as f64;
    for y in 0..height as usize {
        let source_y = ((y as f64 + 0.5) * step_y) as usize;
        let row = source_y.min(image.height as usize - 1) * image.width as usize;
        for x in 0..width as usize {
            let source_x = ((x as f64 + 0.5) * step_x) as usize;
            let source_x = source_x.min(image.width as usize - 1);
            let pixel = (row + source_x) * 3;
            let out = y * stride + x * 4;
            data[out] = image.rgb[pixel + 2];
            data[out + 1] = image.rgb[pixel + 1];
            data[out + 2] = image.rgb[pixel];
            data[out + 3] = 0xff;
        }
    }
    DisplayFrame {
        data,
        width: width as i32,
        height: height as i32,
        stride: stride as i32,
    }
}

impl Frame {
    fn from_display(display: DisplayFrame) -> Result<Self> {
        if std::env::var_os("GLINT_TRACE").is_some() {
            eprintln!(
                "glint: display frame {}x{} stride {}",
                display.width, display.height, display.stride
            );
        }
        let surface = cairo::ImageSurface::create_for_data(
            display.data,
            cairo::Format::Rgb24,
            display.width,
            display.height,
            display.stride,
        )?;
        Ok(Self { surface })
    }
}

struct Screen {
    area: gtk::DrawingArea,
    logical: (i32, i32),
    frame: Frame,
    rect: Cell<Rect>,
    cursor: Cell<(f64, f64)>,
    cursor_seen: Cell<bool>,
}

struct Shared {
    application: gtk::Application,
    outcome: RefCell<Option<Selection>>,
    image: RefCell<Option<crate::kwin::Image>>,
    finished: Cell<bool>,
}

pub fn select(
    application_id: &str,
    prepared: std::sync::mpsc::Receiver<Result<Prepared>>,
) -> Result<Option<(Selection, crate::kwin::Image)>> {
    let application = gtk::Application::builder()
        .application_id(application_id)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    crate::trace_stage("application-created");

    let shared = Rc::new(Shared {
        application: application.clone(),
        outcome: RefCell::new(None),
        image: RefCell::new(None),
        finished: Cell::new(false),
    });

    let shared_for_activate = shared.clone();
    application.connect_activate(move |application| {
        let prepared = match prepared.recv() {
            Ok(Ok(prepared)) => prepared,
            Ok(Err(error)) => {
                crate::trace_stage(&format!("capture failed: {error:#}"));
                application.quit();
                return;
            }
            Err(_) => {
                application.quit();
                return;
            }
        };
        crate::trace_stage("frame-built");
        let display = gtk::gdk::Display::default().expect("no display");
        install_styles(&display);
        let Some(monitor) = monitor_for(&display, &prepared.connector) else {
            application.quit();
            return;
        };
        let Ok(frame) = Frame::from_display(prepared.display) else {
            application.quit();
            return;
        };
        let shared_for_activate = shared_for_activate.clone();
        let image = prepared.image;
        build_screen(application, &shared_for_activate, &monitor, &frame);
        *shared_for_activate.image.borrow_mut() = Some(image);
    });

    let _ = application.run_with_args::<&str>(&[]);
    let selection = shared.outcome.borrow_mut().take();
    let image = shared.image.borrow_mut().take();
    Ok(selection.zip(image))
}

fn monitor_for(display: &gtk::gdk::Display, connector: &str) -> Option<gtk::gdk::Monitor> {
    let model = display.monitors();
    let monitors: Vec<gtk::gdk::Monitor> = (0..model.n_items())
        .filter_map(|index| model.item(index))
        .filter_map(|object| object.downcast::<gtk::gdk::Monitor>().ok())
        .collect();
    monitors
        .iter()
        .find(|monitor| monitor.connector().as_deref() == Some(connector))
        .or_else(|| monitors.first())
        .cloned()
}

fn install_styles(display: &gtk::gdk::Display) {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        "window.glint-overlay { background-color: #000000; }
         window.glint-overlay drawingarea { background-color: #000000; }",
    );
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn build_screen(
    application: &gtk::Application,
    shared: &Rc<Shared>,
    monitor: &gtk::gdk::Monitor,
    frame: &Frame,
) {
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
    crate::trace_stage("window-built");

    let geometry = monitor.geometry();
    let screen = Rc::new(Screen {
        area: area.clone(),
        logical: (geometry.width(), geometry.height()),
        frame: Frame {
            surface: frame.surface.clone(),
        },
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

    window.set_default_size(geometry.width(), geometry.height());
    arm_scripted_selection(&screen, shared, geometry);
    window.fullscreen_on_monitor(monitor);
    crate::trace_stage("before-present");
    window.present();
    window.fullscreen_on_monitor(monitor);
    crate::trace_stage("presented");
}

fn arm_scripted_selection(
    screen: &Rc<Screen>,
    shared: &Rc<Shared>,
    geometry: gtk::gdk::Rectangle,
) {
    let Ok(spec) = std::env::var("GLINT_SELECT") else {
        return;
    };
    let mut parts = spec.split(',').filter_map(|part| part.trim().parse::<f64>().ok());
    let (Some(x), Some(y), Some(width), Some(height)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    let local = Rect {
        x,
        y,
        width,
        height,
    };
    if local.x >= geometry.width() as f64 || local.y >= geometry.height() as f64 {
        return;
    }
    let screen_for_map = screen.clone();
    let shared_for_map = shared.clone();
    screen.area.connect_map(move |_| {
        screen_for_map.rect.set(local);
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
    let logical_width = screen.logical.0.max(1) as f64;
    let logical_height = screen.logical.1.max(1) as f64;
    let factor_x = screen.frame.surface.width() as f64 / logical_width;
    let factor_y = screen.frame.surface.height() as f64 / logical_height;
    let selection = Selection {
        x: (rect.x * factor_x).round().max(0.0) as u32,
        y: (rect.y * factor_y).round().max(0.0) as u32,
        width: (rect.width * factor_x).round().max(1.0) as u32,
        height: (rect.height * factor_y).round().max(1.0) as u32,
    };
    *shared.outcome.borrow_mut() = Some(selection);
    shared.application.quit();
}

fn paint(screen: &Screen, context: &cairo::Context, width: i32, height: i32) {
    let started = std::time::Instant::now();
    let width = width as f64;
    let height = height as f64;

    if let Err(error) = context.set_source_surface(&screen.frame.surface, 0.0, 0.0) {
        if std::env::var_os("GLINT_TRACE").is_some() {
            eprintln!(
                "glint: set_source_surface failed: {error} (surface {}x{})",
                screen.frame.surface.width(),
                screen.frame.surface.height()
            );
        }
    }
    context.paint().ok();

    let rect = screen.rect.get();
    if rect.is_usable() {
        dim_outside(context, rect, width, height);
        paint_border(context, rect);
        paint_handles(context, rect);
        paint_size_label(context, rect, width, screen);
    } else {
        context.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        context.rectangle(0.0, 0.0, width, height);
        context.fill().ok();
        if screen.cursor_seen.get() {
            paint_crosshair(context, screen, width, height);
        }
        paint_hint(context, width, height);
    }
    if std::env::var_os("GLINT_TRACE").is_some() {
        eprintln!("glint: frame painted in {} µs", started.elapsed().as_micros());
    }
}

fn dim_outside(context: &cairo::Context, rect: Rect, width: f64, height: f64) {
    context.set_source_rgba(0.0, 0.0, 0.0, 0.35);
    context.rectangle(0.0, 0.0, width, rect.y);
    context.rectangle(0.0, rect.y + rect.height, width, height - rect.y - rect.height);
    context.rectangle(0.0, rect.y, rect.x, rect.height);
    context.rectangle(
        rect.x + rect.width,
        rect.y,
        width - rect.x - rect.width,
        rect.height,
    );
    context.fill().ok();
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

fn paint_size_label(context: &cairo::Context, rect: Rect, width: f64, screen: &Screen) {
    let factor = screen.frame.surface.width() as f64 / screen.logical.0.max(1) as f64;
    let text = format!(
        "{} × {}",
        (rect.width * factor).round() as i64,
        (rect.height * factor).round() as i64
    );
    let x = rect.x.clamp(6.0, (width - 110.0).max(6.0));
    let y = if rect.y > 30.0 {
        rect.y - 26.0
    } else {
        rect.y + 8.0
    };
    draw_chip(context, &text, x, y);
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
    context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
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
    context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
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
    fn display_frame_swaps_to_bgr_and_pads_the_stride() {
        let image = crate::kwin::Image {
            width: 2,
            height: 1,
            rgb: vec![10, 20, 30, 40, 50, 60],
            scale: 1.0,
            screen: Some("DP-1".to_string()),
        };
        let display = super::display_frame(&image);
        assert_eq!(display.width, 2);
        assert_eq!(display.height, 1);
        assert_eq!(display.stride, 8);
        assert_eq!(&display.data[..4], &[30, 20, 10, 0xff]);
        assert_eq!(&display.data[4..7], &[60, 50, 40]);
    }

    #[test]
    fn frame_surface_sees_the_display_bytes() {
        let image = crate::kwin::Image {
            width: 1,
            height: 1,
            rgb: vec![10, 20, 30],
            scale: 1.0,
            screen: Some("DP-1".to_string()),
        };
        let display = super::display_frame(&image);
        let mut frame = super::Frame::from_display(display).unwrap();
        let data = frame.surface.data().unwrap();
        assert_eq!(&data[..3], &[30, 20, 10]);
    }

    #[test]
    fn tiny_drags_are_not_usable() {
        let rect = Rect::from_corners(10.0, 10.0, 10.5, 11.0, (100.0, 100.0));
        assert!(rect.is_empty());
    }
}
