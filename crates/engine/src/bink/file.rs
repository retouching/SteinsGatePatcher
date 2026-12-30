// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 fxd0h <weimaraner@gmail.com>
// Changed in December 2026: reads the file one packet at a time, with its rate and its sound.

//! The file: its header, then one packet for each picture, with the sound before the picture. From binkr-core 0.5.0.

use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::time::Duration;

use super::sound::{self, Coding, Track};
use super::{Fault, Setup};

pub(super) mod copy;

/// Most pictures: ten hours at 30 a second.
const MOST_PICTURES: usize = 1_080_000;
const MOST_TRACKS: usize = 16;
/// Most bytes of one packet.
const MOST_BYTES: u64 = 64 << 20;

/// What a video says of itself.
#[derive(Clone, Debug)]
pub struct Header {
    pub(super) setup: Setup,
    /// Pictures in a number of seconds.
    pub rate: (u32, u32),
    /// Only the first one is read.
    pub(super) track: Option<Track>,
    tracks: usize,
    /// Where each packet starts, then where the last one ends. The lowest bit tells the key pictures.
    index: Vec<u32>,
}

pub(crate) struct Video<R> {
    pub header: Header,
    from: R,
}

impl Header {
    pub fn width(&self) -> usize {
        self.setup.width
    }

    pub fn height(&self) -> usize {
        self.setup.height
    }

    pub fn has_sound(&self) -> bool {
        self.track.is_some()
    }

    /// How many pictures there are.
    pub fn count(&self) -> usize {
        self.index.len() - 1
    }

    /// Whether a picture needs nothing before it.
    pub fn is_key(&self, picture: usize) -> bool {
        self.index[picture] & 1 == 1
    }

    pub fn duration(&self) -> Duration {
        self.time_of(self.count())
    }

    /// When a picture starts.
    pub fn time_of(&self, picture: usize) -> Duration {
        let (pictures, seconds) = self.rate;
        let nanos = picture as u128 * u128::from(seconds) * 1_000_000_000;
        // Rounded up, so that this time is never the one of the picture before.
        Duration::from_nanos(nanos.div_ceil(u128::from(pictures)) as u64)
    }

    /// The picture that shows at some time.
    pub fn picture_at(&self, time: Duration) -> usize {
        let (pictures, seconds) = self.rate;
        let picture = time.as_nanos() * u128::from(pictures) / (u128::from(seconds) * 1_000_000_000);
        (picture as usize).min(self.count() - 1)
    }

    /// The pictures that can be drawn without those before: from a key picture to the next one.
    pub(crate) fn passages(&self) -> Vec<Range<usize>> {
        let mut starts: Vec<_> = (0..self.count()).filter(|&picture| self.is_key(picture)).collect();
        starts.push(self.count());
        starts.windows(2).map(|ends| ends[0]..ends[1]).collect()
    }

    /// The size of the file.
    pub(crate) fn length(&self) -> u64 {
        u64::from(self.index[self.count()] & !1)
    }

    /// Where the table of the pictures is.
    fn table(&self) -> usize {
        48 + 12 * self.tracks
    }

    fn place(&self, picture: usize) -> (u64, u64) {
        let start = u64::from(self.index[picture] & !1);
        (start, u64::from(self.index[picture + 1] & !1) - start)
    }
}

fn number(from: &mut impl Read) -> Result<u32, Fault> {
    let mut bytes = [0; 4];
    from.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

impl<R: Read + Seek> Video<R> {
    pub fn open(mut from: R) -> Result<Self, Fault> {
        let length = from.seek(SeekFrom::End(0))?;
        from.seek(SeekFrom::Start(0))?;
        // Each revision has other rules: only the one of the game was compared with what its library shows.
        if number(&mut from)?.to_le_bytes() != *b"KB2j" {
            return Err(Fault::Bad("not a Bink 2 video of the game"));
        }
        let mut words = [0; 10];
        for word in &mut words {
            *word = number(&mut from)?;
        }
        let [_, count, _, _, width, height, pictures, seconds, flags, tracks] = words;
        let (count, tracks) = (count as usize, tracks as usize);
        let is_size = |size: u32| (17..=4096).contains(&size);
        if !(1..=MOST_PICTURES).contains(&count) || tracks > MOST_TRACKS || !is_size(width) || !is_size(height) {
            return Err(Fault::Bad("wrong header"));
        }
        if seconds == 0 || !(1..=1000).contains(&(pictures / seconds)) {
            return Err(Fault::Bad("wrong rate"));
        }
        number(&mut from)?;
        // The largest packets, the formats, then the numbers of the tracks.
        let about = (0..3 * tracks).map(|_| number(&mut from)).collect::<Result<Vec<_>, _>>()?;
        let track = (tracks > 0).then(|| {
            let format = about[tracks];
            Track {
                rate: format & 0xffff,
                channels: 1 + (format >> 29 & 1) as usize,
                coding: if flags >> 18 & 1 == 1 { Coding::Second } else { Coding::First },
            }
        });
        if tracks > 0 && about[tracks] >> 28 & 1 == 0 {
            return Err(Fault::Bad("unknown kind of sound"));
        }
        let mut bytes = vec![0; 4 * (count + 1)];
        from.read_exact(&mut bytes)?;
        let index: Vec<_> = bytes.as_chunks().0.iter().map(|&bytes| u32::from_le_bytes(bytes)).collect();
        let start = u64::from(index[0] & !1);
        let is_in_order = index.windows(2).all(|pair| pair[0] & !1 <= pair[1] & !1);
        let is_whole = u64::from(index[count] & !1) <= length;
        if start < 48 + 12 * tracks as u64 + bytes.len() as u64 || !is_in_order || !is_whole || index[0] & 1 == 0 {
            return Err(Fault::Bad("wrong table of the pictures"));
        }
        let setup = Setup { width: width as usize, height: height as usize, flags, alpha: flags >> 20 & 1 == 1 };
        Ok(Self { header: Header { setup, rate: (pictures, seconds), track, tracks, index }, from })
    }

    /// Puts the data of a picture in `data`.
    pub fn picture(&mut self, picture: usize, data: &mut Vec<u8>) -> Result<(), Fault> {
        let (start, mut left) = self.header.place(picture);
        self.from.seek(SeekFrom::Start(start))?;
        for _ in 0..self.header.tracks {
            let size = self.size_of_the_sound(&mut left)?;
            self.from.seek_relative(size as i64)?;
            left -= size;
        }
        self.read(left, data)
    }

    /// Puts all that comes with a picture in `data`, and gives where the picture starts there.
    pub fn packet(&mut self, picture: usize, data: &mut Vec<u8>) -> Result<usize, Fault> {
        let (start, size) = self.header.place(picture);
        self.from.seek(SeekFrom::Start(start))?;
        self.read(size, data)?;
        let mut rest = &data[..];
        for _ in 0..self.header.tracks {
            let size = number(&mut rest)? as usize;
            rest = rest.get(size..).ok_or(Fault::Bad("a sound is longer than its packet"))?;
        }
        Ok(data.len() - rest.len())
    }

    /// Puts the packet of the first track that comes with a picture in `data`. It can be empty.
    pub fn sound(&mut self, picture: usize, data: &mut Vec<u8>) -> Result<(), Fault> {
        data.clear();
        if self.header.tracks == 0 {
            return Ok(());
        }
        let (start, mut left) = self.header.place(picture);
        self.from.seek(SeekFrom::Start(start))?;
        let size = self.size_of_the_sound(&mut left)?;
        self.read(size, data)
    }

    /// How many samples come with each picture, all channels together.
    pub fn samples(&mut self) -> Result<Vec<usize>, Fault> {
        let mut data = [0; 4];
        let count = if self.header.tracks == 0 { 0 } else { self.header.count() };
        (0..count)
            .map(|picture| {
                let (start, mut left) = self.header.place(picture);
                self.from.seek(SeekFrom::Start(start))?;
                match self.size_of_the_sound(&mut left) {
                    Ok(4..) => {}
                    // Without sound, or damaged: this packet stays silent.
                    Ok(_) | Err(Fault::Bad(_)) => return Ok(0),
                    Err(fault) => return Err(fault),
                }
                self.from.read_exact(&mut data)?;
                Ok(sound::samples_of(data))
            })
            .collect()
    }

    fn size_of_the_sound(&mut self, left: &mut u64) -> Result<u64, Fault> {
        let wrong = Fault::Bad("a sound is longer than its packet");
        let Some(rest) = left.checked_sub(4) else { return Err(wrong) };
        *left = rest;
        let size = u64::from(number(&mut self.from)?);
        if size > rest { Err(wrong) } else { Ok(size) }
    }

    fn read(&mut self, size: u64, data: &mut Vec<u8>) -> Result<(), Fault> {
        if size > MOST_BYTES {
            return Err(Fault::Bad("a packet is too large"));
        }
        data.clear();
        data.resize(size as usize, 0);
        Ok(self.from.read_exact(data)?)
    }
}
