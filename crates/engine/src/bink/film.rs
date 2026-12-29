//! The pictures of a video, one after the other or one alone. Each one is made from the one before, except the key
//! pictures. These can be minutes apart: whoever jumps a lot keeps some pictures on the way, to start from them.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use super::decoder::Decoder;
use super::picture::Picture;
use super::{Fault, Header, Video, open, pixels};
use crate::canvas::Canvas;
use crate::error::Result;
use crate::image::{Area, Image};
use crate::progress::Progress;
use crate::videos::{Gray, Images};

/// Where a thumbnail is looked for: one picture out of `STEP`, among the first ones.
const STEP: usize = 15;
const FIRST_ONES: usize = 600;
/// How far the levels of a picture are from their average, when there is something to see. Most often: 40 to 80.
const CONTRAST: f64 = 40.0;
/// One picture out of `GAP` is kept when they are asked in any order, and no more than `MOST_KEPT`.
const GAP: usize = 64;
const MOST_KEPT: usize = 32;

/// A video that is open to draw its pictures.
pub struct Film {
    path: PathBuf,
    video: Video,
    decoder: Decoder,
    /// The data of a picture.
    data: Vec<u8>,
    still: Still,
    next: Picture,
    /// Pictures to start from when someone goes back, the last ones that were drawn at the end.
    pub(super) kept: VecDeque<Still>,
}

/// A picture as the next one needs it.
#[derive(Clone)]
pub struct Still {
    /// Nothing before the first one.
    number: Option<usize>,
    pub(super) picture: Picture,
    is_damaged: bool,
}

impl Still {
    pub fn number(&self) -> Option<usize> {
        self.number
    }

    /// Some data could not be read, in this picture or in one that it was made from.
    pub fn is_damaged(&self) -> bool {
        self.is_damaged
    }

    /// Bytes that it takes.
    pub fn size(&self) -> usize {
        self.picture.size()
    }
}

impl Film {
    pub fn open(path: &Path) -> Result<Self> {
        let video = open(path)?;
        let decoder = Decoder::new(video.header.setup);
        let still = Still { number: None, picture: decoder.blank(), is_damaged: false };
        let (next, data, kept) = (decoder.blank(), Vec::new(), VecDeque::new());
        Ok(Self { path: path.to_owned(), video, decoder, data, still, next, kept })
    }

    /// Draws each picture with several threads, for someone who waits for it.
    pub fn in_a_hurry(mut self) -> Self {
        self.decoder.is_shared = true;
        self
    }

    pub fn header(&self) -> &Header {
        &self.video.header
    }

    /// The last picture that was drawn.
    pub fn still(&self) -> &Still {
        &self.still
    }

    /// Draws the picture that follows. When its data cannot be read, the one before stays, as in the game.
    pub fn advance(&mut self) -> Result<()> {
        let number = self.still.number.map_or(0, |number| number + 1);
        let is_key = self.video.header.is_key(number);
        let drawn = self
            .video
            .picture(number, &mut self.data)
            .and_then(|()| self.decoder.decode(&self.data, is_key, &self.still.picture, &mut self.next));
        match drawn {
            Ok(()) => {
                std::mem::swap(&mut self.still.picture, &mut self.next);
                self.still.is_damaged &= !is_key;
            }
            Err(Fault::Bad(_)) => self.still.is_damaged = true,
            Err(fault) => return Err(fault.of(&self.path)),
        }
        self.still.number = Some(number);
        Ok(())
    }

    /// Takes the shortest way to a picture: from here, from a key picture, or from one that was kept. Gives how many
    /// pictures there are to draw, this one included.
    pub fn approach(&mut self, number: usize, kept: Option<&Still>) -> usize {
        let here = self.still.number.filter(|&here| here <= number);
        let kept = kept.filter(|kept| kept.number > here && kept.number <= Some(number));
        let after = |place: Option<usize>| place.map_or(0, |place| place + 1);
        // A key picture needs nothing before it, and the first one always is one.
        let first = after(kept.map_or(here, |kept| kept.number));
        if let Some(key) = (first..=number).rev().find(|&key| self.video.header.is_key(key)) {
            self.still.number = key.checked_sub(1);
        } else if let Some(kept) = kept {
            self.still.clone_from(kept);
        }
        number + 1 - after(self.still.number)
    }

    /// Goes to a picture and draws it.
    pub fn go_to(&mut self, number: usize) -> Result<()> {
        for _ in 0..self.approach(number, None) {
            self.advance()?;
        }
        Ok(())
    }

    /// Gets ready to follow something from a picture. It can be minutes after the last one that needs nothing before it,
    /// and someone can give up meanwhile.
    pub fn reach(&mut self, number: usize, progress: &Progress) -> Result<()> {
        /// Pictures drawn before looking at whether someone still waits.
        const STEP: usize = 256;
        let key = (0..=number).rev().find(|&key| self.header().is_key(key)).unwrap_or(0);
        for number in (key..=number).step_by(STEP) {
            self.gray(number as u32)?;
            progress.check()?;
        }
        Ok(())
    }

    /// Writes the pixels of the last picture, in RGBA.
    pub fn paint(&self, pixels: &mut Vec<u8>) {
        let setup = self.video.header.setup;
        pixels.resize(4 * setup.width * setup.height, 0);
        pixels::paint(&self.still.picture, &setup, pixels);
    }

    /// A picture alone, in its real size. The next ones come faster.
    pub fn image(&mut self, number: usize) -> Result<Image> {
        self.go_to(number.min(self.header().count() - 1))?;
        let mut pixels = Vec::new();
        self.paint(&mut pixels);
        Ok(Image { width: self.header().width(), height: self.header().height(), pixels })
    }

    /// A picture that shows what the video is, as large as it can be in some room. Many videos start in the dark or with a
    /// flash: it is the first one with enough contrast.
    pub fn thumbnail(&mut self, room: (usize, usize)) -> Result<Image> {
        let (mut pixels, mut best) = (Vec::new(), -1.0);
        for number in (0..self.header().count().min(FIRST_ONES)).step_by(STEP) {
            self.go_to(number)?;
            let contrast = contrast(&self.still.picture);
            if contrast > best {
                self.paint(&mut pixels);
                best = contrast;
            }
            if contrast > CONTRAST {
                break;
            }
        }
        Ok(self.reduce(&pixels, room))
    }

    /// The last picture that was drawn, as large as it can be in some room.
    pub fn small(&self, room: (usize, usize)) -> Image {
        let mut pixels = Vec::new();
        self.paint(&mut pixels);
        self.reduce(&pixels, room)
    }

    fn reduce(&self, pixels: &[u8], room: (usize, usize)) -> Image {
        let size = (self.header().width(), self.header().height());
        let mut canvas = Canvas::new(size, room);
        if let Some((mut reducer, _)) = canvas.fit_at(Area(0, 0, size.0 as i32, size.1 as i32), (0, 0)).reducer() {
            pixels.as_chunks().0.chunks_exact(size.0).for_each(|row| reducer.push(row));
            canvas.lay(&reducer.finish());
        }
        canvas.finish()
    }
}

/// To follow something, which goes back in the video by groups of pictures.
impl Images for Film {
    fn gray(&mut self, number: u32) -> Result<Gray<'_>> {
        let number = number as usize;
        if number >= self.header().count() {
            return Err(Fault::Bad("it has no such picture").of(&self.path));
        }
        let mut kept = std::mem::take(&mut self.kept);
        let closest = kept.iter().filter(|kept| kept.number <= Some(number)).max_by_key(|kept| kept.number);
        for _ in 0..self.approach(number, closest) {
            self.advance()?;
            let here = self.still.number;
            if here.is_some_and(|here| here.is_multiple_of(GAP)) && kept.iter().all(|kept| kept.number != here) {
                if kept.len() == MOST_KEPT {
                    kept.pop_front();
                }
                kept.push_back(self.still.clone());
            }
        }
        self.kept = kept;
        let (width, height, picture) = (self.header().width(), self.header().height(), &self.still.picture);
        Ok(Gray { width, height, pitch: picture.pitch[0], pixels: &picture.planes[0] })
    }
}

fn contrast(picture: &Picture) -> f64 {
    // A few levels are enough.
    let levels = || picture.planes[0].iter().step_by(7).map(|&level| f64::from(level));
    let count = levels().count() as f64;
    let average = levels().sum::<f64>() / count;
    (levels().map(|level| (level - average).powi(2)).sum::<f64>() / count).sqrt()
}
