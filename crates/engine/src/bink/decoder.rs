// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 fxd0h <weimaraner@gmail.com>
// Changed in December 2026: `plain.rs` of binkr-core 0.5.0, written again to be fast on any processor.

//! The pictures of a Bink 2 video. `plain.rs` has the same rules, one after the other: both give the same bytes.

use super::picture::{FrameFlags, Layout, PLANES, Picture, chroma, head};
use super::tables::{DC_SCALE, RUN_CODES, RUN_END, RUN_ESCAPE, RUN_SEVEN, SCAN, VECTOR_CODES, WEIGHTS};
use super::{Fault, Setup};
use notes::{Note, Notes, Part, Parts};

mod describe;
pub mod ink;
pub mod notes;
mod out;
pub mod writer;

const INTER: u8 = 0;
const RESIDUAL: u8 = 1;
const SKIP: u8 = 2;
const INTRA: u8 = 3;

type Pair = [i32; 2];

/// What the macroblocks of a row tell those that follow.
#[derive(Clone, Copy)]
pub struct Known {
    /// The kinds of macroblocks, from the one that has the shortest code.
    list: [u8; 4],
    /// For each plane, the last blocks with levels, and those of the first code: of `INTRA`, then of `RESIDUAL`.
    seen: [[(u32, u32); PLANES]; 2],
}

impl Default for Known {
    fn default() -> Self {
        Self { list: [INTER, RESIDUAL, SKIP, INTRA], seen: Default::default() }
    }
}

/// The pixels of a macroblock in each plane, one row after the other. Colors only use the first 256.
type Square = [[u8; 1024]; PLANES];

/// Where a block is in its macroblock, from its place in the stream.
#[inline(always)]
fn place(block: usize) -> (usize, usize) {
    (block / 4 % 2 * 2 + block % 2, block / 8 * 2 + block / 2 % 2)
}

/// Pixels in a side of a macroblock.
fn side(plane: usize) -> usize {
    32 >> chroma(plane)
}

/// What the next macroblocks need to know of one.
#[derive(Clone, Copy, Default)]
struct Mb {
    kind: u8,
    /// Quantisers: intra, then residual.
    q: [i32; 2],
    v: [Pair; 4],
}

/// Decodes one picture after the other. It keeps nothing of a picture but room to work.
pub struct Decoder {
    setup: Setup,
    layout: Layout,
    mbs: Vec<Mb>,
    /// The average of each block of 8 × 8, and how many levels it has.
    dcs: [Vec<i16>; PLANES],
    levels: [Vec<u8>; PLANES],
    /// The slices and the planes each have a thread.
    pub is_shared: bool,
}

impl Decoder {
    pub fn new(setup: Setup) -> Self {
        let layout = Layout::new(&setup);
        let blocks = |plane: usize| {
            if exists(plane, setup.alpha) { layout.columns(plane) * layout.rows(plane) / 64 } else { 0 }
        };
        Self {
            setup,
            mbs: vec![Mb::default(); layout.mb_cols * layout.mb_rows],
            dcs: std::array::from_fn(|plane| vec![0; blocks(plane)]),
            levels: std::array::from_fn(|plane| vec![0; blocks(plane)]),
            layout,
            is_shared: false,
        }
    }

    /// A black picture, for the first one to start from.
    pub fn blank(&self) -> Picture {
        Picture::new(&self.layout, self.setup.alpha)
    }

    /// Draws the picture of a packet in `to`, from the one before. After an error, `to` is not to be shown.
    pub fn decode(&mut self, packet: &[u8], is_key: bool, from: &Picture, to: &mut Picture) -> Result<(), Fault> {
        self.draw(packet, is_key, from, to, None)
    }

    /// The same thing, with notes for the one that writes the picture again.
    pub fn draw(
        &mut self,
        packet: &[u8],
        is_key: bool,
        from: &Picture,
        to: &mut Picture,
        mut notes: Option<&mut Notes>,
    ) -> Result<(), Fault> {
        let layout = self.layout.clone();
        let (flags, strings) = head(&layout, packet)?;
        let has_alpha = self.setup.alpha && flags.constant_alpha().is_none();
        let frame = Frame { layout: &layout, flags, is_key, from, has_alpha };
        let mut strings: Vec<_> = strings.into_iter().map(|data| Bits { data, at: 0 }).collect();
        let marks = marks_of(&mut strings[0], &frame)?;
        let mut of = notes.as_mut().map(|notes| {
            notes.marks.clone_from(&marks);
            notes.start = strings[0].at;
            &mut notes.of[..]
        });
        let is_shared = self.is_shared && strings.len() > 1;
        let works = self.slices(to).into_iter().zip(strings).map(|(slice, bits)| {
            let notes = of.as_mut().map(|of| cut(of, slice.rows * layout.mb_cols));
            (slice, bits, notes)
        });
        if is_shared {
            let mut works: Vec<_> = works.collect();
            std::thread::scope(|scope| {
                let last = works.pop();
                let decode = |(slice, bits, notes): (Slice, Bits, _)| slice.decode(&frame, bits, notes);
                let others: Vec<_> = works.into_iter().map(|work| scope.spawn(move || decode(work))).collect();
                let result = last.map_or(Ok(()), decode);
                let is_right = |thread: std::thread::ScopedJoinHandle<'_, Result<(), Fault>>| {
                    thread.join().unwrap_or(Err(Fault::Bad("a picture cannot be drawn")))
                };
                others.into_iter().map(is_right).collect::<Result<Vec<_>, _>>().and(result)
            })?;
        } else {
            for (slice, bits, notes) in works {
                slice.decode(&frame, bits, notes)?;
            }
        }
        if let Some(value) = flags.constant_alpha() {
            to.planes[3].fill(value);
        }
        if let Some(notes) = notes {
            notes.before.clone_from(to);
        }
        self.smooth(&frame, &marks, to);
        Ok(())
    }

    /// The slices of a picture, each with its part of everything.
    fn slices<'a>(&'a mut self, to: &'a mut Picture) -> Vec<Slice<'a>> {
        let (layout, alpha) = (&self.layout, self.setup.alpha);
        let mut mbs = &mut self.mbs[..];
        let mut outs = to.planes.each_mut().map(|plane| &mut plane[..]);
        let mut dcs = self.dcs.each_mut().map(|plane| &mut plane[..]);
        let mut levels = self.levels.each_mut().map(|plane| &mut plane[..]);
        let slices = layout.slices.iter().map(|&(first, rows)| {
            let samples = |plane: usize| {
                if exists(plane, alpha) { layout.columns(plane) * ((rows * 32) >> chroma(plane)) } else { 0 }
            };
            Slice {
                first,
                rows,
                mbs: cut(&mut mbs, rows * layout.mb_cols),
                planes: std::array::from_fn(|plane| Plane {
                    out: cut(&mut outs[plane], samples(plane)),
                    dcs: cut(&mut dcs[plane], samples(plane) / 64),
                    levels: cut(&mut levels[plane], samples(plane) / 64),
                    pitch: layout.columns(plane),
                }),
            }
        });
        slices.collect()
    }

    /// Smooths the edges, once the slices are drawn.
    fn smooth(&self, frame: &Frame, marks: &Marks, to: &mut Picture) {
        let layout = &self.layout;
        let count = if frame.has_alpha { PLANES } else { 3 };
        let mut works = to.planes.iter_mut().zip(&self.dcs).zip(&self.levels).take(count).enumerate().map(
            |(index, ((out, dcs), levels))| Smooth {
                frame,
                mbs: &self.mbs,
                marks,
                index,
                n: 4 >> chroma(index),
                pitch: layout.columns(index),
                out,
                dcs,
                levels,
            },
        );
        if self.is_shared {
            std::thread::scope(|scope| {
                let luma = works.next();
                for mut work in works {
                    scope.spawn(move || work.run());
                }
                if let Some(mut luma) = luma {
                    luma.run();
                }
            });
        } else {
            works.for_each(|mut work| work.run());
        }
    }
}

fn exists(plane: usize, alpha: bool) -> bool {
    plane < 3 || alpha
}

/// Takes the first items of a slice away.
fn cut<'a, T>(from: &mut &'a mut [T], count: usize) -> &'a mut [T] {
    let (first, rest) = std::mem::take(from).split_at_mut(count);
    *from = rest;
    first
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// The next 57 bits at least, the first one lowest. Those behind the end are zero: `is_over` tells.
    #[inline(always)]
    fn peek(&self) -> u64 {
        let at = self.at / 8;
        let word = match self.data.get(at..).and_then(|rest| rest.first_chunk()) {
            Some(bytes) => u64::from_le_bytes(*bytes),
            None => self.last(at),
        };
        word >> (self.at % 8)
    }

    #[cold]
    fn last(&self, at: usize) -> u64 {
        let mut bytes = [0; 8];
        let rest = self.data.get(at..).unwrap_or_default();
        bytes[..rest.len()].copy_from_slice(rest);
        u64::from_le_bytes(bytes)
    }

    fn is_over(&self) -> bool {
        self.at > 8 * self.data.len()
    }

    #[inline(always)]
    fn take(&mut self, count: usize) -> u32 {
        let value = self.peek() & ((1 << count) - 1);
        self.at += count;
        value as u32
    }

    #[inline(always)]
    fn flag(&mut self) -> bool {
        self.take(1) == 1
    }

    /// Ones before the first zero, 11 at most. The bit after them is used up too.
    #[inline(always)]
    fn ones(&mut self) -> u32 {
        let count = ones(self.peek());
        self.at += count as usize + 1;
        count
    }
}

#[inline(always)]
fn ones(bits: u64) -> u32 {
    (!bits | 1 << 11).trailing_zeros()
}

/// For each value of the next bits: the symbol, and the length of its code in the high byte.
const fn table<const SIZE: usize>(codes: &[(u32, u32)]) -> [u16; SIZE] {
    let mut table = [0; SIZE];
    let mut symbol = 0;
    while symbol < codes.len() {
        let (value, length) = codes[symbol];
        let mut at = value as usize;
        while at < SIZE {
            table[at] = symbol as u16 | (length as u16) << 8;
            at += 1 << length;
        }
        symbol += 1;
    }
    table
}

static RUNS: [[u16; 512]; 2] = [table(&RUN_CODES[0]), table(&RUN_CODES[1])];
static VECTORS: [u16; 128] = {
    // The last one starts an escape.
    let mut codes = [(0, 4); 16];
    let mut i = 0;
    while i < 15 {
        codes[i] = (VECTOR_CODES[i].0, VECTOR_CODES[i].1);
        i += 1;
    }
    table(&codes)
};

struct Frame<'a> {
    layout: &'a Layout,
    flags: FrameFlags,
    is_key: bool,
    from: &'a Picture,
    has_alpha: bool,
}

impl Frame<'_> {
    /// The least and the most that eight times an average can be.
    fn averages(&self, is_intra: bool) -> (i32, i32) {
        match (is_intra, self.flags.wide_dc()) {
            (true, _) => (0, 2047),
            (_, true) => (-2047, 2047),
            _ => (-1023, 1023),
        }
    }
}

/// The part of a plane that a slice draws.
struct Plane<'a> {
    out: &'a mut [u8],
    dcs: &'a mut [i16],
    levels: &'a mut [u8],
    pitch: usize,
}

struct Slice<'a> {
    first: usize,
    rows: usize,
    mbs: &'a mut [Mb],
    planes: [Plane<'a>; PLANES],
}

fn median(a: i32, b: i32, c: i32) -> i32 {
    a.min(b).max(a.max(b).min(c))
}

/// Edges that are not to be smoothed: the horizontal ones, then the vertical ones.
type Marks = [Vec<bool>; 2];

fn marks_of(bits: &mut Bits, frame: &Frame) -> Result<Marks, Fault> {
    let layout = frame.layout;
    let mut marks = [vec![false; 4 * layout.mb_rows], vec![false; 4 * layout.mb_cols]];
    if frame.flags.edge_lists() {
        if frame.flags.horizontal_edges() {
            edges(bits, &mut marks[0][1..layout.drawn_height / 8]);
        }
        if frame.flags.vertical_edges() {
            edges(bits, &mut marks[1][1..layout.drawn_width / 8]);
        }
    }
    if bits.is_over() { Err(Fault::Bad("a picture is cut short")) } else { Ok(marks) }
}

fn edges(bits: &mut Bits, marks: &mut [bool]) {
    if !bits.flag() {
        marks.iter_mut().for_each(|mark| *mark = bits.flag());
        return;
    }
    let (mut at, mut turn, mut last) = (0, false, false);
    while at < marks.len() {
        let left = marks.len() - at;
        let is_run = bits.flag();
        last = if turn { !last } else { bits.flag() };
        if is_run {
            let size = match left {
                0..4 => 2,
                4..16 => 4,
                _ => 5,
            };
            let mut count = left.min(size + if turn { 1 } else { 2 });
            turn = true;
            if left > count {
                let more = bits.take(size) as usize;
                count += more.min(left - count);
                turn = more != (1 << size) - 1;
            }
            marks[at..at + count].fill(last);
            at += count;
        } else {
            marks[at] = last;
            let count = 5.min(left);
            marks[at + 1..at + count].iter_mut().for_each(|mark| *mark = bits.flag());
            at += count;
            turn = false;
        }
    }
}

impl Slice<'_> {
    fn decode(mut self, frame: &Frame, mut bits: Bits, mut notes: Option<&mut [Note]>) -> Result<(), Fault> {
        for row in 0..self.rows {
            let mut known = Known::default();
            for col in 0..frame.layout.mb_cols {
                let (from, before) = (bits.at as u32, known);
                let parts = self.macroblock(&mut bits, frame, (row, col), &mut known)?;
                if bits.is_over() {
                    return Err(Fault::Bad("a picture is cut short"));
                }
                if let Some(notes) = &mut notes {
                    let to = bits.at as u32;
                    notes[row * frame.layout.mb_cols + col] = Note { from, to, known: before, parts };
                }
            }
        }
        Ok(())
    }

    fn macroblock(
        &mut self,
        bits: &mut Bits,
        frame: &Frame,
        (row, col): (usize, usize),
        known: &mut Known,
    ) -> Result<Parts, Fault> {
        let mut parts = Parts::default();
        let width = frame.layout.mb_cols;
        let here = row * width + col;
        let kind = if frame.is_key {
            INTRA
        } else {
            let place = bits.peek().trailing_zeros().min(2) as usize;
            // 1, 01, then 000 and 001 with their last bit.
            let place = if place < 2 { place } else { 2 + (bits.peek() >> 2 & 1) as usize };
            bits.at += [1, 2, 3, 3][place];
            let kind = known.list[place];
            if place > 0 {
                known.list.swap(place, place - 1);
            }
            kind
        };
        let above = (row > 0).then(|| self.mbs[here - width]);
        let left = (col > 0).then(|| self.mbs[here - 1]);
        let corner = (row > 0 && col > 0).then(|| self.mbs[here - width - 1]);
        let mut mb = Mb { kind, ..Mb::default() };
        mb.q = std::array::from_fn(|i| match (&above, &left, &corner) {
            (Some(above), Some(left), Some(corner)) => median(above.q[i], left.q[i], corner.q[i]),
            (Some(mb), ..) | (_, Some(mb), _) => mb.q[i],
            _ => 16,
        });
        if kind == SKIP {
            self.mbs[here] = mb;
            self.skip(frame, (row, col));
            return Ok(parts);
        }
        mb.v = self.vectors(bits, kind, &above, &left, &corner)?;
        let planes = if frame.has_alpha { PLANES } else { 3 };
        if kind != INTRA {
            for plane in 0..planes {
                self.predict(frame, plane, (row, col), &mb.v);
            }
        }
        if kind == INTER {
            self.mbs[here] = mb;
            return Ok(parts);
        }
        let which = usize::from(kind == RESIDUAL);
        let mut size = 0;
        while size < 4 && !bits.flag() {
            size += 1;
        }
        let size = match size {
            3 => 3 + bits.take(1),
            4 => 5 + bits.take(5),
            _ => size,
        } as i32;
        mb.q[which] += if size != 0 && bits.flag() { -size } else { size };
        if !(0..=36).contains(&mb.q[which]) {
            return Err(Fault::Bad("wrong quantiser"));
        }
        self.mbs[here] = mb;
        let mut has_chroma = kind == INTRA;
        for plane in 0..planes {
            if plane == 1 && kind == RESIDUAL {
                has_chroma = bits.flag();
                if !has_chroma {
                    (known.seen[1][1], known.seen[1][2]) = ((0, 0), (0, 0));
                }
            }
            if chroma(plane) == 0 {
                parts[plane] = self.blocks::<4>(bits, frame, plane, (row, col), &mut known.seen[which][plane]);
            } else if has_chroma {
                parts[plane] = self.blocks::<2>(bits, frame, plane, (row, col), &mut known.seen[which][plane]);
            }
        }
        Ok(parts)
    }

    fn vectors(
        &self,
        bits: &mut Bits,
        kind: u8,
        above: &Option<Mb>,
        left: &Option<Mb>,
        corner: &Option<Mb>,
    ) -> Result<[Pair; 4], Fault> {
        let (mut is_one, mut d) = (false, [[0; 2]; 4]);
        if kind != INTRA {
            is_one = bits.flag();
            let count = if is_one { 1 } else { 4 };
            for part in 0..2 {
                for d in &mut d[..count] {
                    d[part] = difference(bits)?;
                }
            }
        }
        let mut v = [[0; 2]; 4];
        for part in 0..2 {
            let of = |mb: &Mb, i: usize| mb.v[i][part];
            let d = d.map(|d| d[part]);
            let first = match (above, left, corner) {
                (Some(above), Some(left), Some(corner)) => median(of(above, 2), of(left, 1), of(corner, 3)),
                (Some(above), ..) => median(of(above, 0), of(above, 2), of(above, 3)),
                (_, Some(left), _) => median(of(left, 0), of(left, 1), of(left, 3)),
                _ => 0,
            };
            let v0 = d[0].wrapping_add(first);
            let parts = if is_one {
                [v0; 4]
            } else {
                let (v1, v2) = match (above, left) {
                    (Some(above), left) => {
                        let v1 = d[1].wrapping_add(median(of(above, 2), of(above, 3), v0));
                        let guess = match left {
                            Some(left) => median(of(left, 1), of(left, 3), v0),
                            None => median(of(above, 2), v0, v1),
                        };
                        (v1, d[2].wrapping_add(guess))
                    }
                    (None, Some(left)) => {
                        let v2 = d[2].wrapping_add(median(of(left, 1), of(left, 3), v0));
                        (d[1].wrapping_add(median(of(left, 1), v0, v2)), v2)
                    }
                    _ => (d[1].wrapping_add(v0), d[2].wrapping_add(v0)),
                };
                [v0, v1, v2, d[3].wrapping_add(median(v0, v1, v2))]
            };
            for (v, value) in v.iter_mut().zip(parts) {
                // Far more than the largest picture. Without this, a damaged file could go over the numbers.
                v[part] = value.clamp(-(1 << 24), 1 << 24);
            }
        }
        Ok(v)
    }

    /// The same place in the picture before.
    fn skip(&mut self, frame: &Frame, (row, col): (usize, usize)) {
        for index in 0..if frame.has_alpha { PLANES } else { 3 } {
            let side = 32 >> chroma(index);
            let plane = &mut self.planes[index];
            let (pitch, x) = (plane.pitch, side * col);
            let source = &frame.from.planes[index][side * (self.first + row) * pitch..];
            let out = &mut plane.out[side * row * pitch..][..side * pitch];
            // The averages of the half that is not drawn are those of the upper half.
            let is_cut = 32 * (self.first + row) + 16 >= frame.layout.drawn_height;
            for (y, out) in out.chunks_exact_mut(pitch).enumerate() {
                let y = if is_cut { y % (side / 2) } else { y };
                out[x..x + side].copy_from_slice(&source[y * pitch + x..][..side]);
            }
        }
    }

    /// A macroblock from four places of the picture before.
    fn predict(&mut self, frame: &Frame, index: usize, (row, col): (usize, usize), v: &[Pair; 4]) {
        let layout = frame.layout;
        let side = 16 >> chroma(index);
        let plane = &mut self.planes[index];
        let source = &frame.from.planes[index][..];
        for (i, v) in v.iter().enumerate() {
            let (qx, qy) = (2 * col + i % 2, 2 * row + i / 2);
            let x = limited(frame.flags, v[0] + 32 * qx as i32, layout.drawn_width);
            let y = limited(frame.flags, v[1] + 32 * (qy + 2 * self.first) as i32, layout.drawn_height);
            let out = &mut plane.out[side * (qy * plane.pitch + qx)..];
            if chroma(index) == 0 {
                luma(source, plane.pitch, (x, y), out);
            } else {
                tint(source, plane.pitch, (x, y), out);
            }
        }
    }

    /// The blocks of a macroblock in a plane: `N` × `N` of them.
    #[inline(always)]
    fn blocks<const N: usize>(
        &mut self,
        bits: &mut Bits,
        frame: &Frame,
        index: usize,
        (row, col): (usize, usize),
        seen: &mut (u32, u32),
    ) -> Part {
        let flags = frame.flags;
        let mb_cols = frame.layout.mb_cols;
        let mb = &self.mbs[row * mb_cols + col];
        let is_intra = mb.kind == INTRA;
        let plane = &mut self.planes[index];
        let cols = N * mb_cols;
        // Which blocks have levels.
        if N == 4 {
            let mut ones = seen.0.count_ones();
            let is_inverted = ones >= 8;
            if is_inverted {
                ones = 16 - ones;
            }
            let mut coded = 0;
            if !bits.flag() {
                if ones > 3 {
                    coded = bits.take(16);
                } else {
                    for group in 0..4 {
                        if !bits.flag() {
                            coded |= bits.take(4) << (4 * group);
                        }
                    }
                }
            }
            if is_inverted {
                coded = !coded & 0xffff;
            }
            let is_second = !(flags.wide_dc() && coded == 0) && bits.flag();
            *seen = (coded, if is_second { coded } else { 0 });
        } else if bits.flag() {
            seen.0 = if seen.0.count_ones() >= 2 { 15 } else { 0 };
        } else {
            let coded = bits.take(4);
            *seen = (coded, if bits.flag() { coded } else { 0 });
        }
        // Averages.
        let q = mb.q[usize::from(!is_intra)] as usize;
        let place = |i: usize| {
            let (x, y) = place(i);
            (N * col + x, N * row + y)
        };
        let mut d = [0i32; 16];
        let is_sent = bits.flag();
        if is_sent {
            let scale = i64::from(DC_SCALE[q.max(8)]);
            for d in &mut d[..N * N] {
                let ones = bits.ones();
                let size = if ones <= 3 { ones } else { bits.take(ones as usize - 3) + (1 << (ones - 3)) + 2 };
                if size > 0 {
                    let value = ((i64::from(size) * scale + 512) >> 10) as i32;
                    *d = if bits.flag() { -value } else { value };
                }
            }
        }
        if is_sent || is_intra {
            let (least, most) = frame.averages(is_intra);
            for (i, d) in d.iter().enumerate().take(N * N) {
                let (x, y) = place(i);
                let guess = guess::<N>(plane, self.mbs, mb_cols, is_intra, (row, col), (x, y));
                plane.dcs[y * cols + x] = (guess + d).clamp(least, most) as i16;
            }
        } else {
            if seen.0 == 0 {
                return Part::default();
            }
            for y in N * row..N * (row + 1) {
                plane.dcs[y * cols + N * col..][..N].fill(0);
            }
        }
        // Levels and transform.
        let from = bits.at as u32;
        let set = if is_intra { usize::from(N == 2) } else { 2 };
        let (weights, shift) = (&WEIGHTS[set][q & 3], (q >> 2) as u32);
        let runs = &RUNS[usize::from(seen.1 == 0)];
        let side = 8 * N;
        let filters = !is_intra && !flags.wide_dc() && (flags.vertical_edges() || flags.horizontal_edges());
        let mut square = [[0i16; 32]; 32];
        for i in 0..N * N {
            let (x, y) = place(i);
            let at = y * cols + x;
            let dc = plane.dcs[at];
            let start = 8 * dc + 32;
            let (left, top) = (8 * (x - N * col), 8 * (y - N * row));
            let count = if seen.0 >> i & 1 == 1 {
                let mut block = [[0i16; 8]; 8];
                block[0][0] = start;
                let count = read_levels(bits, runs, weights, shift, block.as_flattened_mut());
                if count > 0 {
                    let block = transform(&block);
                    for (row, values) in square[top..top + 8].iter_mut().zip(&block) {
                        row[left..left + 8].copy_from_slice(values);
                    }
                }
                count
            } else {
                0
            };
            if count == 0 && start >> 6 != 0 {
                square[top..top + 8].iter_mut().for_each(|row| row[left..left + 8].fill(start >> 6));
            }
            plane.levels[at] = count;
        }
        let part = Part { coded: seen.0 as u16, is_first: seen.1 != 0, has_averages: true, from, to: bits.at as u32 };
        if filters {
            let class = |x: usize, y: usize| class(plane.levels[(N * row + y) * cols + N * col + x]);
            let dc = |x: usize, y: usize| i32::from(plane.dcs[(N * row + y) * cols + N * col + x]) & 0xfff;
            let classes = |a: (usize, usize), z: (usize, usize)| {
                let c = (class(a.0, a.1), class(z.0, z.1));
                let is_flat = c == (3, 3) && (dc(a.0, a.1) - dc(z.0, z.1)).abs() <= 32;
                (c != (0, 0) && !is_flat).then_some(c)
            };
            if flags.vertical_edges() {
                for y in 0..N {
                    for x in 1..N {
                        if let Some(c) = classes((x - 1, y), (x, y)) {
                            for row in &mut square[8 * y..8 * y + 8] {
                                let four = &mut row[8 * x - 2..8 * x + 2];
                                let v = edge([0, 1, 2, 3].map(|i| i32::from(four[i])), c);
                                four.iter_mut().zip(v).for_each(|(four, v)| *four = v as i16);
                            }
                        }
                    }
                }
            }
            if flags.horizontal_edges() {
                for y in 1..N {
                    for x in 0..N {
                        if let Some(c) = classes((x, y - 1), (x, y)) {
                            for k in 8 * x..8 * x + 8 {
                                let v = edge([0, 1, 2, 3].map(|i| i32::from(square[8 * y + i - 2][k])), c);
                                (0..4).for_each(|i| square[8 * y + i - 2][k] = v[i] as i16);
                            }
                        }
                    }
                }
            }
        }
        let rows = plane.out[side * row * plane.pitch..].chunks_exact_mut(plane.pitch);
        for (out, values) in rows.zip(&square[..side]) {
            let out = &mut out[side * col..][..side];
            if is_intra {
                out.iter_mut().zip(values).for_each(|(out, &value)| *out = value.clamp(0, 255) as u8);
            } else {
                let add = |(out, &value): (&mut u8, &i16)| {
                    *out = (i16::from(*out)).saturating_add(value).clamp(0, 255) as u8;
                };
                out.iter_mut().zip(values).for_each(add);
            }
        }
        part
    }
}

fn difference(bits: &mut Bits) -> Result<i32, Fault> {
    let entry = VECTORS[bits.peek() as usize & 127];
    bits.at += usize::from(entry >> 8);
    let symbol = usize::from(entry & 0xff);
    if symbol < 15 {
        return Ok(VECTOR_CODES[symbol].2);
    }
    let zeros = bits.peek().trailing_zeros() as usize;
    if zeros > 11 {
        return Err(Fault::Bad("wrong movement"));
    }
    bits.at += zeros + 1;
    let value = bits.take(zeros + 4) as i32 + (1 << (zeros + 4)) - 1;
    Ok(if value % 2 == 0 { value / 2 } else { -(value + 1) / 2 })
}

#[inline(always)]
fn guess<const N: usize>(
    plane: &Plane,
    mbs: &[Mb],
    mb_cols: usize,
    is_intra: bool,
    (row, col): (usize, usize),
    (x, y): (usize, usize),
) -> i32 {
    let cols = N * mb_cols;
    let dc = |x: usize, y: usize| i32::from(plane.dcs[y * cols + x]);
    let value = |x: usize, y: usize| {
        if is_intra && mbs[y / N * mb_cols + x / N].kind != INTRA { average(plane, x, y) } else { dc(x, y) }
    };
    let (has_up, has_side) = if is_intra { (y > 0, x > 0) } else { (y > N * row, x > N * col) };
    if has_up && has_side {
        let (a, l, c) = (value(x, y - 1), value(x - 1, y), value(x - 1, y - 1));
        (a + l - c).max(a.min(l).min(c)).min(a.max(l).max(c))
    } else if has_up {
        let (a, b) = (value(x, y - 1), value(x + 1, y - 1));
        (2 * a - b).max(a.min(b)).min(a.max(b))
    } else if has_side && x % 2 == 0 {
        let (a, b) = (value(x - 1, y), value(x - 1, y + 1));
        (2 * a - b).max(a.min(b)).min(a.max(b))
    } else if has_side {
        value(x - 1, y)
    } else if is_intra {
        1024
    } else {
        0
    }
}

/// Keeps a place inside the picture, in halves of a pixel.
fn limited(flags: FrameFlags, place: i32, size: usize) -> i32 {
    let double = 2 * size as i32;
    if flags.signed_limits() {
        return if place % 2 == 0 { place.max(0).min(double - 32) } else { place.max(5).min(double - 37) };
    }
    let (small, room) = if place % 2 == 0 { (0, double - 32) } else { (4, double - 42) };
    if (place - small) as u32 <= room as u32 {
        place
    } else if (place as u32) < small as u32 {
        small
    } else {
        room
    }
}

#[inline(always)]
fn six(v: [i16; 6]) -> i16 {
    (((19 * (v[2] + v[3])) >> 1) + ((v[0] + v[5]) >> 1) - 2 * (v[1] + v[4]) + 8) >> 4
}

/// 16 × 16 pixels from a place in halves of a pixel.
fn luma(source: &[u8], pitch: usize, (x, y): (i32, i32), out: &mut [u8]) {
    let (is_across, is_down) = (x & 1 == 1, y & 1 == 1);
    let (x, y) = ((x >> 1) as usize, (y >> 1) as usize);
    let row = |y: usize| &source[y * pitch..][..pitch];
    let across = |y: usize| -> [i16; 16] {
        let from: &[u8; 21] = row(y)[x - 2..].first_chunk().expect("limited");
        std::array::from_fn(|i| six([0, 1, 2, 3, 4, 5].map(|k| i16::from(from[i + k]))))
    };
    let still = |y: usize| -> [i16; 16] {
        let from: &[u8; 16] = row(y)[x..].first_chunk().expect("limited");
        from.map(i16::from)
    };
    let outs = out.chunks_mut(pitch).take(16);
    match (is_across, is_down) {
        (false, false) => {
            for (k, out) in outs.enumerate() {
                out[..16].copy_from_slice(&row(y + k)[x..x + 16]);
            }
        }
        (true, false) => {
            for (k, out) in outs.enumerate() {
                out[..16].copy_from_slice(&across(y + k).map(|v| v.clamp(0, 255) as u8));
            }
        }
        _ => {
            let lines: [[i16; 16]; 21] =
                std::array::from_fn(|k| if is_across { across(y + k - 2) } else { still(y + k - 2) });
            for (k, out) in outs.enumerate() {
                let six: [u8; 16] =
                    std::array::from_fn(|i| six([0, 1, 2, 3, 4, 5].map(|n| lines[k + n][i])).clamp(0, 255) as u8);
                out[..16].copy_from_slice(&six);
            }
        }
    }
}

/// 8 × 8 pixels of a chroma plane from a place in quarters of a pixel.
fn tint(source: &[u8], pitch: usize, (x, y): (i32, i32), out: &mut [u8]) {
    let (fx, fy) = ((x & 3) as u16, (y & 3) as u16);
    let (x, y) = ((x >> 2) as usize, (y >> 2) as usize);
    let outs = out.chunks_mut(pitch).take(8);
    if (fx, fy) == (0, 0) {
        for (k, out) in outs.enumerate() {
            out[..8].copy_from_slice(&source[(y + k) * pitch + x..][..8]);
        }
        return;
    }
    // The column and the row after the last ones are only there when they count.
    let line = |y: usize| -> [u16; 8] {
        let row = &source[y * pitch + x..];
        let from: [u8; 8] = *row.first_chunk().expect("limited");
        let next: [u8; 8] = if fx > 0 { *row[1..].first_chunk().expect("limited") } else { from };
        std::array::from_fn(|i| (4 - fx) * u16::from(from[i]) + fx * u16::from(next[i]))
    };
    let mut above = line(y);
    for (k, out) in outs.enumerate() {
        let below = if fy > 0 { line(y + k + 1) } else { above };
        let mixed: [u8; 8] = std::array::from_fn(|i| (((4 - fy) * above[i] + fy * below[i] + 8) >> 4) as u8);
        out[..8].copy_from_slice(&mixed);
        above = if fy > 0 || k == 7 { below } else { line(y + k + 1) };
    }
}

/// The average of a block that is already drawn, eight times larger.
fn average(plane: &Plane, x: usize, y: usize) -> i32 {
    let row = |k: usize| -> [u16; 8] {
        let from: &[u8; 8] = plane.out[(8 * y + k) * plane.pitch + 8 * x..].first_chunk().expect("inside");
        from.map(u16::from)
    };
    let mix = |a: [u16; 8], b: [u16; 8]| -> [u16; 8] { std::array::from_fn(|i| (a[i] + b[i] + 1) >> 1) };
    let four = |k: usize| mix(mix(row(k), row(k + 1)), mix(row(k + 2), row(k + 3)));
    i32::from(mix(four(0), four(4)).iter().sum::<u16>())
}

/// Puts the levels of a block at their places, and counts them.
#[inline(always)]
fn read_levels(bits: &mut Bits, runs: &[u16; 512], weights: &[u16; 64], shift: u32, block: &mut [i16]) -> u8 {
    let block: &mut [i16; 64] = block.try_into().expect("64 of them");
    let (mut n, mut free, mut count) = (1, 0, 0);
    while n < 64 {
        // 37 bits at most from here to the sign.
        let mut next = bits.peek();
        let mut used = 0;
        if free > 0 {
            free -= 1;
        } else {
            let entry = runs[next as usize & 511];
            let length = u32::from(entry >> 8);
            (next, used) = (next >> length, length);
            match usize::from(entry & 0xff) {
                RUN_END => {
                    bits.at += used as usize;
                    break;
                }
                RUN_SEVEN => free = 6,
                RUN_ESCAPE => {
                    n += next as usize & 63;
                    (next, used) = (next >> 6, used + 6);
                }
                zeros => n += zeros,
            }
            if n > 63 {
                bits.at += used as usize;
                break;
            }
        }
        let ones = ones(next);
        next >>= ones + 1;
        used += ones + 1;
        let size = if ones <= 2 {
            ones + 1
        } else {
            let more = ones - 2;
            let size = (next as u32 & ((1 << more) - 1)) + (1 << more) + 2;
            (next, used) = (next >> more, used + more);
            size
        } as i32;
        let level = if next & 1 == 1 { -size } else { size };
        bits.at += used as usize + 1;
        let place = usize::from(SCAN[n]) & 63;
        block[place] = ((level * i32::from(weights[place])).wrapping_shl(shift).wrapping_add(64) >> 7) as i16;
        count += 1;
        n += 1;
    }
    count
}

type Row = [i16; 8];

/// Eight lines side by side.
#[inline(always)]
fn lines(s: &[Row; 8]) -> [Row; 8] {
    #[inline(always)]
    fn add(a: Row, b: Row) -> Row {
        std::array::from_fn(|i| a[i].wrapping_add(b[i]))
    }
    #[inline(always)]
    fn sub(a: Row, b: Row) -> Row {
        std::array::from_fn(|i| a[i].wrapping_sub(b[i]))
    }
    #[inline(always)]
    fn sh<const N: u32>(a: Row) -> Row {
        a.map(|v| v >> N)
    }
    let a = |v: Row| add(v, sh::<2>(v));
    let c = |v: Row| sub(sub(v, sh::<2>(v)), sh::<4>(v));
    let d = |v: Row| sub(add(v, sh::<2>(v)), sh::<4>(v));
    let (sum, difference) = (add(s[0], s[4]), sub(s[0], s[4]));
    let (wide, narrow) = (add(a(s[2]), sh::<1>(s[6])), sub(sh::<1>(s[2]), a(s[6])));
    let e = [add(sum, wide), add(difference, narrow), sub(difference, narrow), sub(sum, wide)];
    let (m, j) = (add(s[1], add(s[3], s[5])), sub(s[1], add(s[3], s[5])));
    let (n, r) = (add(sub(s[3], s[5]), s[7]), sub(sub(s[3], s[5]), s[7]));
    let o = [add(d(m), sh::<2>(n)), add(j, c(r)), sub(c(j), r), sub(sh::<2>(m), d(n))];
    [
        add(e[0], o[0]),
        add(e[1], o[1]),
        add(e[2], o[2]),
        add(e[3], o[3]),
        sub(e[3], o[3]),
        sub(e[2], o[2]),
        sub(e[1], o[1]),
        sub(e[0], o[0]),
    ]
}

#[inline(always)]
fn transform(block: &[Row; 8]) -> [Row; 8] {
    let once = lines(block);
    let turned: [Row; 8] = std::array::from_fn(|v| std::array::from_fn(|col| once[col][v]));
    lines(&turned).map(|row| row.map(|v| v >> 6))
}

fn class(levels: u8) -> u8 {
    match levels {
        0 => 3,
        1..4 => 2,
        4..8 => 1,
        _ => 0,
    }
}

/// Smooths the two pixels on each side of an edge.
#[inline(always)]
fn edge(v: [i32; 4], (p, q): (u8, u8)) -> [i32; 4] {
    let d = v[2] - v[1];
    let (far, near) = ((d + 4) >> 3, (d + 2) >> 2);
    let on = |is_on: bool, by: i32| if is_on { by } else { 0 };
    [v[0] + on(p >= 2, far), v[1] + on(p >= 1, near), v[2] - on(q >= 1, near), v[3] - on(q >= 2, far)]
}

/// What is done on a whole plane, once its slices are drawn.
struct Smooth<'a> {
    frame: &'a Frame<'a>,
    mbs: &'a [Mb],
    marks: &'a Marks,
    index: usize,
    /// Blocks on a side of a macroblock.
    n: usize,
    pitch: usize,
    out: &'a mut [u8],
    dcs: &'a [i16],
    levels: &'a [u8],
}

impl Smooth<'_> {
    fn run(&mut self) {
        let flags = self.frame.flags;
        if self.mbs.iter().any(|mb| mb.kind == INTRA) {
            self.slopes();
        }
        if self.index > 2 {
            return;
        }
        if flags.vertical_edges() {
            self.vertical();
        }
        if flags.horizontal_edges() {
            self.horizontal();
        }
    }

    fn rows(&self) -> usize {
        self.frame.layout.drawn_height >> (3 + chroma(self.index))
    }

    fn mb(&self, x: usize, y: usize) -> &Mb {
        &self.mbs[y / self.n * self.frame.layout.mb_cols + x / self.n]
    }

    fn class_at(&self, mb: &Mb, x: usize, y: usize) -> u8 {
        if mb.kind == INTRA { class(self.levels[y * self.n * self.frame.layout.mb_cols + x]) } else { 0 }
    }

    /// The blocks without any level become slopes between the averages around them.
    fn slopes(&mut self) {
        let (cols, all_rows) = (self.n * self.frame.layout.mb_cols, self.n * self.frame.layout.mb_rows);
        let limit = self.frame.flags.slope_limit();
        let is_flat = |x: usize, y: usize| self.class_at(self.mb(x, y), x, y) == 3;
        let flat: Vec<_> =
            (0..all_rows).flat_map(|y| (0..cols).map(move |x| (x, y))).map(|(x, y)| is_flat(x, y)).collect();
        let dc = |at: usize| i32::from(self.dcs[at]);
        let step = |a: i32, m: i32, z: i32| -> [i32; 8] {
            let (a, z) = (a - m, z - m);
            let half = |a: i32, z: i32| {
                [
                    (a * 26624) >> 16,
                    ((a * 18432) >> 16) + (z >> 7),
                    ((a * 12288) >> 16) + (z >> 5),
                    ((a * 7168) >> 16) + (z >> 4),
                ]
            };
            let (s, e) = (half(a, z), half(z, a));
            [m + s[0], m + s[1], m + s[2], m + s[3], m + e[3], m + e[2], m + e[1], m + e[0]]
        };
        for y in 0..self.rows() {
            for x in 0..cols {
                let at = y * cols + x;
                if !flat[at] {
                    continue;
                }
                let c = dc(at);
                let counts = |dx: isize, dy: isize| {
                    let (x, y) = (x.checked_add_signed(dx)?, y.checked_add_signed(dy)?);
                    let at = y * cols + x;
                    (x < cols && y < all_rows && flat[at]).then(|| dc(at)).filter(|value| (value - c).abs() < limit)
                };
                let side = |dx, dy| counts(dx, dy).unwrap_or(c);
                let (left, right) = (side(-1, 0), side(1, 0));
                let across = |dy, middle| {
                    step(counts(-1, dy).unwrap_or(left), middle, counts(1, dy).unwrap_or(right)).map(|value| value + 4)
                };
                let (top, own, low) =
                    (across(-1, side(0, -1)), step(left, c, right).map(|v| v + 4), across(1, side(0, 1)));
                let columns: [[i32; 8]; 8] = std::array::from_fn(|i| step(top[i], own[i], low[i]));
                for (k, out) in self.out[8 * y * self.pitch..].chunks_mut(self.pitch).take(8).enumerate() {
                    for (out, column) in out[8 * x..8 * x + 8].iter_mut().zip(&columns) {
                        *out = (column[k] >> 3).clamp(0, 255) as u8;
                    }
                }
            }
        }
    }

    /// How to smooth the edge between two blocks, if it needs it. `at` is the place of the second one across the edge.
    #[inline(always)]
    fn between(&self, a: (usize, usize), z: (usize, usize), at: usize) -> Option<(u8, u8)> {
        let (first, second) = (self.mb(a.0, a.1), self.mb(z.0, z.1));
        if first.kind == INTRA || second.kind == INTRA {
            let c = (self.class_at(first, a.0, a.1), self.class_at(second, z.0, z.1));
            return Some(c).filter(|&c| c != (0, 0) && c != (3, 3));
        }
        let quarter = self.n / 2;
        let of = |mb: &Mb, x: usize, y: usize| mb.v[y / quarter % 2 * 2 + x / quarter % 2];
        let (u, v) = (of(first, a.0, a.1), of(second, z.0, z.1));
        let is_far = (u[0] - v[0]).abs() > 1 || (u[1] - v[1]).abs() > 1;
        (at.is_multiple_of(quarter) && is_far).then_some((3, 3))
    }

    /// Nothing moves on either side: there is no edge to look at.
    fn is_still(&self, a: (usize, usize), z: (usize, usize)) -> bool {
        self.mb(a.0, a.1).kind == SKIP && self.mb(z.0, z.1).kind == SKIP
    }

    fn vertical(&mut self) {
        let cols = self.n * self.frame.layout.mb_cols;
        let shift = chroma(self.index);
        for y in 0..self.rows() {
            for x in (1..cols).filter(|&x| !self.marks[1][x << shift]) {
                if self.is_still((x - 1, y), (x, y)) {
                    continue;
                }
                let Some(c) = self.between((x - 1, y), (x, y), x) else { continue };
                for out in self.out[8 * y * self.pitch..].chunks_mut(self.pitch).take(8) {
                    let four: &mut [u8; 4] = out[8 * x - 2..].first_chunk_mut().expect("inside");
                    *four = edge(four.map(i32::from), c).map(|v| v.clamp(0, 255) as u8);
                }
            }
        }
    }

    fn horizontal(&mut self) {
        let cols = self.n * self.frame.layout.mb_cols;
        let shift = chroma(self.index);
        let pitch = self.pitch;
        for y in (1..self.rows()).filter(|&y| !self.marks[0][y << shift]) {
            for x in 0..cols {
                if self.is_still((x, y - 1), (x, y)) {
                    continue;
                }
                let Some(c) = self.between((x, y - 1), (x, y), y) else { continue };
                let area = &mut self.out[(8 * y - 2) * pitch + 8 * x..];
                let rows: [[u8; 8]; 4] = std::array::from_fn(|k| *area[k * pitch..].first_chunk().expect("inside"));
                let mut done = [[0u8; 8]; 4];
                for i in 0..8 {
                    let v = edge(rows.map(|row| i32::from(row[i])), c);
                    (0..4).for_each(|k| done[k][i] = v[k].clamp(0, 255) as u8);
                }
                for (k, row) in done.iter().enumerate() {
                    area[k * pitch..][..8].copy_from_slice(row);
                }
            }
        }
    }
}
