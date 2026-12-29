// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 fxd0h <weimaraner@gmail.com>
// Changed in December 2026: only revisions h to n, without HDR, and sizes that are checked.

//! The sizes of a picture, its planes, and the head of its packet. From binkr-core 0.5.0.

use super::{Fault, Setup};

/// Luma, V, U, then alpha.
pub const PLANES: usize = 4;

/// Sizes that follow from the header.
#[derive(Clone, Debug)]
pub struct Layout {
    pub mb_cols: usize,
    pub mb_rows: usize,
    /// Size of the drawn luma: the width a multiple of 32, the height of 16.
    pub drawn_width: usize,
    pub drawn_height: usize,
    /// First macroblock row and number of rows of each slice.
    pub slices: Vec<(usize, usize)>,
}

impl Layout {
    pub fn new(setup: &Setup) -> Self {
        let (mb_cols, mb_rows) = (setup.width.div_ceil(32), setup.height.div_ceil(32));
        let full = 32 * mb_rows;
        let count = if full < 128 { 1 } else { [2, 3, 4, 8][setup.flags as usize & 3] };
        let mut at = 0;
        let slices = (0..count)
            .map(|i| {
                let (rest, left) = (full - 32 * at, count - i);
                let rows = if left == 1 { rest / 32 } else { (rest + 32 * left - 1) / left / 32 };
                at += rows;
                (at - rows, rows)
            })
            .collect();
        Self { mb_cols, mb_rows, drawn_width: 32 * mb_cols, drawn_height: setup.height.next_multiple_of(16), slices }
    }

    /// Bytes before the data of the first slice.
    pub fn head(&self) -> usize {
        4 * self.slices.len().max(2)
    }

    /// Rows of a plane. More than are drawn: the averages of undrawn blocks are taken there.
    pub fn rows(&self, plane: usize) -> usize {
        (32 * self.mb_rows) >> chroma(plane)
    }

    pub fn columns(&self, plane: usize) -> usize {
        self.drawn_width >> chroma(plane)
    }
}

/// 1 for the two chroma planes, which have half the size.
pub fn chroma(plane: usize) -> usize {
    usize::from(plane == 1 || plane == 2)
}

/// A whole picture, which is also all that the next one needs. Its rows have no gap between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub planes: [Vec<u8>; PLANES],
    /// Bytes from a row to the next one.
    pub pitch: [usize; PLANES],
}

impl Picture {
    pub fn new(layout: &Layout, alpha: bool) -> Self {
        let exists = |plane: usize| plane < 3 || alpha;
        let size = |plane| if exists(plane) { layout.columns(plane) * layout.rows(plane) } else { 0 };
        Self {
            planes: std::array::from_fn(|plane| vec![0; size(plane)]),
            pitch: std::array::from_fn(|plane| layout.columns(plane)),
        }
    }

    /// Bytes that it takes.
    pub fn size(&self) -> usize {
        self.planes.iter().map(Vec::len).sum()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FrameFlags(pub u32);

impl FrameFlags {
    /// The limit of the slopes.
    pub fn slope_limit(self) -> i32 {
        8 * (self.0 & 0xff) as i32
    }
    pub fn vertical_edges(self) -> bool {
        self.0 >> 14 & 1 == 0
    }
    pub fn horizontal_edges(self) -> bool {
        self.0 >> 15 & 1 == 0
    }
    pub fn edge_lists(self) -> bool {
        self.0 >> 16 & 1 == 1
    }
    pub fn signed_limits(self) -> bool {
        self.0 >> 17 & 1 == 1
    }
    pub fn wide_dc(self) -> bool {
        self.0 >> 18 & 1 == 1
    }
    pub fn constant_alpha(self) -> Option<u8> {
        (self.0 >> 19 & 1 == 1).then_some((self.0 >> 24) as u8)
    }
}

/// The head of a packet: the flags, and the bytes from the start of each slice to the end of the packet.
pub fn head<'a>(layout: &Layout, packet: &'a [u8]) -> Result<(FrameFlags, Vec<&'a [u8]>), Fault> {
    if packet.len() < layout.head() {
        return Err(Fault::Bad("a picture is cut short"));
    }
    let word = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|byte| packet[4 * i + byte]));
    if word(0) >> 13 & 1 == 0 {
        return Err(Fault::Bad("unknown kind of picture"));
    }
    let slices = (0..layout.slices.len()).map(|k| match k {
        0 => Ok(&packet[layout.head()..]),
        _ if layout.slices[k].1 == 0 => Ok(&packet[..0]),
        _ => packet
            .get(word(k) as usize..)
            .filter(|slice| !slice.is_empty())
            .ok_or(Fault::Bad("a slice is outside of its picture")),
    });
    Ok((FrameFlags(word(0)), slices.collect::<Result<_, _>>()?))
}
