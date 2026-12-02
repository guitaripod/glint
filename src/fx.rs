use crate::kwin::Image;
use gtk::cairo;

pub fn rect(from: (f64, f64), to: (f64, f64)) -> (f64, f64, f64, f64) {
    let x = from.0.min(to.0);
    let y = from.1.min(to.1);
    (x, y, (from.0 - to.0).abs(), (from.1 - to.1).abs())
}

fn native_region(
    image: &Image,
    factor: f64,
    from: (f64, f64),
    to: (f64, f64),
) -> Option<(u32, u32, u32, u32, f64, f64)> {
    let (x, y, width, height) = rect(from, to);
    if width < 3.0 || height < 3.0 {
        return None;
    }
    let sx = (x * factor).round().max(0.0) as u32;
    let sy = (y * factor).round().max(0.0) as u32;
    if sx >= image.width || sy >= image.height {
        return None;
    }
    let sw = ((width * factor).round() as u32).min(image.width - sx).max(1);
    let sh = ((height * factor).round() as u32).min(image.height - sy).max(1);
    Some((sx, sy, sw, sh, x, y))
}

fn sample(image: &Image, x: f64, y: f64) -> (u8, u8, u8) {
    let sx = x.round().clamp(0.0, image.width as f64 - 1.0) as u32;
    let sy = y.round().clamp(0.0, image.height as f64 - 1.0) as u32;
    let index = ((sy * image.width + sx) * 3) as usize;
    (
        image.rgb[index],
        image.rgb[index + 1],
        image.rgb[index + 2],
    )
}

pub fn blur(
    image: &Image,
    factor: f64,
    from: (f64, f64),
    to: (f64, f64),
    radius: f64,
) -> Option<Image> {
    let (sx, sy, sw, sh, _, _) = native_region(image, factor, from, to)?;
    let width = sw as usize;
    let height = sh as usize;
    let count = width * height;
    let mut red = vec![0f32; count];
    let mut green = vec![0f32; count];
    let mut blue = vec![0f32; count];
    for row in 0..height {
        let source = ((sy as usize + row) * image.width as usize + sx as usize) * 3;
        for column in 0..width {
            let pixel = source + column * 3;
            red[row * width + column] = image.rgb[pixel] as f32;
            green[row * width + column] = image.rgb[pixel + 1] as f32;
            blue[row * width + column] = image.rgb[pixel + 2] as f32;
        }
    }

    let radius = ((radius * factor * 0.5).round() as usize).clamp(1, 240);
    for channel in [&mut red, &mut green, &mut blue] {
        for _ in 0..3 {
            box_blur_horizontal(channel, width, height, radius);
            box_blur_vertical(channel, width, height, radius);
        }
    }

    let (_, _, logical_width, logical_height) = rect(from, to);
    let out_width = logical_width.round().max(1.0) as u32;
    let out_height = logical_height.round().max(1.0) as u32;
    let mut rgb = vec![0u8; (out_width * out_height * 3) as usize];
    for row in 0..out_height as usize {
        let source_row = (row as f64 / out_height as f64 * height as f64) as usize;
        let source_row = source_row.min(height - 1);
        for column in 0..out_width as usize {
            let source_column = (column as f64 / out_width as f64 * width as f64) as usize;
            let source_column = source_column.min(width - 1);
            let index = source_row * width + source_column;
            let target = (row * out_width as usize + column) * 3;
            rgb[target] = red[index].clamp(0.0, 255.0).round() as u8;
            rgb[target + 1] = green[index].clamp(0.0, 255.0).round() as u8;
            rgb[target + 2] = blue[index].clamp(0.0, 255.0).round() as u8;
        }
    }
    Some(Image {
        width: out_width,
        height: out_height,
        rgb,
        scale: image.scale,
        screen: image.screen.clone(),
    })
}

/// Blurs the whole image on a `divisor`× downscaled copy, cheap enough to paint behind a live preview.
pub fn blur_frame(image: &Image, radius_native: f64, divisor: u32) -> Option<Image> {
    if divisor == 0 {
        return None;
    }
    let width = image.width.div_ceil(divisor) as usize;
    let height = image.height.div_ceil(divisor) as usize;
    if width == 0 || height == 0 {
        return None;
    }
    let divisor = divisor as usize;
    let count = width * height;
    let mut red = vec![0f32; count];
    let mut green = vec![0f32; count];
    let mut blue = vec![0f32; count];
    for row in 0..height {
        let first_row = row * divisor;
        let last_row = (first_row + divisor).min(image.height as usize);
        for column in 0..width {
            let first_column = column * divisor;
            let last_column = (first_column + divisor).min(image.width as usize);
            let index = row * width + column;
            let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
            for source_row in first_row..last_row {
                let start = (source_row * image.width as usize + first_column) * 3;
                for pixel in image.rgb[start..start + (last_column - first_column) * 3]
                    .chunks_exact(3)
                {
                    r += pixel[0] as u32;
                    g += pixel[1] as u32;
                    b += pixel[2] as u32;
                }
            }
            let weight = ((last_row - first_row) * (last_column - first_column)) as f32;
            red[index] = r as f32 / weight;
            green[index] = g as f32 / weight;
            blue[index] = b as f32 / weight;
        }
    }

    let radius = ((radius_native / divisor as f64).round() as usize).max(1);
    for channel in [&mut red, &mut green, &mut blue] {
        for _ in 0..3 {
            box_blur_horizontal(channel, width, height, radius);
            box_blur_vertical(channel, width, height, radius);
        }
    }

    let mut rgb = vec![0u8; count * 3];
    for (index, out) in rgb.chunks_exact_mut(3).enumerate() {
        out[0] = red[index].clamp(0.0, 255.0).round() as u8;
        out[1] = green[index].clamp(0.0, 255.0).round() as u8;
        out[2] = blue[index].clamp(0.0, 255.0).round() as u8;
    }
    Some(Image {
        width: width as u32,
        height: height as u32,
        rgb,
        scale: image.scale,
        screen: image.screen.clone(),
    })
}

pub fn mosaic(
    image: &Image,
    factor: f64,
    from: (f64, f64),
    to: (f64, f64),
    block: f64,
) -> Option<Image> {
    let (sx, sy, _, _, _, _) = native_region(image, factor, from, to)?;
    let (_, _, logical_width, logical_height) = rect(from, to);
    let out_width = logical_width.round().max(1.0) as u32;
    let out_height = logical_height.round().max(1.0) as u32;
    let block = (block * factor).max(1.0);
    let mut rgb = vec![0u8; (out_width * out_height * 3) as usize];
    for row in 0..out_height {
        for column in 0..out_width {
            let native_x = sx as f64 + column as f64 * factor;
            let native_y = sy as f64 + row as f64 * factor;
            let snap_x = sx as f64 + ((native_x - sx as f64) / block).floor() * block + block / 2.0;
            let snap_y = sy as f64 + ((native_y - sy as f64) / block).floor() * block + block / 2.0;
            let (r, g, b) = sample(image, snap_x, snap_y);
            let target = ((row * out_width + column) * 3) as usize;
            rgb[target] = r;
            rgb[target + 1] = g;
            rgb[target + 2] = b;
        }
    }
    Some(Image {
        width: out_width,
        height: out_height,
        rgb,
        scale: image.scale,
        screen: image.screen.clone(),
    })
}

fn box_blur_horizontal(channel: &mut [f32], width: usize, height: usize, radius: usize) {
    let mut prefix = vec![0f64; width + 1];
    let mut line = vec![0f32; width];
    for row in 0..height {
        let start = row * width;
        for column in 0..width {
            prefix[column + 1] = prefix[column] + channel[start + column] as f64;
        }
        for column in 0..width {
            let low = column.saturating_sub(radius);
            let high = (column + radius).min(width - 1);
            line[column] = ((prefix[high + 1] - prefix[low]) / (high - low + 1) as f64) as f32;
        }
        channel[start..start + width].copy_from_slice(&line);
    }
}

fn box_blur_vertical(channel: &mut [f32], width: usize, height: usize, radius: usize) {
    let mut prefix = vec![0f64; height + 1];
    let mut line = vec![0f32; height];
    for column in 0..width {
        for row in 0..height {
            prefix[row + 1] = prefix[row] + channel[row * width + column] as f64;
        }
        for row in 0..height {
            let low = row.saturating_sub(radius);
            let high = (row + radius).min(height - 1);
            line[row] = ((prefix[high + 1] - prefix[low]) / (high - low + 1) as f64) as f32;
        }
        for row in 0..height {
            channel[row * width + column] = line[row];
        }
    }
}

pub fn surface(image: &Image) -> Option<cairo::ImageSurface> {
    surface_of(image, 0, 0, image.width, image.height)
}

/// Builds an ARGB32 cairo surface holding exactly the requested sub-rectangle of `image`.
pub fn surface_of(
    image: &Image,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Option<cairo::ImageSurface> {
    if width == 0 || height == 0 {
        return None;
    }
    if x.checked_add(width)? > image.width || y.checked_add(height)? > image.height {
        return None;
    }
    let width = width as usize;
    let height = height as usize;
    let stride = width * 4;
    let mut data = vec![0u8; stride * height];
    for row in 0..height {
        let start = ((y as usize + row) * image.width as usize + x as usize) * 3;
        let source = image.rgb.get(start..start + width * 3)?;
        let line = &mut data[row * stride..row * stride + stride];
        for (pixel, out) in source.chunks_exact(3).zip(line.chunks_exact_mut(4)) {
            out.copy_from_slice(&[pixel[2], pixel[1], pixel[0], 0xff]);
        }
    }
    cairo::ImageSurface::create_for_data(
        data,
        cairo::Format::Rgb24,
        width as i32,
        height as i32,
        stride as i32,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker() -> Image {
        let mut rgb = Vec::new();
        for y in 0..32u32 {
            for x in 0..32u32 {
                let value = if (x / 4 + y / 4) % 2 == 0 { 20 } else { 230 };
                rgb.extend_from_slice(&[value, value, value]);
            }
        }
        Image {
            width: 32,
            height: 32,
            rgb,
            scale: 1.0,
            screen: None,
        }
    }


    fn wide_checker() -> Image {
        let mut rgb = Vec::new();
        for y in 0..64u32 {
            for x in 0..64u32 {
                let value = if (x / 4 + y / 4) % 2 == 0 { 20 } else { 230 };
                rgb.extend_from_slice(&[value, value, value]);
            }
        }
        Image {
            width: 64,
            height: 64,
            rgb,
            scale: 2.0,
            screen: None,
        }
    }

    fn gradient() -> Image {
        let mut rgb = Vec::new();
        for _ in 0..32u32 {
            for x in 0..32u32 {
                let value = (x * 8) as u8;
                rgb.extend_from_slice(&[value, value, value]);
            }
        }
        Image {
            width: 32,
            height: 32,
            rgb,
            scale: 1.0,
            screen: None,
        }
    }

    fn spread(image: &Image) -> u8 {
        let values: Vec<u8> = image.rgb.iter().step_by(3).copied().collect();
        values.iter().max().unwrap() - values.iter().min().unwrap()
    }

    #[test]
    fn blur_reduces_contrast() {
        let source = checker();
        let blurred = blur(&source, 1.0, (0.0, 0.0), (32.0, 32.0), 8.0).unwrap();
        assert!(spread(&blurred) < spread(&source) / 2);
    }

    #[test]
    fn mosaic_flattens_into_blocks() {
        let source = gradient();
        let mosaic = mosaic(&source, 1.0, (0.0, 0.0), (32.0, 32.0), 8.0).unwrap();
        let value = |x: u32, y: u32| mosaic.rgb[((y * mosaic.width + x) * 3) as usize];
        assert_eq!(value(1, 1), value(6, 6));
        assert_ne!(value(1, 1), value(12, 1));
    }

    #[test]
    fn surface_of_extracts_the_requested_rectangle() {
        let source = Image {
            width: 4,
            height: 3,
            rgb: (0..36).collect(),
            scale: 1.0,
            screen: None,
        };
        let surface = surface_of(&source, 1, 1, 2, 1).unwrap();
        assert_eq!((surface.width(), surface.height()), (2, 1));
        assert!(surface_of(&source, 3, 1, 2, 1).is_none());
        assert!(surface_of(&source, 0, 0, 0, 3).is_none());
    }

    #[test]
    fn blur_frame_blurs_a_downscaled_copy() {
        let source = wide_checker();
        let blurred = blur_frame(&source, 24.0, 4).unwrap();
        assert_eq!((blurred.width, blurred.height), (16, 16));
        assert_eq!(blurred.scale, source.scale);
        assert!(spread(&blurred) < spread(&source));
    }

    #[test]
    fn blur_frame_rejects_a_zero_divisor() {
        assert!(blur_frame(&wide_checker(), 24.0, 0).is_none());
    }
}
