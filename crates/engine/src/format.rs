//! PNG files and the DDS textures of the game.

use std::io::{BufReader, Cursor, Read, Seek, SeekFrom, Write as _};

use crate::image::{Area, Image, Pixel};

/// Largest side accepted, to refuse absurd files before allocating anything.
const MAX_SIDE: usize = 8192;
/// Bytes at the start of a file that tell the size of its picture.
pub const START: u64 = 128;
/// Size of the header of a DDS file.
const DDS_HEADER: usize = 128;
/// Bytes of a DXT5 block of 4 × 4 pixels, the only kind the game uses.
const BLOCK: usize = 16;
/// Side of a block, in pixels.
pub const SIDE: usize = 4;

/// A picture whose rows are read when they are needed: some of the game's would take fifty megabytes once decoded.
pub struct Source<R> {
    input: R,
    pub width: usize,
    pub height: usize,
    pub is_texture: bool,
}

impl<R: Read + Seek> Source<R> {
    pub fn new(mut input: R) -> Result<Self, String> {
        let text = |error: std::io::Error| error.to_string();
        let mut start = Vec::new();
        input.by_ref().take(START).read_to_end(&mut start).map_err(text)?;
        let (width, height) = size(&start)?;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(format!("unsupported size: {width} × {height}"));
        }
        let is_texture = is_texture(&start);
        let blocks = width.div_ceil(SIDE) * height.div_ceil(SIDE);
        if is_texture && input.seek(SeekFrom::End(0)).map_err(text)? < (DDS_HEADER + blocks * BLOCK) as u64 {
            return Err("texture cut short".into());
        }
        Ok(Self { input, width, height, is_texture })
    }

    pub fn area(&self) -> Area {
        Area(0, 0, self.width as i32, self.height as i32)
    }

    /// Gives the rows of a part of the picture, from top to bottom. It must be inside the picture.
    pub fn rows(&mut self, part: Area, mut take: impl FnMut(&[Pixel])) -> Result<(), String> {
        let [left, top, right, bottom] = [part.0, part.1, part.2, part.3].map(|side| side as usize);
        if self.is_texture {
            return self.rows_of_blocks([left, top, right, bottom], take).map_err(|error| error.to_string());
        }
        let text = |error: png::DecodingError| error.to_string();
        self.input.seek(SeekFrom::Start(0)).map_err(|error| error.to_string())?;
        let mut decoder = png::Decoder::new(BufReader::with_capacity(1 << 15, &mut self.input));
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(text)?;
        let is_gray = reader.output_color_type().0 == png::ColorType::GrayscaleAlpha;
        let mut colored = Vec::new();
        let mut give = |row: &[u8]| {
            if is_gray {
                colored.clear();
                colored.extend(row.as_chunks().0.iter().map(|&[gray, alpha]| [gray, gray, gray, alpha]));
                take(&colored[left..right]);
            } else {
                take(&row.as_chunks().0[left..right]);
            }
        };
        if reader.info().interlaced {
            let mut pixels = vec![0; reader.output_buffer_size().ok_or("image too large")?];
            let length = reader.next_frame(&mut pixels).map_err(text)?.line_size;
            pixels.chunks_exact(length).take(bottom).skip(top).for_each(give);
            return Ok(());
        }
        for y in 0..bottom {
            let row = reader.next_row().map_err(text)?.ok_or("picture cut short")?;
            if y >= top {
                give(row.data());
            }
        }
        Ok(())
    }

    fn rows_of_blocks(&mut self, area: [usize; 4], mut take: impl FnMut(&[Pixel])) -> std::io::Result<()> {
        let [left, top, right, bottom] = area;
        let first = left / SIDE;
        let width = (right.div_ceil(SIDE) - first) * SIDE;
        let mut data = vec![0; width / SIDE * BLOCK];
        let mut pixels = vec![[0; 4]; width * SIDE];
        for line in top / SIDE..bottom.div_ceil(SIDE) {
            let at = DDS_HEADER + (line * self.width.div_ceil(SIDE) + first) * BLOCK;
            self.input.seek(SeekFrom::Start(at as u64))?;
            self.input.read_exact(&mut data)?;
            for (number, block) in data.as_chunks::<BLOCK>().0.iter().enumerate() {
                let block = texpresso::Format::Bc3.decompress_block(block);
                for (y, row) in block.as_chunks::<SIDE>().0.iter().enumerate() {
                    pixels[y * width + number * SIDE..][..SIDE].copy_from_slice(row);
                }
            }
            for y in top.max(line * SIDE)..bottom.min((line + 1) * SIDE) {
                take(&pixels[y % SIDE * width + left % SIDE..][..right - left]);
            }
        }
        Ok(())
    }

    /// A part of the picture, which must be inside it.
    pub fn part(&mut self, part: Area) -> Result<Image, String> {
        let mut pixels = Vec::with_capacity(part.width() * part.height() * 4);
        self.rows(part, |row| pixels.extend_from_slice(row.as_flattened()))?;
        Ok(Image { width: part.width(), height: part.height(), pixels })
    }

    /// Several parts of the picture. A PNG file is only read once.
    pub fn parts(&mut self, parts: &[Area]) -> Result<Vec<Image>, String> {
        let Some(all) = parts.iter().copied().reduce(Area::with) else { return Ok(Vec::new()) };
        if self.is_texture {
            return parts.iter().map(|&part| self.part(part)).collect();
        }
        let empty = |part: &Area| Vec::with_capacity(part.width() * part.height() * 4);
        let mut pixels: Vec<_> = parts.iter().map(empty).collect();
        let mut y = all.1;
        self.rows(all, |row| {
            for (part, pixels) in parts.iter().zip(&mut pixels).filter(|(part, _)| (part.1..part.3).contains(&y)) {
                let columns = (part.0 - all.0) as usize..(part.2 - all.0) as usize;
                pixels.extend_from_slice(row[columns].as_flattened());
            }
            y += 1;
        })?;
        let image = |(part, pixels): (&Area, _)| Image { width: part.width(), height: part.height(), pixels };
        Ok(parts.iter().zip(pixels).map(image).collect())
    }
}

fn is_texture(data: &[u8]) -> bool {
    data.starts_with(b"DDS ")
}

/// Reads the size of a picture from the start of its file.
pub fn size(start: &[u8]) -> Result<(usize, usize), String> {
    if is_texture(start) { dds_size(start) } else { png_size(start) }
}

pub fn png_size(start: &[u8]) -> Result<(usize, usize), String> {
    let side = |at: usize| Some(u32::from_be_bytes(start.get(at..at + 4)?.try_into().ok()?) as usize);
    match (start.starts_with(b"\x89PNG\r\n\x1a\n"), side(16), side(20)) {
        (true, Some(width), Some(height)) => Ok((width, height)),
        _ => Err("not a PNG file".into()),
    }
}

fn dds_size(start: &[u8]) -> Result<(usize, usize), String> {
    if start.len() < DDS_HEADER || &start[84..88] != b"DXT5" {
        return Err("not a DXT5 texture".into());
    }
    let [height, width] = [12, 16].map(|at| crate::mpk::u32_at(start, at) as usize);
    Ok((width, height))
}

/// Whether the game can read a PNG file as it is: all of its own have eight bits per channel,
/// no palette and no interlacing.
pub fn is_plain_png(data: &[u8]) -> bool {
    matches!(data.get(24..29), Some([8, 0 | 2 | 6, 0, 0, 0]))
}

/// Says why a PNG file cannot be read to its end.
pub fn check_png(data: &[u8]) -> Result<(), String> {
    let mut source = Source::new(Cursor::new(data))?;
    source.rows(source.area(), |_| {})
}

/// Reads a whole picture, whatever its format.
pub fn decode(data: &[u8]) -> Result<Image, String> {
    let mut source = Source::new(Cursor::new(data))?;
    source.part(source.area())
}

const WRITTEN: &str = "rows of the right size are written to memory";

/// What a PNG file has to be good at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fast {
    ToWrite,
    /// For a large picture that is mostly empty, and that the game reads while it shows something else: it is there in
    /// a quarter of the time.
    ToRead,
}

fn start_png(out: &mut Vec<u8>, width: usize, height: usize, fast: Fast) -> png::Writer<&mut Vec<u8>> {
    let mut encoder = png::Encoder::new(out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    if fast == Fast::ToRead {
        encoder.set_deflate_compression(png::DeflateCompression::Level(6));
        encoder.set_filter(png::Filter::NoFilter);
    }
    encoder.write_header().expect(WRITTEN)
}

/// Writes a PNG file. `rows` gives each of its rows, from top to bottom, to the function that it receives.
pub fn encode_png<E>(
    (width, height): (usize, usize),
    fast: Fast,
    rows: impl FnOnce(&mut dyn FnMut(&[Pixel])) -> Result<(), E>,
) -> Result<Vec<u8>, E> {
    let mut parts = Vec::new();
    let mut writer = start_png(&mut parts, width, height, fast);
    let mut stream = writer.stream_writer_with_size(1 << 15).expect(WRITTEN);
    rows(&mut |row| stream.write_all(row.as_flattened()).expect(WRITTEN))?;
    stream.finish().expect(WRITTEN);
    writer.finish().expect(WRITTEN);

    // The fonts of the game have all their data in one chunk.
    let mut data = Vec::with_capacity(parts.len());
    let mut chunks = &parts[8..];
    while let Some(&length) = chunks.first_chunk() {
        let (chunk, rest) = chunks.split_at(u32::from_be_bytes(length) as usize + 12);
        if &chunk[4..8] == b"IDAT" {
            data.extend_from_slice(&chunk[8..chunk.len() - 4]);
        }
        chunks = rest;
    }
    drop(parts);
    let mut out = Vec::with_capacity(data.len() + 100);
    let mut writer = start_png(&mut out, width, height, fast);
    writer.write_chunk(png::chunk::IDAT, &data).expect(WRITTEN);
    writer.finish().expect(WRITTEN);
    Ok(out)
}

/// Writes a picture in a PNG file, with other parts in the place of its own.
pub fn encode_with<R: Read + Seek>(source: &mut Source<R>, parts: &[(Area, Image)]) -> Result<Vec<u8>, String> {
    let (area, mut line, mut y) = (source.area(), vec![[0; 4]; source.width], 0);
    encode_png((source.width, source.height), Fast::ToWrite, |put| {
        source.rows(area, |row| {
            line.copy_from_slice(row);
            for (part, image) in parts.iter().filter(|(part, _)| (part.1..part.3).contains(&y)) {
                line[part.0 as usize..part.2 as usize].copy_from_slice(image.row((y - part.1) as usize));
            }
            put(&line);
            y += 1;
        })
    })
}

/// Puts an image in a texture. The blocks that it does not change keep their exact bytes: what nobody touched loses
/// no quality.
pub fn put(texture: &mut [u8], image: &Image, (left, top): (usize, usize)) -> Result<(), String> {
    let (width, height) = dds_size(texture)?;
    let params = texpresso::Params { algorithm: texpresso::Algorithm::ClusterFit, ..Default::default() };
    let (right, bottom) = ((left + image.width).min(width), (top + image.height).min(height));
    let pixels = image.pixels.as_chunks::<4>().0;
    let blocks = texture[DDS_HEADER..].as_chunks_mut::<BLOCK>().0;
    for row in top / SIDE..bottom.div_ceil(SIDE) {
        for column in left / SIDE..right.div_ceil(SIDE) {
            let block = blocks.get_mut(row * width.div_ceil(SIDE) + column).ok_or("texture cut short")?;
            let official = texpresso::Format::Bc3.decompress_block(block).map(visible);
            let (mut wanted, mut mask) = (official, 0);
            for (index, pixel) in wanted.iter_mut().enumerate() {
                let (x, y) = (column * SIDE + index % SIDE, row * SIDE + index / SIDE);
                if x < width && y < height {
                    mask |= 1 << index;
                } else {
                    *pixel = [0; 4];
                }
                if (left..right).contains(&x) && (top..bottom).contains(&y) {
                    *pixel = visible(pixels[(y - top) * image.width + x - left]);
                }
            }
            let is_same = (0..wanted.len()).all(|index| mask >> index & 1 == 0 || wanted[index] == official[index]);
            if !is_same {
                texpresso::Format::Bc3.compress_block_masked(wanted, mask, params, block);
            }
        }
    }
    Ok(())
}

/// Fully transparent pixels have no visible color: editors change it when they save.
fn visible(pixel: Pixel) -> Pixel {
    if pixel[3] == 0 { [0; 4] } else { pixel }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::texture;

    fn image(width: usize, height: usize, pixel: impl Fn(usize, usize) -> Pixel) -> Image {
        let pixels = (0..width * height).flat_map(|index| pixel(index % width, index / width)).collect();
        Image { width, height, pixels }
    }

    #[test]
    fn png_survives_a_round_trip() {
        let picture = image(13, 7, |x, y| [x as u8 * 19, y as u8 * 30, 200, 255 - x as u8]);
        let png = picture.to_png();
        assert_eq!(png_size(&png[..24]), Ok((13, 7)));
        assert!(png_size(&png[1..]).is_err());
        assert_eq!(decode(&png).unwrap(), picture);
        assert!(decode(&png[..40]).is_err() && decode(&png[..png.len() / 2]).is_err());
        assert_eq!(decode(&picture.to_fast_png()).unwrap(), picture);
    }

    #[test]
    fn reads_every_kind_of_png() {
        let encode = |color: png::ColorType, depth: png::BitDepth, palette: Option<Vec<u8>>, data: &[u8]| {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 2, 2);
            encoder.set_color(color);
            encoder.set_depth(depth);
            palette.into_iter().for_each(|palette| encoder.set_palette(palette));
            encoder.write_header().unwrap().write_image_data(data).unwrap();
            decode(&out).unwrap().pixels
        };
        let gray = |values: [u8; 4]| values.map(|value| [value, value, value, 255]).concat();
        assert_eq!(encode(png::ColorType::Grayscale, png::BitDepth::Eight, None, &[1, 2, 3, 4]), gray([1, 2, 3, 4]));
        assert_eq!(encode(png::ColorType::Grayscale, png::BitDepth::One, None, &[0x40, 0x80]), gray([0, 255, 255, 0]));
        let sixteen: Vec<u8> = [9, 8, 7, 6].iter().flat_map(|&value| [value, 200]).collect();
        assert_eq!(encode(png::ColorType::Grayscale, png::BitDepth::Sixteen, None, &sixteen), gray([9, 8, 7, 6]));
        let indexed =
            encode(png::ColorType::Indexed, png::BitDepth::Eight, Some(vec![1, 2, 3, 4, 5, 6]), &[1, 0, 0, 1]);
        assert_eq!(indexed, [[4, 5, 6, 255], [1, 2, 3, 255], [1, 2, 3, 255], [4, 5, 6, 255]].concat());
    }

    #[test]
    fn reads_only_a_part_of_a_picture() {
        let picture = image(23, 14, |x, y| [x as u8 * 11, y as u8 * 18, (x * y) as u8, 255]);
        for data in [picture.to_png(), texture(&picture)] {
            let whole = decode(&data).unwrap();
            for part in [Area(0, 0, 23, 14), Area(3, 2, 4, 3), Area(5, 6, 22, 13), Area(19, 11, 23, 14)] {
                let read = Source::new(Cursor::new(&data)).unwrap().part(part).unwrap();
                assert_eq!(read, whole.part(part), "{part:?}");
            }
            let parts = [Area(5, 6, 22, 13), Area(3, 2, 6, 7), Area(0, 9, 23, 10)];
            let read = Source::new(Cursor::new(&data)).unwrap().parts(&parts).unwrap();
            assert_eq!(read, parts.map(|part| whole.part(part)));
        }
    }

    #[test]
    fn only_the_changed_blocks_are_compressed_again() {
        let official = texture(&image(16, 10, |x, y| [x as u8 * 15, y as u8 * 20, 90, 255]));
        let whole = decode(&official).unwrap();
        let mut same = official.clone();
        put(&mut same, &whole, (0, 0)).unwrap();
        assert!(same == official);

        let mut edited = whole.clone();
        edited.pixels[(5 * 16 + 9) * 4..][..4].copy_from_slice(&[255, 255, 255, 255]);
        let different = |changed: &[u8]| -> Vec<usize> {
            let blocks = |data: &[u8]| data[DDS_HEADER..].as_chunks::<BLOCK>().0.to_vec();
            let (before, after) = (blocks(&official), blocks(changed));
            (0..before.len()).filter(|&number| before[number] != after[number]).collect()
        };
        let mut changed = official.clone();
        put(&mut changed, &edited, (0, 0)).unwrap();
        assert_eq!(different(&changed), [6]);
        // The same with only the part that changed.
        let mut part = official.clone();
        put(&mut part, &edited.part(Area(7, 3, 11, 9)), (7, 3)).unwrap();
        assert!(part == changed);
    }

    #[test]
    fn refuses_other_textures() {
        assert!(decode(b"DDS ").is_err());
        let mut data = texture(&image(8, 8, |_, _| [1, 2, 3, 4]));
        assert!(decode(&data[..data.len() - 1]).is_err());
        data[84..88].copy_from_slice(b"DXT1");
        assert!(decode(&data).is_err());
    }
}
