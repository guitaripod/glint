#![allow(dead_code)]

#[path = "../src/kwin.rs"]
mod kwin;
#[path = "../src/editor.rs"]
mod editor;
#[path = "../src/fx.rs"]
mod fx;

use gtk::cairo;
use std::collections::HashMap;
use std::rc::Rc;

const LOGICAL_WIDTH: f64 = 2400.0;
const LOGICAL_HEIGHT: f64 = 1500.0;
const SCALE: f64 = 2.0;
const CROP: (f64, f64, f64, f64) = (250.0, 150.0, 1560.0, 980.0);
const HOLE: (f64, f64, f64, f64) = (590.0, 250.0, 960.0, 790.0);

fn backdrop(context: &cairo::Context) {
    let background = cairo::LinearGradient::new(0.0, 0.0, 0.0, LOGICAL_HEIGHT);
    background.add_color_stop_rgb(0.0, 0.07, 0.09, 0.12);
    background.add_color_stop_rgb(1.0, 0.12, 0.17, 0.22);
    context.set_source(&background).unwrap();
    context.paint().unwrap();

    let glow = cairo::RadialGradient::new(2050.0, 260.0, 50.0, 2050.0, 260.0, 760.0);
    glow.add_color_stop_rgba(0.0, 0.20, 0.89, 0.61, 0.30);
    glow.add_color_stop_rgba(1.0, 0.20, 0.89, 0.61, 0.0);
    context.set_source(&glow).unwrap();
    context.paint().unwrap();

    let glow = cairo::RadialGradient::new(320.0, 1300.0, 40.0, 320.0, 1300.0, 620.0);
    glow.add_color_stop_rgba(0.0, 0.30, 0.64, 1.0, 0.24);
    glow.add_color_stop_rgba(1.0, 0.30, 0.64, 1.0, 0.0);
    context.set_source(&glow).unwrap();
    context.paint().unwrap();

    context.set_source_rgba(1.0, 1.0, 1.0, 0.055);
    rounded(context, 200.0, 120.0, 1980.0, 1280.0, 28.0);
    context.fill().unwrap();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.08);
    context.set_line_width(1.0);
    rounded(context, 200.5, 120.5, 1979.0, 1279.0, 28.0);
    context.stroke().unwrap();

    chrome(context);
    sidebar(context);
    document(context);
    details(context);
}

fn chrome(context: &cairo::Context) {
    for (index, color) in [
        (0.95, 0.45, 0.45),
        (0.95, 0.78, 0.35),
        (0.42, 0.86, 0.55),
    ]
    .iter()
    .enumerate()
    {
        context.set_source_rgba(color.0, color.1, color.2, 0.75);
        context.arc(262.0 + index as f64 * 26.0, 186.0, 7.5, 0.0, std::f64::consts::TAU);
        context.fill().unwrap();
    }

    context.set_source_rgba(1.0, 1.0, 1.0, 0.10);
    rounded(context, 352.0, 166.0, 430.0, 40.0, 20.0);
    context.fill().unwrap();
    text(context, "glint · notes", 372.0, 193.0, 20.0, (0.86, 0.90, 0.95), 0.95, false);

    context.set_source_rgba(0.20, 0.89, 0.61, 0.18);
    rounded(context, 1600.0, 166.0, 170.0, 40.0, 20.0);
    context.fill().unwrap();
    text(context, "Share", 1652.0, 193.0, 20.0, (0.20, 0.89, 0.61), 0.95, true);
}

fn sidebar(context: &cairo::Context) {
    context.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    rounded(context, 268.0, 238.0, 296.0, 824.0, 18.0);
    context.fill().unwrap();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.09);
    context.set_line_width(1.0);
    rounded(context, 268.5, 238.5, 295.0, 823.0, 18.0);
    context.stroke().unwrap();

    context.set_source_rgba(1.0, 1.0, 1.0, 0.09);
    rounded(context, 290.0, 262.0, 252.0, 36.0, 18.0);
    context.fill().unwrap();
    text(context, "Search", 310.0, 287.0, 19.0, (0.70, 0.76, 0.84), 0.9, false);

    for (index, entry) in ["All notes", "Inbox", "Drafts", "Highlights", "Fixes", "Archive"]
        .iter()
        .enumerate()
    {
        let y = 352.0 + index as f64 * 44.0;
        if *entry == "Highlights" {
            context.set_source_rgba(0.20, 0.89, 0.61, 0.16);
            rounded(context, 290.0, y - 24.0, 252.0, 36.0, 12.0);
            context.fill().unwrap();
        }
        let alpha = if *entry == "Highlights" { 0.98 } else { 0.82 };
        text(context, entry, 308.0, y, 21.0, (0.86, 0.90, 0.95), alpha, false);
    }

    context.set_source_rgba(1.0, 1.0, 1.0, 0.07);
    rounded(context, 290.0, 930.0, 252.0, 1.0, 0.0);
    context.fill().unwrap();
    text(context, "7 notes · synced", 300.0, 986.0, 18.0, (0.66, 0.72, 0.80), 0.9, false);
}

fn document(context: &cairo::Context) {
    text(context, "Release notes", 640.0, 372.0, 54.0, (0.95, 0.96, 0.98), 0.95, true);
    text(
        context,
        "glint 0.3.0  ·  KDE Plasma 6  ·  Wayland",
        640.0,
        420.0,
        26.0,
        (0.62, 0.68, 0.76),
        0.9,
        false,
    );

    text(context, "HIGHLIGHTS", 640.0, 500.0, 19.0, (0.20, 0.89, 0.61), 0.9, true);

    for (index, line) in [
        "Rounded tool corners and a calmer toolbar.",
        "Faster capture on multi-monitor desktops.",
        "Focus leaves one detail sharp to the eye.",
        "Spotlight dims everything around a callout.",
    ]
    .iter()
    .enumerate()
    {
        text(
            context,
            line,
            640.0,
            556.0 + index as f64 * 40.0,
            26.0,
            (0.78, 0.83, 0.89),
            0.72,
            false,
        );
    }

    context.set_source_rgba(1.0, 1.0, 1.0, 0.09);
    rounded(context, 640.0, 712.0, 800.0, 1.0, 0.0);
    context.fill().unwrap();

    context.set_source_rgba(1.0, 1.0, 1.0, 0.08);
    rounded(context, 640.0, 1058.0, 860.0, 1.0, 0.0);
    context.fill().unwrap();
    text(
        context,
        "Updated 2 minutes ago",
        1260.0,
        1094.0,
        24.0,
        (0.70, 0.76, 0.84),
        0.85,
        false,
    );

    context.set_source_rgba(0.20, 0.89, 0.61, 0.92);
    rounded(context, 640.0, 890.0, 280.0, 82.0, 18.0);
    context.fill().unwrap();
    text(context, "Ship it", 686.0, 944.0, 30.0, (0.05, 0.09, 0.10), 0.95, true);
}

fn details(context: &cairo::Context) {
    panel(context, 1588.0, 258.0, 182.0, 470.0);
    text(context, "Details", 1606.0, 300.0, 19.0, (0.86, 0.90, 0.95), 0.95, true);
    context.set_source_rgba(0.20, 0.89, 0.61, 0.18);
    rounded(context, 1606.0, 318.0, 92.0, 30.0, 15.0);
    context.fill().unwrap();
    text(context, "v0.3.0", 1618.0, 340.0, 17.0, (0.20, 0.89, 0.61), 1.0, true);
    for (index, (label, value)) in [
        ("Status", "Ready"),
        ("Owner", "Marcus"),
        ("Branch", "master"),
        ("Checks", "4 / 4"),
        ("Files", "12"),
        ("Review", "2"),
    ]
    .iter()
    .enumerate()
    {
        let y = 400.0 + index as f64 * 44.0;
        text(context, label, 1606.0, y, 17.0, (0.68, 0.74, 0.82), 0.7, false);
        text(context, value, 1690.0, y, 17.0, (0.88, 0.92, 0.96), 0.9, false);
    }

    panel(context, 1588.0, 790.0, 182.0, 252.0);
    text(context, "Assets", 1606.0, 830.0, 18.0, (0.86, 0.90, 0.95), 0.92, true);
    for (index, line) in ["macOS 14 MB", "Linux 9 MB", "Windows 11 MB"].iter().enumerate() {
        text(
            context,
            line,
            1606.0,
            878.0 + index as f64 * 42.0,
            17.0,
            (0.74, 0.80, 0.87),
            0.8,
            false,
        );
    }
}

fn panel(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64) {
    context.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    rounded(context, x, y, width, height, 16.0);
    context.fill().unwrap();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.09);
    context.set_line_width(1.0);
    rounded(context, x + 0.5, y + 0.5, width - 1.0, height - 1.0, 16.0);
    context.stroke().unwrap();
}

fn text(
    context: &cairo::Context,
    content: &str,
    x: f64,
    y: f64,
    size: f64,
    color: (f64, f64, f64),
    alpha: f64,
    bold: bool,
) {
    context.set_source_rgba(color.0, color.1, color.2, alpha);
    context.select_font_face(
        "Noto Sans",
        cairo::FontSlant::Normal,
        if bold {
            cairo::FontWeight::Bold
        } else {
            cairo::FontWeight::Normal
        },
    );
    context.set_font_size(size);
    context.move_to(x, y);
    context.show_text(content).unwrap();
}

fn rounded(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    context.new_sub_path();
    context.arc(x + width - radius, y + radius, radius, -std::f64::consts::FRAC_PI_2, 0.0);
    context.arc(x + width - radius, y + height - radius, radius, 0.0, std::f64::consts::FRAC_PI_2);
    context.arc(x + radius, y + height - radius, radius, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    context.arc(x + radius, y + radius, radius, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    context.close_path();
}

fn as_image(surface: &mut cairo::ImageSurface) -> kwin::Image {
    let width = surface.width() as u32;
    let height = surface.height() as u32;
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap();
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for row in 0..height as usize {
        let line = &data[row * stride..row * stride + width as usize * 4];
        for pixel in line.chunks_exact(4) {
            rgb.push(pixel[2]);
            rgb.push(pixel[1]);
            rgb.push(pixel[0]);
        }
    }
    kwin::Image {
        width,
        height,
        rgb,
        scale: 1.0,
        screen: None,
    }
}

fn focus_annotation(state: &editor::State, image: &kwin::Image) -> editor::Annotation {
    let mut annotation = editor::Annotation {
        shape: editor::Shape::Focus {
            from: (HOLE.0, HOLE.1),
            to: (HOLE.0 + HOLE.2, HOLE.1 + HOLE.3),
            frame: (0.0, 0.0),
            patch: None,
        },
        color: 0,
        width: state.size(editor::Tool::Focus),
    };
    let mut cache: HashMap<u32, Rc<cairo::ImageSurface>> = HashMap::new();
    editor::resolve_effect(&mut annotation, image, SCALE, &mut cache);
    annotation
}

fn main() {
    let physical_width = (LOGICAL_WIDTH * SCALE) as i32;
    let physical_height = (LOGICAL_HEIGHT * SCALE) as i32;
    let mut surface = cairo::ImageSurface::create(cairo::Format::Rgb24, physical_width, physical_height).unwrap();
    {
        let context = cairo::Context::new(&surface).unwrap();
        context.scale(SCALE, SCALE);
        backdrop(&context);
        surface.flush();
    }
    let image = as_image(&mut surface);

    let mut state = editor::State::new();
    state.tool = editor::Tool::Focus;
    state.levels[editor::Tool::Focus.index()] = 2;
    state.color = 0;
    state.commit(focus_annotation(&state, &image));
    state.commit(editor::Annotation {
        shape: editor::Shape::Text {
            at: (1090.0, 760.0),
            text: "ships today".to_string(),
        },
        color: 3,
        width: state.size(editor::Tool::Text),
    });
    state.commit(editor::Annotation {
        shape: editor::Shape::Arrow {
            from: (1148.0, 790.0),
            to: (902.0, 874.0),
        },
        color: 0,
        width: state.size(editor::Tool::Arrow),
    });
    state.markers = 1;
    state.commit(editor::Annotation {
        shape: editor::Shape::Marker {
            at: (1392.0, 916.0),
            number: 1,
        },
        color: 3,
        width: state.size(editor::Tool::Marker),
    });

    let context = cairo::Context::new(&surface).unwrap();
    context.scale(SCALE, SCALE);

    context.save().unwrap();
    context.set_source_rgba(0.0, 0.0, 0.0, 0.60);
    context.rectangle(0.0, 0.0, LOGICAL_WIDTH, CROP.1);
    context.rectangle(0.0, CROP.1 + CROP.3, LOGICAL_WIDTH, LOGICAL_HEIGHT - CROP.1 - CROP.3);
    context.rectangle(0.0, CROP.1, CROP.0, CROP.3);
    context.rectangle(CROP.0 + CROP.2, CROP.1, LOGICAL_WIDTH - CROP.0 - CROP.2, CROP.3);
    context.fill().unwrap();
    context.restore().unwrap();

    context.save().unwrap();
    context.rectangle(CROP.0, CROP.1, CROP.2, CROP.3);
    context.clip();
    let shapes: Vec<editor::Annotation> = state.shapes.clone();
    editor::paint_shapes(&context, &shapes, 1.0, (0.0, 0.0));
    context.restore().unwrap();

    context.set_source_rgba(1.0, 1.0, 1.0, 0.95);
    context.set_line_width(1.0);
    context.rectangle(CROP.0, CROP.1, CROP.2, CROP.3);
    context.stroke().unwrap();
    for (x, y) in [
        (CROP.0, CROP.1),
        (CROP.0 + CROP.2 / 2.0, CROP.1),
        (CROP.0 + CROP.2, CROP.1),
        (CROP.0 + CROP.2, CROP.1 + CROP.3 / 2.0),
        (CROP.0 + CROP.2, CROP.1 + CROP.3),
        (CROP.0 + CROP.2 / 2.0, CROP.1 + CROP.3),
        (CROP.0, CROP.1 + CROP.3),
        (CROP.0, CROP.1 + CROP.3 / 2.0),
    ] {
        context.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        context.arc(x, y, 4.0, 0.0, std::f64::consts::TAU);
        context.fill().unwrap();
        context.set_source_rgba(0.0, 0.0, 0.0, 0.6);
        context.set_line_width(1.0);
        context.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
        context.stroke().unwrap();
    }

    let (bar_width, _bar_height) = editor::bar_size();
    let origin = (
        (CROP.0 + CROP.2 / 2.0 - bar_width / 2.0).clamp(12.0, LOGICAL_WIDTH - bar_width - 12.0),
        CROP.1 + CROP.3 + 16.0,
    );
    let hits = editor::bar_hits(origin);
    let hover = hits
        .iter()
        .position(|hit| hit.action == editor::Action::Tool(editor::Tool::Focus));
    editor::paint_bar(&context, origin, &hits, &state, hover, 1.0);
    if let Some(index) = hover {
        let hit = &hits[index];
        let (name, key, detail) = editor::tooltip(hit.action, &state);
        editor::paint_tooltip(
            &context,
            hit,
            name,
            key,
            &detail,
            origin,
            (LOGICAL_WIDTH, LOGICAL_HEIGHT),
            1.0,
        );
    }

    surface.flush();
    let mut output = cairo::ImageSurface::create(cairo::Format::Rgb24, physical_width, physical_height).unwrap();
    {
        let copy = cairo::Context::new(&output).unwrap();
        copy.set_source_surface(&surface, 0.0, 0.0).unwrap();
        copy.paint().unwrap();
    }
    output.flush();
    let path = std::env::args().nth(1).unwrap_or_else(|| "/tmp/editor.png".to_string());
    let mut file = std::fs::File::create(&path).unwrap();
    {
        let mut encoder = png::Encoder::new(&mut file, physical_width as u32, physical_height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let stride = output.stride() as usize;
        let data = output.data().unwrap();
        let mut rgb = Vec::with_capacity((physical_width * physical_height * 3) as usize);
        for row in 0..physical_height as usize {
            let line = &data[row * stride..row * stride + physical_width as usize * 4];
            for pixel in line.chunks_exact(4) {
                rgb.push(pixel[2]);
                rgb.push(pixel[1]);
                rgb.push(pixel[0]);
            }
        }
        writer.write_image_data(&rgb).unwrap();
    }
    println!("wrote {path}");
}
