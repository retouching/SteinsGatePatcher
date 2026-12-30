//! What a decoder keeps of a picture for the one that writes it again.

use super::{Decoder, Known, Marks, Mb, PLANES, Picture};

pub struct Notes {
    /// The picture before its edges are smoothed.
    pub(super) before: Picture,
    pub(super) mbs: Vec<Mb>,
    pub(super) marks: Marks,
    /// Where the first macroblock starts, after the marks.
    pub(super) start: usize,
    pub(super) of: Vec<Note>,
}

/// Where a macroblock is in the bits of its slice, and what was known before it.
#[derive(Clone, Copy, Default)]
pub struct Note {
    pub from: u32,
    pub to: u32,
    pub known: Known,
    pub parts: Parts,
}

/// What a macroblock says of a plane.
#[derive(Clone, Copy, Default)]
pub struct Part {
    /// The blocks that have levels.
    pub coded: u16,
    /// Which of the two codes these levels have.
    pub is_first: bool,
    pub has_averages: bool,
    /// The bits of the levels.
    pub from: u32,
    pub to: u32,
}

pub type Parts = [Part; PLANES];

impl Notes {
    pub fn new(decoder: &Decoder) -> Self {
        let mbs = decoder.mbs.clone();
        let of = vec![Note::default(); mbs.len()];
        Self { before: decoder.blank(), mbs, marks: Marks::default(), start: 0, of }
    }
}
