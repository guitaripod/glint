use gtk::cairo;
use std::rc::Rc;

pub const BUTTON: f64 = 38.0;
pub const GAP: f64 = 6.0;
pub const PAD: f64 = 8.0;

pub const PALETTE: [(f64, f64, f64); 8] = [
    (1.0, 0.30, 0.30),
    (1.0, 0.65, 0.24),
    (1.0, 0.88, 0.30),
    (0.20, 0.89, 0.61),
    (0.30, 0.64, 1.0),
    (0.72, 0.44, 1.0),
    (1.0, 1.0, 1.0),
    (0.05, 0.05, 0.07),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Rect,
    Ellipse,
    Pen,
    Highlighter,
    Text,
    Marker,
    Blur,
    Mosaic,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Arrow,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Pen,
        Tool::Highlighter,
        Tool::Text,
        Tool::Marker,
        Tool::Blur,
        Tool::Mosaic,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Tool(Tool),
    Color(usize),
    Narrower,
    Wider,
    Fill,
    Undo,
    Redo,
    Copy,
    Save,
    Cancel,
}

#[derive(Clone)]
pub struct Hit {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub action: Action,
}

#[derive(Clone)]
pub enum Shape {
    Arrow {
        from: (f64, f64),
        to: (f64, f64),
    },
    Box {
        from: (f64, f64),
        to: (f64, f64),
        filled: bool,
    },
    Ellipse {
        from: (f64, f64),
        to: (f64, f64),
        filled: bool,
    },
    Stroke {
        points: Vec<(f64, f64)>,
        highlighter: bool,
    },
    Text {
        at: (f64, f64),
        text: String,
    },
    Marker {
        at: (f64, f64),
        number: u32,
    },
    Blur {
        from: (f64, f64),
        to: (f64, f64),
        patch: Option<Rc<cairo::ImageSurface>>,
    },
    Mosaic {
        from: (f64, f64),
        to: (f64, f64),
        patch: Option<Rc<cairo::ImageSurface>>,
    },
}

#[derive(Clone)]
pub struct Annotation {
    pub shape: Shape,
    pub color: usize,
    pub width: f64,
}

pub struct State {
    pub tool: Tool,
    pub color: usize,
    pub width: f64,
    pub filled: bool,
    pub shapes: Vec<Annotation>,
    pub redo: Vec<Annotation>,
    pub draft: Option<Annotation>,
    pub text: Option<(String, (f64, f64))>,
    pub markers: u32,
}

impl State {
    pub fn new() -> Self {
        Self {
            tool: Tool::Arrow,
            color: 0,
            width: 4.0,
            filled: false,
            shapes: Vec::new(),
            redo: Vec::new(),
            draft: None,
            text: None,
            markers: 0,
        }
    }

    pub fn commit(&mut self, annotation: Annotation) {
        self.shapes.push(annotation);
        self.redo.clear();
    }

    pub fn undo(&mut self) {
        if let Some(shape) = self.shapes.pop() {
            self.redo.push(shape);
        }
    }

    pub fn redo(&mut self) {
        if let Some(shape) = self.redo.pop() {
            self.shapes.push(shape);
        }
    }

    pub fn drawing(&self) -> impl Iterator<Item = &Annotation> {
        self.shapes.iter().chain(self.draft.iter())
    }
}

fn actions() -> Vec<Action> {
    let mut list: Vec<Action> = Tool::ALL.iter().map(|tool| Action::Tool(*tool)).collect();
    list.extend((0..PALETTE.len()).map(Action::Color));
    list.push(Action::Narrower);
    list.push(Action::Wider);
    list.push(Action::Fill);
    list.push(Action::Undo);
    list.push(Action::Redo);
    list.push(Action::Copy);
    list.push(Action::Save);
    list.push(Action::Cancel);
    list
}

pub fn bar_size() -> (f64, f64) {
    let count = actions().len() as f64;
    (
        PAD * 2.0 + count * BUTTON + (count - 1.0) * GAP,
        BUTTON + PAD * 2.0,
    )
}

pub fn bar_hits(origin: (f64, f64)) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut x = origin.0 + PAD;
    for action in actions() {
        hits.push(Hit {
            x,
            y: origin.1 + PAD,
            width: BUTTON,
            height: BUTTON,
            action,
        });
        x += BUTTON + GAP;
    }
    hits
}

pub fn paint_bar(context: &cairo::Context, origin: (f64, f64), hits: &[Hit], state: &State) {
    let (width, height) = bar_size();
    context.save().ok();
    context.set_source_rgba(0.07, 0.07, 0.09, 0.97);
    rounded(context, origin.0, origin.1, width, height, 10.0);
    context.fill().ok();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    context.set_line_width(1.0);
    rounded(context, origin.0 + 0.5, origin.1 + 0.5, width - 1.0, height - 1.0, 10.0);
    context.stroke().ok();

    for hit in hits {
        let active = match hit.action {
            Action::Tool(tool) => tool == state.tool,
            Action::Color(index) => index == state.color,
            Action::Fill => state.filled,
            _ => false,
        };
        if active {
            context.set_source_rgba(0.32, 0.33, 0.40, 0.95);
            rounded(context, hit.x, hit.y, hit.width, hit.height, 7.0);
            context.fill().ok();
        }
        paint_action(context, hit, state);
    }
    context.restore().ok();
}

fn paint_action(context: &cairo::Context, hit: &Hit, state: &State) {
    let cx = hit.x + hit.width / 2.0;
    let cy = hit.y + hit.height / 2.0;
    context.save().ok();
    context.set_line_width(1.7);
    context.set_line_cap(cairo::LineCap::Round);
    context.set_line_join(cairo::LineJoin::Round);

    match hit.action {
        Action::Tool(tool) => {
            let dim = if tool == state.tool { 1.0 } else { 0.85 };
            context.set_source_rgba(0.94, 0.95, 0.97, dim);
            paint_tool(context, tool, cx, cy);
        }
        Action::Color(index) => {
            let (r, g, b) = PALETTE[index];
            context.set_source_rgb(r, g, b);
            context.arc(cx, cy, 10.0, 0.0, std::f64::consts::TAU);
            context.fill().ok();
            if index == state.color {
                context.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                context.arc(cx, cy, 13.5, 0.0, std::f64::consts::TAU);
                context.stroke().ok();
            }
        }
        Action::Narrower | Action::Wider => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.85);
            let thickness = if hit.action == Action::Narrower { 1.5 } else { 5.0 };
            context.set_line_width(thickness);
            context.move_to(cx - 8.0, cy);
            context.line_to(cx + 8.0, cy);
            context.stroke().ok();
            context.set_line_width(1.7);
            let sign = if hit.action == Action::Narrower { -1.0 } else { 1.0 };
            context.move_to(cx + 8.0 * sign, cy - 5.5);
            context.line_to(cx + 8.0 * sign, cy + 5.5);
            context.stroke().ok();
        }
        Action::Fill => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.85);
            context.rectangle(cx - 9.0, cy - 9.0, 18.0, 18.0);
            context.stroke().ok();
            if state.filled {
                context.set_source_rgba(0.94, 0.95, 0.97, 0.9);
                context.rectangle(cx - 5.0, cy - 5.0, 10.0, 10.0);
                context.fill().ok();
            }
        }
        Action::Undo | Action::Redo => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.85);
            let direction = if hit.action == Action::Undo { 1.0 } else { -1.0 };
            context.arc(cx, cy + 2.0, 8.5, std::f64::consts::PI, std::f64::consts::TAU);
            context.stroke().ok();
            context.move_to(cx - 8.5 * direction, cy + 2.0);
            context.line_to(cx - 3.0 * direction, cy + 2.0);
            context.line_to(cx - 3.0 * direction, cy - 2.5);
            context.stroke().ok();
        }
        Action::Copy => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.85);
            context.rectangle(cx - 9.0, cy - 9.0, 12.0, 14.0);
            context.stroke().ok();
            context.rectangle(cx - 3.0, cy - 3.0, 12.0, 14.0);
            context.stroke().ok();
        }
        Action::Save => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.85);
            context.move_to(cx, cy - 10.0);
            context.line_to(cx, cy + 3.0);
            context.stroke().ok();
            context.move_to(cx - 5.5, cy - 2.0);
            context.line_to(cx, cy + 3.0);
            context.line_to(cx + 5.5, cy - 2.0);
            context.stroke().ok();
            context.move_to(cx - 10.0, cy + 9.0);
            context.line_to(cx + 10.0, cy + 9.0);
            context.stroke().ok();
        }
        Action::Cancel => {
            context.set_source_rgba(0.95, 0.45, 0.45, 0.95);
            context.move_to(cx - 7.0, cy - 7.0);
            context.line_to(cx + 7.0, cy + 7.0);
            context.move_to(cx + 7.0, cy - 7.0);
            context.line_to(cx - 7.0, cy + 7.0);
            context.stroke().ok();
        }
    }
    context.restore().ok();
}

fn paint_tool(context: &cairo::Context, tool: Tool, cx: f64, cy: f64) {
    match tool {
        Tool::Arrow => {
            context.move_to(cx - 10.0, cy + 9.0);
            context.line_to(cx + 9.0, cy - 9.0);
            context.stroke().ok();
            context.move_to(cx + 1.5, cy - 9.0);
            context.line_to(cx + 9.0, cy - 9.0);
            context.line_to(cx + 9.0, cy - 1.5);
            context.stroke().ok();
        }
        Tool::Rect => {
            context.rectangle(cx - 10.0, cy - 8.0, 20.0, 16.0);
            context.stroke().ok();
        }
        Tool::Ellipse => {
            context.arc(cx, cy, 9.0, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
        }
        Tool::Pen => {
            context.move_to(cx - 10.0, cy + 9.0);
            context.curve_to(cx - 4.0, cy - 11.0, cx + 3.0, cy + 11.0, cx + 10.0, cy - 9.0);
            context.stroke().ok();
        }
        Tool::Highlighter => {
            context.set_line_width(6.0);
            context.move_to(cx - 10.0, cy + 4.5);
            context.line_to(cx + 10.0, cy - 4.5);
            context.stroke().ok();
        }
        Tool::Text => {
            context.move_to(cx - 8.0, cy - 9.0);
            context.line_to(cx + 8.0, cy - 9.0);
            context.move_to(cx, cy - 9.0);
            context.line_to(cx, cy + 9.0);
            context.stroke().ok();
        }
        Tool::Marker => {
            context.arc(cx, cy, 9.0, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
            context.set_font_size(12.0);
            context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            context.move_to(cx - 3.5, cy + 4.5);
            context.show_text("1").ok();
        }
        Tool::Blur => {
            context.arc(cx, cy, 9.5, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
            context.arc(cx, cy, 5.0, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
            context.arc(cx, cy, 1.5, 0.0, std::f64::consts::TAU);
            context.fill().ok();
        }
        Tool::Mosaic => {
            context.rectangle(cx - 9.0, cy - 9.0, 18.0, 18.0);
            context.stroke().ok();
            context.move_to(cx - 3.0, cy - 9.0);
            context.line_to(cx - 3.0, cy + 9.0);
            context.move_to(cx + 3.0, cy - 9.0);
            context.line_to(cx + 3.0, cy + 9.0);
            context.move_to(cx - 9.0, cy - 3.0);
            context.line_to(cx + 9.0, cy - 3.0);
            context.move_to(cx - 9.0, cy + 3.0);
            context.line_to(cx + 9.0, cy + 3.0);
            context.stroke().ok();
        }
    }
}

fn rounded(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    context.new_sub_path();
    context.arc(
        x + width - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        0.0,
    );
    context.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    context.arc(
        x + radius,
        y + height - radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    context.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::PI,
        1.5 * std::f64::consts::PI,
    );
    context.close_path();
}

pub fn paint_shapes(
    context: &cairo::Context,
    shapes: &[Annotation],
    scale: f64,
    origin: (f64, f64),
) {
    context.save().ok();
    context.translate(origin.0, origin.1);
    context.scale(scale, scale);
    for annotation in shapes {
        paint_annotation(context, annotation);
    }
    context.restore().ok();
}

fn paint_annotation(context: &cairo::Context, annotation: &Annotation) {
    let (r, g, b) = PALETTE[annotation.color];
    context.save().ok();
    context.set_line_cap(cairo::LineCap::Round);
    context.set_line_join(cairo::LineJoin::Round);
    context.set_line_width(annotation.width);

    match &annotation.shape {
        Shape::Arrow { from, to } => {
            context.set_source_rgb(r, g, b);
            context.move_to(from.0, from.1);
            context.line_to(to.0, to.1);
            context.stroke().ok();
            let angle = (to.1 - from.1).atan2(to.0 - from.0);
            let head = (annotation.width * 3.5).max(10.0);
            for turn in [2.6, -2.6] {
                context.move_to(to.0, to.1);
                context.line_to(
                    to.0 + head * (angle + turn).cos(),
                    to.1 + head * (angle + turn).sin(),
                );
            }
            context.stroke().ok();
        }
        Shape::Box { from, to, filled } => {
            context.set_source_rgb(r, g, b);
            let (x, y, w, h) = rect_of(*from, *to);
            context.rectangle(x, y, w, h);
            if *filled {
                context.fill().ok();
            } else {
                context.stroke().ok();
            }
        }
        Shape::Ellipse { from, to, filled } => {
            context.set_source_rgb(r, g, b);
            let (x, y, w, h) = rect_of(*from, *to);
            context.save().ok();
            context.translate(x + w / 2.0, y + h / 2.0);
            context.scale(w.max(1.0) / 2.0, h.max(1.0) / 2.0);
            context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            context.restore().ok();
            if *filled {
                context.fill().ok();
            } else {
                context.stroke().ok();
            }
        }
        Shape::Stroke { points, highlighter } => {
            if *highlighter {
                context.set_source_rgba(r, g, b, 0.35);
                context.set_line_width(annotation.width * 4.0);
            } else {
                context.set_source_rgb(r, g, b);
            }
            if let Some(first) = points.first() {
                context.move_to(first.0, first.1);
                for point in &points[1..] {
                    context.line_to(point.0, point.1);
                }
                context.stroke().ok();
            }
        }
        Shape::Text { at, text } => {
            context.set_source_rgb(r, g, b);
            let size = annotation.width * 5.0 + 10.0;
            context.set_font_size(size);
            context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            context.move_to(at.0, at.1 + size);
            context.show_text(text).ok();
        }
        Shape::Marker { at, number } => {
            let radius = annotation.width * 2.6 + 8.0;
            context.set_source_rgb(r, g, b);
            context.arc(at.0, at.1, radius, 0.0, std::f64::consts::TAU);
            context.fill().ok();
            let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            if luminance > 0.6 {
                context.set_source_rgb(0.05, 0.05, 0.07);
            } else {
                context.set_source_rgb(1.0, 1.0, 1.0);
            }
            let size = radius * 1.25;
            context.set_font_size(size);
            context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            let glyph = number.to_string();
            if let Ok(extents) = context.text_extents(&glyph) {
                context.move_to(
                    at.0 - extents.width() / 2.0 - extents.x_bearing(),
                    at.1 + size * 0.36,
                );
                context.show_text(&glyph).ok();
            }
        }
        Shape::Blur { from, to, patch } | Shape::Mosaic { from, to, patch } => {
            let (x, y, w, h) = rect_of(*from, *to);
            match patch {
                Some(surface) => {
                    context.set_source_surface(&**surface, x, y).ok();
                    context.rectangle(x, y, w, h);
                    context.fill().ok();
                }
                None => {
                    context.set_source_rgba(0.1, 0.1, 0.12, 0.55);
                    context.rectangle(x, y, w, h);
                    context.fill().ok();
                }
            }
        }
    }
    context.restore().ok();
}

fn rect_of(from: (f64, f64), to: (f64, f64)) -> (f64, f64, f64, f64) {
    let x = from.0.min(to.0);
    let y = from.1.min(to.1);
    (x, y, (from.0 - to.0).abs(), (from.1 - to.1).abs())
}

pub fn hit_test(hits: &[Hit], x: f64, y: f64) -> Option<Action> {
    hits.iter()
        .find(|hit| x >= hit.x && x <= hit.x + hit.width && y >= hit.y && y <= hit.y + hit.height)
        .map(|hit| hit.action)
}

pub fn start_shape(tool: Tool, at: (f64, f64), state: &mut State) -> Option<Annotation> {
    let width = state.width;
    let color = state.color;
    let shape = match tool {
        Tool::Arrow => Shape::Arrow {
            from: at,
            to: at,
        },
        Tool::Rect => Shape::Box {
            from: at,
            to: at,
            filled: state.filled,
        },
        Tool::Ellipse => Shape::Ellipse {
            from: at,
            to: at,
            filled: state.filled,
        },
        Tool::Pen => Shape::Stroke {
            points: vec![at],
            highlighter: false,
        },
        Tool::Highlighter => Shape::Stroke {
            points: vec![at],
            highlighter: true,
        },
        Tool::Blur => Shape::Blur {
            from: at,
            to: at,
            patch: None,
        },
        Tool::Mosaic => Shape::Mosaic {
            from: at,
            to: at,
            patch: None,
        },
        Tool::Marker => {
            state.markers += 1;
            state.commit(Annotation {
                shape: Shape::Marker {
                    at,
                    number: state.markers,
                },
                color,
                width,
            });
            return None;
        }
        Tool::Text => {
            state.text = Some((String::new(), at));
            return None;
        }
    };
    Some(Annotation {
        shape,
        color,
        width,
    })
}

pub fn update_shape(annotation: &mut Annotation, to: (f64, f64)) {
    match &mut annotation.shape {
        Shape::Arrow { to: end, .. } => *end = to,
        Shape::Box { to: end, .. } => *end = to,
        Shape::Ellipse { to: end, .. } => *end = to,
        Shape::Blur { to: end, .. } => *end = to,
        Shape::Mosaic { to: end, .. } => *end = to,
        Shape::Stroke { points, .. } => points.push(to),
        _ => {}
    }
}

pub fn resolve_effect(annotation: &mut Annotation, image: &crate::kwin::Image, factor: f64) {
    match &mut annotation.shape {
        Shape::Blur { from, to, patch } if patch.is_none() => {
            if let Some(result) = crate::fx::blur(image, factor, *from, *to, annotation.width) {
                *patch = crate::fx::surface(&result).map(Rc::new);
            }
        }
        Shape::Mosaic { from, to, patch } if patch.is_none() => {
            if let Some(result) = crate::fx::mosaic(image, factor, *from, *to, 10.0) {
                *patch = crate::fx::surface(&result).map(Rc::new);
            }
        }
        _ => {}
    }
}

pub fn finish_shape(annotation: Annotation) -> Option<Annotation> {
    match &annotation.shape {
        Shape::Arrow { from, to } | Shape::Box { from, to, .. } | Shape::Ellipse { from, to, .. } => {
            if (from.0 - to.0).abs() < 2.0 && (from.1 - to.1).abs() < 2.0 {
                return None;
            }
        }
        Shape::Blur { from, to, .. } | Shape::Mosaic { from, to, .. } => {
            if (from.0 - to.0).abs() < 6.0 && (from.1 - to.1).abs() < 6.0 {
                return None;
            }
        }
        Shape::Stroke { points, .. } => {
            if points.len() < 2 {
                return None;
            }
        }
        _ => {}
    }
    Some(annotation)
}
