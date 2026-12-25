//! PNG files and the DDS textures of the game.

use std::io::Cursor;

/// An image in RGBA, eight bits per channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn filled(width: usize, height: usize, color: [u8; 4]) -> Self {
        Self { width, height, pixels: color.repeat(width * height) }
    }

    pub fn to_png(&self) -> Vec<u8> {
        encode_png(self.width, self.height, &self.pixels)
    }

    /// A part of the image, which must be inside it.
    pub fn part(&self, left: usize, top: usize, width: usize, height: usize) -> Self {
        let rows = (top..top + height).flat_map(|y| &self.pixels[(y * self.width + left) * 4..][..width * 4]);
        Self { width, height, pixels: rows.copied().collect() }
    }

    /// The image reduced to fit in a room `(width, height)`, or as it is when it is smaller.
    pub fn shrunk(&self, room: (usize, usize)) -> Self {
        let scale = (room.0 as f32 / self.width as f32).min(room.1 as f32 / self.height as f32);
        if scale >= 1.0 {
            return self.clone();
        }
        let size = |side: usize| ((side as f32 * scale).round() as usize).max(1);
        let (width, height) = (size(self.width), size(self.height));
        // For each pixel of the small side: the first pixel it covers, and how much of each.
        let shares = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
            let step = from as f32 / to as f32;
            let share = |target: usize| {
                let (start, end) = (target as f32 * step, ((target + 1) as f32 * step).min(from as f32));
                let first = start as usize;
                let covered = |pixel: usize| (end.min(pixel as f32 + 1.0) - start.max(pixel as f32)) / (end - start);
                (first, (first..(end.ceil() as usize).min(from)).map(covered).collect())
            };
            (0..to).map(share).collect()
        };
        let (columns, rows) = (shares(self.width, width), shares(self.height, height));
        let source = self.pixels.as_chunks::<4>().0;
        let mut pixels = Vec::with_capacity(width * height * 4);
        let mut line = vec![[0f32; 4]; self.width];
        for (top, weights) in &rows {
            line.fill([0.0; 4]);
            for (row, &weight) in weights.iter().enumerate() {
                for (sum, &[r, g, b, a]) in line.iter_mut().zip(&source[(top + row) * self.width..][..self.width]) {
                    // Transparent pixels have no color to give.
                    let alpha = f32::from(a) * weight;
                    let color = [f32::from(r) * alpha, f32::from(g) * alpha, f32::from(b) * alpha, alpha];
                    (0..4).for_each(|channel| sum[channel] += color[channel]);
                }
            }
            for (left, weights) in &columns {
                let mut sum = [0f32; 4];
                for (pixel, &weight) in line[*left..].iter().zip(weights) {
                    (0..4).for_each(|channel| sum[channel] += pixel[channel] * weight);
                }
                let alpha = sum[3].max(1e-6);
                pixels
                    .extend([sum[0] / alpha, sum[1] / alpha, sum[2] / alpha, sum[3]].map(|value| (value + 0.5) as u8));
            }
        }
        Self { width, height, pixels }
    }

    /// Lays another image over this one. What is outside is left out.
    pub fn lay(&mut self, other: &Self, left: i32, top: i32) {
        let (first, last) = (0.max(-left), (other.width as i32).min(self.width as i32 - left));
        if first >= last {
            return;
        }
        for y in 0.max(-top)..(other.height as i32).min(self.height as i32 - top) {
            let source = &other.pixels[(y as usize * other.width + first as usize) * 4..];
            let target = &mut self.pixels[((y + top) as usize * self.width + (first + left) as usize) * 4..];
            let length = (last - first) as usize;
            for (under, &over) in target.as_chunks_mut().0.iter_mut().zip(source.as_chunks().0).take(length) {
                blend(under, over);
            }
        }
    }

    /// Lays another image over this one, stretched to a place `[left, top, width, height]`.
    pub fn lay_stretched(&mut self, other: &Self, [left, top, width, height]: [f32; 4]) {
        // For each pixel of a side: the two pixels it falls between, and the weight of the second.
        let mix = |start: f32, length: f32, from: usize, to: usize| -> Vec<(usize, usize, usize, u32)> {
            let last = from as i32 - 1;
            let range = (start.round().max(0.0) as usize)..((start + length).round().clamp(0.0, to as f32) as usize);
            let place = |target: usize| {
                let at = (target as f32 + 0.5 - start) / length * from as f32 - 0.5;
                let first = at.floor();
                let near = |pixel: i32| pixel.clamp(0, last) as usize;
                (target, near(first as i32), near(first as i32 + 1), ((at - first) * 256.0) as u32)
            };
            range.map(place).collect()
        };
        let columns = mix(left, width, other.width, self.width);
        let source = other.pixels.as_chunks::<4>().0;
        let row_length = self.width;
        for (y, above, below, down) in mix(top, height, other.height, self.height) {
            let (above, below) = (&source[above * other.width..], &source[below * other.width..]);
            let target = &mut self.pixels.as_chunks_mut::<4>().0[y * row_length..][..row_length];
            for &(x, before, after, right) in &columns {
                let corners = [
                    (above[before], (256 - right) * (256 - down)),
                    (above[after], right * (256 - down)),
                    (below[before], (256 - right) * down),
                    (below[after], right * down),
                ];
                // Transparent pixels have no color to give.
                let alpha: u64 = corners.iter().map(|&(pixel, weight)| u64::from(weight) * u64::from(pixel[3])).sum();
                if alpha == 0 {
                    continue;
                }
                let channel = |channel: usize| {
                    let sum = corners
                        .iter()
                        .map(|&(pixel, weight)| u64::from(weight) * u64::from(pixel[3]) * u64::from(pixel[channel]));
                    (sum.sum::<u64>() / alpha) as u8
                };
                blend(&mut target[x], [channel(0), channel(1), channel(2), (alpha >> 16) as u8]);
            }
        }
    }
}

/// Puts a pixel over another.
pub fn blend(under: &mut [u8; 4], over: [u8; 4]) {
    match (over[3], under[3]) {
        (0, _) => {}
        (255, _) | (_, 0) => *under = over,
        (alpha, below) => {
            let (alpha, below) = (u32::from(alpha), u32::from(below));
            // What the pixel below still shows, then the opacity of both, in 1/255 of 1/255.
            let left = below * (255 - alpha);
            let total = alpha * 255 + left;
            for channel in 0..3 {
                let sum = u32::from(over[channel]) * alpha * 255 + u32::from(under[channel]) * left;
                under[channel] = ((sum + total / 2) / total) as u8;
            }
            under[3] = ((total + 127) / 255) as u8;
        }
    }
}

/// Largest side accepted, to refuse absurd files before allocating anything.
const MAX_SIDE: u32 = 8192;

/// Size of the header of a DDS file.
const DDS_HEADER: usize = 128;
/// Bytes of a DXT5 block of 4 × 4 pixels.
const BLOCK: usize = 16;

/// Reads the size of a PNG file from its header.
pub fn png_size(data: &[u8]) -> Result<(usize, usize), String> {
    let side = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    match (data.starts_with(b"\x89PNG\r\n\x1a\n"), side(16), side(20)) {
        (true, Some(width), Some(height)) => Ok((width, height)),
        _ => Err("not a PNG file".into()),
    }
}

/// Whether the game can read a PNG file as it is: all of its own have eight bits per channel,
/// no palette and no interlacing.
pub fn is_plain_png(data: &[u8]) -> bool {
    matches!(data.get(24..29), Some([8, 0 | 2 | 6, 0, 0, 0]))
}

pub fn decode_png(data: &[u8]) -> Result<Image, String> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!("{width} × {height} pixels is too large"));
    }
    let mut data = vec![0; reader.output_buffer_size().ok_or("image too large")?];
    let frame = reader.next_frame(&mut data).map_err(|error| error.to_string())?;
    data.truncate(frame.buffer_size());
    let pixels = match frame.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::GrayscaleAlpha => {
            data.as_chunks().0.iter().flat_map(|&[gray, alpha]| [gray, gray, gray, alpha]).collect()
        }
        color => return Err(format!("unsupported colour type {color:?}")),
    };
    Ok(Image { width: width as usize, height: height as usize, pixels })
}

pub fn encode_png(width: usize, height: usize, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    // Writing to memory cannot fail, and the size of the buffer is ours.
    let mut writer = encoder.write_header().expect("valid PNG header");
    writer.write_image_data(pixels).expect("pixels match the size");
    writer.finish().expect("PNG written to memory");
    out
}

/// Reads the size of a DDS file from its header.
pub fn dds_size(data: &[u8]) -> Result<(usize, usize), String> {
    if data.len() < DDS_HEADER || &data[..4] != b"DDS " || &data[84..88] != b"DXT5" {
        return Err("not a DXT5 texture".into());
    }
    let side = |at| crate::mpk::u32_at(data, at);
    let (height, width) = (side(12), side(16));
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!("unsupported size: {width} × {height}"));
    }
    Ok((width as usize, height as usize))
}

/// Reads a picture of the game, whatever its format.
pub fn decode(data: &[u8]) -> Result<Image, String> {
    if data.starts_with(b"DDS ") { Ok(Texture::parse(data)?.decode()) } else { decode_png(data) }
}

/// A picture of the game once changed, in the same format.
pub fn edited(data: &[u8], edit: impl FnOnce(&mut Image)) -> Result<Vec<u8>, String> {
    let mut picture = decode(data)?;
    edit(&mut picture);
    if data.starts_with(b"DDS ") {
        return Ok(Texture::parse(data)?.with_pixels(&picture));
    }
    Ok(picture.to_png())
}

/// A DXT5 texture, the only kind the game uses.
pub struct Texture<'a> {
    pub width: usize,
    pub height: usize,
    data: &'a [u8],
}

impl<'a> Texture<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, String> {
        let (width, height) = dds_size(data)?;
        if data.len() < DDS_HEADER + width.div_ceil(4) * height.div_ceil(4) * BLOCK {
            return Err("texture cut short".into());
        }
        Ok(Self { width, height, data })
    }

    pub fn decode(&self) -> Image {
        let mut pixels = vec![0; self.width * self.height * 4];
        texpresso::Format::Bc3.decompress(&self.data[DDS_HEADER..], self.width, self.height, &mut pixels);
        Image { width: self.width, height: self.height, pixels }
    }

    /// The texture with the pixels of `image`. Blocks that did not change keep their exact bytes,
    /// so the parts of the picture nobody touched lose no quality.
    pub fn with_pixels(&self, image: &Image) -> Vec<u8> {
        let official = self.decode();
        let columns = self.width.div_ceil(4);
        let mut out = self.data.to_vec();
        let params = texpresso::Params { algorithm: texpresso::Algorithm::ClusterFit, ..Default::default() };
        for (index, block) in
            out[DDS_HEADER..].as_chunks_mut::<BLOCK>().0.iter_mut().take(columns * self.height.div_ceil(4)).enumerate()
        {
            let at = (index % columns * 4, index / columns * 4);
            let (wanted, mask) = block_pixels(image, at);
            if wanted != block_pixels(&official, at).0 {
                texpresso::Format::Bc3.compress_block_masked(wanted, mask, params, block);
            }
        }
        out
    }
}

/// The 16 pixels of a block, and which of them are inside the image.
fn block_pixels(image: &Image, (left, top): (usize, usize)) -> ([[u8; 4]; 16], u32) {
    let mut pixels = [[0; 4]; 16];
    let mut mask = 0;
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = (left + index % 4, top + index / 4);
        if x < image.width && y < image.height {
            let at = (y * image.width + x) * 4;
            pixel.copy_from_slice(&image.pixels[at..at + 4]);
            // Fully transparent pixels have no visible colour: editors change it when they save.
            if pixel[3] == 0 {
                *pixel = [0; 4];
            }
            mask |= 1 << index;
        }
    }
    (pixels, mask)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::texture;

    fn image(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Image {
        let pixels = (0..width * height).flat_map(|index| pixel(index % width, index / width)).collect();
        Image { width, height, pixels }
    }

    #[test]
    fn lays_images_over_others() {
        let under = Image::filled(4, 3, [100, 0, 0, 255]);
        let over = image(2, 2, |x, _| [0, 200, 0, if x == 0 { 255 } else { 128 }]);
        let mut out = under.clone();
        out.lay(&over, 3, -1);
        let pixel = |image: &Image, x: usize, y: usize| -> [u8; 4] {
            image.pixels[(y * image.width + x) * 4..][..4].try_into().unwrap()
        };
        assert_eq!((pixel(&out, 3, 0), pixel(&out, 3, 1)), ([0, 200, 0, 255], [100, 0, 0, 255]));
        out.lay(&over, -1, 0);
        assert_eq!(pixel(&out, 0, 0), [50, 100, 0, 255]);
        out.lay(&over, 40, 40);
        assert_eq!(out.part(1, 0, 2, 3), under.part(1, 0, 2, 3));

        // Over nothing, a pixel keeps its color.
        let mut empty = Image::filled(2, 1, [9, 9, 9, 0]);
        empty.lay(&over, 0, 0);
        assert_eq!(pixel(&empty, 1, 0), [0, 200, 0, 128]);
        empty.lay(&over, 0, 0);
        assert_eq!(pixel(&empty, 1, 0), [0, 200, 0, 192]);
    }

    #[test]
    fn stretches_images() {
        let picture = image(2, 1, |x, _| [x as u8 * 200, 0, 0, 255]);
        let mut out = Image::filled(8, 4, [0, 0, 0, 0]);
        out.lay_stretched(&picture, [2.0, 1.0, 4.0, 2.0]);
        let reds: Vec<_> = out.part(0, 1, 8, 1).pixels.chunks(4).map(|pixel| (pixel[0], pixel[3])).collect();
        assert_eq!(reds, [(0, 0), (0, 0), (0, 255), (50, 255), (150, 255), (200, 255), (0, 0), (0, 0)]);
        assert!(out.part(0, 0, 8, 1).pixels.iter().all(|&byte| byte == 0));

        // The same picture, as it is.
        let picture = image(5, 4, |x, y| [x as u8 * 9, y as u8 * 9, 1, 255 - x as u8]);
        let mut out = Image::filled(5, 4, [0; 4]);
        out.lay_stretched(&picture, [0.0, 0.0, 5.0, 4.0]);
        assert_eq!(out, picture);
        // Mostly outside.
        out.lay_stretched(&picture, [-50.0, -40.0, 100.0, 80.0]);
        out.lay_stretched(&picture, [50.0, 40.0, 10.0, 10.0]);
    }

    #[test]
    fn png_survives_a_round_trip() {
        let picture = image(13, 7, |x, y| [x as u8 * 19, y as u8 * 30, 200, 255 - x as u8]);
        let png = encode_png(picture.width, picture.height, &picture.pixels);
        assert_eq!(png_size(&png[..24]), Ok((13, 7)));
        assert!(png_size(&png[1..]).is_err());
        assert_eq!(decode_png(&png).unwrap(), picture);
        assert!(decode_png(&png[..40]).is_err());
    }

    #[test]
    fn only_the_changed_blocks_are_compressed_again() {
        let official = texture(&image(16, 10, |x, y| [x as u8 * 15, y as u8 * 20, 90, 255]));
        let mut edited = Texture::parse(&official).unwrap().decode();
        assert!(Texture::parse(&official).unwrap().with_pixels(&edited) == official);

        edited.pixels[(5 * 16 + 9) * 4..][..4].copy_from_slice(&[255, 255, 255, 255]);
        let changed = Texture::parse(&official).unwrap().with_pixels(&edited);
        let blocks = |data: &[u8]| data[DDS_HEADER..].chunks(BLOCK).map(<[u8]>::to_vec).collect::<Vec<_>>();
        let different: Vec<_> = blocks(&official)
            .iter()
            .zip(&blocks(&changed))
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(different, [6]);
    }

    #[test]
    fn refuses_other_textures() {
        assert!(Texture::parse(b"DDS ").is_err());
        let mut data = texture(&image(8, 8, |_, _| [1, 2, 3, 4]));
        assert!(Texture::parse(&data[..data.len() - 1]).is_err());
        data[84..88].copy_from_slice(b"DXT1");
        assert!(Texture::parse(&data).is_err());
    }
}
