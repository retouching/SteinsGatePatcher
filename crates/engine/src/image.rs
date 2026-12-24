//! PNG files and the DDS textures of the game.

use std::io::Cursor;

/// An image in RGBA, eight bits per channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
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

    fn image(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Image {
        let pixels = (0..width * height).flat_map(|index| pixel(index % width, index / width)).collect();
        Image { width, height, pixels }
    }

    fn texture(image: &Image) -> Vec<u8> {
        let mut data = vec![0; DDS_HEADER + image.width.div_ceil(4) * image.height.div_ceil(4) * BLOCK];
        data[..4].copy_from_slice(b"DDS ");
        data[12..16].copy_from_slice(&(image.height as u32).to_le_bytes());
        data[16..20].copy_from_slice(&(image.width as u32).to_le_bytes());
        data[84..88].copy_from_slice(b"DXT5");
        Texture::parse(&data).unwrap().with_pixels(image)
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
