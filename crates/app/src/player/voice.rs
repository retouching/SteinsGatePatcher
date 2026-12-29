//! Reads a sound at some speed, without making it higher or lower.
//!
//! At another speed than the usual one, the sound is made of short pieces that fade into each other. Each piece is taken
//! near the place where the video is, where it looks most like what follows the piece before.

use std::f64::consts::PI;

use sgp_engine::bink::Sound;

/// Length of a piece, in seconds.
const PIECE: f64 = 0.02;
/// How far from its place a piece can be taken, in seconds. It is enough for a sound of 50 Hz to fall in step.
const REACH: f64 = 0.01;
/// One sample out of so many is compared.
const EVERY: usize = 4;

/// Where a sound is being read. The places are in samples of the video.
#[derive(Clone)]
pub struct Voice {
    /// The next one to give.
    pub place: f64,
    /// Where the piece that goes away and the one that comes start.
    pieces: [f64; 2],
    /// How many samples of them were given.
    given: f64,
}

impl Voice {
    pub fn new(place: f64) -> Self {
        Self { place, pieces: [place; 2], given: 0.0 }
    }

    /// The left and the right level, then it goes on by `step` samples of sound, which are `speed` times more of the
    /// video. Nothing, and no move, while this part of the sound is not read yet.
    pub fn next(&mut self, sound: &Sound, step: f64, speed: f64) -> Option<[f32; 2]> {
        if speed == 1.0 {
            let level = between(sound, self.place)?;
            self.place += step;
            return Some(level);
        }
        let length = (PIECE * f64::from(sound.rate)).round();
        if self.given >= length {
            let former = self.pieces[1] + length;
            self.pieces = [former, alike(sound, former as usize, self.place, length as usize)?];
            self.given -= length;
        }
        let [old, new] = self.pieces.map(|piece| between(sound, piece + self.given));
        let (old, new) = (old?, new?);
        let share = ((1.0 - (PI * self.given / length).cos()) / 2.0) as f32;
        self.given += step;
        self.place += step * speed;
        Some([0, 1].map(|channel| old[channel] + (new[channel] - old[channel]) * share))
    }
}

/// The level between two samples.
fn between(sound: &Sound, place: f64) -> Option<[f32; 2]> {
    let (first, share) = (place as usize, place.fract() as f32);
    let (a, b) = (sound.at(first)?, sound.at(first + 1)?);
    Some([0, 1].map(|channel| a[channel] + (b[channel] - a[channel]) * share))
}

/// The place around another one where the sound looks most like the one that starts at `wanted`.
fn alike(sound: &Sound, wanted: usize, around: f64, length: usize) -> Option<f64> {
    let reach = (REACH * f64::from(sound.rate)) as usize;
    let start = (around as usize).saturating_sub(reach);
    let wanted = sound.mono(wanted..wanted + length)?;
    let near = sound.mono(start..start + 2 * reach + length)?;
    let likeness = |at: usize| {
        let pairs = wanted.iter().zip(&near[at..]).step_by(EVERY);
        let (product, energy) = pairs.fold((0.0, 1e-9), |(product, energy), (a, b)| (product + a * b, energy + b * b));
        product / f32::sqrt(energy)
    };
    // The middle first: in a silence, every place is as good.
    let better = |best: (usize, f32), at: usize| {
        let found = likeness(at);
        if found > best.1 { (at, found) } else { best }
    };
    let best = (0..=2 * reach).step_by(EVERY).fold((reach, likeness(reach)), better);
    let close = best.0.saturating_sub(EVERY - 1)..=(best.0 + EVERY - 1).min(2 * reach);
    Some((start + close.fold(best, better).0) as f64)
}

#[cfg(test)]
mod tests {
    use sgp_engine::testing;

    use super::*;

    /// How many times a second a sound goes from below zero to above it, and its quietest 10 ms compared with its loudest.
    fn heard(levels: &[f32], rate: usize) -> (f64, f32) {
        let crossings = levels.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
        let loudest = |part: &[f32]| part.iter().fold(0.0f32, |loudest, level| loudest.max(level.abs()));
        let parts = || levels.chunks_exact(rate / 100).map(loudest);
        let evenness = parts().fold(1.0, f32::min) / parts().fold(0.0, f32::max);
        (crossings as f64 * rate as f64 / levels.len() as f64, evenness)
    }

    #[test]
    fn another_speed_keeps_the_height_of_the_sound() {
        let rate = 48_000;
        let wave = |tone: f64| {
            let level = move |place: usize| (place as f64 / f64::from(rate) * tone * 2.0 * PI).sin() * 16_000.0;
            testing::sound(rate, &(0..2 * rate as usize).map(|place| level(place) as i16).collect::<Vec<_>>())
        };
        for tone in [110.0, 440.0, 3000.0] {
            let sound = wave(tone);
            for speed in [0.5, 0.75, 1.0, 1.5] {
                let mut voice = Voice::new(4800.0);
                let levels: Vec<_> = (0..48_000).map(|_| voice.next(&sound, 1.0, speed).unwrap()[0]).collect();
                let (found, evenness) = heard(&levels, 48_000);
                assert!((found - tone).abs() < 0.01 * tone + 1.0, "{tone} at {speed}: {found}");
                assert!(evenness > 0.9, "{tone} at {speed}: {evenness}");
                assert!((voice.place - (4800.0 + 48_000.0 * speed)).abs() < 0.1);
            }
        }
    }

    #[test]
    fn the_usual_speed_gives_the_samples_as_they_are() {
        let levels: Vec<_> = (0..3000).map(|place| place as i16).collect();
        let sound = testing::sound(1000, &levels);
        let mut voice = Voice::new(990.0);
        for place in 990..2000 {
            assert_eq!(voice.next(&sound, 1.0, 1.0), Some([place as f32 / 32768.0; 2]));
        }
        // A card with twice more samples.
        assert_eq!(voice.next(&sound, 0.5, 1.0), Some([2000.0 / 32768.0; 2]));
        assert_eq!(voice.next(&sound, 0.5, 1.0), Some([2000.5 / 32768.0; 2]));
    }

    #[test]
    fn the_ends_of_a_sound_are_no_trouble() {
        let sound = testing::sound(1000, &[500; 300]);
        for (start, speed) in [(0.0, 0.5), (280.0, 1.5), (299.0, 1.0), (5000.0, 0.75)] {
            let mut voice = Voice::new(start);
            assert!((0..500).all(|_| voice.next(&sound, 1.0, speed).is_some()));
        }
    }
}
