//! Gray images in the size of the search, and their blur.

use super::Gray;
use crate::image::Area;

pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 360;

/// An image of the video, made small. Details are found to a twentieth of its pixels: a larger one is only slower.
pub struct Small(Vec<u8>);

impl Small {
    /// Nothing if the image has no pixels, or not all of them.
    pub fn new(image: &Gray) -> Option<Self> {
        let Gray { width, height, pitch, pixels } = *image;
        let length = pitch.checked_mul(height.checked_sub(1)?)?.checked_add(width)?;
        if width == 0 || pitch < width || pixels.len() < length {
            return None;
        }
        let columns: Vec<_> = (0..WIDTH).flat_map(|column| shares(column, width, WIDTH)).collect();
        let mut small = Vec::with_capacity(WIDTH * HEIGHT);
        let (mut sums, mut row) = (vec![0.0; width], [0.0; WIDTH]);
        for number in 0..HEIGHT {
            sums.fill(0.0);
            for (_, from, share) in shares(number, height, HEIGHT) {
                let line = &pixels[from * pitch..][..width];
                sums.iter_mut().zip(line).for_each(|(sum, &pixel)| *sum += f32::from(pixel) * share);
            }
            row.fill(0.0);
            columns.iter().for_each(|&(column, from, share)| row[column] += sums[from] * share);
            small.extend(row.iter().map(|value| value.round() as u8));
        }
        Some(Self(small))
    }

    /// The pixel at a place, if there is one.
    pub fn pixel(&self, [x, y]: [f64; 2]) -> Option<u8> {
        let is_inside = x >= 0.0 && y >= 0.0 && x < WIDTH as f64 && y < HEIGHT as f64;
        is_inside.then(|| self.0[y as usize * WIDTH + x as usize])
    }
}

/// What each of the `from` pixels of a side gives to one of the `to` pixels that take their place.
fn shares(number: usize, from: usize, to: usize) -> impl Iterator<Item = (usize, usize, f32)> {
    let (start, end) = (number * from, (number + 1) * from);
    (start / to..end.div_ceil(to)).map(move |at| {
        let shared = end.min((at + 1) * to) - start.max(at * to);
        (number, at, shared as f32 / from as f32)
    })
}

/// A part of a small image, blurred.
pub struct Field {
    left: usize,
    top: usize,
    height: usize,
    /// Column after column.
    values: Vec<f32>,
}

impl Field {
    pub const WHOLE: Area = Area(0, 0, WIDTH as i32, HEIGHT as i32);

    /// Blurs a part of an image by a Gaussian, whose deviations are along x and y. The part cannot be empty.
    pub fn new(image: &Small, part: Area, blur: [f64; 2]) -> Self {
        let [across, down] = blur.map(Average::new);
        // What is around counts too.
        let reach =
            |average: &Option<Average>| average.as_ref().map_or(0, |average| TIMES * (average.whole + 1)) as i32;
        let (x, y) = (reach(&across), reach(&down));
        let Area(left, top, right, bottom) = Area(part.0 - x, part.1 - y, part.2 + x, part.3 + y).shared(Self::WHOLE);
        let [left, top, right, bottom] = [left, top, right, bottom].map(|side| side as usize);
        let (width, height) = (right - left, bottom - top);
        let rows = image.0.as_chunks::<WIDTH>().0[top..bottom].iter();
        let mut values: Vec<f32> = rows.flat_map(|row| &row[left..right]).map(|&pixel| pixel.into()).collect();
        if let Some(average) = down {
            values = average.blur(values, width);
        }
        values = turned(&values, width);
        if let Some(average) = across {
            values = average.blur(values, height);
        }
        Self { left, top, height, values }
    }

    /// The value between four pixels. The place has to be in the part, one pixel away from its right and its bottom.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let (column, row) = (x as usize, y as usize);
        let (x, y) = (x - column as f32, y - row as f32);
        let first = (column - self.left) * self.height + row - self.top;
        let [a, b] = [first, first + self.height].map(|at| {
            let pair = &self.values[at..at + 2];
            pair[0] + (pair[1] - pair[0]) * y
        });
        a + (b - a) * x
    }
}

/// Rows of values as columns.
fn turned(values: &[f32], width: usize) -> Vec<f32> {
    /// Small squares stay in the memory that is the closest to the processor.
    const SIDE: usize = 16;
    let height = values.len() / width;
    let mut turned = vec![0.0; values.len()];
    for top in (0..height).step_by(SIDE) {
        for left in (0..width).step_by(SIDE) {
            for row in top..(top + SIDE).min(height) {
                let from = &values[row * width..][left..(left + SIDE).min(width)];
                from.iter().enumerate().for_each(|(column, value)| turned[(left + column) * height + row] = *value);
            }
        }
    }
    turned
}

/// As many moving averages are nearly a Gaussian.
const TIMES: usize = 3;

/// A moving average along the columns, whose height is not a whole number of pixels.
struct Average {
    /// Pixels on each side that count for one, and how much the next one does.
    whole: usize,
    part: f32,
    share: f32,
}

impl Average {
    /// The one that gives this deviation when it is done `TIMES` times. Nothing if it would not show.
    fn new(deviation: f64) -> Option<Self> {
        let reach = ((4.0 * deviation * deviation + 1.0).sqrt() - 1.0) / 2.0;
        let whole = reach.floor();
        let share = (1.0 / (2.0 * reach + 1.0)) as f32;
        (deviation >= 0.3).then_some(Self { whole: whole as usize, part: (reach - whole) as f32, share })
    }

    fn blur(&self, mut values: Vec<f32>, width: usize) -> Vec<f32> {
        let mut next = vec![0.0; values.len()];
        for _ in 0..TIMES {
            self.slide(&values, &mut next, width);
            std::mem::swap(&mut values, &mut next);
        }
        values
    }

    /// All the columns at once. The first and the last row go on outside.
    fn slide(&self, values: &[f32], to: &mut [f32], width: usize) {
        let last = values.len() / width - 1;
        let row = |number: usize| &values[number.min(last) * width..][..width];
        let mut sums = row(0).to_vec();
        for by in 1..=self.whole {
            sums.iter_mut().zip(row(0)).zip(row(by)).for_each(|((sum, first), value)| *sum += first + value);
        }
        for (at, to) in to.chunks_exact_mut(width).enumerate() {
            let [before, leaves] = [self.whole + 1, self.whole].map(|by| row(at.saturating_sub(by)));
            let next = row(at + self.whole + 1);
            for ((((to, sum), before), leaves), next) in to.iter_mut().zip(&mut sums).zip(before).zip(leaves).zip(next)
            {
                *to = (*sum + self.part * (before + next)) * self.share;
                *sum += next - leaves;
            }
        }
    }
}
