use anyhow::Result;
use gtk::cairo;
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::editor::{self, Action, State, Tool};
use crate::kwin::Image;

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

    fn contains(&self, point: &(f64, f64)) -> bool {
        point.0 >= self.x
            && point.0 <= self.x + self.width
            && point.1 >= self.y
            && point.1 <= self.y + self.height
    }
}

pub fn prepare(image: Image) -> Result<Prepared> {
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

fn display_frame(image: &Image) -> DisplayFrame {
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
            let source_x = (((x as f64 + 0.5) * step_x) as usize).min(image.width as usize - 1);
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

pub struct DisplayFrame {
    pub data: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
}

pub struct Prepared {
    pub connector: String,
    pub image: Image,
    pub display: DisplayFrame,
}

struct Frame {
    surface: cairo::ImageSurface,
}

impl Frame {
    fn from_display(display: DisplayFrame) -> Result<Self> {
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

enum Phase {
    Selecting,
    Editing,
}

struct Session {
    application: gtk::Application,
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    monitor: gtk::gdk::Monitor,
    phase: RefCell<Phase>,
    frame: RefCell<Option<Frame>>,
    image: RefCell<Option<Image>>,
    base: RefCell<Option<cairo::ImageSurface>>,
    scale: RefCell<f64>,
    selection: RefCell<Rect>,
    cursor: RefCell<(f64, f64)>,
    cursor_seen: RefCell<bool>,
    state: RefCell<State>,
    hits: RefCell<Vec<editor::Hit>>,
    scratch: RefCell<HashMap<u32, cairo::ImageSurface>>,
    finished: RefCell<bool>,
}

pub fn run(
    application_id: &str,
    prepared: std::sync::mpsc::Receiver<Result<Prepared>>,
) -> Result<Option<Image>> {
    let application = gtk::Application::builder()
        .application_id(application_id)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    crate::trace_stage("application-created");

    let outcome: Rc<RefCell<Option<Result<Option<Image>>>>> = Rc::new(RefCell::new(None));
    let application_for_activate = application.clone();
    let outcome_for_activate = outcome.clone();
    let prepared = RefCell::new(Some(prepared));

    application.connect_activate(move |application| {
        let receiver = match prepared.borrow_mut().take() {
            Some(receiver) => receiver,
            None => return,
        };
        let prepared = match receiver.recv() {
            Ok(Ok(prepared)) => prepared,
            Ok(Err(error)) => {
                *outcome_for_activate.borrow_mut() = Some(Err(error));
                application.quit();
                return;
            }
            Err(_) => {
                *outcome_for_activate.borrow_mut() = Some(Ok(None));
                application.quit();
                return;
            }
        };
        crate::trace_stage("frame-built");

        let display = gtk::gdk::Display::default().expect("no display");
        install_styles(&display);
        let Some(monitor) = monitor_for(&display, &prepared.connector) else {
            *outcome_for_activate.borrow_mut() = Some(Ok(None));
            application.quit();
            return;
        };

        let Ok(frame) = Frame::from_display(prepared.display) else {
            *outcome_for_activate.borrow_mut() = Some(Ok(None));
            application.quit();
            return;
        };

        let session = Rc::new(Session {
            application: application_for_activate.clone(),
            window: gtk::ApplicationWindow::builder()
                .application(application)
                .decorated(false)
                .resizable(false)
                .can_focus(true)
                .build(),
            area: gtk::DrawingArea::new(),
            monitor,
            phase: RefCell::new(Phase::Selecting),
            frame: RefCell::new(Some(frame)),
            image: RefCell::new(Some(prepared.image)),
            base: RefCell::new(None),
            scale: RefCell::new(1.0),
            selection: RefCell::new(Rect::default()),
            cursor: RefCell::new((0.0, 0.0)),
            cursor_seen: RefCell::new(false),
            state: RefCell::new(State::new()),
            hits: RefCell::new(Vec::new()),
            scratch: RefCell::new(HashMap::new()),
            finished: RefCell::new(false),
        });

        build_window(&session, &outcome_for_activate);
        present_selection(&session);
    });

    let _ = application.run_with_args::<&str>(&[]);
    let result = outcome.borrow_mut().take().unwrap_or(Ok(None));
    result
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

fn build_window(session: &Rc<Session>, outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>) {
    session.window.add_css_class("glint-overlay");
    session.window.set_title(Some("glint"));
    session.area.set_hexpand(true);
    session.area.set_vexpand(true);
    session.window.set_child(Some(&session.area));

    let session_for_draw = session.clone();
    session.area.set_draw_func(move |_, context, width, height| {
        paint(&session_for_draw, context, width, height);
    });

    wire_pointer(session, outcome);
    wire_keyboard(session, outcome);
    crate::trace_stage("window-built");
}

fn present_selection(session: &Rc<Session>) {
    let geometry = session.monitor.geometry();
    session.window.set_cursor_from_name(Some("crosshair"));
    session
        .window
        .set_default_size(geometry.width(), geometry.height());
    arm_scripted_selection(session);
    session.window.fullscreen_on_monitor(&session.monitor);
    crate::trace_stage("before-present");
    session.window.present();
    session.window.fullscreen_on_monitor(&session.monitor);
    crate::trace_stage("presented");
}

fn arm_scripted_selection(session: &Rc<Session>) {
    let Ok(spec) = std::env::var("GLINT_SELECT") else {
        return;
    };
    let mut parts = spec.split(',').filter_map(|part| part.trim().parse::<f64>().ok());
    let (Some(x), Some(y), Some(width), Some(height)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    let rect = Rect {
        x,
        y,
        width,
        height,
    };
    let session_for_map = session.clone();
    session.area.connect_map(move |_| {
        session_for_map.selection.replace(rect);
        begin_editing(&session_for_map, rect);
    });
}

fn wire_pointer(session: &Rc<Session>, outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>) {
    let motion = gtk::EventControllerMotion::new();
    let session_for_motion = session.clone();
    motion.connect_motion(move |_, x, y| {
        *session_for_motion.cursor.borrow_mut() = (x, y);
        *session_for_motion.cursor_seen.borrow_mut() = true;
        session_for_motion.area.queue_draw();
    });
    session.area.add_controller(motion);

    let right_click = gtk::GestureClick::new();
    right_click.set_button(3);
    let session_for_right = session.clone();
    let outcome_for_right = outcome.clone();
    right_click.connect_pressed(move |_, _, _, _| {
        cancel(&session_for_right, &outcome_for_right);
    });
    session.area.add_controller(right_click);

    let click = gtk::GestureClick::new();
    click.set_button(1);
    let session_for_click = session.clone();
    let outcome_for_click = outcome.clone();
    click.connect_pressed(move |_, _, x, y| {
        handle_click(&session_for_click, &outcome_for_click, x, y);
    });
    session.area.add_controller(click);

    let drag = gtk::GestureDrag::new();
    let session_for_begin = session.clone();
    drag.connect_drag_begin(move |_, x, y| {
        if matches!(*session_for_begin.phase.borrow(), Phase::Editing)
            && editor_area(&session_for_begin).contains(&(x, y))
        {
            let at = image_point(&session_for_begin, x, y);
            let tool = session_for_begin.state.borrow().tool;
            let mut state = session_for_begin.state.borrow_mut();
            state.draft = editor::start_shape(tool, at, &mut state);
        }
    });

    let session_for_update = session.clone();
    drag.connect_drag_update(move |gesture, offset_x, offset_y| {
        let (start_x, start_y) = gesture.start_point().unwrap_or((0.0, 0.0));
        match *session_for_update.phase.borrow() {
            Phase::Selecting => {
                let bounds = selection_bounds(&session_for_update);
                let rect = Rect::from_corners(
                    start_x,
                    start_y,
                    start_x + offset_x,
                    start_y + offset_y,
                    bounds,
                );
                session_for_update.selection.replace(rect);
                session_for_update.area.queue_draw();
            }
            Phase::Editing => {
                let at = image_point(&session_for_update, start_x + offset_x, start_y + offset_y);
                let mut state = session_for_update.state.borrow_mut();
                if let Some(draft) = state.draft.as_mut() {
                    editor::update_shape(draft, at);
                }
                drop(state);
                session_for_update.area.queue_draw();
            }
        }
    });

    let session_for_end = session.clone();
    drag.connect_drag_end(move |gesture, offset_x, offset_y| {
        let (start_x, start_y) = gesture.start_point().unwrap_or((0.0, 0.0));
        let editing = matches!(*session_for_end.phase.borrow(), Phase::Editing);
        if !editing {
            let bounds = selection_bounds(&session_for_end);
            let rect = Rect::from_corners(
                start_x,
                start_y,
                start_x + offset_x,
                start_y + offset_y,
                bounds,
            );
            if rect.is_usable() {
                begin_editing(&session_for_end, rect);
            } else {
                session_for_end.selection.replace(Rect::default());
                session_for_end.area.queue_draw();
            }
            return;
        }
        {
            {
                let at = image_point(&session_for_end, start_x + offset_x, start_y + offset_y);
                let mut state = session_for_end.state.borrow_mut();
                if let Some(draft) = state.draft.as_mut() {
                    editor::update_shape(draft, at);
                }
                if let Some(draft) = state.draft.take() {
                    if let Some(done) = editor::finish_shape(draft) {
                        state.commit(done);
                    }
                }
                drop(state);
                session_for_end.area.queue_draw();
            }
        }
    });
    session.area.add_controller(drag);
}

fn wire_keyboard(session: &Rc<Session>, outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>) {
    let keys = gtk::EventControllerKey::new();
    let session_for_keys = session.clone();
    let outcome_for_keys = outcome.clone();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        handle_key(&session_for_keys, &outcome_for_keys, key, modifiers)
    });
    session.window.add_controller(keys);
}

fn handle_key(
    session: &Rc<Session>,
    outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>,
    key: gtk::gdk::Key,
    modifiers: gtk::gdk::ModifierType,
) -> gtk::glib::Propagation {
    let control = modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    match *session.phase.borrow() {
        Phase::Selecting => match key {
            gtk::gdk::Key::Escape => {
                cancel(session, outcome);
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        },
        Phase::Editing => {
            let mut state = session.state.borrow_mut();
            if let Some((text, _)) = state.text.as_mut() {
                match key {
                    gtk::gdk::Key::Escape => {
                        state.text = None;
                    }
                    gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
                        commit_text(&mut state);
                    }
                    gtk::gdk::Key::BackSpace => {
                        text.pop();
                    }
                    _ => {
                        if let Some(character) = key.to_unicode() {
                            if !character.is_control() {
                                text.push(character);
                            }
                        }
                    }
                }
                drop(state);
                session.area.queue_draw();
                return gtk::glib::Propagation::Stop;
            }
            drop(state);

            match key {
                gtk::gdk::Key::Escape => {
                    cancel(session, outcome);
                    gtk::glib::Propagation::Stop
                }
                gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
                    finish(session, outcome);
                    gtk::glib::Propagation::Stop
                }
                _ if control => match key {
                    gtk::gdk::Key::z | gtk::gdk::Key::Z => {
                        if modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
                            session.state.borrow_mut().redo();
                        } else {
                            session.state.borrow_mut().undo();
                        }
                        session.area.queue_draw();
                        gtk::glib::Propagation::Stop
                    }
                    gtk::gdk::Key::y | gtk::gdk::Key::Y => {
                        session.state.borrow_mut().redo();
                        session.area.queue_draw();
                        gtk::glib::Propagation::Stop
                    }
                    _ => gtk::glib::Propagation::Proceed,
                },
                _ => {
                    let tool = match key {
                        gtk::gdk::Key::a => Some(Tool::Arrow),
                        gtk::gdk::Key::r => Some(Tool::Rect),
                        gtk::gdk::Key::e => Some(Tool::Ellipse),
                        gtk::gdk::Key::p => Some(Tool::Pen),
                        gtk::gdk::Key::h => Some(Tool::Highlighter),
                        gtk::gdk::Key::t => Some(Tool::Text),
                        gtk::gdk::Key::n => Some(Tool::Marker),
                        gtk::gdk::Key::m => Some(Tool::Mosaic),
                        _ => None,
                    };
                    if let Some(tool) = tool {
                        session.state.borrow_mut().tool = tool;
                        session.area.queue_draw();
                        return gtk::glib::Propagation::Stop;
                    }
                    match key {
                        gtk::gdk::Key::bracketleft => {
                            let mut state = session.state.borrow_mut();
                            state.width = (state.width - 1.0).max(1.0);
                            drop(state);
                            session.area.queue_draw();
                            gtk::glib::Propagation::Stop
                        }
                        gtk::gdk::Key::bracketright => {
                            let mut state = session.state.borrow_mut();
                            state.width = (state.width + 1.0).min(16.0);
                            drop(state);
                            session.area.queue_draw();
                            gtk::glib::Propagation::Stop
                        }
                        _ => gtk::glib::Propagation::Proceed,
                    }
                }
            }
        }
    }
}

fn commit_text(state: &mut State) {
    if let Some((text, at)) = state.text.take() {
        if !text.trim().is_empty() {
            let color = state.color;
            let width = state.width;
            state.commit(editor::Annotation {
                shape: editor::Shape::Text { at, text },
                color,
                width,
            });
        }
    }
}

fn handle_click(
    session: &Rc<Session>,
    outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>,
    x: f64,
    y: f64,
) {
    if !matches!(*session.phase.borrow(), Phase::Editing) {
        return;
    }
    let hits = session.hits.borrow().clone();
    if let Some(action) = editor::hit_test(&hits, x, y) {
        let mut state = session.state.borrow_mut();
        match action {
            Action::Tool(tool) => state.tool = tool,
            Action::Color(index) => state.color = index,
            Action::Narrower => state.width = (state.width - 1.0).max(1.0),
            Action::Wider => state.width = (state.width + 1.0).min(16.0),
            Action::Undo => state.undo(),
            Action::Redo => state.redo(),
            Action::Done => {
                drop(state);
                finish(session, outcome);
                return;
            }
            Action::Cancel => {
                drop(state);
                cancel(session, outcome);
                return;
            }
        }
        drop(state);
        session.area.queue_draw();
        return;
    }

    if !editor_area(session).contains(&(x, y)) {
        return;
    }
    let at = image_point(session, x, y);
    let mut state = session.state.borrow_mut();
    match state.tool {
        Tool::Text => {
            commit_text(&mut state);
            state.text = Some((String::new(), at));
        }
        Tool::Marker => {
            state.markers += 1;
            let number = state.markers;
            let color = state.color;
            let width = state.width;
            state.commit(editor::Annotation {
                shape: editor::Shape::Marker { at, number },
                color,
                width,
            });
        }
        _ => {}
    }
    drop(state);
    session.area.queue_draw();
}

fn begin_editing(session: &Rc<Session>, selection: Rect) {
    let taken = session.image.borrow_mut().take();
    let Some(image) = taken else {
        return;
    };
    let x = selection.x.round().max(0.0) as u32;
    let y = selection.y.round().max(0.0) as u32;
    let width = selection
        .width
        .round()
        .max(1.0)
        .min((image.width.saturating_sub(x)) as f64) as u32;
    let height = selection
        .height
        .round()
        .max(1.0)
        .min((image.height.saturating_sub(y)) as f64) as u32;
    let Ok(crop) = image.crop(x, y, width, height) else {
        return;
    };
    let crop_width = crop.width as f64;
    let crop_height = crop.height as f64;

    let geometry = session.monitor.geometry();
    let available_width = geometry.width() as f64 - 80.0;
    let available_height = geometry.height() as f64 - 120.0 - editor::TOOLBAR_HEIGHT;
    let scale = (available_width / crop_width)
        .min(available_height / crop_height)
        .min(1.0);

    let display_width = (crop_width * scale).round().max(editor::MIN_WIDTH);
    let display_height = (crop_height * scale).round();
    let offset_x = ((display_width - crop_width * scale) / 2.0).max(0.0);

    let Ok(surface) = surface_from_image_scaled(&crop, scale) else {
        return;
    };

    *session.base.borrow_mut() = Some(surface);
    *session.image.borrow_mut() = Some(crop);
    *session.scale.borrow_mut() = scale;
    *session.selection.borrow_mut() = Rect {
        x: offset_x,
        y: 0.0,
        width: crop_width * scale,
        height: crop_height * scale,
    };
    *session.phase.borrow_mut() = Phase::Editing;

    session.window.unfullscreen();
    session.window.set_cursor_from_name(Some("default"));
    session
        .window
        .set_default_size(display_width as i32, (display_height + editor::TOOLBAR_HEIGHT) as i32);
    session.area.queue_draw();
    crate::trace_stage("editing");
}

fn surface_from_image_scaled(image: &Image, scale: f64) -> Result<cairo::ImageSurface> {
    let width = (image.width as f64 * scale).round().max(1.0) as i32;
    let height = (image.height as f64 * scale).round().max(1.0) as i32;
    let stride = (width * 4) as usize;
    let mut data = vec![0u8; stride * height as usize];
    let sample = |x: f64, y: f64| -> usize {
        let sx = x.round().clamp(0.0, image.width as f64 - 1.0) as usize;
        let sy = y.round().clamp(0.0, image.height as f64 - 1.0) as usize;
        (sy * image.width as usize + sx) * 3
    };
    for y in 0..height {
        let source_y = (y as f64 + 0.5) / scale - 0.5;
        for x in 0..width {
            let source_x = (x as f64 + 0.5) / scale - 0.5;
            let out = y as usize * stride + x as usize * 4;
            let pixel = sample(source_x, source_y);
            data[out] = image.rgb[pixel + 2];
            data[out + 1] = image.rgb[pixel + 1];
            data[out + 2] = image.rgb[pixel];
            data[out + 3] = 0xff;
        }
    }
    let surface = cairo::ImageSurface::create_for_data(
        data,
        cairo::Format::Rgb24,
        width,
        height,
        stride as i32,
    )?;
    Ok(surface)
}

fn selection_bounds(session: &Session) -> (f64, f64) {
    let width = session.area.width().max(1) as f64;
    let height = session.area.height().max(1) as f64;
    if matches!(*session.phase.borrow(), Phase::Selecting) {
        let logical = session.monitor.geometry();
        (logical.width() as f64, logical.height() as f64)
    } else {
        (width, height)
    }
}

fn editor_area(session: &Session) -> Rect {
    let selection = *session.selection.borrow();
    Rect {
        x: selection.x,
        y: selection.y,
        width: selection.width,
        height: selection.height,
    }
}

fn image_point(session: &Session, x: f64, y: f64) -> (f64, f64) {
    let scale = *session.scale.borrow();
    let area = editor_area(session);
    ((x - area.x) / scale, (y - area.y) / scale)
}

fn paint(session: &Session, context: &cairo::Context, width: i32, height: i32) {
    let started = std::time::Instant::now();
    match *session.phase.borrow() {
        Phase::Selecting => paint_selection(session, context, width, height),
        Phase::Editing => paint_editor(session, context, width, height),
    }
    if std::env::var_os("GLINT_TRACE").is_some() {
        eprintln!("glint: frame painted in {} µs", started.elapsed().as_micros());
    }
}

fn paint_selection(session: &Session, context: &cairo::Context, width: i32, height: i32) {
    let width = width as f64;
    let height = height as f64;
    if let Some(frame) = session.frame.borrow().as_ref() {
        let _ = context.set_source_surface(&frame.surface, 0.0, 0.0);
        context.paint().ok();
    }

    let rect = *session.selection.borrow();
    if rect.is_usable() {
        dim_outside(context, rect, width, height);
        paint_border(context, rect);
        paint_handles(context, rect);
    } else {
        context.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        context.rectangle(0.0, 0.0, width, height);
        context.fill().ok();
        if *session.cursor_seen.borrow() {
            paint_crosshair(session, context, width, height);
        }
        paint_hint(context, width, height);
    }
}

fn paint_editor(session: &Session, context: &cairo::Context, width: i32, height: i32) {
    let width = width as f64;
    let height = height as f64;
    context.set_source_rgba(0.04, 0.04, 0.05, 1.0);
    context.rectangle(0.0, 0.0, width, height);
    context.fill().ok();

    let area = editor_area(session);
    let scale = *session.scale.borrow();
    let base = session.base.borrow();
    if let Some(surface) = base.as_ref() {
        let _ = context.set_source_surface(surface, area.x, area.y);
        context.paint().ok();
    }
    drop(base);

    let state = session.state.borrow();
    let shapes: Vec<editor::Annotation> = state.drawing().cloned().collect();
    if let Some(surface) = session.base.borrow().as_ref() {
        editor::paint_shapes(
            context,
            surface,
            &shapes,
            scale,
            (area.x, area.y),
            &mut session.scratch.borrow_mut(),
        );
    }
    if let Some((text, at)) = state.text.as_ref() {
        paint_text_caret(context, text, *at, scale, area, state.width, state.color);
    }
    drop(state);

    let hits = editor::toolbar(width, height, &session.state.borrow());
    editor::paint_toolbar(context, width, height, &hits, &session.state.borrow());
    *session.hits.borrow_mut() = hits;
}

fn paint_text_caret(
    context: &cairo::Context,
    text: &str,
    at: (f64, f64),
    scale: f64,
    area: Rect,
    width: f64,
    color: usize,
) {
    let (r, g, b) = editor::PALETTE[color];
    let size = (width * 5.0 + 10.0) * scale;
    context.save().ok();
    context.set_source_rgb(r, g, b);
    context.set_font_size(size);
    context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    let x = area.x + at.0 * scale;
    let y = area.y + (at.1 + width * 5.0 + 10.0) * scale;
    context.move_to(x, y);
    context.show_text(text).ok();
    let width_px = context.text_extents(text).map(|e| e.x_advance()).unwrap_or(0.0);
    context.set_line_width(1.5 * scale.max(0.5));
    context.move_to(x + width_px + 1.0, y - size * 0.8);
    context.line_to(x + width_px + 1.0, y + size * 0.1);
    context.stroke().ok();
    context.restore().ok();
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

fn paint_crosshair(session: &Session, context: &cairo::Context, width: f64, height: f64) {
    let (x, y) = *session.cursor.borrow();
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

fn finish(session: &Rc<Session>, outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>) {
    if *session.finished.borrow() {
        return;
    }
    *session.finished.borrow_mut() = true;
    let mut state = session.state.borrow_mut();
    commit_text(&mut state);
    let shapes = state.shapes.clone();
    let width = state.width;
    drop(state);
    let _ = width;

    let image_ref = session.image.borrow();
    let Some(image) = image_ref.as_ref() else {
        *outcome.borrow_mut() = Some(Ok(None));
        session.application.quit();
        return;
    };
    if std::env::var_os("GLINT_TRACE").is_some() {
        for shape in &shapes {
            let kind = match &shape.shape {
                editor::Shape::Arrow { .. } => "arrow",
                editor::Shape::Box { .. } => "box",
                editor::Shape::Ellipse { .. } => "ellipse",
                editor::Shape::Stroke { highlighter, .. } => {
                    if *highlighter { "highlighter" } else { "pen" }
                }
                editor::Shape::Text { .. } => "text",
                editor::Shape::Marker { .. } => "marker",
                editor::Shape::Mosaic { .. } => "mosaic",
            };
            eprintln!("glint: shape {kind}");
        }
    }
    let result = render_output(image, &shapes);
    drop(image_ref);
    *outcome.borrow_mut() = Some(result.map(Some));
    session.application.quit();
}

fn render_output(image: &Image, shapes: &[editor::Annotation]) -> Result<Image> {
    let width = image.width as i32;
    let height = image.height as i32;
    let base = surface_from_image(image)?;
    let stride = width as usize * 4;
    let mut target = cairo::ImageSurface::create_for_data(
        vec![0u8; stride * height as usize],
        cairo::Format::Rgb24,
        width,
        height,
        stride as i32,
    )?;
    {
        let context = cairo::Context::new(&target)?;
        let _ = context.set_source_surface(&base, 0.0, 0.0);
        context.paint().ok();
        let mut scratch = HashMap::new();
        editor::paint_shapes(&context, &base, shapes, 1.0, (0.0, 0.0), &mut scratch);
    }
    target.flush();
    let stride = target.stride() as usize;
    let data = target.data()?;
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height as usize {
        let row = &data[y * stride..y * stride + width as usize * 4];
        for pixel in row.chunks_exact(4) {
            rgb.push(pixel[2]);
            rgb.push(pixel[1]);
            rgb.push(pixel[0]);
        }
    }
    Ok(Image {
        width: image.width,
        height: image.height,
        rgb,
        scale: image.scale,
        screen: image.screen.clone(),
    })
}

fn surface_from_image(image: &Image) -> Result<cairo::ImageSurface> {
    let width = image.width as i32;
    let height = image.height as i32;
    let stride = width as usize * 4;
    let mut data = vec![0u8; stride * height as usize];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let pixel = (y * width as usize + x) * 3;
            let out = y * stride + x * 4;
            data[out] = image.rgb[pixel + 2];
            data[out + 1] = image.rgb[pixel + 1];
            data[out + 2] = image.rgb[pixel];
            data[out + 3] = 0xff;
        }
    }
    Ok(cairo::ImageSurface::create_for_data(
        data,
        cairo::Format::Rgb24,
        width,
        height,
        stride as i32,
    )?)
}

fn cancel(session: &Rc<Session>, outcome: &Rc<RefCell<Option<Result<Option<Image>>>>>) {
    if *session.finished.borrow() {
        return;
    }
    *session.finished.borrow_mut() = true;
    *outcome.borrow_mut() = Some(Ok(None));
    session.application.quit();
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
        let rect = Rect::from_corners(-20.0, -10.0, 400.0, 400.0, (100.0, 50.0));
        assert_eq!(rect.x, 0.0);
        assert_eq!(rect.y, 0.0);
        assert_eq!(rect.width, 100.0);
        assert_eq!(rect.height, 50.0);
    }

    #[test]
    fn tiny_drags_are_not_usable() {
        let rect = Rect::from_corners(10.0, 10.0, 10.5, 11.0, (100.0, 100.0));
        assert!(!rect.is_usable());
    }
}
