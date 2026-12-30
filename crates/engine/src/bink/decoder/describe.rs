//! What a macroblock has to say to show some pixels.

use super::notes::Parts;
use super::out::{Level, Out, is_first_shorter};
use super::{INTRA, PLANES, Pair, SCAN, Square, WEIGHTS, chroma, place, side};
use std::sync::OnceLock;

/// What a macroblock says, whatever its neighbours let guess. The bits of its levels are in some data next to it.
#[derive(Clone, Copy, Default)]
pub struct Said {
    pub kind: u8,
    pub q: i32,
    pub v: [Pair; 4],
    pub parts: Parts,
    /// Eight times the average of each block, in the order of the stream.
    pub averages: [[i16; 16]; PLANES],
}

/// Describes what is wanted, less a guess when there is one. The bits of the levels go in `out`.
pub fn describe(mut said: Said, want: &Square, guess: Option<&Square>, planes: usize, out: &mut Out) -> Said {
    out.clear();
    let is_intra = said.kind == INTRA;
    // A level is worth its bits from a bit more than the half of a step.
    let round_up = if is_intra { 0.42 } else { 0.35 };
    let mut levels: Vec<Level> = Vec::with_capacity(256);
    for plane in 0..planes {
        let (side, blocks) = (side(plane), (side(plane) / 8).pow(2));
        let set = if is_intra { chroma(plane) } else { 2 };
        let steps = Steps::of(set, said.q);
        let least = ((1.0 - round_up) / steps.reach).powi(2);
        levels.clear();
        let part = &mut said.parts[plane];
        for (block, average) in said.averages[plane].iter_mut().enumerate().take(blocks) {
            let (x, y) = place(block);
            let pixels: [[f32; 8]; 8] = std::array::from_fn(|row| {
                let at = (8 * y + row) * side + 8 * x;
                let eight = |square: &Square| *square[plane][at..].first_chunk::<8>().expect("inside");
                let (want, guess) = (eight(want), guess.map_or([0; 8], eight));
                std::array::from_fn(|i| f32::from(i16::from(want[i]) - i16::from(guess[i])))
            });
            let sum: f32 = pixels.as_flattened().iter().sum();
            let squares: f32 = pixels.as_flattened().iter().map(|value| value * value).sum();
            *average = (sum / 8.0).round() as i16;
            if squares - sum * sum / 64.0 < least {
                // No frequency can have a level.
                continue;
            }
            let waves = frequencies(&pixels);
            let sizes: [[f32; 8]; 8] = std::array::from_fn(|across| {
                std::array::from_fn(|down| waves[down][across].abs() * steps.scales[8 * across + down] + round_up)
            });
            let sizes = sizes.as_flattened();
            for (at, &place) in SCAN.iter().enumerate().skip(1) {
                let place = usize::from(place) & 63;
                if sizes[place] >= 1.0 {
                    // The code can go a bit further than this.
                    let size = sizes[place].min(1000.0) as i16;
                    let level = if waves[place & 7][place >> 3] < 0.0 { -size } else { size };
                    levels.push((block as u8, at as u8, level));
                    part.coded |= 1 << block;
                }
            }
        }
        part.is_first = is_first_shorter(&levels);
        part.has_averages = true;
        part.from = out.count() as u32;
        levels.chunk_by(|one, other| one.0 == other.0).for_each(|block| out.levels(block, part.is_first));
        part.to = out.count() as u32;
    }
    said
}

/// The steps of the levels, for some weights and a quantiser.
struct Steps {
    /// How many steps a frequency has in 1, by its place in a block of the stream.
    scales: [f32; 64],
    /// The most steps that a frequency can have when the squares of the pixels have a sum of 1.
    reach: f32,
}

impl Steps {
    fn of(set: usize, q: i32) -> &'static Self {
        static ALL: OnceLock<Vec<Steps>> = OnceLock::new();
        const COUNT: usize = 37;
        let all = ALL.get_or_init(|| {
            let length = |wave: usize| waves().by_wave[wave].iter().map(|value| value * value).sum::<f32>().sqrt();
            let steps = |at: usize| {
                let (set, q) = (at / COUNT, at % COUNT);
                let scales = WEIGHTS[set][q & 3].map(|weight| 128.0 / (f32::from(weight) * (1 << (q >> 2)) as f32));
                let reach = (1..64).map(|at| 64.0 * length(at >> 3) * length(at & 7) * scales[at]);
                Self { scales, reach: reach.fold(0.0, f32::max) }
            };
            (0..WEIGHTS.len() * COUNT).map(steps).collect()
        });
        &all[COUNT * set + q as usize]
    }
}

/// The opposite of the first half of `transform`: how much of each wave there is in each pixel of a line.
struct Waves {
    by_wave: [[f32; 8]; 8],
    by_pixel: [[f32; 8]; 8],
}

fn waves() -> &'static Waves {
    static WAVES: OnceLock<Waves> = OnceLock::new();
    WAVES.get_or_init(|| {
        // What `lines` makes of each wave, without its roundings, next to nothing but ones on a diagonal.
        let mut rows = [[0f64; 16]; 8];
        for wave in 0..8 {
            let mut s = [0f64; 8];
            s[wave] = 1.0;
            let (sum, difference) = (s[0] + s[4], s[0] - s[4]);
            let (wide, narrow) = (1.25 * s[2] + s[6] / 2.0, s[2] / 2.0 - 1.25 * s[6]);
            let even = [sum + wide, difference + narrow, difference - narrow, sum - wide];
            let (m, j) = (s[1] + s[3] + s[5], s[1] - s[3] - s[5]);
            let (n, r) = (s[3] - s[5] + s[7], s[3] - s[5] - s[7]);
            let odd = [1.1875 * m + n / 4.0, j + 0.6875 * r, 0.6875 * j - r, m / 4.0 - 1.1875 * n];
            for i in 0..4 {
                rows[i][wave] = even[i] + odd[i];
                rows[7 - i][wave] = even[i] - odd[i];
            }
            rows[wave][8 + wave] = 1.0;
        }
        // Each step leaves nothing but a one in a column. The waves are all different, so there always is a pivot.
        for column in 0..8 {
            let size = |row: &usize| rows[*row][column].abs();
            let pivot = (column..8).max_by(|one, other| size(one).total_cmp(&size(other))).unwrap_or(column);
            rows.swap(column, pivot);
            let by = rows[column][column];
            rows[column].iter_mut().for_each(|value| *value /= by);
            let pivot = rows[column];
            for (_, row) in rows.iter_mut().enumerate().filter(|(row, _)| *row != column) {
                let by = row[column];
                row.iter_mut().zip(pivot).for_each(|(value, pivot)| *value -= by * pivot);
            }
        }
        let by_wave: [[f32; 8]; 8] =
            std::array::from_fn(|wave| std::array::from_fn(|pixel| rows[wave][8 + pixel] as f32));
        Waves { by_wave, by_pixel: std::array::from_fn(|pixel| std::array::from_fn(|wave| by_wave[wave][pixel])) }
    })
}

/// The frequencies of a block, 64 times larger as in the stream: those down, then those across.
#[inline(always)]
fn frequencies(pixels: &[[f32; 8]; 8]) -> [[f32; 8]; 8] {
    let Waves { by_wave, by_pixel } = waves();
    let add = |to: &mut [f32; 8], from: &[f32; 8], by: f32| (0..8).for_each(|i| to[i] += from[i] * by);
    let mut across = [[0f32; 8]; 8];
    for (across, row) in across.iter_mut().zip(pixels) {
        (0..8).for_each(|pixel| add(across, &by_pixel[pixel], row[pixel]));
    }
    let mut both = [[0f32; 8]; 8];
    for (both, wave) in both.iter_mut().zip(by_wave) {
        (0..8).for_each(|row| add(both, &across[row], 64.0 * wave[row]));
    }
    both
}

#[cfg(test)]
mod tests {
    use super::super::transform;
    use super::*;

    /// What the decoder makes of the frequencies of some pixels are these pixels.
    #[test]
    fn finds_the_frequencies_of_a_block() {
        let pixels: [[f32; 8]; 8] =
            std::array::from_fn(|y| std::array::from_fn(|x| ((x * 37 + y * 91 + x * x * y * 13) % 256) as f32 - 128.0));
        let waves = frequencies(&pixels);
        // The decoder has them turned, and rounds in the end.
        let block = std::array::from_fn(|across| std::array::from_fn(|down| waves[down][across].round() as i16));
        let mut block: [[i16; 8]; 8] = block;
        block[0][0] += 32;
        let again = transform(&block);
        for (row, (again, pixels)) in again.iter().zip(&pixels).enumerate() {
            let is_near = again.iter().zip(pixels).all(|(&one, &other)| (f32::from(one) - other).abs() <= 2.0);
            assert!(is_near, "{row}: {again:?} {pixels:?}");
        }
    }
}
