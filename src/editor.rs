use gtk::cairo;
use std::rc::Rc;

pub const BUTTON: f64 = 44.0;
pub const GAP: f64 = 5.0;
pub const PAD: f64 = 10.0;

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
    Focus,
    Spotlight,
}

pub const STROKE_LEVELS: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0];
pub const BLUR_LEVELS: [f64; 6] = [4.0, 8.0, 14.0, 22.0, 34.0, 50.0];
pub const MOSAIC_LEVELS: [f64; 5] = [6.0, 10.0, 14.0, 20.0, 28.0];
pub const SPOTLIGHT_LEVELS: [f64; 5] = [30.0, 45.0, 60.0, 75.0, 90.0];

impl Tool {
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|item| *item == self).unwrap_or(0)
    }

    pub fn levels(self) -> &'static [f64] {
        match self {
            Tool::Blur | Tool::Focus => &BLUR_LEVELS,
            Tool::Mosaic => &MOSAIC_LEVELS,
            Tool::Spotlight => &SPOTLIGHT_LEVELS,
            _ => &STROKE_LEVELS,
        }
    }

    pub fn default_level(self) -> usize {
        match self {
            Tool::Blur | Tool::Focus => 3,
            Tool::Mosaic => 1,
            Tool::Spotlight => 2,
            _ => 3,
        }
    }

    pub fn parameter(self) -> &'static str {
        match self {
            Tool::Blur | Tool::Focus => "strength",
            Tool::Mosaic => "block",
            Tool::Spotlight => "dim",
            _ => "thickness",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Tool::Spotlight => "%",
            _ => "px",
        }
    }

    pub const ALL: [Tool; 11] = [
        Tool::Arrow,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Pen,
        Tool::Highlighter,
        Tool::Text,
        Tool::Marker,
        Tool::Blur,
        Tool::Mosaic,
        Tool::Focus,
        Tool::Spotlight,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Tool(Tool),
    Color(usize),
    SizeDown,
    SizeUp,
    Level,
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
    Focus {
        from: (f64, f64),
        to: (f64, f64),
        frame: (f64, f64),
        patch: Option<Rc<cairo::ImageSurface>>,
    },
    Spotlight {
        from: (f64, f64),
        to: (f64, f64),
        alpha: f64,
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
    pub levels: [usize; 11],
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
            levels: std::array::from_fn(|index| Tool::ALL[index].default_level()),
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

    pub fn size(&self, tool: Tool) -> f64 {
        let levels = tool.levels();
        let index = self.levels[tool.index()].min(levels.len() - 1);
        levels[index]
    }

    pub fn level(&self, tool: Tool) -> usize {
        self.levels[tool.index()].min(tool.levels().len() - 1)
    }

    pub fn step(&mut self, delta: i32) {
        let tool = self.tool;
        let count = tool.levels().len() as i32;
        let next = (self.level(tool) as i32 + delta).clamp(0, count - 1);
        self.levels[tool.index()] = next as usize;
    }

    pub fn reset_level(&mut self) {
        let tool = self.tool;
        self.levels[tool.index()] = tool.default_level();
    }

    pub fn can_undo(&self) -> bool {
        !self.shapes.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// Applies a wheel gesture to whatever sits under the pointer, falling back to the active tool.
pub fn scroll(state: &mut State, hovered: Option<Action>, steps: i32) -> bool {
    if steps == 0 {
        return false;
    }
    if matches!(hovered, Some(Action::Color(_))) {
        state.color = (state.color as i32 + steps).rem_euclid(PALETTE.len() as i32) as usize;
        return true;
    }
    let level = state.level(state.tool);
    state.step(steps);
    state.level(state.tool) != level
}

fn actions() -> Vec<Action> {
    let mut list: Vec<Action> = Tool::ALL.iter().map(|tool| Action::Tool(*tool)).collect();
    list.extend((0..PALETTE.len()).map(Action::Color));
    list.push(Action::SizeDown);
    list.push(Action::Level);
    list.push(Action::SizeUp);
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

pub fn paint_bar(
    context: &cairo::Context,
    origin: (f64, f64),
    hits: &[Hit],
    state: &State,
    hover: Option<usize>,
    hover_alpha: f64,
) {
    let (width, height) = bar_size();
    context.save().ok();
    context.set_source_rgba(0.07, 0.07, 0.09, 0.97);
    rounded(context, origin.0, origin.1, width, height, 10.0);
    context.fill().ok();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    context.set_line_width(1.0);
    rounded(context, origin.0 + 0.5, origin.1 + 0.5, width - 1.0, height - 1.0, 10.0);
    context.stroke().ok();

    for (index, hit) in hits.iter().enumerate() {
        let active = match hit.action {
            Action::Tool(tool) => tool == state.tool,
            Action::Color(color) => color == state.color,
            Action::Fill => state.filled,
            _ => false,
        };
        let enabled = match hit.action {
            Action::Undo => state.can_undo(),
            Action::Redo => state.can_redo(),
            _ => true,
        };
        if active {
            context.set_source_rgba(0.30, 0.31, 0.38, 0.95);
            rounded(context, hit.x, hit.y, hit.width, hit.height, 8.0);
            context.fill().ok();
            context.set_source_rgba(1.0, 1.0, 1.0, 0.10);
            context.set_line_width(1.0);
            rounded(context, hit.x + 0.5, hit.y + 0.5, hit.width - 1.0, hit.height - 1.0, 8.0);
            context.stroke().ok();
        }
        let is_hovered = hover == Some(index);
        if is_hovered && !active {
            context.set_source_rgba(1.0, 1.0, 1.0, 0.09 * hover_alpha);
            rounded(context, hit.x, hit.y, hit.width, hit.height, 8.0);
            context.fill().ok();
        }
        let scale = 1.18 * if is_hovered { 1.0 + 0.05 * hover_alpha } else { 1.0 };
        context.save().ok();
        if !enabled {
            context.push_group();
        }
        context.translate(hit.x + hit.width / 2.0, hit.y + hit.height / 2.0);
        context.scale(scale, scale);
        context.translate(-(hit.x + hit.width / 2.0), -(hit.y + hit.height / 2.0));
        paint_action(context, hit, state);
        if !enabled {
            context.pop_group_to_source().ok();
            context.paint_with_alpha(0.32).ok();
        }
        context.restore().ok();
    }
    context.restore().ok();
}

pub fn tooltip(
    action: Action,
    state: &State,
) -> (&'static str, &'static str, String) {
    let parameter = match action {
        Action::Tool(tool) => {
            let value = state.size(tool);
            format!(
                "{} {} {} · {}/{}",
                tool.parameter(),
                value.round(),
                tool.unit(),
                state.level(tool) + 1,
                tool.levels().len()
            )
        }
        Action::SizeDown | Action::SizeUp | Action::Level => {
            let tool = state.tool;
            let value = state.size(tool);
            format!(
                "{} {} {} · {}/{}",
                tool.parameter(),
                value.round(),
                tool.unit(),
                state.level(tool) + 1,
                tool.levels().len()
            )
        }
        Action::Fill => {
            if state.filled {
                "on".to_string()
            } else {
                "off".to_string()
            }
        }
        Action::Undo if !state.can_undo() => "nothing to undo".to_string(),
        Action::Redo if !state.can_redo() => "nothing to redo".to_string(),
        Action::Color(index) => {
            let (r, g, b) = PALETTE[index];
            format!(
                "#{:02X}{:02X}{:02X}",
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8
            )
        }
        _ => String::new(),
    };
    let (name, key) = label(action);
    (name, key, parameter)
}

fn label(action: Action) -> (&'static str, &'static str) {
    match action {
        Action::Tool(Tool::Arrow) => ("Arrow", "A"),
        Action::Tool(Tool::Rect) => ("Rectangle", "R"),
        Action::Tool(Tool::Ellipse) => ("Ellipse", "E"),
        Action::Tool(Tool::Pen) => ("Pen", "P"),
        Action::Tool(Tool::Highlighter) => ("Highlighter", "H"),
        Action::Tool(Tool::Text) => ("Text", "T"),
        Action::Tool(Tool::Marker) => ("Numbered marker", "N"),
        Action::Tool(Tool::Blur) => ("Gaussian blur", "B"),
        Action::Tool(Tool::Mosaic) => ("Mosaic", "M"),
        Action::Tool(Tool::Focus) => ("Focus", "O"),
        Action::Tool(Tool::Spotlight) => ("Spotlight", "V"),
        Action::Color(0) => ("Red", ""),
        Action::Color(1) => ("Orange", ""),
        Action::Color(2) => ("Yellow", ""),
        Action::Color(3) => ("Green", ""),
        Action::Color(4) => ("Blue", ""),
        Action::Color(5) => ("Purple", ""),
        Action::Color(6) => ("White", ""),
        Action::Color(_) => ("Black", ""),
        Action::SizeDown => ("Smaller", "["),
        Action::SizeUp => ("Larger", "]"),
        Action::Level => ("Size", "["),
        Action::Fill => ("Filled shapes", "F"),
        Action::Undo => ("Undo", "Ctrl+Z"),
        Action::Redo => ("Redo", "Ctrl+Shift+Z"),
        Action::Copy => ("Copy", "Ctrl+C"),
        Action::Save => ("Save", "Ctrl+S"),
        Action::Cancel => ("Discard", "Esc"),
    }
}

pub fn paint_tooltip(
    context: &cairo::Context,
    hit: &Hit,
    name: &str,
    key: &str,
    detail: &str,
    bar_origin: (f64, f64),
    screen: (f64, f64),
    alpha: f64,
) {
    if alpha <= 0.01 {
        return;
    }
    context.save().ok();
    context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    context.set_font_size(14.5);
    let name_width = context.text_extents(name).map(|e| e.x_advance()).unwrap_or(0.0);
    let key_width = if key.is_empty() {
        0.0
    } else {
        context.set_font_size(12.0);
        context.text_extents(key).map(|e| e.x_advance()).unwrap_or(0.0) + 11.0
    };
    let detail_width = if detail.is_empty() {
        0.0
    } else {
        context.set_font_size(12.5);
        context.text_extents(detail).map(|e| e.x_advance()).unwrap_or(0.0)
    };
    let padding = 11.0;
    let width = (padding * 2.0 + name_width + key_width).max(detail_width + padding * 2.0);
    let height = if detail.is_empty() { 34.0 } else { 52.0 };
    let center = hit.x + hit.width / 2.0;
    let mut x = center - width / 2.0;
    x = x.clamp(8.0, (screen.0 - width - 8.0).max(8.0));
    let y = (bar_origin.1 - height - 10.0).max(8.0);

    context.push_group();
    context.set_source_rgba(0.05, 0.05, 0.07, 0.97);
    rounded(context, x, y, width, height, 9.0);
    context.fill().ok();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.10);
    context.set_line_width(1.0);
    rounded(context, x + 0.5, y + 0.5, width - 1.0, height - 1.0, 9.0);
    context.stroke().ok();

    let tail_x = center.clamp(x + 12.0, x + width - 12.0);
    context.move_to(tail_x - 6.0, y + height);
    context.line_to(tail_x, y + height + 6.0);
    context.line_to(tail_x + 6.0, y + height);
    context.close_path();
    context.fill().ok();

    context.set_source_rgba(0.96, 0.97, 0.99, 1.0);
    context.set_font_size(14.5);
    context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    context.move_to(x + padding, y + (if detail.is_empty() { 22.0 } else { 21.0 }));
    context.show_text(name).ok();
    if !key.is_empty() {
        context.set_source_rgba(0.62, 0.64, 0.70, 1.0);
        context.set_font_size(12.0);
        context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        context.move_to(x + width - padding - key_width + 11.0, y + (if detail.is_empty() { 22.0 } else { 21.0 }));
        context.show_text(key).ok();
    }
    if !detail.is_empty() {
        context.set_source_rgba(0.66, 0.68, 0.74, 1.0);
        context.set_font_size(12.5);
        context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        context.move_to(x + padding, y + 39.0);
        context.show_text(detail).ok();
    }
    let pattern = context.pop_group().ok();
    if let Some(pattern) = pattern {
        context.set_source(&pattern).ok();
        context.paint_with_alpha(alpha).ok();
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
    context.set_source_rgba(0.94, 0.95, 0.97, 0.88);

    match hit.action {
        Action::Tool(tool) => paint_tool(context, tool, cx, cy, state),
        Action::Color(index) => {
            let (r, g, b) = PALETTE[index];
            context.set_source_rgb(r, g, b);
            context.arc(cx, cy, 10.0, 0.0, std::f64::consts::TAU);
            context.fill().ok();
            if index == state.color {
                context.set_source_rgba(1.0, 1.0, 1.0, 0.92);
                context.set_line_width(1.6);
                context.arc(cx, cy, 13.5, 0.0, std::f64::consts::TAU);
                context.stroke().ok();
            }
        }
        Action::SizeDown | Action::SizeUp => {
            context.set_line_width(2.2);
            context.move_to(cx - 7.5, cy);
            context.line_to(cx + 7.5, cy);
            context.stroke().ok();
            if hit.action == Action::SizeUp {
                context.move_to(cx, cy - 7.5);
                context.line_to(cx, cy + 7.5);
                context.stroke().ok();
            }
        }
        Action::Level => {
            let value = format!("{}", state.size(state.tool).round());
            let unit = state.tool.unit();
            context.set_font_size(14.5);
            context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            let value_width = context.text_extents(&value).map(|e| e.x_advance()).unwrap_or(0.0);
            context.set_font_size(9.5);
            let unit_width = context.text_extents(unit).map(|e| e.x_advance()).unwrap_or(0.0);
            let total = value_width + unit_width + 2.0;
            context.set_source_rgba(0.94, 0.95, 0.97, 0.92);
            context.set_font_size(14.5);
            context.move_to(cx - total / 2.0, cy + 5.0);
            context.show_text(&value).ok();
            context.set_source_rgba(0.62, 0.64, 0.70, 0.9);
            context.set_font_size(9.5);
            context.move_to(cx - total / 2.0 + value_width + 2.0, cy + 5.0);
            context.show_text(unit).ok();
        }
        Action::Fill => {
            context.rectangle(cx - 9.0, cy - 9.0, 18.0, 18.0);
            context.stroke().ok();
            if state.filled {
                context.rectangle(cx - 9.0, cy - 9.0, 18.0, 18.0);
                context.set_source_rgba(0.94, 0.95, 0.97, 0.85);
                context.fill().ok();
            } else {
                context.move_to(cx - 9.0, cy + 9.0);
                context.line_to(cx + 9.0, cy - 9.0);
                context.line_to(cx + 9.0, cy + 9.0);
                context.close_path();
                context.set_source_rgba(0.94, 0.95, 0.97, 0.5);
                context.fill().ok();
            }
        }
        Action::Undo | Action::Redo => {
            let direction = if hit.action == Action::Undo { 1.0 } else { -1.0 };
            context.arc(cx, cy + 3.0, 8.5, std::f64::consts::PI, std::f64::consts::TAU);
            context.stroke().ok();
            let tip = (cx - 8.5 * direction, cy + 3.0);
            context.move_to(tip.0, tip.1 - 4.0);
            context.line_to(tip.0 - 4.0 * direction, tip.1 + 1.0);
            context.line_to(tip.0 + 0.5 * direction, tip.1 + 4.5);
            context.close_path();
            context.fill().ok();
        }
        Action::Copy => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.35);
            rounded(context, cx - 10.0, cy - 10.0, 12.0, 15.0, 2.0);
            context.fill().ok();
            context.set_source_rgba(0.94, 0.95, 0.97, 0.9);
            context.set_line_width(1.8);
            rounded(context, cx - 3.0, cy - 4.0, 12.0, 15.0, 2.0);
            context.stroke().ok();
        }
        Action::Save => {
            context.set_line_width(1.8);
            context.move_to(cx, cy - 10.0);
            context.line_to(cx, cy + 2.0);
            context.stroke().ok();
            context.move_to(cx - 5.0, cy - 3.0);
            context.line_to(cx, cy + 2.5);
            context.line_to(cx + 5.0, cy - 3.0);
            context.stroke().ok();
            context.move_to(cx - 9.0, cy + 6.0);
            context.line_to(cx - 9.0, cy + 9.5);
            context.line_to(cx + 9.0, cy + 9.5);
            context.line_to(cx + 9.0, cy + 6.0);
            context.stroke().ok();
        }
        Action::Cancel => {
            context.set_source_rgba(0.95, 0.47, 0.47, 0.95);
            context.set_line_width(2.0);
            context.move_to(cx - 6.5, cy - 6.5);
            context.line_to(cx + 6.5, cy + 6.5);
            context.move_to(cx + 6.5, cy - 6.5);
            context.line_to(cx - 6.5, cy + 6.5);
            context.stroke().ok();
        }
    }
    context.restore().ok();
}

fn paint_tool(context: &cairo::Context, tool: Tool, cx: f64, cy: f64, state: &State) {
    let active = tool == state.tool;
    context.set_source_rgba(0.94, 0.95, 0.97, if active { 1.0 } else { 0.86 });
    match tool {
        Tool::Arrow => {
            context.set_line_width(2.0);
            context.move_to(cx - 9.5, cy + 9.0);
            context.line_to(cx + 6.5, cy - 6.5);
            context.stroke().ok();
            context.move_to(cx + 9.5, cy - 9.5);
            context.line_to(cx + 2.0, cy - 8.4);
            context.line_to(cx + 8.4, cy - 2.0);
            context.close_path();
            context.fill().ok();
        }
        Tool::Rect => {
            context.set_line_width(1.8);
            rounded(context, cx - 9.5, cy - 7.5, 19.0, 15.0, 2.5);
            context.stroke().ok();
        }
        Tool::Ellipse => {
            context.set_line_width(1.8);
            context.save().ok();
            context.translate(cx, cy);
            context.scale(9.5, 7.5);
            context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            context.restore().ok();
            context.stroke().ok();
        }
        Tool::Pen => {
            context.set_line_width(2.2);
            context.move_to(cx - 8.5, cy + 8.5);
            context.line_to(cx + 5.5, cy - 5.5);
            context.stroke().ok();
            context.move_to(cx + 9.5, cy - 9.5);
            context.line_to(cx + 4.0, cy - 7.6);
            context.line_to(cx + 7.6, cy - 4.0);
            context.close_path();
            context.fill().ok();
            context.arc(cx - 8.5, cy + 8.5, 1.8, 0.0, std::f64::consts::TAU);
            context.fill().ok();
        }
        Tool::Highlighter => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.35);
            context.set_line_width(7.0);
            context.move_to(cx - 9.0, cy + 5.0);
            context.line_to(cx + 7.0, cy - 5.0);
            context.stroke().ok();
            context.set_source_rgba(0.94, 0.95, 0.97, if active { 1.0 } else { 0.86 });
            context.set_line_width(1.8);
            context.move_to(cx - 6.0, cy + 8.5);
            context.line_to(cx + 9.0, cy - 1.0);
            context.stroke().ok();
            context.move_to(cx - 2.0, cy + 3.0);
            context.line_to(cx + 4.0, cy + 8.5);
            context.stroke().ok();
        }
        Tool::Text => {
            context.set_line_width(2.0);
            context.move_to(cx - 8.0, cy - 8.0);
            context.line_to(cx + 8.0, cy - 8.0);
            context.move_to(cx, cy - 8.0);
            context.line_to(cx, cy + 8.0);
            context.move_to(cx - 4.0, cy + 8.0);
            context.line_to(cx + 4.0, cy + 8.0);
            context.stroke().ok();
        }
        Tool::Marker => {
            context.arc(cx, cy, 9.0, 0.0, std::f64::consts::TAU);
            context.fill().ok();
            context.set_source_rgb(0.05, 0.05, 0.07);
            context.set_font_size(12.0);
            context.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            context.move_to(cx - 3.5, cy + 4.5);
            context.show_text("1").ok();
        }
        Tool::Blur => {
            let soft = cairo::RadialGradient::new(cx - 1.0, cy, 0.5, cx - 1.0, cy, 9.5);
            soft.add_color_stop_rgba(0.0, 0.94, 0.95, 0.97, 1.0);
            soft.add_color_stop_rgba(0.45, 0.94, 0.95, 0.97, 0.55);
            soft.add_color_stop_rgba(1.0, 0.94, 0.95, 0.97, 0.0);
            context.set_source(&soft).ok();
            context.arc(cx - 1.0, cy, 9.5, 0.0, std::f64::consts::TAU);
            context.fill().ok();
            context.set_source_rgba(0.94, 0.95, 0.97, 0.30);
            context.set_line_width(1.1);
            context.arc(cx - 1.0, cy, 9.5, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
        }
        Tool::Mosaic => {
            context.set_line_width(1.7);
            for (dx, dy, filled) in [
                (-9.5, -9.5, true),
                (0.5, -9.5, false),
                (-9.5, 0.5, false),
                (0.5, 0.5, true),
            ] {
                let rect = (cx + dx, cy + dy, 9.0, 9.0);
                context.rectangle(rect.0, rect.1, rect.2, rect.3);
                if filled {
                    context.fill().ok();
                } else {
                    context.stroke().ok();
                }
            }
        }
        Tool::Focus => {
            context.set_source_rgba(0.94, 0.95, 0.97, if active { 1.0 } else { 0.86 });
            context.set_line_width(1.8);
            rounded(context, cx - 6.0, cy - 4.5, 12.0, 9.0, 2.4);
            context.stroke().ok();
            context.set_source_rgba(0.94, 0.95, 0.97, 0.45);
            context.set_line_width(1.4);
            for (side_x, side_y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let x = cx + side_x * 9.5;
                let y = cy + side_y * 8.5;
                context.move_to(x - side_x * 3.0, y);
                context.line_to(x, y);
                context.line_to(x, y - side_y * 3.0);
            }
            context.stroke().ok();
        }
        Tool::Spotlight => {
            context.set_source_rgba(0.94, 0.95, 0.97, 0.40);
            context.set_line_width(1.7);
            context.arc(cx, cy, 7.0, 0.0, std::f64::consts::TAU);
            context.stroke().ok();
            for step in 0..4 {
                let angle = step as f64 * std::f64::consts::FRAC_PI_2;
                context.move_to(cx + 9.4 * angle.cos(), cy + 9.4 * angle.sin());
                context.line_to(cx + 12.0 * angle.cos(), cy + 12.0 * angle.sin());
            }
            context.stroke().ok();
            context.set_source_rgba(0.94, 0.95, 0.97, if active { 1.0 } else { 0.9 });
            context.arc(cx, cy, 3.4, 0.0, std::f64::consts::TAU);
            context.fill().ok();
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
        Shape::Focus {
            from,
            to,
            frame,
            patch,
        } => {
            let (x, y, w, h) = rect_of(*from, *to);
            match patch {
                Some(surface) => {
                    context.save().ok();
                    context.set_fill_rule(cairo::FillRule::EvenOdd);
                    context.rectangle(0.0, 0.0, frame.0, frame.1);
                    let radius = 14.0_f64.min(w / 2.0).min(h / 2.0);
                    rounded(context, x, y, w, h, radius);
                    context.clip();
                    context.scale(
                        frame.0 / surface.width() as f64,
                        frame.1 / surface.height() as f64,
                    );
                    context.set_source_surface(&**surface, 0.0, 0.0).ok();
                    let source = context.source();
                    source.set_filter(cairo::Filter::Good);
                    source.set_extend(cairo::Extend::Pad);
                    context.paint().ok();
                    context.restore().ok();
                }
                None => paint_outside(context, x, y, w, h, 0.35),
            }
        }
        Shape::Spotlight { from, to, alpha } => {
            let (x, y, w, h) = rect_of(*from, *to);
            paint_outside(context, x, y, w, h, *alpha);
        }
    }
    context.restore().ok();
}

/// Fills the four bands around a hole, bounded by whatever clip the caller has in place.
fn paint_outside(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64, alpha: f64) {
    const REACH: f64 = 100_000.0;
    let left = x - REACH;
    let top = y - REACH;
    let right = x + width + REACH;
    let bottom = y + height + REACH;
    context.set_source_rgba(0.0, 0.0, 0.0, alpha);
    context.rectangle(left, top, right - left, y - top);
    context.rectangle(left, y + height, right - left, bottom - (y + height));
    context.rectangle(left, y, x - left, height);
    context.rectangle(x + width, y, right - (x + width), height);
    context.fill().ok();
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
    let width = state.size(tool);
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
        Tool::Focus => Shape::Focus {
            from: at,
            to: at,
            frame: (0.0, 0.0),
            patch: None,
        },
        Tool::Spotlight => Shape::Spotlight {
            from: at,
            to: at,
            alpha: state.size(tool) / 100.0,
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
        Shape::Focus { to: end, .. } => *end = to,
        Shape::Spotlight { to: end, .. } => *end = to,
        Shape::Stroke { points, .. } => points.push(to),
        _ => {}
    }
}

pub fn resolve_effect(
    annotation: &mut Annotation,
    image: &crate::kwin::Image,
    factor: f64,
    cache: &mut std::collections::HashMap<u32, Rc<cairo::ImageSurface>>,
) {
    match &mut annotation.shape {
        Shape::Blur { from, to, patch } if patch.is_none() => {
            if let Some(result) = crate::fx::blur(image, factor, *from, *to, annotation.width) {
                *patch = crate::fx::surface(&result).map(Rc::new);
            }
        }
        Shape::Mosaic { from, to, patch } if patch.is_none() => {
            if let Some(result) = crate::fx::mosaic(image, factor, *from, *to, annotation.width) {
                *patch = crate::fx::surface(&result).map(Rc::new);
            }
        }
        Shape::Focus { frame, patch, .. } => {
            *frame = (image.width as f64 / factor, image.height as f64 / factor);
            if patch.is_none() {
                let strength = annotation.width.round().max(0.0) as u32;
                *patch = match cache.get(&strength) {
                    Some(surface) => Some(surface.clone()),
                    None => {
                        let built = crate::fx::blur_frame(image, annotation.width * factor, 4)
                            .and_then(|result| crate::fx::surface(&result))
                            .map(Rc::new);
                        if let Some(surface) = built.as_ref() {
                            cache.insert(strength, surface.clone());
                        }
                        built
                    }
                };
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
        Shape::Blur { from, to, .. }
        | Shape::Mosaic { from, to, .. }
        | Shape::Focus { from, to, .. }
        | Shape::Spotlight { from, to, .. } => {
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

#[cfg(test)]
mod tests {
    use super::{Action, State, Tool};
    use gtk::cairo;
    use std::rc::Rc;

    #[test]
    fn size_levels_step_and_clamp() {
        let mut state = State::new();
        state.tool = Tool::Blur;
        assert_eq!(state.size(Tool::Blur), 22.0);
        for _ in 0..4 {
            state.step(1);
        }
        assert_eq!(state.size(Tool::Blur), 50.0);
        assert_eq!(state.level(Tool::Blur), 5);
        state.step(1);
        assert_eq!(state.size(Tool::Blur), 50.0);
    }

    #[test]
    fn every_tool_keeps_its_own_level() {
        let mut state = State::new();
        state.tool = Tool::Blur;
        state.step(-1);
        state.tool = Tool::Arrow;
        state.step(-1);
        state.step(-1);
        assert_eq!(state.size(Tool::Arrow), 2.0);
        assert_eq!(state.size(Tool::Blur), 14.0);
        assert_eq!(state.size(Tool::Mosaic), 10.0);
    }

    #[test]
    fn the_wheel_steps_the_active_tool_and_clamps_at_both_ends() {
        let mut state = State::new();
        state.tool = Tool::Arrow;
        assert_eq!(state.size(Tool::Arrow), 4.0);
        assert!(super::scroll(&mut state, None, 1));
        assert_eq!(state.size(Tool::Arrow), 6.0);
        for _ in 0..10 {
            super::scroll(&mut state, None, 1);
        }
        assert_eq!(state.level(Tool::Arrow), super::STROKE_LEVELS.len() - 1);
        assert!(!super::scroll(&mut state, None, 1));
        assert_eq!(state.size(Tool::Arrow), 16.0);
        for _ in 0..10 {
            super::scroll(&mut state, None, -1);
        }
        assert_eq!(state.level(Tool::Arrow), 0);
        assert!(!super::scroll(&mut state, None, -1));
        assert_eq!(state.size(Tool::Arrow), 1.0);
    }

    #[test]
    fn the_wheel_over_a_colour_wraps_around_the_palette() {
        let mut state = State::new();
        state.color = 3;
        let level = state.level(state.tool);
        assert!(super::scroll(&mut state, Some(Action::Color(7)), 1));
        assert_eq!(state.color, 4);
        assert!(super::scroll(&mut state, Some(Action::Color(2)), 1));
        assert_eq!(state.color, 5);
        state.color = 7;
        assert!(super::scroll(&mut state, Some(Action::Color(0)), 1));
        assert_eq!(state.color, 0);
        assert!(super::scroll(&mut state, Some(Action::Color(0)), -1));
        assert_eq!(state.color, 7);
        assert!(!super::scroll(&mut state, Some(Action::Color(0)), 0));
        assert_eq!(state.color, 7);
        assert_eq!(state.level(state.tool), level);
    }

    #[test]
    fn the_wheel_over_the_size_buttons_steps_only_the_active_tool() {
        let mut state = State::new();
        state.tool = Tool::Mosaic;
        let arrow = state.level(Tool::Arrow);
        let blur = state.level(Tool::Blur);
        assert!(super::scroll(&mut state, Some(Action::SizeUp), 1));
        assert_eq!(state.level(Tool::Mosaic), 2);
        assert_eq!(state.level(Tool::Arrow), arrow);
        assert_eq!(state.level(Tool::Blur), blur);
        assert!(super::scroll(&mut state, Some(Action::SizeDown), -1));
        assert_eq!(state.level(Tool::Mosaic), 1);
        assert_eq!(state.level(Tool::Arrow), arrow);
        assert_eq!(state.level(Tool::Blur), blur);
    }

    #[test]
    fn reset_level_restores_only_the_active_tool() {
        let mut state = State::new();
        state.tool = Tool::Arrow;
        state.step(-1);
        state.step(-1);
        state.tool = Tool::Blur;
        state.step(1);
        assert_ne!(state.level(Tool::Blur), Tool::Blur.default_level());
        assert_ne!(state.level(Tool::Arrow), Tool::Arrow.default_level());
        state.reset_level();
        assert_eq!(state.level(Tool::Blur), Tool::Blur.default_level());
        assert_ne!(state.level(Tool::Arrow), Tool::Arrow.default_level());
        assert_eq!(state.level(Tool::Arrow), 1);
        assert_eq!(state.level(Tool::Mosaic), Tool::Mosaic.default_level());
    }

    #[test]
    fn undo_and_redo_report_state() {
        let mut state = State::new();
        assert!(!state.can_undo());
        assert!(!state.can_redo());
        state.shapes.push(super::Annotation {
            shape: super::Shape::Marker {
                at: (0.0, 0.0),
                number: 1,
            },
            color: 0,
            width: 4.0,
        });
        assert!(state.can_undo());
        state.undo();
        assert!(!state.can_undo());
        assert!(state.can_redo());
    }

    fn solid(width: i32, height: i32, color: (f64, f64, f64)) -> Rc<cairo::ImageSurface> {
        let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, width, height).unwrap();
        {
            let context = cairo::Context::new(&surface).unwrap();
            context.set_source_rgb(color.0, color.1, color.2);
            context.paint().unwrap();
        }
        Rc::new(surface)
    }

    fn white_target() -> cairo::ImageSurface {
        let target = cairo::ImageSurface::create(cairo::Format::Rgb24, 64, 64).unwrap();
        {
            let context = cairo::Context::new(&target).unwrap();
            context.set_source_rgb(1.0, 1.0, 1.0);
            context.paint().unwrap();
        }
        target
    }

    fn pixel(surface: &mut cairo::ImageSurface, x: usize, y: usize) -> (u8, u8, u8) {
        surface.flush();
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let index = y * stride + x * 4;
        (data[index + 2], data[index + 1], data[index])
    }

    fn focus_annotation(width: f64) -> super::Annotation {
        super::Annotation {
            shape: super::Shape::Focus {
                from: (8.0, 8.0),
                to: (24.0, 24.0),
                frame: (0.0, 0.0),
                patch: None,
            },
            color: 0,
            width,
        }
    }

    #[test]
    fn focus_keeps_the_hole_sharp_and_paints_the_patch_outside() {
        let mut target = white_target();
        {
            let context = cairo::Context::new(&target).unwrap();
            super::paint_annotation(
                &context,
                &super::Annotation {
                    shape: super::Shape::Focus {
                        from: (16.0, 16.0),
                        to: (48.0, 48.0),
                        frame: (64.0, 64.0),
                        patch: Some(solid(8, 8, (0.8, 0.15, 0.15))),
                    },
                    color: 0,
                    width: 22.0,
                },
            );
        }
        assert_eq!(pixel(&mut target, 32, 32), (255, 255, 255));
        let (r, g, b) = pixel(&mut target, 2, 2);
        assert!(r > 180 && g < 80 && b < 80, "corner was ({r}, {g}, {b})");
    }

    #[test]
    fn focus_shapes_at_one_strength_share_a_cached_blur() {
        let image = crate::kwin::Image {
            width: 32,
            height: 32,
            rgb: vec![140u8; 32 * 32 * 3],
            scale: 1.0,
            screen: None,
        };
        let mut cache = std::collections::HashMap::new();
        let mut first = focus_annotation(22.0);
        let mut second = focus_annotation(22.0);
        super::resolve_effect(&mut first, &image, 1.0, &mut cache);
        super::resolve_effect(&mut second, &image, 1.0, &mut cache);
        assert_eq!(cache.len(), 1);
        match (&first.shape, &second.shape) {
            (
                super::Shape::Focus {
                    patch: Some(one),
                    frame: one_frame,
                    ..
                },
                super::Shape::Focus {
                    patch: Some(two),
                    frame: two_frame,
                    ..
                },
            ) => {
                assert!(Rc::ptr_eq(one, two));
                assert_eq!(*one_frame, (32.0, 32.0));
                assert_eq!(*two_frame, (32.0, 32.0));
            }
            _ => panic!("both focus shapes should carry a patch"),
        }
    }

    #[test]
    fn a_focus_drag_resolves_to_a_shared_patch() {
        let image = crate::kwin::Image {
            width: 40,
            height: 40,
            rgb: vec![90u8; 40 * 40 * 3],
            scale: 1.0,
            screen: None,
        };
        let mut state = super::State::new();
        state.tool = super::Tool::Focus;
        let mut annotation = super::start_shape(super::Tool::Focus, (4.0, 4.0), &mut state).unwrap();
        super::update_shape(&mut annotation, (30.0, 28.0));
        let mut annotation = super::finish_shape(annotation).unwrap();
        let mut cache = std::collections::HashMap::new();
        super::resolve_effect(&mut annotation, &image, 1.0, &mut cache);
        match annotation.shape {
            super::Shape::Focus {
                patch: Some(_),
                frame,
                ..
            } => assert_eq!(frame, (40.0, 40.0)),
            _ => panic!("a committed focus drag must carry a frame and a patch"),
        }
    }

    #[test]
    fn spotlight_darkens_outside_and_leaves_the_centre() {
        let mut target = white_target();
        {
            let context = cairo::Context::new(&target).unwrap();
            super::paint_annotation(
                &context,
                &super::Annotation {
                    shape: super::Shape::Spotlight {
                        from: (16.0, 16.0),
                        to: (48.0, 48.0),
                        alpha: 0.6,
                    },
                    color: 0,
                    width: 60.0,
                },
            );
        }
        assert_eq!(pixel(&mut target, 32, 32), (255, 255, 255));
        let (r, g, b) = pixel(&mut target, 2, 2);
        assert!(r < 130 && r > 80 && g == r && b == r, "corner was ({r}, {g}, {b})");
    }
}

