use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedFd as MessageFd, OwnedValue, Value};

const SERVICE: &str = "org.kde.KWin.ScreenShot2";
const PATH: &str = "/org/kde/KWin/ScreenShot2";
const IFACE: &str = "org.kde.KWin.ScreenShot2";

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub scale: f64,
    pub screen: Option<String>,
}

pub struct Client {
    connection: Connection,
    version: u32,
}

pub enum Target<'a> {
    Area {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    Screen(&'a str),
    ActiveScreen,
    ActiveWindow,
    Workspace,
}

impl Client {
    pub fn connect() -> Result<Self> {
        let connection = Connection::session().context("no session bus")?;
        let mut client = Self {
            connection,
            version: 0,
        };
        client.probe()?;
        Ok(client)
    }

    pub fn can_hide_caller_windows(&self) -> bool {
        self.version >= 5
    }

    fn probe(&mut self) -> Result<()> {
        let reply = self
            .connection
            .call_method(
                Some(SERVICE),
                PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(IFACE, "Version"),
            )
            .map_err(describe_bus_error)?;
        let body = reply.body();
        let version: Value = body.deserialize()?;
        let version = u32::try_from(&version).unwrap_or(0);
        if version < 2 {
            bail!("KWin ScreenShot2 reports version {version}; KDE Plasma 6 is required");
        }
        self.version = version;
        Ok(())
    }

    pub fn capture(&self, target: Target<'_>, native: bool, cursor: bool) -> Result<Image> {
        let (read_end, write_end) = make_pipe()?;
        let mut options: HashMap<&str, Value<'static>> = HashMap::new();
        options.insert("include-cursor", Value::from(cursor));
        options.insert("hide-caller-windows", Value::from(true));
        if native {
            options.insert("native-resolution", Value::from(true));
        }
        let pipe = MessageFd::from(write_end);

        let reply = match target {
            Target::Area {
                x,
                y,
                width,
                height,
            } => self.connection.call_method(
                Some(SERVICE),
                PATH,
                Some(IFACE),
                "CaptureArea",
                &(x, y, width, height, &options, pipe),
            ),
            Target::Screen(name) => self.connection.call_method(
                Some(SERVICE),
                PATH,
                Some(IFACE),
                "CaptureScreen",
                &(name, &options, pipe),
            ),
            Target::ActiveScreen => self.connection.call_method(
                Some(SERVICE),
                PATH,
                Some(IFACE),
                "CaptureActiveScreen",
                &(&options, pipe),
            ),
            Target::ActiveWindow => self.connection.call_method(
                Some(SERVICE),
                PATH,
                Some(IFACE),
                "CaptureActiveWindow",
                &(&options, pipe),
            ),
            Target::Workspace => self.connection.call_method(
                Some(SERVICE),
                PATH,
                Some(IFACE),
                "CaptureWorkspace",
                &(&options, pipe),
            ),
        }
        .map_err(describe_bus_error)?;

        let metadata: HashMap<String, OwnedValue> = reply.body().deserialize()?;
        read_pixels(read_end, &metadata)
    }
}

fn make_pipe() -> Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0 as RawFd; 2];
    let status = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
    if status != 0 {
        bail!("pipe2 failed: {}", std::io::Error::last_os_error());
    }
    let pipe_size = unsafe { libc::fcntl(fds[0], libc::F_SETPIPE_SZ, 1 << 20) };
    if std::env::var_os("GLINT_TRACE").is_some() {
        eprintln!("glint: pipe buffer {pipe_size} bytes");
    }
    let read_end = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    let write_end = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    Ok((read_end, write_end))
}

fn read_pixels(read_end: OwnedFd, metadata: &HashMap<String, OwnedValue>) -> Result<Image> {
    let width = field_u32(metadata, "width")?;
    let height = field_u32(metadata, "height")?;
    let stride = field_u32(metadata, "stride")? as usize;
    let scale = field_f64(metadata, "scale").unwrap_or(1.0);
    let screen = field_string(metadata, "screen");
    let format = field_u32(metadata, "format").unwrap_or(16);

    let read_started = std::time::Instant::now();
    let mut file = File::from(read_end);
    let mut raw = Vec::with_capacity(stride * height as usize);
    file.read_to_end(&mut raw)
        .context("reading pixels from KWin")?;
    let read_time = read_started.elapsed();

    let needed = stride * height as usize;
    if raw.len() < needed {
        bail!(
            "KWin wrote {} bytes, expected {needed} for {width}×{height}",
            raw.len()
        );
    }

    let repack_started = std::time::Instant::now();
    let layout = pixel_layout(format)?;
    let row_bytes = width as usize * layout.bytes_per_pixel();
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for row in 0..height as usize {
        let start = row * stride;
        let pixels = &raw[start..start + row_bytes];
        layout.push_rgb(pixels, &mut rgb);
    }

    if std::env::var_os("GLINT_TRACE").is_some() {
        eprintln!(
            "glint: read {} ms, repack {} ms ({width}x{height} format {format})",
            read_time.as_millis(),
            repack_started.elapsed().as_millis()
        );
    }

    Ok(Image {
        width,
        height,
        rgb,
        scale,
        screen,
    })
}

enum PixelLayout {
    Rgbx,
    Word,
    Rgb24,
    TenBit { bgr: bool },
}

impl PixelLayout {
    const fn bytes_per_pixel(&self) -> usize {
        match self {
            Self::Rgb24 => 3,
            _ => 4,
        }
    }

    fn push_rgb(&self, pixels: &[u8], rgb: &mut Vec<u8>) {
        match self {
            Self::Rgbx => {
                let start = rgb.len();
                rgb.resize(start + pixels.len() / 4 * 3, 0);
                for (pixel, out) in pixels
                    .chunks_exact(4)
                    .zip(rgb[start..].chunks_exact_mut(3))
                {
                    out.copy_from_slice(&pixel[..3]);
                }
            }
            Self::Word => {
                for pixel in pixels.chunks_exact(4) {
                    rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
                }
            }
            Self::Rgb24 => rgb.extend_from_slice(pixels),
            Self::TenBit { bgr } => {
                for pixel in pixels.chunks_exact(4) {
                    let word = u32::from_le_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]);
                    let (red, blue) = if *bgr {
                        (word & 0x3ff, (word >> 20) & 0x3ff)
                    } else {
                        ((word >> 20) & 0x3ff, word & 0x3ff)
                    };
                    let green = (word >> 10) & 0x3ff;
                    rgb.push(narrow(red));
                    rgb.push(narrow(green));
                    rgb.push(narrow(blue));
                }
            }
        }
    }
}

fn narrow(value: u32) -> u8 {
    ((value * 255 + 511) / 1023) as u8
}

fn pixel_layout(format: u32) -> Result<PixelLayout> {
    match format {
        4 | 5 | 6 => Ok(PixelLayout::Word),
        13 => Ok(PixelLayout::Rgb24),
        14 | 15 | 16 => Ok(PixelLayout::Rgbx),
        17 | 18 => Ok(PixelLayout::TenBit { bgr: true }),
        19 | 20 => Ok(PixelLayout::TenBit { bgr: false }),
        other => bail!("unsupported QImage format {other} from KWin"),
    }
}

fn field_u32(metadata: &HashMap<String, OwnedValue>, key: &str) -> Result<u32> {
    let value = metadata
        .get(key)
        .ok_or_else(|| anyhow!("KWin reply missing `{key}`"))?;
    u32::try_from(value).with_context(|| format!("KWin sent a non-integer `{key}`"))
}

fn field_f64(metadata: &HashMap<String, OwnedValue>, key: &str) -> Option<f64> {
    metadata.get(key).and_then(|value| f64::try_from(value).ok())
}

fn field_string(metadata: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let value = metadata.get(key)?;
    let text: &str = value.downcast_ref().ok()?;
    Some(text.to_string())
}

fn describe_bus_error(error: zbus::Error) -> anyhow::Error {
    let text = error.to_string();
    if text.contains("NoAuthorized") {
        anyhow!("KWin refused the capture: this binary is not authorised for ScreenShot2")
    } else if text.contains("UnknownMethod") || text.contains("ServiceUnknown") {
        anyhow!("KWin ScreenShot2 is unavailable; KDE Plasma 6 with KWin is required")
    } else {
        anyhow!(text)
    }
}

impl Image {
    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Image> {
        if x + width > self.width || y + height > self.height {
            bail!(
                "crop {}×{} at {x},{y} exceeds image {}×{}",
                width,
                height,
                self.width,
                self.height
            );
        }
        let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
        for row in y..y + height {
            let start = ((row * self.width + x) * 3) as usize;
            let end = start + width as usize * 3;
            rgb.extend_from_slice(&self.rgb[start..end]);
        }
        Ok(Image {
            width,
            height,
            rgb,
            scale: self.scale,
            screen: self.screen.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(layout: &PixelLayout, word: u32) -> Vec<u8> {
        let mut rgb = Vec::new();
        layout.push_rgb(&word.to_le_bytes(), &mut rgb);
        rgb
    }

    #[test]
    fn rgbx_is_not_shuffled() {
        let decoded = decode(&PixelLayout::Rgbx, u32::from_le_bytes([10, 20, 30, 0]));
        assert_eq!(decoded, vec![10, 20, 30]);
    }

    #[test]
    fn thirty_bit_follows_gl_rgb10_a2_packing() {
        let word = (3 << 30) | (1023 << 20) | (511 << 10) | 0;
        let decoded = decode(&PixelLayout::TenBit { bgr: true }, word);
        assert_eq!(decoded, vec![0, 127, 255]);
    }

    #[test]
    fn crop_extracts_the_requested_rows() {
        let image = Image {
            width: 2,
            height: 2,
            rgb: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            scale: 1.0,
            screen: None,
        };
        let cropped = image.crop(0, 1, 2, 1).unwrap();
        assert_eq!(cropped.rgb, vec![7, 8, 9, 10, 11, 12]);
    }

    #[test]
    fn crop_beyond_bounds_is_rejected() {
        let image = Image {
            width: 2,
            height: 2,
            rgb: vec![0; 12],
            scale: 1.0,
            screen: None,
        };
        assert!(image.crop(1, 0, 2, 1).is_err());
    }
}
