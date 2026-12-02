use anyhow::{bail, Context, Result};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::kwin::Image;

pub fn encode_png(image: &Image) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, image.width, image.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(match std::env::var("GLINT_PNG_FILTER").as_deref() {
            Ok("none") => png::Filter::NoFilter,
            Ok("up") => png::Filter::Up,
            Ok("sub") => png::Filter::Sub,
            _ => png::Filter::Adaptive,
        });
        let mut writer = encoder.write_header().context("png header")?;
        writer.write_image_data(&image.rgb).context("png data")?;
    }
    Ok(output)
}

pub fn copy_to_clipboard(png: &[u8]) -> Result<()> {
    let mut child = Command::new("wl-copy")
        .arg("--type")
        .arg("image/png")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("wl-copy is not installed")?;
    child
        .stdin
        .as_mut()
        .context("wl-copy closed its stdin")?
        .write_all(png)
        .context("writing the image to wl-copy")?;
    let status = child.wait().context("waiting for wl-copy")?;
    if !status.success() {
        bail!("wl-copy exited with {status}");
    }
    Ok(())
}

pub fn write_stdout(png: &[u8]) -> Result<()> {
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(png)?;
    stdout.flush()?;
    Ok(())
}

pub fn save(png: &[u8], path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    fs::write(path, png).with_context(|| format!("writing {}", path.display()))
}

pub fn default_path() -> PathBuf {
    pictures_dir()
        .join("Screenshots")
        .join(format!("Screenshot-{}.png", timestamp()))
}

fn pictures_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_PICTURES_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let file = home.join(".config/user-dirs.dirs");
    if let Ok(text) = fs::read_to_string(&file) {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("XDG_PICTURES_DIR=") {
                let value = rest.trim().trim_matches('"').replacen("$HOME", "", 1);
                if value.is_empty() {
                    return home;
                }
                return home.join(value.trim_start_matches('/'));
            }
        }
    }
    home.join("Pictures")
}

pub fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0);
    let (year, month, day) = civil_date(seconds.div_euclid(86_400));
    let rem = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}-{:02}-{:02}-{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_date(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

pub fn notify(summary: &str, body: &str, icon: Option<&Path>) {
    let mut command = Command::new("notify-send");
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .arg("--app-name")
        .arg("glint");
    if let Some(icon) = icon {
        command.arg("--icon").arg(icon);
    }
    command.arg(summary).arg(body);
    let _ = command.status();
}
