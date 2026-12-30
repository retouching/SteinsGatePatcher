//! Writes the pictures of a video again, one after the other, with something above them.

use std::path::{Path, PathBuf};

use super::decoder::Decoder;
use super::decoder::notes::Notes;
use super::decoder::writer::Goal;
use super::picture::{Layout, Picture};
use super::{Fault, Ink, Video, open};
use crate::error::Result;
use crate::image::Image;

/// A video whose pictures are written again.
pub(crate) struct Rewriter {
    path: PathBuf,
    video: Video,
    layout: Layout,
    decoder: Decoder,
    notes: Notes,
    data: Vec<u8>,
    /// The last picture, then room for the next one: the official ones, and those that were written.
    official: [Picture; 2],
    own: [Picture; 2],
    /// The macroblocks of the last picture that are not the official ones.
    is_changed: Vec<bool>,
    next: usize,
}

/// What goes above a picture.
#[derive(Clone, Copy)]
pub(crate) struct Above<'a> {
    pub ink: Option<&'a Ink>,
    /// The picture before has the same ink.
    pub is_still: bool,
    /// The next picture has the same ink.
    pub stays: bool,
}

impl Rewriter {
    pub fn open(path: &Path) -> Result<Self> {
        let video = open(path)?;
        let setup = video.header.setup;
        let (layout, decoder) = (Layout::new(&setup), Decoder::new(setup));
        let blank = || [decoder.blank(), decoder.blank()];
        let (official, own, notes) = (blank(), blank(), Notes::new(&decoder));
        let is_changed = vec![false; layout.mb_cols * layout.mb_rows];
        Ok(Self {
            path: path.to_owned(),
            video,
            layout,
            decoder,
            notes,
            data: Vec::new(),
            official,
            own,
            is_changed,
            next: 0,
        })
    }

    /// Goes to a picture that needs nothing before it.
    pub fn start(&mut self, key: usize) {
        self.next = key;
    }

    /// Takes an image whose left and top are at a place of the pictures. Nothing if it is transparent.
    pub fn ink(&self, image: &Image, place: (usize, usize)) -> Option<Ink> {
        Ink::new(&self.layout, image, place)
    }

    /// Whether the last picture is the official one.
    pub fn is_official(&self) -> bool {
        !self.is_changed.contains(&true)
    }

    /// Writes the next picture. Nothing if it stays as it is.
    pub fn advance(&mut self, above: Above) -> Result<Option<Vec<u8>>> {
        let result = self.write(above);
        self.next += 1;
        result.map_err(|fault| fault.of(&self.path))
    }

    fn write(&mut self, Above { ink, is_still, stays }: Above) -> Result<Option<Vec<u8>>, Fault> {
        let is_key = self.video.header.is_key(self.next);
        let was_official = self.is_official();
        let is_written = ink.is_some() || !(is_key || was_official);
        let (before, official) = self.official.split_at_mut(1);
        let notes = is_written.then_some(&mut self.notes);
        let drawn = self
            .video
            .picture(self.next, &mut self.data)
            .and_then(|()| self.decoder.draw(&self.data, is_key, &before[0], &mut official[0], notes));
        match drawn {
            // As in the game, the picture before stays.
            Err(Fault::Bad(_)) => return Ok(None),
            drawn => drawn?,
        }
        self.official.swap(0, 1);
        if !is_written {
            self.is_changed.fill(false);
            return Ok(None);
        }
        let [official, before] = &self.official;
        let (own, to) = self.own.split_at_mut(1);
        let goal = Goal {
            packet: &self.data,
            is_key,
            official,
            from: if was_official { before } else { &own[0] },
            ink,
            // A key picture has to say everything again.
            is_still: is_still && !is_key,
            stays,
        };
        let packet = self.decoder.rewrite(&goal, &mut self.notes, &mut to[0], &mut self.is_changed)?;
        self.own.swap(0, 1);
        Ok(Some(packet))
    }
}
