//! The whole sound of a video in memory, for whoever plays it or draws it.

use std::iter::Enumerate;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::vec::IntoIter;

use super::sound::Decoder;
use super::{Fault, Video, open};
use crate::error::Result;

/// How much longer than its pictures the sound can be, in seconds. Beyond, its sizes are wrong.
const MOST_AFTER: usize = 60;

/// The samples of a video. They come second by second, from the first one to the last one.
pub struct Sound {
    /// Samples of a channel in a second.
    pub rate: u32,
    pub channels: usize,
    /// Samples of a channel.
    pub length: usize,
    /// One second in each.
    parts: Vec<OnceLock<Box<[i16]>>>,
    damaged: AtomicUsize,
}

/// Reads a sound, one second after the other.
pub struct Loading {
    sound: Arc<Sound>,
    video: Video,
    decoder: Decoder,
    /// Samples that come with each picture, all channels together.
    sizes: Enumerate<IntoIter<usize>>,
    data: Vec<u8>,
    samples: Vec<f32>,
    /// The next part to fill.
    part: usize,
}

impl Sound {
    /// Opens the sound of a video, if it has one. Nothing of it is read before `Loading::read_on`.
    pub fn open(path: &Path) -> Result<Option<Loading>> {
        let mut video = open(path)?;
        Self::prepare(&mut video).map_err(|fault| fault.of(path)).map(|prepared| {
            let (sound, decoder, sizes) = prepared?;
            let sizes = sizes.into_iter().enumerate();
            Some(Loading { sound: sound.into(), video, decoder, sizes, data: Vec::new(), samples: Vec::new(), part: 0 })
        })
    }

    /// The sound of a video, read to its end.
    pub fn read(path: &Path) -> Result<Option<Arc<Self>>> {
        Ok(Self::open(path)?.map(|mut loading| {
            while loading.read_on() {}
            loading.sound
        }))
    }

    /// A sound with one channel, for the tests.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn of(rate: u32, levels: &[i16]) -> Self {
        let parts = levels.chunks(rate as usize).map(|part| OnceLock::from(Box::from(part))).collect();
        Self { rate, channels: 1, length: levels.len(), parts, damaged: AtomicUsize::new(0) }
    }

    fn prepare(video: &mut Video) -> Result<Option<(Self, Decoder, Vec<usize>)>, Fault> {
        let Some(track) = video.header.track else { return Ok(None) };
        let decoder = Decoder::new(track)?;
        let sizes = video.samples()?;
        let length = sizes.iter().sum::<usize>() / track.channels;
        let rate = track.rate as usize;
        if length / rate > video.header.duration().as_secs() as usize + MOST_AFTER {
            return Err(Fault::Bad("the sound is much longer than the video"));
        }
        let parts = (0..length.div_ceil(rate)).map(|_| OnceLock::new()).collect();
        let sound = Self { rate: track.rate, channels: track.channels, length, parts, damaged: AtomicUsize::new(0) };
        Ok(Some((sound, decoder, sizes)))
    }

    /// The left and the right level at some place, from -1 to 1, or nothing while they are not read yet. It is silent
    /// after the end.
    pub fn at(&self, place: usize) -> Option<[f32; 2]> {
        if place >= self.length {
            return Some([0.0; 2]);
        }
        let part = self.parts[place / self.rate as usize].get()?;
        let first = place % self.rate as usize * self.channels;
        let level = |channel: usize| part.get(first + channel).map_or(0.0, |&level| f32::from(level) / 32768.0);
        Some([level(0), level(self.channels - 1)])
    }

    /// The channels mixed together between two places, to draw them. Nothing while a part of them is not read yet.
    pub fn mono(&self, places: Range<usize>) -> Option<Vec<f32>> {
        places.map(|place| self.at(place).map(|[left, right]| (left + right) / 2.0)).collect()
    }

    /// How many samples of a channel are read, from the first one.
    pub fn loaded(&self) -> usize {
        let parts = self.parts.iter().take_while(|part| part.get().is_some()).count();
        (parts * self.rate as usize).min(self.length)
    }

    /// Packets that could not be read: they are silent.
    pub fn damaged(&self) -> usize {
        self.damaged.load(Ordering::Relaxed)
    }

    /// Bytes in memory once it is read.
    pub fn size(&self) -> usize {
        2 * self.length * self.channels
    }
}

impl Loading {
    pub fn sound(&self) -> &Arc<Sound> {
        &self.sound
    }

    /// Reads one second more. Says whether something was left.
    pub fn read_on(&mut self) -> bool {
        let Some(part) = self.sound.parts.get(self.part) else { return false };
        let room = self.sound.rate as usize * self.sound.channels;
        while self.samples.len() < room
            && let Some((picture, size)) = self.sizes.next()
        {
            let end = self.samples.len() + size;
            let read = self.video.sound(picture, &mut self.data);
            if read.and_then(|()| self.decoder.decode(&self.data, &mut self.samples)).is_err() {
                self.sound.damaged.fetch_add(1, Ordering::Relaxed);
                self.decoder.reset();
            }
            self.samples.resize(end, 0.0);
        }
        let level = |sample: f32| (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        let samples = self.samples.drain(..room.min(self.samples.len()));
        let _ = part.set(samples.map(level).collect());
        self.part += 1;
        true
    }
}
