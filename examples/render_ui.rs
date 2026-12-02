#![allow(dead_code)]

#[path = "../src/kwin.rs"]
mod kwin;
#[path = "../src/editor.rs"]
mod editor;
#[path = "../src/fx.rs"]
mod fx;

use gtk::cairo;
use std::rc::Rc;

const LOGICAL_WIDTH: f64 = 2400.0;
const LOGICAL_HEIGHT: f64 = 1500.0;
const SCALE: f64 = 2.0;

fn backdrop(context: &cairo::Context) {
    let background = cairo::LinearGradient::new(0.0, 0.0, 0.0, LOGICAL_HEIGHT);
    background.add_color_stop_rgb(0.0, 0.07, 0.09, 0.12);
    background.add_color_stop_rgb(1.0, 0.12, 0.17, 0.22);
    context.set_source(&background).unwrap();
    context.paint().unwrap();

    let glow = cairo::RadialGradient::new(2050.0, 260.0, 50.0, 2050.0, 260.0, 760.0);
    glow.add_color_stop_rgba(0.0, 0.20, 0.89, 0.61, 0.35);
    glow.add_color_stop_rgba(1.0, 0.20, 0.89, 0.61, 0.0);
    context.set_source(&glow).unwrap();
    context.paint().unwrap();

    let glow = cairo::RadialGradient::new(320.0, 1300.0, 40.0, 320.0, 1300.0, 620.0);
    glow.add_color_stop_rgba(0.0, 0.30, 0.64, 1.0, 0.28);
    glow.add_color_stop_rgba(1.0, 0.30, 0.64, 1.0, 0.0);
    context.set_source(&glow).unwrap();
    context.paint().unwrap();

    context.set_source_rgba(1.0, 1.0, 1.0, 0.07);
    rounded(context, 260.0, 190.0, 1880.0, 1120.0, 26.0);
    context.fill().unwrap();
    context.set_source_rgba(1.0, 1.0, 1.0, 0.08);
    context.set_line_width(1.0);
    rounded(context, 260.5, 190.5, 1879.0, 1119.0, 26.0);
    context.stroke().unwrap();

    context.set_source_rgba(0.95, 0.96, 0.98, 0.92);
    context.select_font_face("Noto Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    context.set_font_size(58.0);
    context.move_to(360.0, 330.0);
    context.show_text("Release notes").unwrap();

    context.set_source_rgba(0.62, 0.68, 0.76, 0.9);
    context.select_font_face("Noto Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    context.set_font_size(30.0);
    context.move_to(360.0, 386.0);
    context.show_text("glint 0.2.1 · KDE Plasma 6 · Wayland").unwrap();

    for (index, width) in [1500.0, 1420.0, 1540.0, 980.0, 1460.0, 1120.0, 1380.0]
        .iter()
        .enumerate()
    {
        let y = 470.0 + index as f64 * 74.0;
        context.set_source_rgba(0.78, 0.83, 0.89, 0.16);
        rounded(context, 360.0, y, *width, 28.0, 14.0);
        context.fill().unwrap();
    }

    context.set_source_rgba(0.20, 0.89, 0.61, 0.9);
    rounded(context, 360.0, 1000.0, 360.0, 96.0, 20.0);
    context.fill().unwrap();
    context.set_source_rgba(0.05, 0.09, 0.10, 0.95);
    context.set_font_size(34.0);
    context.select_font_face("Noto Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    context.move_to(408.0, 1062.0);
    context.show_text("Ship it").unwrap();
}

fn rounded(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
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

    let blur = fx::blur(&image, SCALE, (352.0, 258.0), (1180.0, 340.0), 26.0)
        .and_then(|patch| fx::surface(&patch))
        .map(Rc::new);

    let mut state = editor::State::new();
    state.tool = editor::Tool::Blur;
    state.color = 0;
    state.commit(editor::Annotation {
        shape: editor::Shape::Arrow {
            from: (430.0, 700.0),
            to: (560.0, 975.0),
        },
        color: 0,
        width: state.size(editor::Tool::Arrow),
    });
    state.commit(editor::Annotation {
        shape: editor::Shape::Blur {
            from: (352.0, 258.0),
            to: (1180.0, 340.0),
            patch: blur,
        },
        color: 0,
        width: state.size(editor::Tool::Blur),
    });
    state.commit(editor::Annotation {
        shape: editor::Shape::Text {
            at: (1180.0, 780.0),
            text: "ships today".to_string(),
        },
        color: 3,
        width: state.size(editor::Tool::Text),
    });
    state.markers = 1;
    state.commit(editor::Annotation {
        shape: editor::Shape::Marker {
            at: (1520.0, 980.0),
            number: 1,
        },
        color: 3,
        width: state.size(editor::Tool::Marker),
    });

    let crop = (250.0, 150.0, 1560.0, 980.0);

    let context = cairo::Context::new(&surface).unwrap();
    context.scale(SCALE, SCALE);

    context.save().unwrap();
    context.set_source_rgba(0.0, 0.0, 0.0, 0.60);
    context.rectangle(0.0, 0.0, LOGICAL_WIDTH, crop.1);
    context.rectangle(0.0, crop.1 + crop.3, LOGICAL_WIDTH, LOGICAL_HEIGHT - crop.1 - crop.3);
    context.rectangle(0.0, crop.1, crop.0, crop.3);
    context.rectangle(crop.0 + crop.2, crop.1, LOGICAL_WIDTH - crop.0 - crop.2, crop.3);
    context.fill().unwrap();
    context.restore().unwrap();

    context.save().unwrap();
    context.rectangle(crop.0, crop.1, crop.2, crop.3);
    context.clip();
    let shapes: Vec<editor::Annotation> = state.shapes.clone();
    editor::paint_shapes(&context, &shapes, 1.0, (0.0, 0.0));
    context.restore().unwrap();

    context.set_source_rgba(1.0, 1.0, 1.0, 0.95);
    context.set_line_width(1.0);
    context.rectangle(crop.0, crop.1, crop.2, crop.3);
    context.stroke().unwrap();
    for (x, y) in [
        (crop.0, crop.1),
        (crop.0 + crop.2 / 2.0, crop.1),
        (crop.0 + crop.2, crop.1),
        (crop.0 + crop.2, crop.1 + crop.3 / 2.0),
        (crop.0 + crop.2, crop.1 + crop.3),
        (crop.0 + crop.2 / 2.0, crop.1 + crop.3),
        (crop.0, crop.1 + crop.3),
        (crop.0, crop.1 + crop.3 / 2.0),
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
        (crop.0 + crop.2 / 2.0 - bar_width / 2.0).clamp(12.0, LOGICAL_WIDTH - bar_width - 12.0),
        crop.1 + crop.3 + 16.0,
    );
    let hits = editor::bar_hits(origin);
    let hover = hits
        .iter()
        .position(|hit| hit.action == editor::Action::Tool(editor::Tool::Blur));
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
    let surface = output;
    let mut surface = surface;
    let path = std::env::args().nth(1).unwrap_or_else(|| "/tmp/editor.png".to_string());
    let mut file = std::fs::File::create(&path).unwrap();
    {
        let mut encoder = png::Encoder::new(&mut file, physical_width as u32, physical_height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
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
