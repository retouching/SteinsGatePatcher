//! What is put above the pictures of a video, in the colors that they have in the file.

use super::super::picture::Layout;
use super::Square;
use crate::image::Image;

/// A drawing above a picture, cut in macroblocks.
pub struct Ink {
    /// The number of the drawing of each macroblock, from 1. 0 without any.
    of: Vec<u32>,
    drawings: Vec<Drawing>,
}

pub struct Drawing {
    /// How opaque each pixel is, and the light that it brings, multiplied by its opacity.
    alpha: [u8; 1024],
    light: [u16; 1024],
    /// The same thing for each square of four pixels: the opacity, then V and U.
    colors: [[u32; 3]; 256],
}

impl Ink {
    /// Takes an image whose left and top are at a place of the picture. Nothing if it is transparent.
    pub fn new(layout: &Layout, image: &Image, (left, top): (usize, usize)) -> Option<Self> {
        let mut ink = Self { of: vec![0; layout.mb_cols * layout.mb_rows], drawings: Vec::new() };
        for y in 0..image.area().height() {
            for (x, &[red, green, blue, alpha]) in image.row(y).iter().enumerate().filter(|(_, pixel)| pixel[3] > 0) {
                let (x, y) = (left + x, top + y);
                let number = &mut ink.of[y / 32 * layout.mb_cols + x / 32];
                if *number == 0 {
                    ink.drawings.push(Drawing { alpha: [0; 1024], light: [0; 1024], colors: [[0; 3]; 256] });
                    *number = ink.drawings.len() as u32;
                }
                let drawing = &mut ink.drawings[*number as usize - 1];
                // The rules of `pixels`, the other way round.
                let [red, green, blue, opacity] = [red, green, blue, alpha].map(f32::from);
                let light = 0.299 * red + 0.587 * green + 0.114 * blue;
                let color = |value: f32, most: f32| {
                    (((value - light) / most + 128.0).clamp(0.0, 255.0) * opacity).round() as u32
                };
                let at = y % 32 * 32 + x % 32;
                drawing.alpha[at] = alpha;
                drawing.light[at] = (light * opacity).round() as u16;
                let four = &mut drawing.colors[y % 32 / 2 * 16 + x % 32 / 2];
                let more = [alpha.into(), color(red, 1.402), color(blue, 1.772)];
                four.iter_mut().zip(more).for_each(|(sum, more)| *sum += more);
            }
        }
        (!ink.drawings.is_empty()).then_some(ink)
    }

    /// What is above a macroblock.
    pub fn drawing(&self, mb: usize) -> Option<&Drawing> {
        self.drawings.get((self.of[mb] as usize).checked_sub(1)?)
    }

    pub fn is_in(&self, mbs: std::ops::Range<usize>) -> bool {
        self.of[mbs].iter().any(|&number| number > 0)
    }
}

impl Drawing {
    /// Covers the pixels of a macroblock. A video that lets something show behind it has its colors over black already,
    /// and any color where it is transparent.
    pub fn cover(&self, square: &mut Square, has_alpha: bool) {
        let [light, v, u, opacity] = square;
        if has_alpha {
            let is_clear = |x: usize, y: usize| opacity[32 * y + x] == 0;
            light.iter_mut().zip(&*opacity).filter(|(_, opacity)| **opacity == 0).for_each(|(light, _)| *light = 0);
            for at in 0..256 {
                let (x, y) = (at % 16 * 2, at / 16 * 2);
                if [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].into_iter().all(|(x, y)| is_clear(x, y)) {
                    (v[at], u[at]) = (128, 128);
                }
            }
            for (opacity, &alpha) in opacity.iter_mut().zip(&self.alpha) {
                *opacity = (255 - (255 - u32::from(*opacity)) * (255 - u32::from(alpha)) / 255) as u8;
            }
        }
        for ((pixel, &alpha), &more) in light.iter_mut().zip(&self.alpha).zip(&self.light) {
            *pixel = ((u32::from(*pixel) * (255 - u32::from(alpha)) + u32::from(more) + 127) / 255) as u8;
        }
        for (color, plane) in [(v, 1), (u, 2)] {
            for (pixel, four) in color.iter_mut().zip(&self.colors) {
                *pixel = ((u32::from(*pixel) * (1020 - four[0]) + four[plane] + 510) / 1020).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bink::Setup;

    fn drawn(square: &mut Square, pixel: [u8; 4], has_alpha: bool) {
        let layout = Layout::new(&Setup { width: 32, height: 32, flags: 0, alpha: has_alpha });
        let ink = Ink::new(&layout, &Image::filled(32, 32, pixel), (0, 0)).unwrap();
        ink.drawing(0).unwrap().cover(square, has_alpha);
    }

    #[test]
    fn covers_the_pixels() {
        let mut square = [[100; 1024]; 4];
        drawn(&mut square, [255, 255, 255, 255], false);
        assert_eq!([square[0][0], square[1][0], square[2][0], square[3][0]], [255, 128, 128, 100]);
        let mut square = [[100; 1024]; 4];
        drawn(&mut square, [255, 0, 0, 128], false);
        // Half of what was there, and half of red.
        assert_eq!([square[0][5], square[1][5], square[2][5]], [88, 178, 92]);
    }

    /// Its colors are over black already, and those of a pixel that does not show can be anything.
    #[test]
    fn covers_a_video_that_is_transparent() {
        let mut square = [[200; 1024], [90; 1024], [160; 1024], [0; 1024]];
        drawn(&mut square, [255, 255, 255, 128], true);
        assert_eq!([square[0][0], square[1][0], square[2][0], square[3][0]], [128, 128, 128, 128]);
        let mut square = [[50; 1024], [128; 1024], [128; 1024], [128; 1024]];
        drawn(&mut square, [0, 0, 0, 128], true);
        assert_eq!([square[0][0], square[3][0]], [25, 192]);
    }

    #[test]
    fn nothing_is_above_most_macroblocks() {
        let layout = Layout::new(&Setup { width: 96, height: 64, flags: 0, alpha: false });
        assert!(Ink::new(&layout, &Image::filled(8, 8, [0; 4]), (0, 0)).is_none());
        let ink = Ink::new(&layout, &Image::filled(4, 4, [255; 4]), (62, 10)).unwrap();
        let has_some: Vec<_> = (0..6).map(|mb| ink.drawing(mb).is_some()).collect();
        assert_eq!(has_some, [false, true, true, false, false, false]);
        assert!(ink.is_in(2..4) && !ink.is_in(3..6));
    }
}
