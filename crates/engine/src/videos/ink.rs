//! How much of each pixel some shapes cover, and the pixels themselves.

use super::line::Color;
use crate::image::{Area, Image, Pixel, blend};

type Point = [f64; 2];

/// The part of each pixel that is covered, from 0 to 1.
pub struct Mask {
    area: Area,
    values: Vec<f32>,
}

impl Mask {
    /// What is inside of some outlines, in an area.
    pub fn inside<'c>(contours: impl IntoIterator<Item = &'c [Point]>, area: Area) -> Self {
        let (width, height) = (area.width(), area.height());
        // What each side adds to the pixels on its right. Two more columns get what is after the end of a row.
        let stride = width + 2;
        let mut sides = vec![0f32; stride * height];
        for contour in contours {
            let next = contour.iter().skip(1).chain(contour.first());
            for (from, to) in contour.iter().zip(next) {
                let place = |point: &Point| [point[0] - f64::from(area.0), point[1] - f64::from(area.1)];
                add_side(&mut sides, stride, height, place(from), place(to));
            }
        }
        let mut values = Vec::with_capacity(width * height);
        for row in sides.chunks_exact(stride) {
            let mut sum = 0.0;
            values.extend(row[..width].iter().map(|side| {
                sum += side;
                f32::min(f32::abs(sum), 1.0)
            }));
        }
        Self { area, values }
    }

    pub fn empty(area: Area) -> Self {
        Self { area, values: vec![0.0; area.width() * area.height()] }
    }

    /// Adds what is near a line. Where it was already covered, it stays as it is.
    pub fn stroke(&mut self, from: Point, to: Point, radius: f64) {
        let reach = radius + 1.0;
        let (width, area) = (self.area.width(), self.area);
        let around = Area(
            (from[0].min(to[0]) - reach).floor() as i32,
            (from[1].min(to[1]) - reach).floor() as i32,
            (from[0].max(to[0]) + reach).ceil() as i32,
            (from[1].max(to[1]) + reach).ceil() as i32,
        )
        .shared(area);
        if around.is_empty() {
            return;
        }
        let (dx, dy) = ((to[0] - from[0]) as f32, (to[1] - from[1]) as f32);
        let length = dx * dx + dy * dy;
        let radius = radius as f32;
        let (inner, outer) = ((radius - 0.5).max(0.0).powi(2), (radius + 0.5).powi(2));
        for y in around.1..around.3 {
            let down = (f64::from(y) + 0.5 - from[1]) as f32;
            let start = (y - area.1) as usize * width;
            let row = &mut self.values[start + (around.0 - area.0) as usize..start + (around.2 - area.0) as usize];
            let first = (f64::from(around.0) + 0.5 - from[0]) as f32;
            for (x, value) in row.iter_mut().enumerate() {
                let right = first + x as f32;
                let along = if length > 0.0 { ((right * dx + down * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
                let (x, y) = (right - along * dx, down - along * dy);
                let distance = x * x + y * y;
                if distance < outer {
                    let covered = if distance <= inner { 1.0 } else { (radius + 0.5 - distance.sqrt()).min(1.0) };
                    // A line thinner than a pixel does not cover any entirely.
                    *value = value.max(covered.min(radius * 2.0));
                }
            }
        }
    }
}

/// Adds one side of an outline. What is on the left of the area counts in its first column.
fn add_side(sides: &mut [f32], stride: usize, height: usize, from: Point, to: Point) {
    if from[1] == to[1] {
        return;
    }
    let (sign, [mut x, top], [_, bottom]) = if from[1] < to[1] { (1.0, from, to) } else { (-1.0, to, from) };
    let slope = (to[0] - from[0]) / (to[1] - from[1]);
    if top < 0.0 {
        x -= top * slope;
    }
    let last = (stride - 2) as f64;
    let rows = top.clamp(0.0, height as f64) as usize..bottom.clamp(0.0, height as f64).ceil() as usize;
    for (y, row) in sides.chunks_exact_mut(stride).enumerate().take(rows.end).skip(rows.start) {
        let tall = (y as f64 + 1.0).min(bottom) - (y as f64).max(top);
        let next = x + slope * tall;
        let (left, right) = (x.min(next).clamp(0.0, last), x.max(next).clamp(0.0, last));
        x = next;
        let share = (tall * sign) as f32;
        let (first, end) = (left as usize, right.ceil() as usize);
        if end <= first + 1 {
            // It stays in one column.
            let after = ((left + right) / 2.0 - first as f64) as f32;
            row[first] += share * (1.0 - after);
            row[first + 1] += share * after;
            continue;
        }
        // What is on the right of the side, from its start to some column.
        let width = right - left;
        let until =
            |x: f64| if x < right { (x - left).max(0.0).powi(2) / 2.0 / width } else { width / 2.0 + x - right };
        let (mut before, mut covered) = (0.0, 0.0);
        for (column, value) in row.iter_mut().enumerate().take(end + 1).skip(first) {
            let sum = until(column as f64 + 1.0);
            *value += share * (sum - before - covered) as f32;
            (before, covered) = (sum, sum - before);
        }
    }
}

/// Some colors, each with what it covers. The colors are multiplied by the opacity, from 0 to 1.
pub struct Group {
    area: Area,
    pixels: Vec<[f32; 4]>,
}

impl Group {
    pub fn empty(area: Area) -> Self {
        Self { area, pixels: vec![[0.0; 4]; area.width() * area.height()] }
    }

    /// Puts a color over what is already there. The mask has the same area.
    pub fn paint(&mut self, mask: &Mask, Color(color): Color) {
        let [r, g, b, a] = color.map(|channel| f32::from(channel) / 255.0);
        for (pixel, &covered) in self.pixels.iter_mut().zip(&mask.values).filter(|(_, covered)| **covered > 0.0) {
            let opacity = a * covered;
            let over = [r * opacity, g * opacity, b * opacity, opacity];
            *pixel = std::array::from_fn(|at| over[at] + pixel[at] * (1.0 - opacity));
        }
    }

    /// Blurs it, by the deviation of a Gaussian along x and y.
    pub fn blur(&mut self, [x, y]: Point) {
        let (width, height) = (self.area.width(), self.area.height());
        let mut row = Vec::new();
        // Three means one after the other are very close to a Gaussian.
        for _ in 0..3 {
            for pixels in self.pixels.chunks_exact_mut(width.max(1)) {
                mean(pixels, &mut row, x as f32);
            }
        }
        let mut column = vec![[0.0; 4]; height];
        for x in 0..width {
            column.iter_mut().zip(self.pixels.iter().skip(x).step_by(width)).for_each(|(to, from)| *to = *from);
            (0..3).for_each(|_| mean(&mut column, &mut row, y as f32));
            self.pixels.iter_mut().skip(x).step_by(width).zip(&column).for_each(|(to, from)| *to = *from);
        }
    }

    /// The color at a place, between its pixels.
    fn at(&self, [x, y]: Point) -> [f32; 4] {
        let (x, y) = (x - f64::from(self.area.0) - 0.5, y - f64::from(self.area.1) - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (right, down) = ((x - left) as f32, (y - top) as f32);
        let (width, height) = (self.area.width() as i64, self.area.height() as i64);
        let mut sum = [0.0; 4];
        for (dx, dy, weight) in [
            (0, 0, (1.0 - right) * (1.0 - down)),
            (1, 0, right * (1.0 - down)),
            (0, 1, (1.0 - right) * down),
            (1, 1, right * down),
        ] {
            let (x, y) = (left as i64 + dx, top as i64 + dy);
            if (0..width).contains(&x) && (0..height).contains(&y) {
                let pixel = self.pixels[(y * width + x) as usize];
                sum.iter_mut().zip(pixel).for_each(|(sum, value)| *sum += value * weight);
            }
        }
        sum
    }
}

/// Replaces each value of a row by the mean of what is around it. Three of them make a blur of this deviation.
fn mean(values: &mut [[f32; 4]], before: &mut Vec<[f32; 4]>, deviation: f32) {
    /// Less than this does not show.
    const LEAST: f32 = 0.3;
    if deviation < LEAST {
        return;
    }
    before.clear();
    before.extend_from_slice(values);
    let radius = ((4.0 * deviation * deviation + 1.0).sqrt() - 1.0) / 2.0;
    let whole = radius as i64;
    // The two values at the ends only count for a part.
    let (part, all) = (radius - whole as f32, 2.0 * radius + 1.0);
    let at = |at: i64| usize::try_from(at).ok().and_then(|at| before.get(at)).copied().unwrap_or_default();
    let mut sum = [0.0; 4];
    for near in 0..=whole {
        sum = std::array::from_fn(|channel| sum[channel] + at(near)[channel]);
    }
    for (place, value) in values.iter_mut().enumerate() {
        let place = place as i64;
        let (first, last) = (at(place - whole - 1), at(place + whole + 1));
        *value = std::array::from_fn(|channel| (sum[channel] + part * (first[channel] + last[channel])) / all);
        let gone = at(place - whole);
        // Sums of numbers that are not exact can go a bit under zero.
        sum = std::array::from_fn(|channel| (sum[channel] + last[channel] - gone[channel]).max(0.0));
    }
}

/// An area of the screen where things are drawn.
pub struct Canvas {
    pub area: Area,
    image: Image,
    /// Where there is something.
    inked: Option<Area>,
}

impl Canvas {
    pub fn new(area: Area) -> Self {
        Self { area, image: Image::filled(area.width(), area.height(), [0; 4]), inked: None }
    }

    /// Puts pixels in an area, which is in the canvas unless it is empty. `pixel` gets the place of each in the area.
    fn put(&mut self, area: Area, pixel: impl Fn(usize) -> Pixel) {
        if area.is_empty() {
            return;
        }
        let width = self.image.width;
        let pixels = self.image.pixels.as_chunks_mut().0;
        for y in area.1..area.3 {
            let start = (y - self.area.1) as usize * width + (area.0 - self.area.0) as usize;
            let first = (y - area.1) as usize * area.width();
            for (at, under) in pixels[start..start + area.width()].iter_mut().enumerate() {
                blend(under, pixel(first + at));
            }
        }
        self.inked = Some(self.inked.map_or(area, |inked| inked.with(area)));
    }

    pub fn paint(&mut self, mask: &Mask, Color([r, g, b, a]): Color, opacity: f64) {
        let alpha = f32::from(a) * opacity as f32;
        self.put(mask.area, |at| [r, g, b, (mask.values[at] * alpha).round() as u8]);
    }

    pub fn lay(&mut self, group: &Group, opacity: f64) {
        let opacity = opacity as f32;
        self.put(group.area, |at| pixel(group.pixels[at], opacity));
    }

    /// Lays something over an area, from what gives the place of each of its pixels in the group.
    pub fn lay_from(&mut self, group: &Group, opacity: f64, area: Area, place: impl Fn(Point) -> Option<Point>) {
        let opacity = opacity as f32;
        self.put(area, |at| {
            let (x, y) = ((at % area.width()) as f64, (at / area.width()) as f64);
            let place = place([f64::from(area.0) + x + 0.5, f64::from(area.1) + y + 0.5]);
            place.map_or([0; 4], |place| pixel(group.at(place), opacity))
        });
    }

    /// The image. The pixels around what is drawn get its color, without any opacity.
    pub fn finish(mut self) -> Image {
        self.spread();
        self.image
    }

    /// When an image gets larger, its pixels are mixed with their neighbours, transparent or not. Without this, they
    /// would be mixed with black.
    fn spread(&mut self) {
        /// How far the color goes.
        const REACH: i32 = 4;
        let Some(inked) = self.inked else { return };
        let area = inked.moved(-self.area.0, -self.area.1).grown(REACH).shared(self.image.area());
        let width = self.image.width;
        let pixels = self.image.pixels.as_chunks_mut::<4>().0;
        let (columns, rows) = (area.width(), area.height());
        let place = |at: usize| (area.1 as usize + at / columns) * width + area.0 as usize + at % columns;
        let around = |at: usize| {
            let (x, y) = ((at % columns) as i32, (at / columns) as i32);
            let sides = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
            let near = sides.into_iter().map(move |(dx, dy)| (x + dx, y + dy));
            near.filter(move |&(x, y)| (0..columns as i32).contains(&x) && (0..rows as i32).contains(&y))
                .map(move |(x, y)| y as usize * columns + x as usize)
        };
        let mut has_color: Vec<_> = (0..columns * rows).map(|at| pixels[place(at)][3] > 0).collect();
        // Only the pixels at the edge of a drawing can give their color.
        let mut edge: Vec<_> = Vec::new();
        for y in 0..rows {
            let row = &has_color[y * columns..][..columns];
            let above = if y > 0 { &has_color[(y - 1) * columns..][..columns] } else { row };
            let below = if y + 1 < rows { &has_color[(y + 1) * columns..][..columns] } else { row };
            for x in 0..columns {
                let near = x.saturating_sub(1)..(x + 2).min(columns);
                if !row[x] && [above, row, below].iter().any(|row| row[near.clone()].contains(&true)) {
                    edge.push(y * columns + x);
                }
            }
        }
        for _ in 0..REACH {
            let mean = |&at: &usize| {
                let (mut sum, mut count) = ([0u32; 3], 0);
                for near in around(at).filter(|&near| has_color[near]) {
                    let pixel = pixels[place(near)];
                    sum.iter_mut().zip(pixel).for_each(|(sum, value)| *sum += u32::from(value));
                    count += 1;
                }
                (at, sum.map(|sum| ((sum + count / 2) / count.max(1)) as u8))
            };
            let colors: Vec<_> = edge.iter().map(mean).collect();
            for &(at, [r, g, b]) in &colors {
                pixels[place(at)] = [r, g, b, 0];
                has_color[at] = true;
            }
            edge = colors.iter().flat_map(|&(at, _)| around(at)).filter(|&near| !has_color[near]).collect();
            edge.sort_unstable();
            edge.dedup();
        }
    }
}

fn pixel([r, g, b, a]: [f32; 4], opacity: f32) -> Pixel {
    if a <= 0.0 {
        return [0; 4];
    }
    let color = |value: f32| (value / a * 255.0).round() as u8;
    [color(r), color(g), color(b), (a * opacity * 255.0).round() as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area(-2, -2, 18, 10);

    fn sum(mask: &Mask) -> f64 {
        mask.values.iter().map(|&value| f64::from(value)).sum()
    }

    fn value(mask: &Mask, x: i32, y: i32) -> f32 {
        mask.values[(y - mask.area.1) as usize * mask.area.width() + (x - mask.area.0) as usize]
    }

    #[test]
    fn covers_what_is_inside() {
        let square = [[1.5, 1.0], [5.0, 1.0], [5.0, 4.25], [1.5, 4.25]];
        let mask = Mask::inside([square.as_slice()], AREA);
        assert_eq!([value(&mask, 0, 2), value(&mask, 1, 2), value(&mask, 2, 2)], [0.0, 0.5, 1.0]);
        assert_eq!([value(&mask, 4, 4), value(&mask, 5, 4), value(&mask, 3, 0)], [0.25, 0.0, 0.0]);
        assert!((sum(&mask) - 3.5 * 3.25).abs() < 1e-4);

        // Whatever the slopes, the whole surface is there.
        let kite = [[2.3, 0.1], [15.2, 3.7], [6.1, 8.9], [0.4, 4.0]];
        let mask = Mask::inside([kite.as_slice()], AREA);
        let cross = |a: Point, b: Point| (a[0] * b[1] - b[0] * a[1]) / 2.0;
        let surface: f64 = (0..4).map(|at| cross(kite[at], kite[(at + 1) % 4])).sum();
        assert!((sum(&mask) - surface).abs() < 1e-3, "{} {surface}", sum(&mask));

        // A hole goes the other way.
        let hole = [[2.0, 3.0], [4.0, 3.0], [4.0, 2.0], [2.0, 2.0]];
        let mask = Mask::inside([square.as_slice(), hole.as_slice()], AREA);
        assert_eq!([value(&mask, 2, 2), value(&mask, 2, 3)], [0.0, 1.0]);
    }

    #[test]
    fn what_is_outside_is_cut() {
        let large = [[-500.0, -300.0], [900.0, -300.0], [900.0, 700.0], [-500.0, 700.0]];
        assert_eq!(sum(&Mask::inside([large.as_slice()], AREA)), 240.0);
        for (dx, dy) in [(100.0, 0.0), (-1000.0, 0.0), (0.0, 1000.0), (0.0, -1000.0)] {
            let away = [[0.0, 0.0], [9.0, 1.0], [5.0, 9.0]].map(|[x, y]| [x + dx, y + dy]);
            assert_eq!(sum(&Mask::inside([away.as_slice()], AREA)), 0.0, "{dx} {dy}");
        }
        let huge = [[-1e9, -1e9], [1e9, -1e9], [1e9, 1e9], [-1e9, 1e9]];
        assert_eq!(sum(&Mask::inside([huge.as_slice()], AREA)), 240.0);
        assert!(Mask::inside([large.as_slice()], Area(0, 0, 0, 0)).values.is_empty());
    }

    #[test]
    fn draws_lines() {
        let mut mask = Mask::empty(AREA);
        mask.stroke([2.0, 4.0], [10.0, 4.0], 2.0);
        assert_eq!(
            [value(&mask, 5, 1), value(&mask, 5, 2), value(&mask, 5, 5), value(&mask, 5, 6)],
            [0.0, 1.0, 1.0, 0.0]
        );
        assert!((sum(&mask) - (32.0 + 4.0 * std::f64::consts::PI)).abs() < 0.8, "round ends: {}", sum(&mask));
        let before = sum(&mask);
        mask.stroke([2.0, 4.0], [10.0, 4.0], 2.0);
        assert_eq!(sum(&mask), before);

        let mut dot = Mask::empty(AREA);
        dot.stroke([5.0, 5.0], [5.0, 5.0], 3.0);
        assert!((sum(&dot) - 9.0 * std::f64::consts::PI).abs() < 0.8);
        dot.stroke([500.0, 5.0], [500.0, 5.0], 3.0);
    }

    #[test]
    fn a_blur_keeps_the_ink() {
        let mut group = Group::empty(Area(0, 0, 61, 41));
        let mut mask = Mask::empty(group.area);
        mask.values[20 * 61 + 30] = 1.0;
        group.paint(&mask, Color([255, 0, 0, 255]));
        group.blur([4.0, 0.0]);
        let row = &group.pixels[20 * 61..][..61];
        assert!((row.iter().map(|pixel| pixel[3]).sum::<f32>() - 1.0).abs() < 1e-3);
        assert_eq!(group.pixels[19 * 61 + 30][3], 0.0, "only along x");
        let spread: f32 = row.iter().enumerate().map(|(x, pixel)| (x as f32 - 30.0).powi(2) * pixel[3]).sum();
        assert!((spread.sqrt() - 4.0).abs() < 0.1, "{}", spread.sqrt());
        group.blur([0.0, 3.0]);
        assert!(group.pixels.iter().all(|pixel| pixel[3] == 0.0 || (pixel[0] / pixel[3] - 1.0).abs() < 1e-3));
    }

    #[test]
    fn transparent_pixels_get_the_color_around_them() {
        let mut canvas = Canvas::new(Area(0, 0, 40, 30));
        let square = [[15.0, 12.0], [22.0, 12.0], [22.0, 18.0], [15.0, 18.0]];
        let mask = Mask::inside([square.as_slice()], Area(14, 11, 24, 20));
        canvas.paint(&mask, Color([250, 200, 10, 255]), 1.0);
        let image = canvas.finish();
        for (x, expected) in [(15, 255), (14, 0), (11, 0)] {
            assert_eq!(image.row(15)[x], [250, 200, 10, expected]);
        }
        assert_eq!(image.row(15)[10], [0; 4]);
        assert_eq!((image.row(8)[11], image.row(7)[18]), ([250, 200, 10, 0], [0; 4]));
        assert_eq!(Canvas::new(Area(0, 0, 3, 3)).finish(), Image::filled(3, 3, [0; 4]));
    }
}
