//! The picture of the bench a published project carries: small, for a list
//! of projects to show beside each name.
//!
//! It is written with at most 256 colors, picked from the ones it has, and
//! comes to a few tens of kilobytes that way: a third of what the same
//! picture weighs with every color it was drawn in. And one that comes from
//! GitHub is read with care, for it is whatever the owner of a repository
//! put under that name.

use eframe::egui;

/// How large the picture is drawn, in pixels.
pub(crate) const SIZE: (u32, u32) = (480, 300);
/// The largest side a picture that came from elsewhere may have.
const LARGEST: u32 = 1_024;
/// How many colors a picture is written with, at most.
const COLORS: usize = 256;
/// Colors are told apart by the five highest bits of red, green and blue.
const BINS: usize = 1 << 15;

/// Where a color falls among the ones that are told apart.
fn bin(pixel: &[u8]) -> usize {
    let high = |n: usize| usize::from(pixel[n] >> 3);
    (high(0) << 10) | (high(1) << 5) | high(2)
}

/// One of the three channels of a bin, from 0 to 31.
fn channel(bin: u16, which: usize) -> u16 {
    (bin >> (10 - 5 * which)) & 31
}

/// How many pixels there are of each color, and what they add up to.
#[derive(Clone, Copy, Default)]
struct Bin {
    count: u64,
    sum: [u64; 3],
}

/// The colors a picture is written with, and which of them each pixel is:
/// the ones it has are split where they are widest, at the middle of the
/// pixels, until there are enough of them.
fn quantize(pixels: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut bins = vec![Bin::default(); BINS];
    let (pixels, _) = pixels.as_chunks::<4>();
    for pixel in pixels {
        let bin = &mut bins[bin(pixel)];
        bin.count += 1;
        for (sum, value) in bin.sum.iter_mut().zip(pixel) {
            *sum += u64::from(*value);
        }
    }
    // There are 32768 of them, and the number of one fits in sixteen bits.
    #[allow(clippy::cast_possible_truncation)]
    let used = (0..BINS).filter(|n| bins[*n].count > 0).map(|n| n as u16);
    let mut boxes: Vec<Vec<u16>> = vec![used.collect()];
    let count = |of: &[u16]| of.iter().map(|n| bins[usize::from(*n)].count).sum::<u64>();
    let spread = |of: &[u16], which: usize| {
        let values = of.iter().map(|n| channel(*n, which));
        let (low, high) = values.fold((31, 0), |(low, high), v| (low.min(v), high.max(v)));
        high.saturating_sub(low)
    };
    let widest = |of: &[u16]| (0..3).max_by_key(|which| spread(of, *which)).unwrap_or(0);
    while boxes.len() < COLORS {
        // The one that has the most pixels over the widest stretch of color.
        let weight = |of: &Vec<u16>| count(of) * u64::from(spread(of, widest(of)));
        let split = boxes.iter().enumerate().filter(|(_, of)| of.len() > 1);
        let Some((n, _)) = split.max_by_key(|(_, of)| weight(of)) else {
            break;
        };
        let mut low = boxes.swap_remove(n);
        let which = widest(&low);
        low.sort_by_key(|n| channel(*n, which));
        let half = count(&low) / 2;
        let mut seen = 0;
        let at = low.iter().position(|n| {
            seen += bins[usize::from(*n)].count;
            seen > half
        });
        let high = low.split_off(at.unwrap_or(1).clamp(1, low.len() - 1));
        boxes.push(low);
        boxes.push(high);
    }
    let mut palette = Vec::with_capacity(boxes.len() * 3);
    let mut which = vec![0_u8; BINS];
    for (n, of) in boxes.iter().enumerate() {
        let count = count(of).max(1);
        let mut sums = [0_u64; 3];
        for bin in of {
            for (sum, part) in sums.iter_mut().zip(bins[usize::from(*bin)].sum) {
                *sum += part;
            }
        }
        for sum in sums {
            palette.push(u8::try_from(sum / count).unwrap_or(u8::MAX));
        }
        for bin in of {
            which[usize::from(*bin)] = u8::try_from(n).unwrap_or(u8::MAX);
        }
    }
    let indices = pixels.iter().map(|pixel| which[bin(pixel)]);
    (palette, indices.collect())
}

/// Writes pixels, RGBA from the top left, as a small PNG. Nothing when they
/// are not a picture of that size.
pub(crate) fn encode(pixels: &[u8], (width, height): (u32, u32)) -> Option<Vec<u8>> {
    let area = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
    if area == 0 || pixels.len() != area * 4 {
        return None;
    }
    let (palette, indices) = quantize(pixels);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_palette(palette);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&indices).ok()?;
    writer.finish().ok()?;
    Some(file)
}

/// Reads a PNG that came from elsewhere, to show. Nothing when it is not
/// one, or is larger than a small picture has any reason to be.
pub(crate) fn decode(file: &[u8]) -> Option<egui::ColorImage> {
    let limits = png::Limits {
        bytes: 8 * 1024 * 1024,
    };
    let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(file), limits);
    // Whatever it was written in, it is read as eight bits a channel.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width == 0 || height == 0 || width > LARGEST || height > LARGEST {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(frame.buffer_size());
    let size = [width as usize, height as usize];
    let pair = |gray: &[u8; 2]| [gray[0], gray[0], gray[0], gray[1]];
    match frame.color_type {
        png::ColorType::Rgb => Some(egui::ColorImage::from_rgb(size, &pixels)),
        png::ColorType::Rgba => Some(egui::ColorImage::from_rgba_unmultiplied(size, &pixels)),
        png::ColorType::Grayscale => Some(egui::ColorImage::from_gray(size, &pixels)),
        png::ColorType::GrayscaleAlpha => {
            let (pairs, _) = pixels.as_chunks::<2>();
            let pixels: Vec<u8> = pairs.iter().flat_map(pair).collect();
            Some(egui::ColorImage::from_rgba_unmultiplied(size, &pixels))
        }
        png::ColorType::Indexed => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with a great many colors in it: a slope of them.
    fn slope((width, height): (u32, u32)) -> Vec<u8> {
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let red = u8::try_from(x * 255 / width).unwrap();
                let green = u8::try_from(y * 255 / height).unwrap();
                let blue = u8::try_from((x + y) % 256).unwrap();
                pixels.extend([red, green, blue, 255]);
            }
        }
        pixels
    }

    #[test]
    fn a_picture_is_written_small_and_reads_back_close_to_what_it_was() {
        let size = (120, 80);
        let pixels = slope(size);
        let file = encode(&pixels, size).unwrap();
        assert!(file.starts_with(&[0x89, b'P', b'N', b'G']));
        let read = decode(&file).unwrap();
        assert_eq!(read.resolution(), [120, 80]);
        // No color is far from the one it stood for.
        let far = read
            .pixels()
            .iter()
            .zip(pixels.as_chunks::<4>().0)
            .map(|(read, was)| {
                let apart = |n: usize| (i32::from(read.to_array()[n]) - i32::from(was[n])).abs();
                apart(0).max(apart(1)).max(apart(2))
            });
        let worst = far.max().unwrap();
        assert!(worst <= 40, "{worst}");
    }

    #[test]
    fn a_picture_of_few_colors_keeps_every_one_of_them() {
        let colors = [[20, 30, 40, 255], [200, 30, 40, 255], [20, 220, 240, 255]];
        let pixels: Vec<u8> = (0..300).flat_map(|n| colors[n % 3]).collect();
        let read = decode(&encode(&pixels, (30, 10)).unwrap()).unwrap();
        for (read, was) in read.pixels().iter().zip(pixels.as_chunks::<4>().0) {
            assert_eq!(read.to_array(), [was[0], was[1], was[2], 255]);
        }
    }

    #[test]
    fn what_is_not_a_small_picture_is_not_read() {
        assert!(decode(b"not a picture").is_none());
        assert!(decode(&[]).is_none());
        // The right start, and nothing after it.
        assert!(decode(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]).is_none());
        // One that is too large to be what this writes.
        let size = (LARGEST + 1, 2);
        let wide = encode(&vec![9; (LARGEST as usize + 1) * 2 * 4], size).unwrap();
        assert!(decode(&wide).is_none());
        // And pixels that are not a picture of the size they say.
        assert!(encode(&[1, 2, 3, 4], (2, 2)).is_none());
        assert!(encode(&[], (0, 0)).is_none());
    }
}
