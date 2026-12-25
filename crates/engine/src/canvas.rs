//! A drawing at the size that it is shown. What goes on it is given at its real size, one row after the other, and
//! reduced on the way: a whole screen of the game never has to be in memory.

use std::collections::VecDeque;
use std::ops::Range;

use crate::image::{Area, Image, Pixel};

/// The drawing. Its pixels are premultiplied: their colors already count as much as they are opaque.
pub struct Canvas {
    width: usize,
    height: usize,
    /// Pixels of the drawing for each real one, across and down.
    scale: (f64, f64),
    pixels: Vec<Pixel>,
}

/// Where a part of a picture goes on a drawing, and how large the drawing is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    from: Area,
    /// Left, top, width and height, in pixels of the drawing.
    to: [f64; 4],
    limits: (usize, usize),
}

/// A picture reduced to the size of the drawing, where it goes.
#[derive(Clone)]
pub struct Stamp {
    left: usize,
    top: usize,
    width: usize,
    /// Premultiplied, like those of the drawing.
    pixels: Vec<Pixel>,
    /// How much of each column and of each row is covered. The sides of a picture can cut a pixel.
    cover: (Vec<f32>, Vec<f32>),
}

/// How the pixels along a side of a picture go in those of the drawing.
struct Side {
    /// First pixel of the drawing that is covered.
    start: usize,
    /// For each pixel of the drawing from there, the first of the picture that goes in it.
    firsts: Vec<usize>,
    /// The share of each one, `count` for each pixel of the drawing.
    weights: Vec<f32>,
    count: usize,
}

/// Makes a stamp from the rows of a picture.
pub struct Reducer {
    columns: Side,
    rows: Side,
    /// Rows received.
    received: usize,
    /// The rows of the stamp that are not complete, before their columns are put together.
    open: VecDeque<Vec<[f32; 4]>>,
    free: Vec<Vec<[f32; 4]>>,
    done: usize,
    pixels: Vec<Pixel>,
}

impl Canvas {
    /// A drawing of something that has a real size, as large as it can be in some room without going beyond that size.
    pub fn new(size: (usize, usize), room: (usize, usize)) -> Self {
        let scale = (room.0 as f64 / size.0 as f64).min(room.1 as f64 / size.1 as f64).min(1.0);
        let [width, height] = [size.0, size.1].map(|side| ((side as f64 * scale).round() as usize).max(1));
        let scale = (width as f64 / size.0 as f64, height as f64 / size.1 as f64);
        Self { width, height, scale, pixels: vec![[0; 4]; width * height] }
    }

    /// The place of a part of a picture: `[left, top, width, height]`, in real pixels.
    pub fn fit(&self, from: Area, [left, top, width, height]: [f32; 4]) -> Fit {
        let [left, width] = [left, width].map(|side| f64::from(side) * self.scale.0);
        let [top, height] = [top, height].map(|side| f64::from(side) * self.scale.1);
        Fit { from, to: [left, top, width, height], limits: (self.width, self.height) }
    }

    /// The place of an area that keeps its size.
    pub fn fit_at(&self, from: Area, (left, top): (i32, i32)) -> Fit {
        self.fit(from, [left as f32, top as f32, from.width() as f32, from.height() as f32])
    }

    pub fn lay(&mut self, stamp: &Stamp) {
        for (y, row) in stamp.rows() {
            let under = &mut self.pixels[y * self.width + stamp.left..][..stamp.width];
            under.iter_mut().zip(row).for_each(|(under, &over)| lay(under, over));
        }
    }

    pub fn fill(&mut self, [r, g, b, a]: Pixel, area: Area) {
        let Some((columns, rows)) = self.fit_at(area, (area.0, area.1)).sides() else { return };
        let alpha = f32::from(a) / 255.0;
        let color = [f32::from(r) * alpha, f32::from(g) * alpha, f32::from(b) * alpha, f32::from(a)];
        let shade = |cover: f32| color.map(|channel| (channel * cover + 0.5) as u8);
        let (across, full) = (columns.cover(), shade(1.0));
        for (y, down) in (rows.start..).zip(rows.cover()) {
            let under = &mut self.pixels[y * self.width + columns.start..][..across.len()];
            for (under, across) in under.iter_mut().zip(&across) {
                let cover = across * down;
                lay(under, if cover == 1.0 { full } else { shade(cover) });
            }
        }
    }

    /// Covers everything with squares of two colors, whose side is in real pixels.
    pub fn checker(&mut self, colors: [Pixel; 2], side: usize) {
        let square = |at: usize, scale: f64| ((at as f64 + 0.5) / scale) as usize / side;
        for (y, row) in self.pixels.chunks_exact_mut(self.width).enumerate() {
            let first = square(y, self.scale.1);
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel = colors[(first + square(x, self.scale.0)) % 2];
            }
        }
    }

    pub fn finish(mut self) -> Image {
        for pixel in self.pixels.iter_mut().filter(|pixel| !matches!(pixel[3], 0 | 255)) {
            let alpha = u16::from(pixel[3]);
            for color in &mut pixel[..3] {
                *color = ((u16::from(*color) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
        Image { width: self.width, height: self.height, pixels: self.pixels.into_flattened() }
    }
}

/// Puts a premultiplied pixel over another.
fn lay(under: &mut Pixel, over: Pixel) {
    match over[3] {
        0 => {}
        255 => *under = over,
        alpha => {
            let left = 255 - u16::from(alpha);
            for (under, over) in under.iter_mut().zip(over) {
                *under = over.saturating_add(((u16::from(*under) * left + 127) / 255) as u8);
            }
        }
    }
}

impl Fit {
    /// The place of a part of the same picture.
    pub fn of(&self, part: Area) -> Self {
        let across = self.to[2] / self.from.width() as f64;
        let down = self.to[3] / self.from.height() as f64;
        let left = self.to[0] + f64::from(part.0 - self.from.0) * across;
        let top = self.to[1] + f64::from(part.1 - self.from.1) * down;
        Self { from: part, to: [left, top, part.width() as f64 * across, part.height() as f64 * down], ..*self }
    }

    fn sides(&self) -> Option<(Side, Side)> {
        let [left, top, width, height] = self.to;
        let columns = Side::new(self.from.width(), left, width, self.limits.0)?;
        Some((columns, Side::new(self.from.height(), top, height, self.limits.1)?))
    }

    /// What reduces the picture, and the part of it that is needed. Nothing if it is outside of the drawing.
    pub fn reducer(&self) -> Option<(Reducer, Area)> {
        let (mut columns, mut rows) = self.sides()?;
        let (across, down) = (columns.cut(), rows.cut());
        let part = Area(across.start as i32, down.start as i32, across.end as i32, down.end as i32);
        let pixels = Vec::with_capacity(columns.firsts.len() * rows.firsts.len());
        let reducer = Reducer { columns, rows, received: 0, open: VecDeque::new(), free: Vec::new(), done: 0, pixels };
        Some((reducer, part.moved(self.from.0, self.from.1)))
    }

    /// A transparent stamp, to add others to it.
    pub fn blank(&self) -> Option<Stamp> {
        let (columns, rows) = self.sides()?;
        let (width, height) = (columns.firsts.len(), rows.firsts.len());
        let cover = (columns.cover(), rows.cover());
        Some(Stamp { left: columns.start, top: rows.start, width, pixels: vec![[0; 4]; width * height], cover })
    }
}

impl Side {
    /// `length` pixels of a picture go from `start` to `start + room` on a side of the drawing that has `limit` pixels.
    fn new(length: usize, start: f64, room: f64, limit: usize) -> Option<Self> {
        /// What the calculations can be wrong by.
        const NOTHING: f64 = 1e-6;
        if length == 0 || room.is_nan() || room <= 0.0 {
            return None;
        }
        // Pixels of the picture for each one of the drawing.
        let step = length as f64 / room;
        let is_reduced = step >= 1.0 - NOTHING;
        let (first, last) = if is_reduced {
            ((start + NOTHING).floor(), (start + room - NOTHING).ceil())
        } else {
            (start.round(), (start + room).round())
        };
        let shown = first.max(0.0) as usize..(last.max(0.0) as usize).min(limit);
        if shown.is_empty() {
            return None;
        }
        // What is around a pixel of the drawing, in the picture.
        let around = |pixel: usize| {
            let at = (pixel as f64 - start) * step;
            (at.max(0.0), (at + step).min(length as f64))
        };
        let begin = |from: f64| (from + NOTHING) as usize;
        let count = if is_reduced {
            let of = |pixel| {
                let (from, to) = around(pixel);
                (to - NOTHING).ceil() as usize - begin(from).min(length - 1)
            };
            shown.clone().map(of).max().unwrap_or(1).max(1)
        } else {
            length.min(2)
        };
        let mut side = Self {
            start: shown.start,
            firsts: Vec::with_capacity(shown.len()),
            weights: vec![0.0; shown.len() * count],
            count,
        };
        for (number, pixel) in shown.enumerate() {
            let weights = &mut side.weights[number * count..][..count];
            if is_reduced {
                let (from, to) = around(pixel);
                let first = begin(from).min(length - count);
                for (at, weight) in (first..).zip(weights) {
                    *weight = (((at + 1) as f64).min(to) - (at as f64).max(from)).max(0.0) as f32 / step as f32;
                }
                side.firsts.push(first);
            } else {
                // Between two pixels of the picture.
                let at = (pixel as f64 + 0.5 - start) * step - 0.5;
                let near = |at: f64| at.clamp(0.0, (length - 1) as f64) as usize;
                let (before, after) = (near(at.floor()), near(at.floor() + 1.0));
                let first = before.min(length - count);
                weights[before - first] += 1.0 - (at - at.floor()) as f32;
                weights[after - first] += (at - at.floor()) as f32;
                side.firsts.push(first);
            }
        }
        Some(side)
    }

    /// Counts from the first pixel that is needed, and says which ones are.
    fn cut(&mut self) -> Range<usize> {
        let (first, last) = (self.firsts[0], self.firsts[self.firsts.len() - 1]);
        self.firsts.iter_mut().for_each(|at| *at -= first);
        first..last + self.count
    }

    /// How much of each pixel of the drawing is covered.
    fn cover(&self) -> Vec<f32> {
        /// What the sums can be wrong by.
        const NOTHING: f32 = 1e-4;
        let whole = |sum: f32| if sum > 1.0 - NOTHING { 1.0 } else { sum };
        self.weights.chunks_exact(self.count).map(|weights| whole(weights.iter().sum())).collect()
    }
}

impl Reducer {
    /// Adds the next row of the part that is needed.
    pub fn push(&mut self, row: &[Pixel]) {
        let Self { columns, rows, received, open, free, done, pixels } = self;
        while rows.firsts.get(*done + open.len()).is_some_and(|first| first <= received) {
            let mut sums = free.pop().unwrap_or_default();
            sums.clear();
            sums.resize(row.len(), [0.0; 4]);
            open.push_back(sums);
        }
        for (number, sums) in (*done..).zip(open.iter_mut()) {
            add(sums, row, rows.weights[number * rows.count + *received - rows.firsts[number]]);
        }
        *received += 1;
        while let Some(sums) = open.pop_front_if(|_| rows.firsts[*done] + rows.count == *received) {
            let across = columns.firsts.iter().zip(columns.weights.chunks_exact(columns.count));
            pixels.extend(across.map(|(&first, weights)| {
                let mut sum = [0f32; 4];
                for (pixel, &weight) in sums[first..].iter().zip(weights) {
                    (0..4).for_each(|channel| sum[channel] += pixel[channel] * weight);
                }
                [sum[0] / 255.0, sum[1] / 255.0, sum[2] / 255.0, sum[3]].map(|value| (value + 0.5) as u8)
            }));
            free.push(sums);
            *done += 1;
        }
    }

    pub fn finish(mut self) -> Stamp {
        let (width, height) = (self.columns.firsts.len(), self.rows.firsts.len());
        // The rows that never came are transparent.
        self.pixels.resize(width * height, [0; 4]);
        let cover = (self.columns.cover(), self.rows.cover());
        Stamp { left: self.columns.start, top: self.rows.start, width, pixels: self.pixels, cover }
    }
}

/// Adds a row of pixels to the sums of a row of the drawing. Transparent pixels have no color to give.
fn add(sums: &mut [[f32; 4]], row: &[Pixel], weight: f32) {
    if weight == 0.0 {
        return;
    }
    for (sum, &[r, g, b, a]) in sums.iter_mut().zip(row) {
        let alpha = f32::from(a) * weight;
        let color = [f32::from(r) * alpha, f32::from(g) * alpha, f32::from(b) * alpha, alpha];
        (0..4).for_each(|channel| sum[channel] += color[channel]);
    }
}

impl Stamp {
    /// Bytes that it takes.
    pub fn weight(&self) -> usize {
        self.pixels.len() * size_of::<Pixel>()
    }

    /// Its rows, and their place in the drawing.
    fn rows(&self) -> impl Iterator<Item = (usize, &[Pixel])> {
        (self.top..).zip(self.pixels.chunks_exact(self.width))
    }

    /// Changes the pixels where another stamp also is, knowing how much the other one covers them.
    fn merge(&mut self, other: &Self, change: impl Fn(&mut Pixel, Pixel, f32)) {
        let columns = self.left.max(other.left)..(self.left + self.width).min(other.left + other.width);
        let bottom = self.top + self.pixels.len() / self.width;
        for (y, row) in other.rows().filter(|(y, _)| (self.top..bottom).contains(y)) {
            for x in columns.clone() {
                let under = &mut self.pixels[(y - self.top) * self.width + x - self.left];
                let at = x - other.left;
                change(under, row[at], other.cover.0[at] * other.cover.1[y - other.top]);
            }
        }
    }

    /// Adds a stamp that shares no real pixel with this one.
    pub fn add(&mut self, other: &Self) {
        self.merge(other, |sum, pixel, _| {
            sum.iter_mut().zip(pixel).for_each(|(sum, value)| *sum = sum.saturating_add(value));
        });
    }

    /// Puts a stamp in the place of what is there, even where it is transparent.
    pub fn replace(&mut self, other: &Self) {
        self.merge(other, |under, over, cover| {
            for (under, over) in under.iter_mut().zip(over) {
                *under = over.saturating_add((f32::from(*under) * (1.0 - cover) + 0.5) as u8);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reduces a part of an image and lays it on a drawing.
    fn lay(canvas: &mut Canvas, picture: &Image, fit: Fit) {
        canvas.lay(&stamp(picture, fit).unwrap());
    }

    fn stamp(picture: &Image, fit: Fit) -> Option<Stamp> {
        let (mut reducer, part) = fit.reducer()?;
        let part = picture.part(part);
        (0..part.height).for_each(|y| reducer.push(part.row(y)));
        Some(reducer.finish())
    }

    fn picture(width: usize, height: usize, pixel: impl Fn(usize, usize) -> Pixel) -> Image {
        let pixels = (0..width * height).flat_map(|index| pixel(index % width, index / width)).collect();
        Image { width, height, pixels }
    }

    #[test]
    fn a_drawing_with_enough_room_keeps_its_real_size() {
        let under = picture(5, 4, |x, y| [x as u8 * 50, y as u8 * 60, 7, 255]);
        let mut canvas = Canvas::new((5, 4), (100, 100));
        lay(&mut canvas, &under, Fit { from: under.area(), to: [0.0, 0.0, 5.0, 4.0], limits: (5, 4) });
        let over = picture(2, 2, |x, _| [0, 200, 0, if x == 0 { 255 } else { 128 }]);
        let fit = canvas.fit_at(over.area(), (3, -1));
        lay(&mut canvas, &over, fit);
        let drawn = canvas.finish();
        assert_eq!((drawn.width, drawn.height), (5, 4));
        assert_eq!(drawn.row(1), under.row(1));
        assert_eq!(drawn.row(0)[..4], [under.row(0)[0], under.row(0)[1], under.row(0)[2], [0, 200, 0, 255]]);
        assert_eq!(drawn.row(0)[4], [100, 100, 3, 255]);

        // What is outside is not even read.
        let canvas = Canvas::new((5, 4), (100, 100));
        for corner in [(40, 0), (0, 40), (-2, 0), (0, -2)] {
            assert!(canvas.fit_at(over.area(), corner).reducer().is_none(), "{corner:?}");
        }
        let (_, part) = canvas.fit_at(Area(10, 10, 90, 90), (-7, -8)).reducer().unwrap();
        assert_eq!(part, Area(17, 18, 22, 22));
    }

    #[test]
    fn each_pixel_is_the_mean_of_those_it_covers() {
        // Black and white columns, then a transparent half whose color must not show.
        let columns = picture(6, 6, |x, _| if x % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] });
        let mut canvas = Canvas::new((6, 6), (3, 3));
        let fit = canvas.fit_at(columns.area(), (0, 0));
        lay(&mut canvas, &columns, fit);
        assert!(canvas.finish().pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [128, 128, 128, 255]));

        let half = picture(6, 6, |x, _| if x % 2 == 0 { [90, 30, 0, 255] } else { [255, 255, 255, 0] });
        let mut canvas = Canvas::new((6, 6), (3, 3));
        lay(&mut canvas, &half, fit);
        assert!(canvas.finish().pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [90, 30, 0, 128]));

        // Sizes that do not fall on whole pixels keep the light of the picture.
        let plain = Image::filled(700, 301, [40, 80, 120, 255]);
        let mut canvas = Canvas::new((700, 301), (97, 1000));
        let fit = canvas.fit_at(plain.area(), (0, 0));
        lay(&mut canvas, &plain, fit);
        let drawn = canvas.finish();
        assert_eq!((drawn.width, drawn.height), (97, 42));
        assert!(drawn.pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [40, 80, 120, 255]));
    }

    #[test]
    fn a_picture_can_get_larger() {
        let two = picture(2, 1, |x, _| [x as u8 * 200, 0, 0, 255]);
        let mut canvas = Canvas::new((8, 4), (8, 4));
        let fit = canvas.fit(two.area(), [2.0, 1.0, 4.0, 2.0]);
        lay(&mut canvas, &two, fit);
        let drawn = canvas.finish();
        let reds: Vec<_> = drawn.row(1).iter().map(|pixel| (pixel[0], pixel[3])).collect();
        assert_eq!(reds, [(0, 0), (0, 0), (0, 255), (50, 255), (150, 255), (200, 255), (0, 0), (0, 0)]);
        assert!(drawn.row(0).iter().chain(drawn.row(3)).all(|pixel| pixel[3] == 0));
    }

    #[test]
    fn fills_what_an_area_covers() {
        let mut canvas = Canvas::new((40, 40), (10, 10));
        canvas.fill([0, 0, 0, 255], Area(0, 0, 40, 40));
        canvas.fill([200, 100, 0, 255], Area(4, 8, 14, 20));
        let drawn = canvas.finish();
        assert_eq!(drawn.row(1)[2], [0, 0, 0, 255]);
        assert_eq!(drawn.row(2)[..5].iter().map(|pixel| pixel[0]).collect::<Vec<_>>(), [0, 200, 200, 100, 0]);
        assert_eq!(drawn.row(5)[1], [0, 0, 0, 255]);
    }

    #[test]
    fn a_part_takes_the_place_of_another() {
        let under = Image::filled(40, 40, [200, 0, 0, 255]);
        let whole = Canvas::new((40, 40), (10, 10)).fit_at(under.area(), (0, 0));
        let mut stamp = stamp(&under, whole).unwrap();
        // The new part is transparent on its left, and starts in the middle of a pixel.
        let part = Area(6, 4, 14, 12);
        let over = picture(8, 8, |x, _| if x < 2 { [0; 4] } else { [0, 100, 0, 255] });
        let fit = whole.of(part);
        let (mut reducer, needed) = fit.reducer().unwrap();
        assert_eq!(needed, part);
        (0..8).for_each(|y| reducer.push(over.row(y)));
        stamp.replace(&reducer.finish());
        let mut canvas = Canvas::new((40, 40), (10, 10));
        canvas.lay(&stamp);
        let drawn = canvas.finish();
        assert_eq!(
            drawn.row(1)[..5],
            [[200, 0, 0, 255], [199, 0, 0, 128], [0, 100, 0, 255], [100, 50, 0, 255], [200, 0, 0, 255]]
        );
    }
}
