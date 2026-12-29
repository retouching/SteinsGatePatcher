// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 fxd0h <weimaraner@gmail.com>
// Changed in December 2026: the first coding of the coefficients, a transform for any processor, samples as f32.

//! The sound of a Bink 2 file: Bink Audio with a cosine transform. From binkr-audio 0.5.0, which reads the second coding
//! of the coefficients. The videos of the game have the first one.

use std::f64::consts::PI;

use super::Fault;

/// Run lengths in units of eight coefficients.
const RUN_UNITS: [usize; 16] = [2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64];
/// Lower band edges in Hz.
const EDGES_HZ: [usize; 25] = [
    0, 100, 200, 300, 400, 510, 630, 770, 920, 1080, 1270, 1480, 1720, 2000, 2320, 2700, 3150, 3700, 4400, 5300, 6400,
    7700, 9500, 12000, 15500,
];
/// The largest scale of a band.
const LAST_SCALE: u32 = 95;
/// Most samples of one packet, all channels together: ten seconds of stereo at 48 kHz.
const MOST_SAMPLES: usize = 960_000;

/// How the coefficients are written: bit 18 of the flags of the file tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coding {
    /// Bands of 8 bits, and each sign just after its coefficient.
    First,
    /// Bands of 7 bits, and the signs of a run after all its coefficients.
    Second,
}

/// A track, as the header of the file describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    /// Samples per second and channel.
    pub rate: u32,
    pub channels: usize,
    pub coding: Coding,
}

pub struct Decoder {
    track: Track,
    /// Length of the transform.
    len: usize,
    /// Samples per channel shared by two neighbouring blocks.
    fade: usize,
    /// First coefficient of every band, then the length.
    starts: Vec<usize>,
    transform: Transform,
    /// The end of the last block of each channel, which fades into the next one.
    kept: Option<Vec<Vec<f32>>>,
}

struct Bits<'a> {
    body: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// Up to 32 bits, the first one lowest.
    fn take(&mut self, count: usize) -> Result<u32, Fault> {
        let end = self.at + count;
        if end > 8 * self.body.len() {
            return Err(Fault::Bad("a sound is damaged"));
        }
        let mut bytes = [0; 8];
        let from = &self.body[self.at / 8..];
        let length = from.len().min(8);
        bytes[..length].copy_from_slice(&from[..length]);
        let value = u64::from_le_bytes(bytes) >> (self.at % 8);
        self.at = end;
        Ok((value & ((1 << count) - 1)) as u32)
    }

    fn flag(&mut self) -> Result<bool, Fault> {
        Ok(self.take(1)? == 1)
    }

    /// A number with an exponent of 5 bits and a mantissa of 23.
    fn float(&mut self) -> Result<f32, Fault> {
        let exponent = self.take(5)? as i32;
        let value = self.take(23)? as f32 * 2f32.powi(exponent - 23);
        Ok(if self.flag()? { -value } else { value })
    }
}

/// How many samples a packet gives, all channels together. It is written in its first bytes. None when it cannot be true.
pub fn samples_of(head: [u8; 4]) -> usize {
    Some(u32::from_le_bytes(head) as usize / 2).filter(|&samples| samples <= MOST_SAMPLES).unwrap_or(0)
}

impl Decoder {
    pub fn new(track: Track) -> Result<Self, Fault> {
        if !(1..=2).contains(&track.channels) || !(8_000..=96_000).contains(&track.rate) {
            return Err(Fault::Bad("unknown kind of sound"));
        }
        let len = match track.rate {
            0..22_050 => 512,
            22_050..44_100 => 1024,
            _ => 2048,
        };
        let half_rate = track.rate.div_ceil(2) as usize;
        let edges = EDGES_HZ.iter().filter(|&&hz| hz < half_rate);
        let mut starts: Vec<_> = edges.map(|hz| 2 * (hz * (len / 2) / half_rate).max(1)).collect();
        starts.push(len);
        Ok(Self { track, len, fade: len / 16, starts, transform: Transform::new(len), kept: None })
    }

    /// To call before a packet that does not follow the last one.
    pub fn reset(&mut self) {
        self.kept = None;
    }

    /// Adds the samples of a packet to `out`, one channel after the other for each instant.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<(), Fault> {
        if packet.is_empty() {
            return Ok(());
        }
        let (head, body) = packet.split_first_chunk().ok_or(Fault::Bad("a sound is damaged"))?;
        let samples = samples_of(*head);
        let channels = self.track.channels;
        let fresh = self.len - self.fade;
        let end = out.len() + samples;
        let mut bits = Bits { body, at: 0 };
        while out.len() < end {
            bits.take(2)?;
            let mut block = Vec::with_capacity(channels);
            for _ in 0..channels {
                let mut wave = self.coefficients(&mut bits)?;
                self.transform.run(&mut wave);
                block.push(wave);
            }
            bits.at = bits.at.next_multiple_of(32);
            if let Some(kept) = &self.kept {
                let whole = (channels * self.fade) as f32;
                for (channel, (wave, before)) in block.iter_mut().zip(kept).enumerate() {
                    for (i, (new, old)) in wave.iter_mut().zip(before).enumerate() {
                        let share = (channels * i + channel) as f32 / whole;
                        *new = *new * share + old * (1.0 - share);
                    }
                }
            }
            for i in 0..fresh {
                out.extend(block.iter().map(|wave| wave[i]));
            }
            self.kept = Some(block.iter().map(|wave| wave[fresh..].to_vec()).collect());
        }
        out.truncate(end);
        Ok(())
    }

    fn coefficients(&self, bits: &mut Bits) -> Result<Vec<f32>, Fault> {
        let mut values = vec![0.0; self.len];
        values[0] = bits.float()?;
        values[1] = bits.float()?;
        let width = if self.track.coding == Coding::First { 8 } else { 7 };
        let bands = self.starts.len() - 1;
        let scales = (0..bands)
            .map(|_| Ok(10f64.powf(0.0664 * f64::from(bits.take(width)?.min(LAST_SCALE))) as f32))
            .collect::<Result<Vec<_>, Fault>>()?;
        let (mut at, mut band) = (2, 0);
        while at < self.len {
            let units = if bits.flag()? { RUN_UNITS[bits.take(4)? as usize] } else { 1 };
            let end = (at + 8 * units).min(self.len);
            let width = bits.take(4)? as usize;
            if width > 0 {
                for value in &mut values[at..end] {
                    *value = bits.take(width)? as f32;
                    if self.track.coding == Coding::First && *value != 0.0 && bits.flag()? {
                        *value = -*value;
                    }
                }
                if self.track.coding == Coding::Second {
                    for value in values[at..end].iter_mut().filter(|value| **value != 0.0) {
                        if bits.flag()? {
                            *value = -*value;
                        }
                    }
                }
                for (i, value) in values[at..end].iter_mut().enumerate() {
                    while self.starts[band + 1] <= at + i {
                        band += 1;
                    }
                    *value *= scales[band];
                }
            }
            at = end;
        }
        Ok(values)
    }
}

/// The inverse cosine transform, through a complex one of half its length:
/// `y[t] = 2 / √N · (X[0] + Σ X[k] cos(πk(2t + 1) / 2N))`, from 16-bit levels to -1..1.
struct Transform {
    /// `e^(iπk / 2N)` for the coefficients.
    turns: Vec<(f32, f32)>,
    /// `e^(2πik / N)`, for the way from a real signal to a complex one, then for its steps.
    steps: Vec<(f32, f32)>,
    /// Where each point goes before the first step.
    order: Vec<usize>,
    points: Vec<(f32, f32)>,
    scale: f32,
}

fn times((a, b): (f32, f32), (c, d): (f32, f32)) -> (f32, f32) {
    (a * c - b * d, a * d + b * c)
}

impl Transform {
    fn new(len: usize) -> Self {
        let half = len / 2;
        let turn = |angle: f64| (angle.cos() as f32, angle.sin() as f32);
        let shift = usize::BITS - half.ilog2();
        Self {
            turns: (0..=half).map(|k| turn(PI * k as f64 / (2 * len) as f64)).collect(),
            steps: (0..half).map(|k| turn(2.0 * PI * k as f64 / len as f64)).collect(),
            order: (0..half).map(|i| i.reverse_bits() >> shift).collect(),
            points: vec![(0.0, 0.0); half],
            scale: (2.0 / (len as f64).sqrt() / 32768.0) as f32,
        }
    }

    fn run(&mut self, values: &mut [f32]) {
        let len = values.len();
        let half = len / 2;
        // Spectrum of the samples in the order 0 2 4 … 5 3 1: V[k] = ½ e^(iπk / 2N) (X[k] − i X[N − k]).
        let spectrum = |k: usize| {
            if k == 0 {
                return (values[0], 0.0);
            }
            let (re, im) = times(self.turns[k], (values[k], -values[len - k]));
            (0.5 * re, 0.5 * im)
        };
        for k in 0..half {
            // V[k + M] is the conjugate of V[M − k].
            let (a, b) = (spectrum(k), spectrum(half - k));
            let b = (b.0, -b.1);
            let (re, im) = times(self.steps[k], (a.0 - b.0, a.1 - b.1));
            self.points[self.order[k]] = (a.0 + b.0 - im, a.1 + b.1 + re);
        }
        let mut size = 2;
        while size <= half {
            let stride = len / size;
            for group in self.points.chunks_exact_mut(size) {
                let (low, high) = group.split_at_mut(size / 2);
                for (i, (low, high)) in low.iter_mut().zip(high).enumerate() {
                    let turned = times(self.steps[i * stride], *high);
                    (*low, *high) = ((low.0 + turned.0, low.1 + turned.1), (low.0 - turned.0, low.1 - turned.1));
                }
            }
            size *= 2;
        }
        for n in 0..half / 2 {
            let (from, back) = (self.points[n], self.points[half - 1 - n]);
            values[4 * n] = self.scale * from.0;
            values[4 * n + 1] = self.scale * back.1;
            values[4 * n + 2] = self.scale * from.1;
            values[4 * n + 3] = self.scale * back.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transform_is_its_sum() {
        for len in [512, 1024, 2048] {
            let mut seed = 1u32;
            let values: Vec<f32> = (0..len)
                .map(|i| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 16) as f32 / (1.0 + i as f32)
                })
                .collect();
            let mut waves = values.clone();
            Transform::new(len).run(&mut waves);
            for (t, wave) in waves.iter().enumerate().step_by(7) {
                let angle = |k: usize| PI * (k * (2 * t + 1)) as f64 / (2 * len) as f64;
                let sum: f64 = (0..len).map(|k| f64::from(values[k]) * angle(k).cos()).sum();
                let exact = 2.0 / (len as f64).sqrt() * sum / 32768.0;
                assert!((f64::from(*wave) - exact).abs() < 1e-4, "{len} {t} {wave} {exact}");
            }
        }
    }
}
