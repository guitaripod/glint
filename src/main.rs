mod kwin;
mod overlay;
mod pipeline;

use anyhow::{bail, Context, Result};
use kwin::{Client, Image, Target};
use std::path::PathBuf;
use std::time::Instant;

const APPLICATION_ID: &str = "io.marcus.glint";

pub static PROCESS_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Region,
    Screen,
    Window,
    Full,
    Area(i32, i32, u32, u32),
}

struct Options {
    mode: Mode,
    output: Option<PathBuf>,
    copy: bool,
    save: bool,
    notify: bool,
    print: bool,
    cursor: bool,
    verbose: bool,
}

fn main() {
    PROCESS_START.get_or_init(std::time::Instant::now);
    std::env::set_var("GTK_A11Y", "none");
    std::env::set_var("GDK_BACKEND", "wayland");
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("glint: {error:#}");
            std::process::exit(2);
        }
    };
    if let Err(error) = run(options) {
        eprintln!("glint: {error:#}");
        std::process::exit(1);
    }
}

fn run(options: Options) -> Result<()> {
    match options.mode {
        Mode::Region => capture_region(options),
        Mode::Screen => capture_preset(options, Target::ActiveScreen, true),
        Mode::Window => capture_preset(options, Target::ActiveWindow, true),
        Mode::Full => capture_preset(options, Target::Workspace, false),
        Mode::Area(x, y, width, height) => {
            capture_preset(options, Target::Area { x, y, width, height }, false)
        }
    }
}

fn capture_region(options: Options) -> Result<()> {
    let Some(selection) = overlay::select(APPLICATION_ID)? else {
        return Ok(());
    };
    let client = Client::connect()?;
    if !client.can_hide_caller_windows() {
        bail!(
            "this KWin only offers ScreenShot2 version < 5, which cannot exclude the \
             selection overlay from the capture"
        );
    }
    let capture_started = Instant::now();
    let image = capture_selection(&client, &selection, options.cursor)?;
    deliver(image, &options, capture_started.elapsed())
}

fn capture_selection(
    client: &Client,
    selection: &overlay::Selection,
    cursor: bool,
) -> Result<Image> {
    if selection.scale > 1 {
        let name = selection
            .monitor
            .as_deref()
            .context("the compositor did not name the monitor under the selection")?;
        let screen = client.capture(Target::Screen(name), true, cursor)?;
        let scale = screen.scale.max(1.0);
        screen.crop(
            ((selection.x - selection.origin_x) as f64 * scale).round() as u32,
            ((selection.y - selection.origin_y) as f64 * scale).round() as u32,
            (selection.width as f64 * scale).round() as u32,
            (selection.height as f64 * scale).round() as u32,
        )
    } else {
        client.capture(
            Target::Area {
                x: selection.x,
                y: selection.y,
                width: selection.width,
                height: selection.height,
            },
            false,
            cursor,
        )
    }
}

fn capture_preset(options: Options, target: Target<'_>, native: bool) -> Result<()> {
    let client = Client::connect()?;
    let capture_started = Instant::now();
    let image = client.capture(target, native, options.cursor)?;
    deliver(image, &options, capture_started.elapsed())
}

fn deliver(image: Image, options: &Options, capture: std::time::Duration) -> Result<()> {
    let encode_started = Instant::now();
    let png = pipeline::encode_png(&image)?;
    let encode = encode_started.elapsed();

    if options.print {
        pipeline::write_stdout(&png)?;
    }

    let mut saved_path = None;
    if options.save {
        let path = options.output.clone().unwrap_or_else(pipeline::default_path);
        pipeline::save(&png, &path)?;
        saved_path = Some(path);
    }

    if options.copy {
        pipeline::copy_to_clipboard(&png)?;
    }

    if options.verbose {
        eprintln!(
            "glint: {}×{} @ {}× — capture {} ms, png {} ms",
            image.width,
            image.height,
            image.scale,
            capture.as_millis(),
            encode.as_millis()
        );
    }

    if options.notify {
        let location = saved_path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "copied to clipboard".to_string());
        let body = format!("{} × {} · {location}", image.width, image.height);
        pipeline::notify("Screenshot", &body, saved_path.as_deref());
    }

    Ok(())
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self> {
        let mut options = Self {
            mode: Mode::Region,
            output: None,
            copy: true,
            save: true,
            notify: true,
            print: false,
            cursor: false,
            verbose: false,
        };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "region" => options.mode = Mode::Region,
                "area" => {
                    let spec = args.next().context("area needs x,y,width,height")?;
                    let mut parts = spec.split(',').filter_map(|part| part.trim().parse::<i64>().ok());
                    let (Some(x), Some(y), Some(width), Some(height)) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    else {
                        bail!("area expects x,y,width,height");
                    };
                    if width <= 0 || height <= 0 {
                        bail!("area needs a positive size");
                    }
                    options.mode = Mode::Area(x as i32, y as i32, width as u32, height as u32);
                }
                "screen" => options.mode = Mode::Screen,
                "window" => options.mode = Mode::Window,
                "full" => options.mode = Mode::Full,
                "-o" | "--out" => {
                    let value = args.next().context("--out needs a path")?;
                    options.output = Some(PathBuf::from(value));
                    options.save = true;
                }
                "--print" => {
                    options.print = true;
                    options.copy = false;
                    options.save = false;
                    options.notify = false;
                }
                "--no-copy" => options.copy = false,
                "--no-save" => options.save = false,
                "--no-notify" => options.notify = false,
                "-c" | "--cursor" => options.cursor = true,
                "-v" | "--verbose" => options.verbose = true,
                "-h" | "--help" => {
                    print_help();
                    std::process::exit(0);
                }
                other => bail!("unknown argument `{other}`; try --help"),
            }
        }
        Ok(options)
    }
}

fn print_help() {
    println!(
        "glint — fast screenshots for KDE Plasma Wayland

usage:
  glint                 select a region, copy and save it
  glint screen          the monitor under the cursor
  glint window          the active window
  glint full            every monitor
  glint area x,y,w,h    an explicit rectangle in the global layout

options:
  -o, --out <path>      write the image here instead of ~/Pictures/Screenshots
      --print           write the PNG to stdout and nothing else
      --no-copy         do not touch the clipboard
      --no-save         do not write a file
      --no-notify       do not show a notification
  -c, --cursor          include the mouse cursor
  -v, --verbose         print capture and encode timings
  -h, --help            this text"
    );
}
