use gtk::cairo;
use std::collections::HashMap;

pub const PALETTE: [(f64, f64, f64); 6] = [
    (1.0, 0.30, 0.30),
    (1.0, 0.65, 0.24),
    (0.20, 0.89, 0.61),
    (0.30, 0.64, 1.0),
    (1.0, 1.0, 1.0),
    (0.05, 0.05, 0.07),
];

const GLYPH_OFFSET: f64 = 25.0;
const BUTTON: f64 = 34.0;
const GAP: f64 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Rect,
    Ellipse,
    Pen,
    Highlighter,
    Text,
    Marker,
    Mosaic,
}

impl Tool {
    pub const ALL: [Tool; 8] = [
        Tool::Arrow,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Pen,
        Tool::Highlighter,
        Tool::Text,
        Tool::Marker,
        Tool::Mosaic,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Tool(Tool),
    Color(usize),
    Narrower,
    Wider,
    Undo,
    Redo,
    Done,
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
    Arrow { from: (f64, f64), to: (f64, f64) },
    Box { from: (f64, f64), to: (f64, f64) },
    Ellipse { from: (f64, f64), to: (f64, f64) },
    Stroke { points: Vec<(f64, f64)>, highlighter: bool },
    Text { at: (f64, f64), text: String },
    Marker { at: (f64, f64), number: u32 },
    Mosaic { from: (f64, f64), to: (f64, f64) },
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

pub const TOOLBAR_HEIGHT: f64 = BUTTON + GAP * 2.0;
pub const MIN_WIDTH: f64 = 940.0;

pub fn toolbar(width: f64, height: f64, state: &State) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut x = GLYPH_OFFSET;

    for tool in Tool::ALL {
        hits.push(Hit {
            x,
            y: height - BUTTON - GAP,
            width: BUTTON,
            height: BUTTON,
            action: Action::Tool(tool),
        });
        x += BUTTON + GAP;
    }

    x += GAP * 2.0;
    for (index, _) in PALETTE.iter().enumerate() {
        hits.push(Hit {
            x,
            y: height - BUTTON - GAP,
            width: BUTTON,
            height: BUTTON,
            action: Action::Color(index),
        });
        x += BUTTON + GAP;
    }

    for action in [Action::Narrower, Action::Wider, Action::Undo, Action::Redo] {
        hits.push(Hit {
            x,
            y: height - BUTTON - GAP,
            width: BUTTON,
            height: BUTTON,
            action,
        });
        x += BUTTON + GAP;
    }

    let right = width - GLYPH_OFFSET - BUTTON;
    hits.push(Hit {
        x: right,
        y: height - BUTTON - GAP,
        width: BUTTON,
        height: BUTTON,
        action: Action::Done,
    });
    hits.push(Hit {
        x: right - BUTTON - GAP,
        y: height - BUTTON - GAP,
        width: BUTTON,
        height: BUTTON,
        action: Action::Cancel,
    });

    let _ = state;
    hits
}

pub fn paint_toolbar(context: &cairo::Context, width: f64, height: f64, hits: &[Hit], state: &State) {
    context.save().ok();
    context.set_source_rgba(0.06, 0.06, 0.08, 0.96);
    context.rectangle(0.0, height - BUTTON - GAP * 2.0, width, BUTTON + GAP * 2.0);
    context.fill().ok();

    for hit in hits {
        let active = match hit.action {
            Action::Tool(tool) => tool == state.tool,
            Action::Color(index) => index == state.color,
            _ => false,
        };
        if active {
            context.set_source_rgba(0.30, 0.30, 0.36, 0.9);
            rounded(context, hit.x, hit.y, hit.width, hit.height, 6.0);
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
    context.set_line_width(1.8);
    context.set_line_cap(cairo::LineCap::Round);
    context.set_line_join(cairo::LineJoin::Round);

    match hit.action {
        Action::Tool(tool) => {
            context.set_source_rgba(0.93, 0.94, 0.96, if tool == state.tool { 1.0 } else { 0.85 });
            paint_tool(context, tool, cx, cy);
        }
        Action::Color(index) => {
            let (r, g, b) = PALETTE[index];
            context.set_source_rgb(r, g, b);
            context.arc(cx, cy, 9.0, 0.0, std::f64::consts::TAU);
            context.fill().ok();
            if index == state.color {
                context.set_source_rgba(1.0, 1.0, 1.0, 0.85);
                context.arc(cx, cy, 12.5, 0.0, std::f64::consts::TAU);
                context.stroke().ok();
            }
        }
        Action::Narrower | Action::Wider => {
            context.set_source_rgba(0.93, 0.94, 0.96, 0.85);
            let thickness = if hit.action == Action::Narrower { 1.5 } else { 5.0 };
            context.set_line_width(thickness);
            context.move_to(cx - 7.0, cy);
            context.line_to(cx + 7.0, cy);
            context.stroke().ok();
            context.set_line_width(1.8);
            let sign = if hit.action == Action::Narrower { -1.0 } else { 1.0 };
            context.move_to(cx + 7.0 * sign, cy - 5.0);
            context.line_to(cx + 7.0 * sign, cy + 5.0);
            context.stroke().ok();
        }
        Action::Undo | Action::Redo => {
            context.set_source_rgba(0.93, 0.94, 0.96, 0.85);
            let direction = if hit.action == Action::Undo { 1.0 } else { -1.0 };
            context.arc(cx, cy + 2.0, 8.0, std::f64::consts::PI, std::f64::consts::TAU);
            context.stroke().ok();
            context.move_to(cx - 8.0 * direction, cy + 2.0);
            context.line_to(cx - 3.0 * direction, cy + 2.0);
            context.line_to(cx - 3.0 * direction, cy - 2.0);
            context.stroke().ok();
        }
        Action::Done => {
            context.set_source_rgba(0.20, 0.89, 0.61, 0.95);
            context.move_to(cx - 7.0, cy);
            context.line_to(cx - 2.0, cy + 6.0);
            context.line_to(cx + 8.0, cy - 7.0);
            context.stroke().ok();
        }
        Action::Cancel => {
            context.set_source_rgba(0.93, 0.94, 0.96, 0.85);
            context.move_to(cx - 6.0, cy - 6.0);
            context.line_to(cx + 6.0, cy + 6.0);
            context.move_to(cx + 6.0, cy - 6.0);
            context.line_to(cx - 6.0, cy + 6.0);
            context.stroke().ok();
        }
    }
    context.restore().ok();
}

fn paint_tool(context: &cairo::Context, tool: Tool, cx: f64, cy: f64) {
    match tool {
        Tool::Arrow => {
            context.move_to(cx - 9.0, cy + 8.0);
            context.line_to(cx + 8.0, cy - 8.0);
            context.stroke().ok();
            context.move_to(cx + 1.0, cy - 8.0);
            context.line_to(cx + 8.0, cy - 8.0);
            context.line_to(cx + 8.0, cy - 1.0);
            context.stroke().ok();
        }
        Tool::Rect => {
            context.rectangle(cx - 9.0, cy - 7.0, 18.0, 14.0);
            context.stroke().ok();
        }
        Tool::Ellipse => {
            context.arc(cx, cy, 8.5, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
        }
        Tool::Pen => {
            context.move_to(cx - 9.0, cy + 8.0);
            context.curve_to(cx - 4.0, cy - 10.0, cx + 3.0, cy + 10.0, cx + 9.0, cy - 8.0);
            context.stroke().ok();
        }
        Tool::Highlighter => {
            context.set_line_width(5.0);
            context.move_to(cx - 9.0, cy + 4.0);
            context.line_to(cx + 9.0, cy - 4.0);
            context.stroke().ok();
        }
        Tool::Text => {
            context.move_to(cx - 7.0, cy - 8.0);
            context.line_to(cx + 7.0, cy - 8.0);
            context.move_to(cx, cy - 8.0);
            context.line_to(cx, cy + 8.0);
            context.stroke().ok();
        }
        Tool::Marker => {
            context.arc(cx, cy, 8.0, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
            context.set_font_size(11.0);
            context.move_to(cx - 3.0, cy + 4.0);
            context.show_text("1").ok();
        }
        Tool::Mosaic => {
            context.rectangle(cx - 8.0, cy - 8.0, 16.0, 16.0);
            context.stroke().ok();
            context.move_to(cx - 2.0, cy - 8.0);
            context.line_to(cx - 2.0, cy + 8.0);
            context.move_to(cx + 4.0, cy - 8.0);
            context.line_to(cx + 4.0, cy + 8.0);
            context.move_to(cx - 8.0, cy - 2.0);
            context.line_to(cx + 8.0, cy - 2.0);
            context.move_to(cx - 8.0, cy + 4.0);
            context.line_to(cx + 8.0, cy + 4.0);
            context.stroke().ok();
        }
    }
}

fn rounded(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    context.new_sub_path();
    context.arc(x + width - radius, y + radius, radius, -std::f64::consts::FRAC_PI_2, 0.0);
    context.arc(x + width - radius, y + height - radius, radius, 0.0, std::f64::consts::FRAC_PI_2);
    context.arc(x + radius, y + height - radius, radius, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    context.arc(x + radius, y + radius, radius, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    context.close_path();
}

pub fn paint_shapes(
    context: &cairo::Context,
    base: &cairo::ImageSurface,
    shapes: &[Annotation],
    scale: f64,
    offset: (f64, f64),
    scratch: &mut HashMap<u32, cairo::ImageSurface>,
) {
    context.save().ok();
    context.translate(offset.0, offset.1);
    context.scale(scale, scale);
    for annotation in shapes {
        paint_annotation(context, base, annotation, scratch);
    }
    context.restore().ok();
}

fn paint_annotation(
    context: &cairo::Context,
    base: &cairo::ImageSurface,
    annotation: &Annotation,
    scratch: &mut HashMap<u32, cairo::ImageSurface>,
) {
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
                context.line_to(to.0 + head * (angle + turn).cos(), to.1 + head * (angle + turn).sin());
            }
            context.stroke().ok();
        }
        Shape::Box { from, to } => {
            context.set_source_rgb(r, g, b);
            let (x, y, w, h) = rect_of(*from, *to);
            context.rectangle(x, y, w, h);
            context.stroke().ok();
        }
        Shape::Ellipse { from, to } => {
            context.set_source_rgb(r, g, b);
            let (x, y, w, h) = rect_of(*from, *to);
            context.save().ok();
            context.translate(x + w / 2.0, y + h / 2.0);
            context.scale(w.max(1.0) / 2.0, h.max(1.0) / 2.0);
            context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            context.restore().ok();
            context.stroke().ok();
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
        Shape::Mosaic { from, to } => {
            paint_mosaic(context, base, *from, *to, scratch);
        }
    }
    context.restore().ok();
}

fn paint_mosaic(
    context: &cairo::Context,
    base: &cairo::ImageSurface,
    from: (f64, f64),
    to: (f64, f64),
    scratch: &mut HashMap<u32, cairo::ImageSurface>,
) {
    let (x, y, w, h) = rect_of(from, to);
    if w < 2.0 || h < 2.0 {
        return;
    }
    let _ = scratch;
    let block = 10.0;
    let small_w = ((w / block).round() as i32).max(1);
    let small_h = ((h / block).round() as i32).max(1);
    let Ok(surface) = cairo::ImageSurface::create(cairo::Format::Rgb24, small_w, small_h) else {
        return;
    };
    {
        let target = gtk::cairo::Context::new(&surface).unwrap();
        target.scale(small_w as f64 / w, small_h as f64 / h);
        target.set_source_surface(base, -x, -y).ok();
        target.paint().ok();
    }
    let pattern = cairo::SurfacePattern::create(&surface);
    pattern.set_filter(cairo::Filter::Nearest);
    pattern.set_matrix(cairo::Matrix::new(
        small_w as f64 / w,
        0.0,
        0.0,
        small_h as f64 / h,
        -x * small_w as f64 / w,
        -y * small_h as f64 / h,
    ));
    if let Err(error) = context.set_source(&pattern) {
        eprintln!("glint: mosaic set_source failed: {error}");
        return;
    }
    context.rectangle(x, y, w, h);
    if let Err(error) = context.fill() {
        eprintln!("glint: mosaic fill failed: {error}");
    }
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
        Tool::Arrow => Shape::Arrow { from: at, to: at },
        Tool::Rect => Shape::Box { from: at, to: at },
        Tool::Ellipse => Shape::Ellipse { from: at, to: at },
        Tool::Pen => Shape::Stroke { points: vec![at], highlighter: false },
        Tool::Highlighter => Shape::Stroke { points: vec![at], highlighter: true },
        Tool::Mosaic => Shape::Mosaic { from: at, to: at },
        Tool::Marker => {
            state.markers += 1;
            state.commit(Annotation {
                shape: Shape::Marker { at, number: state.markers },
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
    Some(Annotation { shape, color, width })
}

pub fn update_shape(annotation: &mut Annotation, to: (f64, f64)) {
    match &mut annotation.shape {
        Shape::Arrow { to: end, .. } => *end = to,
        Shape::Box { to: end, .. } => *end = to,
        Shape::Ellipse { to: end, .. } => *end = to,
        Shape::Mosaic { to: end, .. } => *end = to,
        Shape::Stroke { points, .. } => points.push(to),
        _ => {}
    }
}

pub fn finish_shape(annotation: Annotation) -> Option<Annotation> {
    match &annotation.shape {
        Shape::Arrow { from, to } | Shape::Box { from, to } | Shape::Ellipse { from, to } => {
            if (from.0 - to.0).abs() < 2.0 && (from.1 - to.1).abs() < 2.0 {
                return None;
            }
        }
        Shape::Mosaic { from, to } => {
            if (from.0 - to.0).abs() < 4.0 && (from.1 - to.1).abs() < 4.0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient() -> cairo::ImageSurface {
        let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, 64, 64).unwrap();
        let context = cairo::Context::new(&surface).unwrap();
        for row in 0..64 {
            let value = row as f64 / 64.0;
            context.set_source_rgb(value, 0.2, 1.0 - value);
            context.rectangle(0.0, row as f64, 64.0, 1.0);
            context.fill().unwrap();
        }
        surface
    }

    fn pixel(surface: &mut cairo::ImageSurface, x: usize, y: usize) -> (u8, u8, u8) {
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let offset = y * stride + x * 4;
        (data[offset + 2], data[offset + 1], data[offset])
    }

    #[test]
    fn mosaic_flattens_blocks() {
        let base = gradient();
        let mut target = cairo::ImageSurface::create(cairo::Format::Rgb24, 64, 64).unwrap();
        {
            let context = cairo::Context::new(&target).unwrap();
            context.set_source_surface(&base, 0.0, 0.0).unwrap();
            context.paint().unwrap();
            let shapes = vec![Annotation {
                shape: Shape::Mosaic {
                    from: (8.0, 8.0),
                    to: (56.0, 56.0),
                },
                color: 0,
                width: 4.0,
            }];
            let mut scratch = HashMap::new();
            paint_shapes(&context, &base, &shapes, 1.0, (0.0, 0.0), &mut scratch);
        }
        target.flush();
        let inside_a = pixel(&mut target, 20, 20);
        let inside_b = pixel(&mut target, 20, 24);
        let outside_a = pixel(&mut target, 40, 2);
        let outside_b = pixel(&mut target, 40, 6);
        assert_eq!(inside_a, inside_b, "pixels inside one mosaic block must match");
        assert_ne!(outside_a, outside_b, "the untouched gradient must keep changing");
    }
}
