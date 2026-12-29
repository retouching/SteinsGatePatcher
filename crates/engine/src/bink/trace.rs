//! What a sound looks like: its wave, its high and low sounds, and where something starts to be heard.

use std::f32::consts::TAU;
use std::ops::Range;

use super::Sound;
use crate::image::{Image, Pixel};

/// The wave has this many levels in a second.
pub const LEVELS: usize = 800;
/// The spectrum has this many columns in a second, and this many rows.
pub const COLUMNS: usize = 100;
pub const ROWS: usize = 96;
/// The spectrum is that of so many samples, out of about `RATE` in a second.
const SAMPLES: usize = 512;
const RATE: usize = 16_000;
/// From the lowest sound of the spectrum to the highest one, in hertz.
const LOWEST: f32 = 31.0;
const HIGHEST: f32 = 6_900.0;
/// From a sound that does not show to the one that shows the most, in decibels.
const FAINTEST: f32 = -26.0;
const LOUDEST: f32 = 28.0;
/// The colors of the sounds, from the weakest.
const COLORS: [[u8; 3]; 6] = [[14, 11, 9], [28, 21, 17], [58, 44, 35], [108, 84, 66], [170, 138, 110], [226, 198, 170]];

/// The lowest and the highest level of each part of a sound, `LEVELS` in a second. Its first sample starts a second.
pub fn levels(samples: &[f32], rate: u32) -> Vec<[f32; 2]> {
    let ends = |part: &[f32]| part.iter().fold([0.0_f32; 2], |[low, high], &level| [low.min(level), high.max(level)]);
    parts(samples, rate, LEVELS).map(ends).collect()
}

/// How loud a sound is, in decibels, `COLUMNS` times in a second. Its first sample starts a second.
pub fn volumes(samples: &[f32], rate: u32) -> Vec<f32> {
    let volume = |part: &[f32]| part.iter().map(|level| level * level).sum::<f32>() / part.len() as f32;
    parts(samples, rate, COLUMNS).map(|part| 10.0 * (volume(part) + 1e-9).log10()).collect()
}

/// Cuts each second of a sound in so many parts.
fn parts(samples: &[f32], rate: u32, count: usize) -> impl Iterator<Item = &[f32]> {
    let rate = rate as usize;
    let edge = move |second: &[f32], part: usize| (part * rate / count).min(second.len());
    let cut = move |second| (0..count).map(move |part| &second[edge(second, part)..edge(second, part + 1)]);
    samples.chunks(rate).flat_map(cut).filter(|part| !part.is_empty())
}

/// Where a sound gets louder all at once, in seconds from its start: most often, someone starts to speak. It takes what
/// `volumes` gives.
pub fn starts(volumes: &[f32]) -> Vec<f64> {
    /// Columns that are compared, before and after.
    const BEFORE: usize = 10;
    const AFTER: usize = 6;
    /// Least difference between them, and least volume, in decibels.
    const LOUDER: f32 = 9.0;
    const HEARD: f32 = -48.0;
    /// Least columns between two starts, and how far the best place of one is looked for.
    const APART: usize = 26;
    const NEAR: usize = 9;
    let mean = |columns: Range<usize>| {
        let part = &volumes[columns.start..columns.end.min(volumes.len())];
        part.iter().sum::<f32>() / part.len().max(1) as f32
    };
    let rise = |column: usize| mean(column..column + AFTER) - mean(column.saturating_sub(BEFORE)..column);
    let (mut found, mut column) = (Vec::new(), 1);
    while column < volumes.len() {
        if rise(column) <= LOUDER || mean(column..column + AFTER) <= HEARD {
            column += 1;
            continue;
        }
        let near = column..(column + NEAR).min(volumes.len());
        let best = near.max_by(|&a, &b| rise(a).total_cmp(&rise(b))).unwrap_or(column);
        found.push(best as f64 / COLUMNS as f64);
        column = best + APART;
    }
    found
}

/// Where a sound gets weaker all at once, in seconds from its start. It takes what `volumes` gives.
pub fn ends(volumes: &[f32]) -> Vec<f64> {
    let backwards: Vec<_> = volumes.iter().rev().copied().collect();
    let length = volumes.len() as f64 / COLUMNS as f64;
    starts(&backwards).into_iter().rev().map(|start| length - start).collect()
}

/// Draws how strong each frequency is along a sound, with a fast Fourier transform.
pub struct Spectrum {
    /// What the samples are multiplied by: those of the ends count less.
    window: Vec<f32>,
    /// The turns of the transform, as cosines and sines.
    turns: Vec<[f32; 2]>,
    parts: Vec<[f32; 2]>,
}

impl Default for Spectrum {
    fn default() -> Self {
        let angle = |number: usize| TAU * number as f32 / SAMPLES as f32;
        Self {
            window: (0..SAMPLES).map(|number| 0.5 - 0.5 * angle(number).cos()).collect(),
            turns: (0..SAMPLES / 2).map(|number| [angle(number).cos(), -angle(number).sin()]).collect(),
            parts: vec![[0.0; 2]; SAMPLES],
        }
    }
}

impl Spectrum {
    /// Draws some columns, the highest sounds at the top. Nothing while the sound is not read up to there.
    pub fn draw(&mut self, sound: &Sound, columns: Range<usize>) -> Option<Image> {
        // Without the highest sounds, fewer samples are enough.
        let every = ((sound.rate as usize + RATE / 2) / RATE).max(1);
        let rate = sound.rate as usize / every;
        // The middle of a column is that of its samples.
        let start = |column: usize| ((2 * column + 1) * rate / (2 * COLUMNS)) as isize - SAMPLES as isize / 2;
        let first = start(columns.start).max(0) as usize;
        let end = (start(columns.end - 1) + SAMPLES as isize).max(0) as usize;
        let samples = sound.mono(first * every..end * every)?;
        let samples: Vec<_> = samples.chunks(every).map(|part| part.iter().sum::<f32>() / every as f32).collect();
        let sample = |place: isize| samples.get(usize::try_from(place - first as isize).ok()?).copied();
        let frequency = |row: usize| {
            let share = 1.0 - row as f32 / (ROWS - 1) as f32;
            let hertz = LOWEST + share.powf(1.5) * (HIGHEST - LOWEST);
            (hertz * SAMPLES as f32 / rate as f32) as usize
        };
        let rows: Vec<_> = (0..ROWS).map(frequency).collect();
        let width = columns.len();
        let mut image = Image::filled(width, ROWS, [0; 4]);
        for (x, column) in columns.enumerate() {
            let start = start(column);
            let strength = self.transform(|number| sample(start + number as isize).unwrap_or_default());
            for (y, &frequency) in rows.iter().enumerate() {
                let decibels = 10.0 * (strength(frequency) + 1e-7).log10();
                let color = color((decibels - FAINTEST) / (LOUDEST - FAINTEST));
                image.pixels[4 * (y * width + x)..][..4].copy_from_slice(&color);
            }
        }
        Some(image)
    }

    /// Gives how strong each frequency is among some samples.
    fn transform(&mut self, sample: impl Fn(usize) -> f32) -> impl Fn(usize) -> f32 {
        let (parts, bits) = (&mut self.parts, SAMPLES.ilog2());
        for (number, weight) in self.window.iter().enumerate() {
            let place = number.reverse_bits() >> (usize::BITS - bits);
            parts[place] = [sample(number) * weight, 0.0];
        }
        for half in (0..bits).map(|bit| 1 << bit) {
            for group in parts.chunks_exact_mut(2 * half) {
                let (evens, odds) = group.split_at_mut(half);
                let turns = self.turns.iter().step_by(SAMPLES / 2 / half);
                for ((even, odd), [cosine, sine]) in evens.iter_mut().zip(odds).zip(turns) {
                    let turned = [odd[0] * cosine - odd[1] * sine, odd[0] * sine + odd[1] * cosine];
                    *odd = [even[0] - turned[0], even[1] - turned[1]];
                    *even = [even[0] + turned[0], even[1] + turned[1]];
                }
            }
        }
        // The second half says the same as the first one.
        |frequency| parts[..SAMPLES / 2].get(frequency).map_or(0.0, |[a, b]| a * a + b * b)
    }
}

/// The color of a sound, from nothing to the strongest.
fn color(strength: f32) -> Pixel {
    let place = strength.clamp(0.0, 1.0) * (COLORS.len() - 1) as f32;
    let first = (place as usize).min(COLORS.len() - 2);
    let [red, green, blue] = std::array::from_fn(|channel| {
        let [from, to] = [COLORS[first][channel], COLORS[first + 1][channel]].map(f32::from);
        (from + (to - from) * (place - first as f32)).round() as u8
    });
    [red, green, blue, 255]
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::testing;

    /// Two seconds: silence, then a note.
    fn note(rate: u32, hertz: f32, start: f32) -> Arc<Sound> {
        let level = |sample: u32| {
            let at = sample as f32 / rate as f32;
            if at < start { 0 } else { (8000.0 * (TAU * hertz * at).sin()) as i16 }
        };
        testing::sound(rate, &(0..2 * rate).map(level).collect::<Vec<_>>())
    }

    #[test]
    fn a_note_shows_at_its_height() {
        for (rate, hertz) in [(48_000, 440.0), (44_100, 2_000.0), (16_000, 5_000.0)] {
            let image = Spectrum::default().draw(&note(rate, hertz, 1.0), 0..200).unwrap();
            assert_eq!((image.width, image.height), (200, ROWS));
            let light = |x: usize, y: usize| image.pixels[4 * (y * 200 + x)];
            assert!((0..ROWS).all(|row| light(50, row) == COLORS[0][0]), "nothing is heard at first");
            let row = (0..ROWS).max_by_key(|&row| light(150, row)).unwrap();
            let share = 1.0 - row as f32 / (ROWS - 1) as f32;
            let shown = LOWEST + share.powf(1.5) * (HIGHEST - LOWEST);
            assert!((shown - hertz).abs() < 0.06 * hertz + 40.0, "{hertz} Hz shows at {shown}");
        }
    }

    #[test]
    fn finds_where_someone_starts_to_speak() {
        let sound = note(48_000, 300.0, 0.7);
        let volumes = volumes(&sound.mono(0..sound.length).unwrap(), sound.rate);
        assert_eq!(volumes.len(), 200);
        assert_eq!(starts(&volumes), [0.7]);
        assert!(ends(&volumes).is_empty(), "it is heard until the end");
        let backwards: Vec<_> = volumes.iter().rev().copied().collect();
        let ends = ends(&backwards);
        assert!(ends.len() == 1 && (ends[0] - 1.3).abs() < 1e-9, "{ends:?}");
        assert!(starts(&[-90.0; 50]).is_empty());
        assert!(starts(&[]).is_empty());
    }

    #[test]
    fn the_wave_keeps_its_ends() {
        let levels = levels(&[0.5, -0.25, 0.0, 0.1], 1600);
        assert_eq!(levels, [[-0.25, 0.5], [0.0, 0.1]]);
        // A rate that cannot be cut in equal parts loses nothing.
        let count: usize = parts(&vec![0.0; 50_000], 44_100, LEVELS).map(<[f32]>::len).sum();
        assert_eq!(count, 50_000);
    }
}
