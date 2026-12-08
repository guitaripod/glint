use anyhow::Result;
use gtk::cairo;
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::editor::{self, Action, State, Tool};

type Outcome = Rc<RefCell<Option<Result<Option<(Image, bool, bool)>>>>>;
use crate::kwin::Image;

#[derive(Clone, Copy, Default, PartialEq)]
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

    fn contains(&self, point: (f64, f64)) -> bool {
        point.0 >= self.x
            && point.0 <= self.x + self.width
            && point.1 >= self.y
            && point.1 <= self.y + self.height
    }

    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, PartialEq)]
enum Intent {
    Copy,
    Save,
    Both,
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

enum Phase {
    Selecting,
    Editing,
}

enum Drag {
    None,
    Selecting,
    Drawing,
    Resizing(Edge),
}

struct Crosshair {
    layer: gtk::Fixed,
    vertical: gtk::Box,
    horizontal: gtk::Box,
    extent: std::cell::Cell<(i32, i32)>,
}

impl Crosshair {
    fn new() -> Self {
        let layer = gtk::Fixed::new();
        layer.set_can_target(false);
        layer.set_can_focus(false);
        layer.set_visible(false);
        let vertical = crosshair_line();
        let horizontal = crosshair_line();
        layer.put(&vertical, 0.0, 0.0);
        layer.put(&horizontal, 0.0, 0.0);
        Self {
            layer,
            vertical,
            horizontal,
            extent: std::cell::Cell::new((0, 0)),
        }
    }
}

fn crosshair_line() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("glint-crosshair-line");
    line.set_can_target(false);
    line.set_can_focus(false);
    line
}

struct SelectionLayer {
    dimmer: crate::dimmer::Dimmer,
    hint: gtk::Label,
}

impl SelectionLayer {
    fn new() -> Self {
        let hint = gtk::Label::new(Some("drag to select   ·   Esc to cancel"));
        hint.add_css_class("glint-hint");
        hint.set_can_target(false);
        hint.set_halign(gtk::Align::Center);
        hint.set_valign(gtk::Align::End);
        hint.set_margin_bottom(48);
        Self {
            dimmer: crate::dimmer::Dimmer::new(),
            hint,
        }
    }
}

struct Session {
    application: gtk::Application,
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    crosshair: RefCell<Option<Crosshair>>,
    selection_layer: RefCell<Option<SelectionLayer>>,
    monitor: gtk::gdk::Monitor,
    phase: RefCell<Phase>,
    frame: RefCell<Option<Frame>>,
    image: RefCell<Option<Image>>,
    factor: RefCell<f64>,
    selection: RefCell<Rect>,
    cursor: RefCell<(f64, f64)>,
    cursor_seen: RefCell<bool>,
    state: RefCell<State>,
    effects: RefCell<HashMap<u32, Rc<cairo::ImageSurface>>>,
    hits: RefCell<Vec<editor::Hit>>,
    bar: RefCell<(f64, f64)>,
    drag: RefCell<Drag>,
    resize_origin: RefCell<Option<(f64, f64, Rect)>>,
    finished: RefCell<bool>,
    current_cursor: RefCell<String>,
    hover: RefCell<Option<usize>>,
    hover_since: RefCell<Option<std::time::Instant>>,
    hover_alpha: std::cell::Cell<f64>,
    tip_alpha: std::cell::Cell<f64>,
    scroll_accum: std::cell::Cell<f64>,
    ticking: std::cell::Cell<bool>,
    paints: std::cell::Cell<u32>,
    paint_micros: std::cell::Cell<u64>,
}

pub fn run(
    application_id: &str,
    prepared: std::sync::mpsc::Receiver<Result<Prepared>>,
) -> Result<Option<(Image, bool, bool)>> {
    let application = gtk::Application::builder()
        .application_id(application_id)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    crate::trace_stage("application-created");

    let outcome: Outcome = Rc::new(RefCell::new(None));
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

        let factor = prepared.image.width as f64 / frame.surface.width() as f64;
        let session = Rc::new(Session {
            application: application_for_activate.clone(),
            window: gtk::ApplicationWindow::builder()
                .application(application)
                .decorated(false)
                .resizable(false)
                .can_focus(true)
                .build(),
            area: gtk::DrawingArea::new(),
            crosshair: RefCell::new(None),
            selection_layer: RefCell::new(None),
            monitor,
            phase: RefCell::new(Phase::Selecting),
            frame: RefCell::new(Some(frame)),
            image: RefCell::new(Some(prepared.image)),
            factor: RefCell::new(factor),
            selection: RefCell::new(Rect::default()),
            cursor: RefCell::new((0.0, 0.0)),
            cursor_seen: RefCell::new(false),
            state: RefCell::new(State::new()),
            effects: RefCell::new(HashMap::new()),
            hits: RefCell::new(Vec::new()),
            bar: RefCell::new((0.0, 0.0)),
            drag: RefCell::new(Drag::None),
            resize_origin: RefCell::new(None),
            finished: RefCell::new(false),
            current_cursor: RefCell::new(String::new()),
            hover: RefCell::new(None),
            hover_since: RefCell::new(None),
            hover_alpha: std::cell::Cell::new(0.0),
            tip_alpha: std::cell::Cell::new(0.0),
            scroll_accum: std::cell::Cell::new(0.0),
            ticking: std::cell::Cell::new(false),
            paints: std::cell::Cell::new(0),
            paint_micros: std::cell::Cell::new(0),
        });

        build_window(&session, &outcome_for_activate);
        present(&session, &outcome_for_activate);
    });

    let _ = application.run_with_args::<&str>(&[]);
    let result = outcome.borrow_mut().take().unwrap_or(Ok(None));
    result
}

fn install_styles(display: &gtk::gdk::Display) {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        "window.glint-overlay { background-color: #000000; }
         window.glint-overlay drawingarea { background-color: #000000; }
         .glint-hint { background-color: rgba(23, 23, 28, 0.88); color: rgba(255, 255, 255, 0.95); font: bold 13px Inter; padding: 5px 9px; }
         .glint-crosshair-line { background-color: rgba(255, 255, 255, 0.55); }",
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

fn build_window(session: &Rc<Session>, outcome: &Outcome) {
    session.window.add_css_class("glint-overlay");
    session.window.set_title(Some("glint"));
    session.area.set_hexpand(true);
    session.area.set_vexpand(true);

    let crosshair = Crosshair::new();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&session.area));
    let selection_layer = SelectionLayer::new();
    overlay.add_overlay(&selection_layer.dimmer);
    overlay.add_overlay(&selection_layer.hint);
    overlay.add_overlay(&crosshair.layer);
    session.window.set_child(Some(&overlay));
    *session.crosshair.borrow_mut() = Some(crosshair);
    *session.selection_layer.borrow_mut() = Some(selection_layer);

    let session_for_draw = session.clone();
    session.area.connect_resize({
        let session = session.clone();
        move |_, _, _| refresh_selection(&session)
    });
    session.area.set_draw_func(move |_, context, width, height| {
        paint(&session_for_draw, context, width, height);
    });

    wire_pointer(session, outcome);
    wire_scroll(session);
    wire_keyboard(session, outcome);
    start_animation(session);
    start_sweep(session, outcome);
    crate::trace_stage("window-built");
}

fn start_animation(session: &Rc<Session>) {
    arm_animation(session);
}

/// Keeps the hover and tooltip fades on the frame clock only while one is in flight.
/// A live tick callback makes the cairo renderer commit a frame of the whole frozen
/// frame every refresh, so it must not outlive the animation it serves.
fn arm_animation(session: &Rc<Session>) {
    if session.ticking.replace(true) {
        return;
    }
    let weak = Rc::downgrade(session);
    session.area.add_tick_callback(move |area, _clock| {
        let Some(session) = weak.upgrade() else {
            return gtk::glib::ControlFlow::Break;
        };
        let (changed, keep) = step_animation(&session);
        if changed {
            area.queue_draw();
        }
        if keep {
            gtk::glib::ControlFlow::Continue
        } else {
            session.ticking.set(false);
            gtk::glib::ControlFlow::Break
        }
    });
}

/// Advances the fades by one frame, and reports whether anything moved and whether the
/// clock still has work to do.
fn step_animation(session: &Session) -> (bool, bool) {
    let now = std::time::Instant::now();
    let hovering = session.hover.borrow().is_some();
    let mut changed = false;

    let target = if hovering { 1.0 } else { 0.0 };
    let mut alpha = session.hover_alpha.get();
    if (alpha - target).abs() > 0.01 {
        alpha += (target - alpha) * 0.28;
        session.hover_alpha.set(alpha);
        changed = true;
    } else if alpha != target {
        session.hover_alpha.set(target);
        changed = true;
    }

    let tip_target = match (*session.hover_since.borrow(), hovering) {
        (Some(since), true) if now.duration_since(since).as_millis() > 320 => 1.0,
        _ => 0.0,
    };
    let mut tip = session.tip_alpha.get();
    if (tip - tip_target).abs() > 0.02 {
        tip += (tip_target - tip) * 0.22;
        session.tip_alpha.set(tip);
        changed = true;
    } else if tip != tip_target {
        session.tip_alpha.set(tip_target);
        changed = true;
    }

    (changed, hovering || session.hover_alpha.get() != 0.0 || session.tip_alpha.get() != 0.0)
}

/// Drives a pointer across the screen at frame cadence so the cost of one crosshair
/// motion can be measured without a hand on the mouse. `GLINT_SWEEP=full` reproduces
/// the old path, which repainted the whole frozen frame for every motion.
fn start_sweep(session: &Rc<Session>, outcome: &Outcome) {
    let Some(spec) = std::env::var_os("GLINT_SWEEP") else {
        return;
    };
    let full = spec == "full";
    let drag = spec == "drag";
    let spec_is_idle = spec == "idle";
    let duration = std::time::Duration::from_millis(
        std::env::var("GLINT_SWEEP_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(2500),
    );
    let started = std::time::Instant::now();
    let weak = Rc::downgrade(session);
    let outcome = outcome.clone();
    let frames = std::cell::Cell::new(0u64);
    let baseline: std::cell::Cell<Option<(u32, u64, u64)>> = std::cell::Cell::new(None);
    session.area.add_tick_callback(move |area, clock| {
        let Some(session) = weak.upgrade() else {
            return gtk::glib::ControlFlow::Break;
        };
        let elapsed = started.elapsed();
        let (paints, micros, cpu_base) = match baseline.get() {
            Some(base) => base,
            None => {
                let base = (
                    session.paints.get(),
                    session.paint_micros.get(),
                    process_micros(),
                );
                baseline.set(Some(base));
                base
            }
        };
        if elapsed >= duration {
            let paints = session.paints.get().saturating_sub(paints);
            let micros = session.paint_micros.get().saturating_sub(micros);
            let seconds = elapsed.as_secs_f64();
            let cpu = process_micros().saturating_sub(cpu_base);
            eprintln!(
                "glint: sweep {} frames in {} ms ({:.0} fps, clock {:.0} fps) on {}×{}, {} paints of {} µs each, {} µs of cpu per frame{}",
                frames.get(),
                elapsed.as_millis(),
                frames.get() as f64 / seconds.max(f64::EPSILON),
                clock.fps(),
                area.width(),
                area.height(),
                paints,
                micros / paints.max(1) as u64,
                cpu / frames.get().max(1),
                if full { ", full repaint per motion" } else { "" },
            );
            cancel(&session, &outcome);
            return gtk::glib::ControlFlow::Break;
        }
        frames.set(frames.get() + 1);
        if spec_is_idle {
            return gtk::glib::ControlFlow::Continue;
        }
        let width = area.width().max(1) as f64;
        let height = area.height().max(1) as f64;
        let now = elapsed.as_secs_f64();
        let x = (width * 0.5 * (1.0 + (now * 2.3).sin())).clamp(0.0, width - 1.0);
        let y = (height * 0.5 * (1.0 + (now * 3.1).cos())).clamp(0.0, height - 1.0);
        *session.cursor.borrow_mut() = (x, y);
        *session.cursor_seen.borrow_mut() = true;
        if drag {
            let origin = (width * 0.1, height * 0.1);
            let rect = Rect::from_corners(origin.0, origin.1, x, y, (width, height));
            session.selection.replace(rect);
            refresh_selection(&session);
        }
        if full {
            area.queue_draw();
        } else {
            refresh_crosshair(&session);
        }
        gtk::glib::ControlFlow::Continue
    });
}

/// Process CPU time in microseconds, the honest cost of a frame on a busy box where the
/// compositor, not the client, decides how often frames may be presented.
fn process_micros() -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe {
        if libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut time) != 0 {
            return 0;
        }
    }
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1_000
}

fn present(session: &Rc<Session>, outcome: &Outcome) {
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
    if std::env::var_os("GLINT_AUTOCONFIRM").is_some() {
        let session = session.clone();
        let outcome = outcome.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::ZERO, move || {
            finish(&session, &outcome, Intent::Save);
        });
    }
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
        begin_editing(&session_for_map);
    });
}

fn wire_pointer(session: &Rc<Session>, outcome: &Outcome) {
    let motion = gtk::EventControllerMotion::new();
    let session_for_motion = session.clone();
    motion.connect_motion(move |_, x, y| {
        *session_for_motion.cursor.borrow_mut() = (x, y);
        *session_for_motion.cursor_seen.borrow_mut() = true;
        update_cursor(&session_for_motion, x, y);
        let index = session_for_motion
            .hits
            .borrow()
            .iter()
            .position(|hit| {
                x >= hit.x && x <= hit.x + hit.width && y >= hit.y && y <= hit.y + hit.height
            });
        let previous = *session_for_motion.hover.borrow();
        if previous != index {
            *session_for_motion.hover.borrow_mut() = index;
            *session_for_motion.hover_since.borrow_mut() =
                index.map(|_| std::time::Instant::now());
            arm_animation(&session_for_motion);
        }
        if matches!(*session_for_motion.phase.borrow(), Phase::Selecting) {
            refresh_crosshair(&session_for_motion);
        } else {
            session_for_motion.area.queue_draw();
        }
    });
    let session_for_enter = session.clone();
    motion.connect_enter(move |_, x, y| {
        *session_for_enter.cursor.borrow_mut() = (x, y);
        *session_for_enter.cursor_seen.borrow_mut() = true;
        refresh_crosshair(&session_for_enter);
    });
    session.area.add_controller(motion);

    let right_click = gtk::GestureClick::new();
    right_click.set_button(3);
    let session_for_right = session.clone();
    let outcome_for_right = outcome.clone();
    right_click.connect_pressed(move |_, _, _, _| {
        if !discard_draft(&session_for_right) {
            cancel(&session_for_right, &outcome_for_right);
        }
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
        if matches!(*session_for_begin.phase.borrow(), Phase::Selecting) {
            *session_for_begin.drag.borrow_mut() = Drag::Selecting;
            return;
        }
        let bar = *session_for_begin.bar.borrow();
        let (bar_width, bar_height) = editor::bar_size();
        if x >= bar.0 && x <= bar.0 + bar_width && y >= bar.1 && y <= bar.1 + bar_height {
            *session_for_begin.drag.borrow_mut() = Drag::None;
            return;
        }
        let selection = *session_for_begin.selection.borrow();
        if let Some(edge) = handle_at(selection, x, y) {
            *session_for_begin.drag.borrow_mut() = Drag::Resizing(edge);
            *session_for_begin.resize_origin.borrow_mut() = Some((x, y, selection));
            return;
        }
        if selection.contains((x, y)) {
            let at = image_point(&session_for_begin, x, y);
            let tool = session_for_begin.state.borrow().tool;
            let mut state = session_for_begin.state.borrow_mut();
            state.draft = editor::start_shape(tool, at, &mut state);
            drop(state);
            *session_for_begin.drag.borrow_mut() = Drag::Drawing;
        } else {
            *session_for_begin.drag.borrow_mut() = Drag::None;
        }
    });

    let session_for_update = session.clone();
    drag.connect_drag_update(move |gesture, offset_x, offset_y| {
        let (start_x, start_y) = gesture.start_point().unwrap_or((0.0, 0.0));
        match *session_for_update.drag.borrow() {
            Drag::Selecting => {
                let bounds = screen_bounds(&session_for_update);
                let rect = Rect::from_corners(
                    start_x,
                    start_y,
                    start_x + offset_x,
                    start_y + offset_y,
                    bounds,
                );
                session_for_update.selection.replace(rect);
                refresh_selection(&session_for_update);
                refresh_crosshair(&session_for_update);
            }
            Drag::Resizing(edge) => {
                let Some((origin_x, origin_y, original)) = *session_for_update.resize_origin.borrow()
                else {
                    return;
                };
                let bounds = screen_bounds(&session_for_update);
                let delta_x = start_x + offset_x - origin_x;
                let delta_y = start_y + offset_y - origin_y;
                let rect = resize(original, edge, delta_x, delta_y, bounds);
                session_for_update.selection.replace(rect);
                session_for_update.area.queue_draw();
            }
            Drag::Drawing => {
                let at = image_point(&session_for_update, start_x + offset_x, start_y + offset_y);
                let mut state = session_for_update.state.borrow_mut();
                if let Some(draft) = state.draft.as_mut() {
                    editor::update_shape(draft, at);
                }
                drop(state);
                session_for_update.area.queue_draw();
            }
            Drag::None => {}
        }
    });

    let session_for_end = session.clone();
    drag.connect_drag_end(move |gesture, offset_x, offset_y| {
        let (start_x, start_y) = gesture.start_point().unwrap_or((0.0, 0.0));
        let mode = std::mem::replace(&mut *session_for_end.drag.borrow_mut(), Drag::None);
        match mode {
            Drag::Selecting => {
                let bounds = screen_bounds(&session_for_end);
                let rect = Rect::from_corners(
                    start_x,
                    start_y,
                    start_x + offset_x,
                    start_y + offset_y,
                    bounds,
                );
                if rect.is_usable() {
                    session_for_end.selection.replace(rect);
                    begin_editing(&session_for_end);
                } else {
                    session_for_end.selection.replace(Rect::default());
                    refresh_selection(&session_for_end);
                    refresh_crosshair(&session_for_end);
                }
            }
            Drag::Resizing(_) => {
                *session_for_end.resize_origin.borrow_mut() = None;
                session_for_end.area.queue_draw();
            }
            Drag::Drawing => {
                let at = image_point(&session_for_end, start_x + offset_x, start_y + offset_y);
                let mut state = session_for_end.state.borrow_mut();
                if let Some(draft) = state.draft.as_mut() {
                    editor::update_shape(draft, at);
                }
                let draft = state.draft.take();
                drop(state);
                if let Some(draft) = draft.and_then(editor::finish_shape) {
                    commit(&session_for_end, draft);
                }
                session_for_end.area.queue_draw();
            }
            Drag::None => {}
        }
    });
    session.area.add_controller(drag);
}

/// Drops the in-flight draft without ending the capture, and reports whether it had one.
fn discard_draft(session: &Session) -> bool {
    if !matches!(*session.phase.borrow(), Phase::Editing) {
        return false;
    }
    let text = session.state.borrow_mut().text.take().is_some();
    let drawing = matches!(*session.drag.borrow(), Drag::Drawing)
        && session.state.borrow().draft.is_some();
    let resizing = matches!(*session.drag.borrow(), Drag::Resizing(_));
    if !text && !drawing && !resizing {
        return false;
    }
    *session.drag.borrow_mut() = Drag::None;
    session.state.borrow_mut().draft = None;
    if let Some((_, _, original)) = session.resize_origin.borrow_mut().take() {
        *session.selection.borrow_mut() = original;
    }
    session.area.queue_draw();
    true
}

fn commit(session: &Rc<Session>, mut annotation: editor::Annotation) {
    let factor = *session.factor.borrow();
    let image_ref = session.image.borrow();
    if let Some(image) = image_ref.as_ref() {
        editor::resolve_effect(
            &mut annotation,
            image,
            factor,
            &mut session.effects.borrow_mut(),
        );
    }
    drop(image_ref);
    session.state.borrow_mut().commit(annotation);
}

fn resize(original: Rect, edge: Edge, delta_x: f64, delta_y: f64, bounds: (f64, f64)) -> Rect {
    let mut left = original.x;
    let mut top = original.y;
    let mut right = original.right();
    let mut bottom = original.bottom();
    match edge {
        Edge::Left | Edge::TopLeft | Edge::BottomLeft => left += delta_x,
        Edge::Right | Edge::TopRight | Edge::BottomRight => right += delta_x,
        _ => {}
    }
    match edge {
        Edge::Top | Edge::TopLeft | Edge::TopRight => top += delta_y,
        Edge::Bottom | Edge::BottomLeft | Edge::BottomRight => bottom += delta_y,
        _ => {}
    }
    let left = left.clamp(0.0, bounds.0 - 1.0);
    let top = top.clamp(0.0, bounds.1 - 1.0);
    let right = right.clamp(left + 1.0, bounds.0);
    let bottom = bottom.clamp(top + 1.0, bounds.1);
    Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

fn handle_at(selection: Rect, x: f64, y: f64) -> Option<Edge> {
    let threshold = 9.0;
    let near_left = (x - selection.x).abs() <= threshold;
    let near_right = (x - selection.right()).abs() <= threshold;
    let near_top = (y - selection.y).abs() <= threshold;
    let near_bottom = (y - selection.bottom()).abs() <= threshold;
    let inside_x = x >= selection.x - threshold && x <= selection.right() + threshold;
    let inside_y = y >= selection.y - threshold && y <= selection.bottom() + threshold;
    if !inside_x || !inside_y {
        return None;
    }
    match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) => Some(Edge::TopLeft),
        (_, true, true, _) => Some(Edge::TopRight),
        (true, _, _, true) => Some(Edge::BottomLeft),
        (_, true, _, true) => Some(Edge::BottomRight),
        (true, _, _, _) => Some(Edge::Left),
        (_, true, _, _) => Some(Edge::Right),
        (_, _, true, _) => Some(Edge::Top),
        (_, _, _, true) => Some(Edge::Bottom),
        _ => None,
    }
}

fn update_cursor(session: &Session, x: f64, y: f64) {
    let name = match *session.phase.borrow() {
        Phase::Selecting => "crosshair",
        Phase::Editing => {
            let selection = *session.selection.borrow();
            if let Some(edge) = handle_at(selection, x, y) {
                match edge {
                    Edge::Left | Edge::Right => "ew-resize",
                    Edge::Top | Edge::Bottom => "ns-resize",
                    Edge::TopLeft | Edge::BottomRight => "nwse-resize",
                    Edge::TopRight | Edge::BottomLeft => "nesw-resize",
                }
            } else if selection.contains((x, y)) {
                match session.state.borrow().tool {
                    Tool::Text => "text",
                    _ => "crosshair",
                }
            } else {
                "default"
            }
        }
    };
    let mut current = session.current_cursor.borrow_mut();
    if current.as_str() != name {
        *current = name.to_string();
        session.window.set_cursor_from_name(Some(name));
    }
}

/// The crosshair aid is only worn while there is nothing else to aim at.
fn crosshair_visible(session: &Session) -> bool {
    matches!(*session.phase.borrow(), Phase::Selecting)
        && !session.selection.borrow().is_usable()
        && *session.cursor_seen.borrow()
}

/// Moves the two hairlines with the pointer by dragging two one-pixel widgets, so a
/// motion only damages a line instead of repainting the frozen frame.
fn refresh_crosshair(session: &Session) {
    let crosshair_ref = session.crosshair.borrow();
    let Some(crosshair) = crosshair_ref.as_ref() else {
        return;
    };
    if !crosshair_visible(session) {
        crosshair.layer.set_visible(false);
        return;
    }
    let (x, y) = *session.cursor.borrow();
    let width = session.area.width().max(1);
    let height = session.area.height().max(1);
    if crosshair.extent.get() != (width, height) {
        crosshair.vertical.set_size_request(1, height);
        crosshair.horizontal.set_size_request(width, 1);
        crosshair.extent.set((width, height));
    }
    place_line(
        &crosshair.layer,
        &crosshair.vertical,
        (x.round().clamp(0.0, (width - 1) as f64), 0.0),
    );
    place_line(
        &crosshair.layer,
        &crosshair.horizontal,
        (0.0, y.round().clamp(0.0, (height - 1) as f64)),
    );
    crosshair.layer.set_visible(true);
}

/// Dims and rings the selection through the scene graph; the frozen frame underneath is
/// never repainted while a region is dragged.
fn refresh_selection(session: &Session) {
    let layer_ref = session.selection_layer.borrow();
    let Some(parts) = layer_ref.as_ref() else {
        return;
    };
    let selecting = matches!(*session.phase.borrow(), Phase::Selecting);
    let selection = *session.selection.borrow();
    let usable = selecting && selection.is_usable();
    parts.dimmer.set_visible(selecting);
    parts.hint.set_visible(selecting && !usable);
    parts.dimmer.set_hole(usable.then(|| {
        (
            selection.x.round() as i32,
            selection.y.round() as i32,
            selection.right().round() as i32,
            selection.bottom().round() as i32,
        )
    }));
}

/// Places one hairline. The line is a widget of its own so that moving it damages a
/// one-pixel strip, never the frozen frame underneath.
fn place_line(layer: &gtk::Fixed, line: &gtk::Box, at: (f64, f64)) {
    layer.move_(line, at.0, at.1);
}

fn wire_scroll(session: &Rc<Session>) {
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let session_for_scroll = session.clone();
    scroll.connect_scroll(move |_, _dx, dy| {
        if !matches!(*session_for_scroll.phase.borrow(), Phase::Editing) {
            return gtk::glib::Propagation::Stop;
        }
        let total = session_for_scroll.scroll_accum.get() + dy;
        let whole = total.trunc();
        session_for_scroll.scroll_accum.set(total - whole);
        let steps = (-(whole as i32)).clamp(-3, 3);
        let hovered = {
            let hover = *session_for_scroll.hover.borrow();
            hover.and_then(|index| session_for_scroll.hits.borrow().get(index).map(|hit| hit.action))
        };
        let changed = {
            let mut state = session_for_scroll.state.borrow_mut();
            editor::scroll(&mut state, hovered, steps)
        };
        if changed {
            session_for_scroll.area.queue_draw();
        }
        gtk::glib::Propagation::Stop
    });
    session.area.add_controller(scroll);
}

fn wire_keyboard(session: &Rc<Session>, outcome: &Outcome) {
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
    outcome: &Outcome,
    key: gtk::gdk::Key,
    modifiers: gtk::gdk::ModifierType,
) -> gtk::glib::Propagation {
    let control = modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    if matches!(*session.phase.borrow(), Phase::Selecting) {
        return match key {
            gtk::gdk::Key::Escape => {
                cancel(session, outcome);
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        };
    }

    {
        let mut state = session.state.borrow_mut();
        if let Some((text, _)) = state.text.as_mut() {
            match key {
                gtk::gdk::Key::Escape => state.text = None,
                gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => commit_text(&mut state),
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
    }

    match key {
        gtk::gdk::Key::Escape => {
            cancel(session, outcome);
            gtk::glib::Propagation::Stop
        }
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
            finish(session, outcome, Intent::Both);
            gtk::glib::Propagation::Stop
        }
        _ if control => match key {
            gtk::gdk::Key::c | gtk::gdk::Key::C => {
                finish(session, outcome, Intent::Copy);
                gtk::glib::Propagation::Stop
            }
            gtk::gdk::Key::s | gtk::gdk::Key::S => {
                finish(session, outcome, Intent::Save);
                gtk::glib::Propagation::Stop
            }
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
        gtk::gdk::Key::Tab | gtk::gdk::Key::ISO_Left_Tab => {
            let backwards = key == gtk::gdk::Key::ISO_Left_Tab
                || modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
            cycle_tool(session, backwards);
            gtk::glib::Propagation::Stop
        }
        _ => {
            if let Some(index) = palette_digit(key) {
                session.state.borrow_mut().color = index;
                session.area.queue_draw();
                return gtk::glib::Propagation::Stop;
            }
            let tool = match key {
                gtk::gdk::Key::a => Some(Tool::Arrow),
                gtk::gdk::Key::r => Some(Tool::Rect),
                gtk::gdk::Key::e => Some(Tool::Ellipse),
                gtk::gdk::Key::p => Some(Tool::Pen),
                gtk::gdk::Key::h => Some(Tool::Highlighter),
                gtk::gdk::Key::t => Some(Tool::Text),
                gtk::gdk::Key::n => Some(Tool::Marker),
                gtk::gdk::Key::b => Some(Tool::Blur),
                gtk::gdk::Key::m => Some(Tool::Mosaic),
                gtk::gdk::Key::o => Some(Tool::Focus),
                gtk::gdk::Key::v => Some(Tool::Spotlight),
                _ => None,
            };
            if let Some(tool) = tool {
                session.state.borrow_mut().tool = tool;
                session.area.queue_draw();
                return gtk::glib::Propagation::Stop;
            }
            match key {
                gtk::gdk::Key::_0 => {
                    session.state.borrow_mut().reset_level();
                    session.area.queue_draw();
                    gtk::glib::Propagation::Stop
                }
                gtk::gdk::Key::f => {
                    let mut state = session.state.borrow_mut();
                    state.filled = !state.filled;
                    drop(state);
                    session.area.queue_draw();
                    gtk::glib::Propagation::Stop
                }
                gtk::gdk::Key::bracketleft => {
                    session.state.borrow_mut().step(-1);
                    session.area.queue_draw();
                    gtk::glib::Propagation::Stop
                }
                gtk::gdk::Key::bracketright => {
                    session.state.borrow_mut().step(1);
                    session.area.queue_draw();
                    gtk::glib::Propagation::Stop
                }
                _ => gtk::glib::Propagation::Proceed,
            }
        }
    }
}

fn cycle_tool(session: &Session, backwards: bool) {
    let mut state = session.state.borrow_mut();
    let count = Tool::ALL.len();
    let index = state.tool.index();
    let next = if backwards {
        (index + count - 1) % count
    } else {
        (index + 1) % count
    };
    state.tool = Tool::ALL[next];
    drop(state);
    session.area.queue_draw();
}

/// The palette slot for a number-row key, one-based on the keyboard and zero-based in PALETTE.
fn palette_digit(key: gtk::gdk::Key) -> Option<usize> {
    match key {
        gtk::gdk::Key::_1 => Some(0),
        gtk::gdk::Key::_2 => Some(1),
        gtk::gdk::Key::_3 => Some(2),
        gtk::gdk::Key::_4 => Some(3),
        gtk::gdk::Key::_5 => Some(4),
        gtk::gdk::Key::_6 => Some(5),
        gtk::gdk::Key::_7 => Some(6),
        gtk::gdk::Key::_8 => Some(7),
        _ => None,
    }
}

fn commit_text(state: &mut State) {
    if let Some((text, at)) = state.text.take() {
        if !text.trim().is_empty() {
            let color = state.color;
            let width = state.size(editor::Tool::Text);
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
    outcome: &Outcome,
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
            Action::SizeDown => state.step(-1),
            Action::SizeUp => state.step(1),
            Action::Level => {}
            Action::Fill => state.filled = !state.filled,
            Action::Undo => state.undo(),
            Action::Redo => state.redo(),
            Action::Copy => {
                drop(state);
                finish(session, outcome, Intent::Copy);
                return;
            }
            Action::Save => {
                drop(state);
                finish(session, outcome, Intent::Save);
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

    let selection = *session.selection.borrow();
    if !selection.contains((x, y)) {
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
            let width = state.size(editor::Tool::Marker);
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

fn begin_editing(session: &Rc<Session>) {
    *session.phase.borrow_mut() = Phase::Editing;
    session.window.set_cursor_from_name(Some("crosshair"));
    refresh_selection(session);
    refresh_crosshair(session);
    session.area.queue_draw();
    crate::trace_stage("editing");
}

fn screen_bounds(session: &Session) -> (f64, f64) {
    let geometry = session.monitor.geometry();
    (geometry.width() as f64, geometry.height() as f64)
}

fn image_point(_session: &Session, x: f64, y: f64) -> (f64, f64) {
    (x, y)
}

fn paint(session: &Session, context: &cairo::Context, width: i32, height: i32) {
    let started = std::time::Instant::now();
    let width = width as f64;
    let height = height as f64;

    if let Some(frame) = session.frame.borrow().as_ref() {
        let _ = context.set_source_surface(&frame.surface, 0.0, 0.0);
        context.paint().ok();
    }

    let selection = *session.selection.borrow();
    match *session.phase.borrow() {
        Phase::Selecting => {
        }
        Phase::Editing => {
            dim_outside(context, selection, width, height, 0.60);
            paint_shapes(session, context, selection);
            paint_handles(context, selection);
            paint_bar(session, context, width, height, selection);
        }
    }
    let elapsed = started.elapsed();
    session.paints.set(session.paints.get() + 1);
    session
        .paint_micros
        .set(session.paint_micros.get() + elapsed.as_micros() as u64);
    if std::env::var_os("GLINT_TRACE").is_some() && elapsed.as_micros() > 2000 {
        eprintln!("glint: frame painted in {} µs", elapsed.as_micros());
    }
}

fn paint_shapes(session: &Session, context: &cairo::Context, selection: Rect) {
    context.save().ok();
    context.rectangle(selection.x, selection.y, selection.width, selection.height);
    context.clip();
    let state = session.state.borrow();
    let shapes: Vec<editor::Annotation> = state.drawing().cloned().collect();
    if let Some((text, at)) = state.text.as_ref() {
        paint_text_caret(
            context,
            text,
            *at,
            state.size(editor::Tool::Text),
            state.color,
        );
    }
    drop(state);
    editor::paint_shapes(context, &shapes, 1.0, (0.0, 0.0));
    context.restore().ok();
}

fn paint_text_caret(context: &cairo::Context, text: &str, at: (f64, f64), width: f64, color: usize) {
    let (r, g, b) = editor::PALETTE[color];
    let size = width * 5.0 + 10.0;
    context.save().ok();
    context.set_source_rgb(r, g, b);
    context.set_font_size(size);
    context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    let y = at.1 + size;
    context.move_to(at.0, y);
    context.show_text(text).ok();
    let advance = context.text_extents(text).map(|e| e.x_advance()).unwrap_or(0.0);
    context.set_line_width(1.5);
    context.move_to(at.0 + advance + 1.0, y - size * 0.8);
    context.line_to(at.0 + advance + 1.0, y + size * 0.1);
    context.stroke().ok();
    context.restore().ok();
}

fn paint_bar(
    session: &Session,
    context: &cairo::Context,
    width: f64,
    height: f64,
    selection: Rect,
) {
    let (bar_width, bar_height) = editor::bar_size();
    let x = (selection.x + selection.width / 2.0 - bar_width / 2.0)
        .clamp(12.0, (width - bar_width - 12.0).max(12.0));
    let below = selection.bottom() + 14.0;
    let y = if below + bar_height <= height - 12.0 {
        below
    } else {
        (selection.y - bar_height - 14.0).max(12.0)
    };
    let origin = (x, y);
    *session.bar.borrow_mut() = origin;
    let hits = editor::bar_hits(origin);
    let state = session.state.borrow();
    let hover = *session.hover.borrow();
    editor::paint_bar(context, origin, &hits, &state, hover, session.hover_alpha.get());
    drop(state);
    if let Some(index) = hover {
        if let Some(hit) = hits.get(index) {
            let state = session.state.borrow();
            let (name, key, detail) = editor::tooltip(hit.action, &state);
            drop(state);
            editor::paint_tooltip(
                context,
                hit,
                name,
                key,
                &detail,
                origin,
                (width, height),
                session.tip_alpha.get(),
            );
        }
    }
    *session.hits.borrow_mut() = hits;
}

fn dim_outside(context: &cairo::Context, rect: Rect, width: f64, height: f64, alpha: f64) {
    context.set_source_rgba(0.0, 0.0, 0.0, alpha);
    context.rectangle(0.0, 0.0, width, rect.y);
    context.rectangle(0.0, rect.bottom(), width, height - rect.bottom());
    context.rectangle(0.0, rect.y, rect.x, rect.height);
    context.rectangle(rect.right(), rect.y, width - rect.right(), rect.height);
    context.fill().ok();
}

fn paint_handles(context: &cairo::Context, rect: Rect) {
    let points = [
        (rect.x, rect.y),
        (rect.x + rect.width / 2.0, rect.y),
        (rect.right(), rect.y),
        (rect.right(), rect.y + rect.height / 2.0),
        (rect.right(), rect.bottom()),
        (rect.x + rect.width / 2.0, rect.bottom()),
        (rect.x, rect.bottom()),
        (rect.x, rect.y + rect.height / 2.0),
    ];
    context.save().ok();
    for (x, y) in points {
        context.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        context.arc(x, y, 3.5, 0.0, std::f64::consts::TAU);
        context.fill().ok();
        context.set_source_rgba(0.0, 0.0, 0.0, 0.6);
        context.set_line_width(1.0);
        context.arc(x, y, 4.5, 0.0, std::f64::consts::TAU);
        context.stroke().ok();
    }
    context.restore().ok();
}

fn finish(
    session: &Rc<Session>,
    outcome: &Outcome,
    intent: Intent,
) {
    if *session.finished.borrow() {
        return;
    }
    *session.finished.borrow_mut() = true;
    let mut state = session.state.borrow_mut();
    commit_text(&mut state);
    let shapes = state.shapes.clone();
    drop(state);

    let selection = *session.selection.borrow();
    let factor = *session.factor.borrow();
    let image_ref = session.image.borrow();
    let Some(image) = image_ref.as_ref() else {
        *outcome.borrow_mut() = Some(Ok(None));
        session.application.quit();
        return;
    };
    let result = render_output(image, &shapes, selection, factor);
    drop(image_ref);
    let (copy, save) = match intent {
        Intent::Copy => (true, false),
        Intent::Save => (false, true),
        Intent::Both => (true, true),
    };
    *outcome.borrow_mut() = Some(result.map(|image| Some((image, copy, save))));
    session.application.quit();
}

fn render_output(
    image: &Image,
    shapes: &[editor::Annotation],
    selection: Rect,
    factor: f64,
) -> Result<Image> {
    let x = (selection.x * factor).round().max(0.0) as u32;
    let y = (selection.y * factor).round().max(0.0) as u32;
    let width = (selection.width * factor).round().max(1.0) as u32;
    let height = (selection.height * factor).round().max(1.0) as u32;
    let native_x = x.min(image.width.saturating_sub(1));
    let native_y = y.min(image.height.saturating_sub(1));
    let native_width = width.min(image.width - native_x);
    let native_height = height.min(image.height - native_y);

    let mut target = cairo::ImageSurface::create(
        cairo::Format::Rgb24,
        native_width as i32,
        native_height as i32,
    )?;
    {
        let base = crate::fx::surface_of(image, native_x, native_y, native_width, native_height)
            .ok_or_else(|| anyhow::anyhow!("could not build the output surface"))?;
        let context = cairo::Context::new(&target)?;
        let _ = context.set_source_surface(&base, 0.0, 0.0);
        context.paint().ok();
        editor::paint_shapes(
            &context,
            shapes,
            factor,
            (-selection.x * factor, -selection.y * factor),
        );
    }
    target.flush();
    let stride = target.stride() as usize;
    let data = target.data()?;
    let row_bytes = native_width as usize * 3;
    let row_stride = native_width as usize * 4;
    let mut rgb = vec![0u8; row_bytes * native_height as usize];
    for (row, out) in rgb.chunks_exact_mut(row_bytes).enumerate() {
        let line = &data[row * stride..row * stride + row_stride];
        for (pixel, out_pixel) in line.chunks_exact(4).zip(out.chunks_exact_mut(3)) {
            out_pixel.copy_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
    }
    Ok(Image {
        width: native_width,
        height: native_height,
        rgb,
        scale: image.scale,
        screen: image.screen.clone(),
    })
}

fn cancel(
    session: &Rc<Session>,
    outcome: &Outcome,
) {
    if *session.finished.borrow() {
        return;
    }
    *session.finished.borrow_mut() = true;
    *outcome.borrow_mut() = Some(Ok(None));
    session.application.quit();
}

#[cfg(test)]
mod tests {
    use super::{render_output, resize, Edge, Rect};
    use crate::editor::{Annotation, Shape};
    use crate::kwin::Image;

    fn striped() -> Image {
        let mut rgb = Vec::new();
        for y in 0..4u32 {
            for x in 0..4u32 {
                rgb.extend_from_slice(&[(x * 40) as u8, (y * 40) as u8, 90]);
            }
        }
        Image {
            width: 4,
            height: 4,
            rgb,
            scale: 1.0,
            screen: None,
        }
    }

    #[test]
    fn render_output_crops_the_selection() {
        let image = striped();
        let selection = Rect {
            x: 1.0,
            y: 1.0,
            width: 2.0,
            height: 2.0,
        };
        let output = render_output(&image, &[], selection, 1.0).unwrap();
        assert_eq!((output.width, output.height), (2, 2));
        let mut expected = Vec::new();
        for y in 1..3usize {
            for x in 1..3usize {
                let index = (y * 4 + x) * 3;
                expected.extend_from_slice(&image.rgb[index..index + 3]);
            }
        }
        assert_eq!(output.rgb, expected);
    }

    #[test]
    fn render_output_places_shapes_in_selection_space() {
        let image = striped();
        let selection = Rect {
            x: 1.0,
            y: 1.0,
            width: 2.0,
            height: 2.0,
        };
        let shapes = vec![Annotation {
            shape: Shape::Box {
                from: (1.0, 1.0),
                to: (2.0, 2.0),
                filled: true,
            },
            color: 0,
            width: 1.0,
        }];
        let output = render_output(&image, &shapes, selection, 1.0).unwrap();
        assert_eq!(&output.rgb[..3], &[255, 76, 76]);
        assert_ne!(&output.rgb[3..6], &[255, 76, 76]);
    }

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
    fn resizing_from_the_left_moves_the_edge_only() {
        let original = Rect {
            x: 10.0,
            y: 10.0,
            width: 40.0,
            height: 40.0,
        };
        let resized = resize(original, Edge::Left, -5.0, 0.0, (100.0, 100.0));
        assert_eq!(resized.x, 5.0);
        assert_eq!(resized.width, 45.0);
        assert_eq!(resized.y, 10.0);
        assert_eq!(resized.height, 40.0);
    }

    #[test]
    fn resizing_never_inverts_the_rectangle() {
        let original = Rect {
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 20.0,
        };
        let resized = resize(original, Edge::Right, -40.0, 0.0, (100.0, 100.0));
        assert!(resized.width > 0.0);
    }
}
