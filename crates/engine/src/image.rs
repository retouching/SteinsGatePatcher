//! Images in memory, and areas of images.

use std::convert::Infallible;

use crate::format::{self, Fast, encode_png};

/// Red, green, blue and opacity.
pub type Pixel = [u8; 4];

/// A rectangle: left, top, right and bottom. The last two are outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub struct Area(pub i32, pub i32, pub i32, pub i32);

impl Area {
    pub const fn sized(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self(left, top, left + width, top + height)
    }

    pub fn grown(self, by: i32) -> Self {
        Self(self.0 - by, self.1 - by, self.2 + by, self.3 + by)
    }

    pub fn moved(self, right: i32, down: i32) -> Self {
        Self(self.0 + right, self.1 + down, self.2 + right, self.3 + down)
    }

    pub fn shared(self, other: Self) -> Self {
        let (left, top) = (self.0.max(other.0), self.1.max(other.1));
        Self(left, top, self.2.min(other.2).max(left), self.3.min(other.3).max(top))
    }

    /// The smallest one that has both.
    pub fn with(self, other: Self) -> Self {
        Self(self.0.min(other.0), self.1.min(other.1), self.2.max(other.2), self.3.max(other.3))
    }

    pub fn width(self) -> usize {
        (self.2 - self.0).max(0) as usize
    }

    pub fn height(self) -> usize {
        (self.3 - self.1).max(0) as usize
    }

    pub fn is_empty(self) -> bool {
        self.0 >= self.2 || self.1 >= self.3
    }

    /// Whether another one is entirely in it.
    pub fn holds(self, other: Self) -> bool {
        self.shared(other) == other
    }
}

impl From<Area> for [i32; 4] {
    fn from(area: Area) -> Self {
        [area.0, area.1, area.2, area.3]
    }
}

/// An image in RGBA, eight bits per channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn filled(width: usize, height: usize, color: Pixel) -> Self {
        Self { width, height, pixels: color.repeat(width * height) }
    }

    /// Reads a PNG file, or a texture of the game.
    pub fn decode(data: &[u8]) -> Result<Self, String> {
        format::decode(data)
    }

    pub fn to_png(&self) -> Vec<u8> {
        self.encode(Fast::ToWrite)
    }

    /// A PNG file for what the game loads while a video plays.
    pub fn to_fast_png(&self) -> Vec<u8> {
        self.encode(Fast::ToRead)
    }

    fn encode(&self, fast: Fast) -> Vec<u8> {
        let rows = |put: &mut dyn FnMut(&[Pixel])| {
            (0..self.height).for_each(|y| put(self.row(y)));
            Ok::<_, Infallible>(())
        };
        let Ok(png) = encode_png((self.width, self.height), fast, rows);
        png
    }

    pub fn area(&self) -> Area {
        Area(0, 0, self.width as i32, self.height as i32)
    }

    pub fn row(&self, y: usize) -> &[Pixel] {
        &self.pixels.as_chunks().0[y * self.width..][..self.width]
    }

    /// A part of the image, which must be inside it.
    pub fn part(&self, part: Area) -> Self {
        let columns = part.0 as usize..part.2 as usize;
        let rows = (part.1..part.3).flat_map(|y| self.row(y as usize)[columns.clone()].as_flattened());
        Self { width: part.width(), height: part.height(), pixels: rows.copied().collect() }
    }

    /// Lays another image over this one. What is outside is left out.
    pub fn lay(&mut self, other: &Self, left: i32, top: i32) {
        let part = other.area().shared(self.area().moved(-left, -top));
        if part.is_empty() {
            return;
        }
        for y in part.1..part.3 {
            let source = &other.row(y as usize)[part.0 as usize..part.2 as usize];
            let start = (y + top) as usize * self.width + (part.0 + left) as usize;
            for (under, &over) in self.pixels.as_chunks_mut().0[start..].iter_mut().zip(source) {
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
        for (y, above, below, down) in mix(top, height, other.height, self.height) {
            let (above, below) = (other.row(above), other.row(below));
            let target = &mut self.pixels.as_chunks_mut().0[y * self.width..][..self.width];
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
pub fn blend(under: &mut Pixel, over: Pixel) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, pixel: impl Fn(usize, usize) -> Pixel) -> Image {
        let pixels = (0..width * height).flat_map(|index| pixel(index % width, index / width)).collect();
        Image { width, height, pixels }
    }

    #[test]
    fn lays_images_over_others() {
        let under = Image::filled(4, 3, [100, 0, 0, 255]);
        let over = image(2, 2, |x, _| [0, 200, 0, if x == 0 { 255 } else { 128 }]);
        let mut out = under.clone();
        out.lay(&over, 3, -1);
        assert_eq!((out.row(0)[3], out.row(1)[3]), ([0, 200, 0, 255], [100, 0, 0, 255]));
        out.lay(&over, -1, 0);
        assert_eq!(out.row(0)[0], [50, 100, 0, 255]);
        out.lay(&over, 40, 40);
        assert_eq!(out.part(Area(1, 0, 3, 3)), under.part(Area(1, 0, 3, 3)));

        // Over nothing, a pixel keeps its color.
        let mut empty = Image::filled(2, 1, [9, 9, 9, 0]);
        empty.lay(&over, 0, 0);
        assert_eq!(empty.row(0)[1], [0, 200, 0, 128]);
        empty.lay(&over, 0, 0);
        assert_eq!(empty.row(0)[1], [0, 200, 0, 192]);
    }

    #[test]
    fn stretches_images() {
        let picture = image(2, 1, |x, _| [x as u8 * 200, 0, 0, 255]);
        let mut out = Image::filled(8, 4, [0, 0, 0, 0]);
        out.lay_stretched(&picture, [2.0, 1.0, 4.0, 2.0]);
        let reds: Vec<_> = out.row(1).iter().map(|pixel| (pixel[0], pixel[3])).collect();
        assert_eq!(reds, [(0, 0), (0, 0), (0, 255), (50, 255), (150, 255), (200, 255), (0, 0), (0, 0)]);
        assert!(out.row(0).as_flattened().iter().all(|&byte| byte == 0));

        // The same picture, as it is.
        let picture = image(5, 4, |x, y| [x as u8 * 9, y as u8 * 9, 1, 255 - x as u8]);
        let mut out = Image::filled(5, 4, [0; 4]);
        out.lay_stretched(&picture, [0.0, 0.0, 5.0, 4.0]);
        assert_eq!(out, picture);
        // Mostly outside.
        out.lay_stretched(&picture, [-50.0, -40.0, 100.0, 80.0]);
        out.lay_stretched(&picture, [50.0, 40.0, 10.0, 10.0]);
    }
}
