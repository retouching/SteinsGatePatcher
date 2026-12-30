//! Writes a picture again, with something above it.
//!
//! What does not change keeps its bits, which say the same thing as long as the macroblocks around do. The rest is said
//! again, or anew, whichever costs less. The decoder draws each macroblock that is written, in the picture where it has
//! drawn the official one: the game cannot show anything else than what was chosen.

use super::describe::{Said, describe};
use super::ink::{Drawing, Ink};
use super::notes::{Note, Notes};
use super::out::Out;
use super::{
    Bits, DC_SCALE, Decoder, Fault, Frame, INTER, INTRA, Known, Mb, PLANES, Pair, Picture, Plane, RESIDUAL, SKIP,
    Slice, Square, chroma, cut, exists, guess, head, limited, median, place, side,
};
use std::ops::Range;

/// The quantiser of what is written anew. The videos of the game have 8 to 20.
const Q: i32 = 10;
/// How much finer the first picture of a drawing that stays is: the next ones are made from it.
const CARE: i32 = 6;
/// How much dearer the bits are for the next ones.
const PATIENCE: f32 = 3.0;
/// How much finer a macroblock is where a drawing was: nothing must be left of it.
const CLEAN: i32 = 4;
/// The most steps that an average can take: their code has eleven ones at most.
const MOST_STEPS: i32 = 513;

/// A picture to write again. The decoder has just drawn it.
pub struct Goal<'a> {
    pub packet: &'a [u8],
    pub is_key: bool,
    /// The official picture.
    pub official: &'a Picture,
    /// The picture before, as the game will show it.
    pub from: &'a Picture,
    pub ink: Option<&'a Ink>,
    /// The picture before has the same ink.
    pub is_still: bool,
    /// The next picture has the same ink.
    pub stays: bool,
}

/// How a macroblock is written anew: its quantiser, and what a bit costs in squares of errors.
#[derive(Clone, Copy)]
struct Taste {
    q: i32,
    price: f32,
}

impl Taste {
    fn new(q: i32) -> Self {
        Self { q, price: 0.13 * (q as f32 / 2.0).exp2() }
    }
}

/// The official side of a slice.
#[derive(Clone, Copy)]
struct Official<'a> {
    data: &'a [u8],
    mbs: &'a [Mb],
    notes: &'a [Note],
}

/// Where a macroblock is in its slice: its row, then its column.
type At = (usize, usize);

/// What is wanted of a macroblock.
struct Aim {
    want: Box<Square>,
    planes: usize,
    price: f32,
}

/// A macroblock that is written and drawn.
struct Ready {
    cost: f32,
    words: Out,
    mb: Mb,
    known: Known,
    pixels: Square,
    averages: [[i16; 16]; PLANES],
    levels: [[u8; 16]; PLANES],
}

/// How far some pixels are from others: the largest gap, and the sum of the squares.
#[derive(Clone, Copy)]
struct Gap {
    most: u8,
    squares: f32,
}

impl Gap {
    /// Whether nobody can tell them apart.
    fn is_invisible(self) -> bool {
        self.most <= 2 || (self.most <= 8 && self.squares <= 512.0)
    }
}

/// Room to try things.
struct Desk {
    aim: Aim,
    best: Ready,
    /// The bits of the last try, then those of the levels of what is tried.
    words: Out,
    levels: Out,
}

impl Desk {
    fn new(planes: usize) -> Self {
        let best = Ready {
            cost: 0.0,
            words: Out::default(),
            mb: Mb::default(),
            known: Known::default(),
            pixels: [[0; 1024]; PLANES],
            averages: [[0; 16]; PLANES],
            levels: [[0; 16]; PLANES],
        };
        let aim = Aim { want: Box::new([[0; 1024]; PLANES]), planes, price: 0.0 };
        Self { aim, best, words: Out::default(), levels: Out::default() }
    }
}

/// Something to say, and the data where the bits of its levels are.
#[derive(Clone, Copy)]
struct Words<'a> {
    said: &'a Said,
    data: &'a [u8],
}

/// A slice that is written again.
struct Writer<'a> {
    frame: &'a Frame<'a>,
    goal: &'a Goal<'a>,
    slice: Slice<'a>,
    official: Official<'a>,
    /// The macroblocks of the picture before that are not the official ones.
    is_changed: &'a [bool],
    /// The macroblocks of this slice that are the official ones, before the edges are smoothed.
    is_same: &'a mut [bool],
    out: Out,
}

impl Writer<'_> {
    fn write(mut self) -> Result<Vec<u8>, Fault> {
        let width = self.frame.layout.mb_cols;
        let first = self.slice.first * width;
        let is_anywhere = |ink: &Ink| ink.is_in(first..first + self.official.mbs.len());
        let is_whole = !self.is_changed.contains(&true);
        if is_whole && !self.goal.ink.is_some_and(is_anywhere) {
            self.is_same.fill(true);
            if let (Some(start), Some(end)) = (self.official.notes.first(), self.official.notes.last()) {
                self.out.copy(self.official.data, start.from as usize, end.to as usize);
            }
            return Ok(self.out.finish());
        }
        let mut desk = Desk::new(if self.frame.has_alpha { PLANES } else { 3 });
        for y in 0..self.slice.rows {
            let mut known = Known::default();
            for x in 0..width {
                let (at, here) = ((y, x), y * width + x);
                let drawing = self.goal.ink.and_then(|ink| ink.drawing(first + here));
                if drawing.is_none() && self.is_said_the_same(at, &known) {
                    let is_kept = if is_whole || self.has_its_source(at) {
                        self.keep(at, &mut known)?;
                        true
                    } else {
                        self.draw_again(at, &mut known, &mut desk)?
                    };
                    if is_kept {
                        self.copy_the_bits(here, &mut known);
                        continue;
                    }
                }
                self.say(at, &mut known, drawing, &mut desk)?;
            }
        }
        Ok(self.out.finish())
    }

    /// Whether the official bits say the same thing here: they only tell what the ones before do not let guess.
    fn is_said_the_same(&self, at: At, known: &Known) -> bool {
        let width = self.frame.layout.mb_cols;
        let here = at.0 * width + at.1;
        let kind = self.official.mbs[here].kind;
        if kind == SKIP {
            return true;
        }
        let around = around(self.slice.mbs, width, at).into_iter().zip(around(self.official.mbs, width, at));
        let mut around = around.filter_map(|(own, official)| own.zip(official));
        let has_seen = |which: usize| known.seen[which] == self.official.notes[here].known.seen[which];
        match kind {
            // Its averages are guessed from the pixels around.
            INTRA => {
                let is_same = |down: usize, right: usize| {
                    at.0 < down || at.1 < right || self.is_same[here - down * width - right]
                };
                has_seen(0)
                    && around.all(|(own, official)| own.q[0] == official.q[0])
                    && is_same(1, 0)
                    && is_same(0, 1)
                    && is_same(1, 1)
            }
            RESIDUAL => has_seen(1) && around.all(|(own, official)| own.v == official.v && own.q[1] == official.q[1]),
            _ => around.all(|(own, official)| own.v == official.v),
        }
    }

    /// Whether what the official macroblock takes from the picture before is still there.
    fn has_its_source(&self, (y, x): At) -> bool {
        let layout = self.frame.layout;
        let mb = &self.official.mbs[y * layout.mb_cols + x];
        let y = self.slice.first + y;
        match mb.kind {
            INTRA => true,
            SKIP => !self.is_changed[y * layout.mb_cols + x],
            _ => mb.v.iter().enumerate().all(|(quarter, v)| {
                let left = limited(self.frame.flags, v[0] + 32 * (2 * x + quarter % 2) as i32, layout.drawn_width) >> 1;
                let top = limited(self.frame.flags, v[1] + 32 * (2 * y + quarter / 2) as i32, layout.drawn_height) >> 1;
                // Between two pixels, six of them count.
                let range = |start: i32, count: usize| {
                    (start - 2).max(0) as usize / 32..=((start + 18) as usize / 32).min(count - 1)
                };
                range(top, layout.mb_rows)
                    .all(|y| range(left, layout.mb_cols).all(|x| !self.is_changed[y * layout.mb_cols + x]))
            }),
        }
    }

    /// The official macroblock stays where it is. Only what the next ones learn from those around can be different.
    fn keep(&mut self, at: At, known: &mut Known) -> Result<(), Fault> {
        let width = self.frame.layout.mb_cols;
        let here = at.0 * width + at.1;
        let official = self.official.mbs[here];
        let around = around(self.slice.mbs, width, at);
        let mut mb = Mb { q: quantisers(around), ..official };
        if official.kind == INTRA {
            // It moves like its neighbours, for those that come after.
            let [above, left, corner] = around.map(Option::<&Mb>::copied);
            mb.v = self.slice.vectors(&mut Bits { data: &[], at: 0 }, INTRA, &above, &left, &corner)?;
        }
        if let Some(which) = coded(official.kind) {
            mb.q[which] = official.q[which];
            if at.1 + 1 < width {
                known.seen[which] = self.official.notes[here + 1].known.seen[which];
            }
        }
        self.slice.mbs[here] = mb;
        self.is_same[here] = true;
        Ok(())
    }

    /// The official bits, from what the picture before shows now. Tells whether they still do.
    fn draw_again(&mut self, at: At, known: &mut Known, desk: &mut Desk) -> Result<bool, Fault> {
        let here = at.0 * self.frame.layout.mb_cols + at.1;
        let note = &self.official.notes[here];
        let (mut bits, planes) = (Bits { data: self.official.data, at: note.from as usize }, desk.aim.planes);
        let mut after = Known { list: note.known.list, seen: known.seen };
        self.look(at, planes, &mut desk.aim.want);
        self.slice.macroblock(&mut bits, self.frame, at, &mut after)?;
        let gap = self.gap(at, planes, &desk.aim.want);
        if gap.is_invisible() {
            known.seen = after.seen;
            self.is_same[here] = gap.most == 0;
        } else {
            self.show(at, planes, &desk.aim.want);
        }
        Ok(gap.is_invisible())
    }

    /// The bits of the official macroblock. The first ones tell its kind, with a code that the row changes.
    fn copy_the_bits(&mut self, here: usize, known: &mut Known) {
        let (note, kind) = (&self.official.notes[here], self.official.mbs[here].kind);
        let mut length = 0;
        if !self.frame.is_key {
            length = kind_code(&mut note.known.list.clone(), kind).1;
            let (value, length) = kind_code(&mut known.list, kind);
            self.out.put(value, length);
        }
        self.out.copy(self.official.data, note.from as usize + length, note.to as usize);
    }

    /// Finds what to say to show what is wanted, and says it.
    fn say(&mut self, at: At, known: &mut Known, drawing: Option<&Drawing>, desk: &mut Desk) -> Result<(), Fault> {
        let width = self.frame.layout.mb_cols;
        let here = at.0 * width + at.1;
        let (official, note, planes) = (self.official.mbs[here], self.official.notes[here], desk.aim.planes);
        self.is_same[here] = false;
        desk.best.cost = f32::INFINITY;
        let taste = match drawing {
            // What stays is worth some care when it comes. Then, it is left alone.
            Some(_) if self.goal.is_still => Taste { price: PATIENCE * Taste::new(Q).price, q: Q },
            Some(_) if self.goal.stays => Taste::new(Q - CARE),
            Some(_) => Taste::new(Q),
            None => Taste::new(Q - CLEAN),
        };
        desk.aim.price = taste.price;
        if let Some(drawing) = drawing {
            for plane in 0..planes {
                let start = self.slice.first * side(plane) * self.slice.planes[plane].pitch;
                let from = &self.goal.official.planes[plane][start..];
                let rows = self.rows_of(plane, at).zip(desk.aim.want[plane].chunks_exact_mut(side(plane)));
                rows.for_each(|(range, row)| row.copy_from_slice(&from[range]));
            }
            drawing.cover(&mut desk.aim.want, self.frame.has_alpha);
        } else {
            self.look(at, planes, &mut desk.aim.want);
            // The same thing, for those that are around now.
            let mut said = Said { kind: official.kind, v: official.v, parts: note.parts, ..Said::default() };
            said.q = coded(official.kind).map_or(0, |which| official.q[which]);
            for plane in (0..planes).filter(|&plane| note.parts[plane].has_averages) {
                said.averages[plane] = self.averages(at, plane);
            }
            let words = Words { said: &said, data: self.official.data };
            let gap = self.attempt(at, words, known, desk);
            if gap.is_invisible() {
                self.put(at, known, desk);
                let has_the_same_averages = || {
                    let kept = (0..planes).filter(|&plane| note.parts[plane].has_averages);
                    kept.into_iter().all(|plane| self.averages(at, plane) == said.averages[plane])
                };
                self.is_same[here] = gap.most == 0 && (official.kind != INTRA || has_the_same_averages());
                return Ok(());
            }
        }
        self.say_anew(at, known, drawing.is_some(), taste, desk);
        if desk.best.cost == f32::INFINITY {
            return Err(Fault::Bad("a part of a picture cannot be written"));
        }
        self.put(at, known, desk);
        Ok(())
    }

    fn say_anew(&mut self, at: At, known: &Known, has_ink: bool, taste: Taste, desk: &mut Desk) {
        /// Another kind than `SKIP` takes more bits than this to be of any use.
        const FEW: f32 = 40.0;
        let width = self.frame.layout.mb_cols;
        let official = self.official.mbs[at.0 * width + at.1];
        let planes = desk.aim.planes;
        let mut intra = vec![taste.q];
        if self.frame.is_key {
            intra.extend(Some(official.q[0]).filter(|&q| q < taste.q));
        } else {
            let plain = |kind: u8, v: [Pair; 4]| Said { kind, v, ..Said::default() };
            let gap = self.attempt(at, Words { said: &plain(SKIP, [[0; 2]; 4]), data: &[] }, known, desk);
            if gap.most <= 1 || desk.best.cost < FEW * taste.price || (!has_ink && gap.is_invisible()) {
                return;
            }
            let [above, left, _] = around(self.slice.mbs, width, at);
            let own = matches!(official.kind, INTER | RESIDUAL).then_some(official.v);
            let moves = [Some([[0; 2]; 4]), own, left.map(|mb| [mb.v[1]; 4]), above.map(|mb| [mb.v[2]; 4])];
            let v = self.movement(at, &moves, &desk.aim);
            let gap = self.attempt(at, Words { said: &plain(INTER, v), data: &[] }, known, desk);
            let mut guess = [[0; 1024]; PLANES];
            self.look(at, planes, &mut guess);
            let said = Said { q: taste.q, ..plain(RESIDUAL, v) };
            self.attempt_anew(at, said, Some(&guess), known, desk);
            // The picture before is a better guess than nothing at all.
            if gap.squares < 0.5 * spread(&desk.aim.want, planes) {
                return;
            }
        }
        for q in intra {
            self.attempt_anew(at, Said { kind: INTRA, q, ..Said::default() }, None, known, desk);
        }
    }

    fn attempt_anew(&mut self, at: At, said: Said, guess: Option<&Square>, known: &Known, desk: &mut Desk) {
        let mut levels = std::mem::take(&mut desk.levels);
        let said = describe(said, &desk.aim.want, guess, desk.aim.planes, &mut levels);
        levels.read(|data| self.attempt(at, Words { said: &said, data }, known, desk));
        desk.levels = levels;
    }

    /// Writes a macroblock and draws it. It becomes the best one if it costs less.
    fn attempt(&mut self, at: At, words: Words, known: &Known, desk: &mut Desk) -> Gap {
        let Desk { aim, best, words: out, .. } = desk;
        self.tell(at, words, known, out);
        let mut after = *known;
        let count = out.count();
        let is_right = out.read(|data| {
            let mut bits = Bits { data, at: 0 };
            self.slice.macroblock(&mut bits, self.frame, at, &mut after).is_ok() && bits.at == count
        });
        if !is_right {
            // Something is too far from what is around for its code. No video of the game goes that far.
            return Gap { most: u8::MAX, squares: f32::INFINITY };
        }
        let gap = self.gap(at, aim.planes, &aim.want);
        let cost = gap.squares + aim.price * count as f32;
        if cost < best.cost {
            (best.cost, best.known) = (cost, after);
            best.mb = self.slice.mbs[at.0 * self.frame.layout.mb_cols + at.1];
            self.look(at, aim.planes, &mut best.pixels);
            for plane in 0..aim.planes {
                best.averages[plane] = self.averages(at, plane);
                best.levels[plane] = self.blocks(at, plane, |plane, block| plane.levels[block]);
            }
            std::mem::swap(&mut best.words, out);
        }
        gap
    }

    /// Puts the best macroblock where it goes.
    fn put(&mut self, at: At, known: &mut Known, desk: &Desk) {
        let (best, width) = (&desk.best, self.frame.layout.mb_cols);
        self.slice.mbs[at.0 * width + at.1] = best.mb;
        self.show(at, desk.aim.planes, &best.pixels);
        for plane in 0..desk.aim.planes {
            for i in 0..(side(plane) / 8).pow(2) {
                let block = self.block(at, plane, i);
                self.slice.planes[plane].dcs[block] = best.averages[plane][i];
                self.slice.planes[plane].levels[block] = best.levels[plane][i];
            }
        }
        *known = best.known;
        self.out.append(&best.words);
    }

    /// The best movement of each quarter, among a few ones.
    fn movement(&mut self, at: At, moves: &[Option<[Pair; 4]>], aim: &Aim) -> [Pair; 4] {
        let mut best = [(f32::INFINITY, [0; 2]); 4];
        let is_new = |i: usize| moves[i].is_some() && !moves[..i].contains(&moves[i]);
        for v in (0..moves.len()).filter(|&i| is_new(i)).filter_map(|i| moves[i]) {
            (0..aim.planes).for_each(|plane| self.slice.predict(self.frame, plane, at, &v));
            for (quarter, best) in best.iter_mut().enumerate() {
                let mut sum = 0;
                for plane in 0..aim.planes {
                    let (side, half) = (side(plane), side(plane) / 2);
                    let rows = self.rows_of(plane, at).zip(aim.want[plane].chunks_exact(side));
                    for (row, want) in rows.skip(quarter / 2 * half).take(half) {
                        let part = quarter % 2 * half..(quarter % 2 + 1) * half;
                        sum += squares(&self.slice.planes[plane].out[row][part.clone()], &want[part]);
                    }
                }
                // Another movement than the ones before has to be worth its bits.
                if (sum as f32) < 0.95 * best.0 {
                    *best = (sum as f32, v[quarter]);
                }
            }
        }
        best.map(|(_, v)| v)
    }

    /// Writes a macroblock, for those that are around now.
    fn tell(&mut self, at: At, words: Words, known: &Known, out: &mut Out) {
        out.clear();
        let (said, width) = (words.said, self.frame.layout.mb_cols);
        if !self.frame.is_key {
            let (value, length) = kind_code(&mut known.list.clone(), said.kind);
            out.put(value, length);
        }
        let around = around(self.slice.mbs, width, at);
        if matches!(said.kind, INTER | RESIDUAL) {
            tell_the_movement(&said.v, around, out);
        }
        let Some(which) = coded(said.kind) else { return };
        let gap = said.q - quantisers(around)[which];
        let size = gap.unsigned_abs();
        match size {
            0..=2 => out.put(1 << size, size as usize + 1),
            3 | 4 => {
                out.put(0b1000, 4);
                out.put(size - 3, 1);
            }
            _ => {
                out.put(0, 4);
                out.put(size - 5, 5);
            }
        }
        if gap != 0 {
            out.flag(gap < 0);
        }
        // The guesses of the averages look at what kind of macroblock this is.
        self.slice.mbs[at.0 * width + at.1].kind = said.kind;
        let is_empty = |plane: usize| said.parts[plane].coded == 0 && said.averages[plane] == [0; 16];
        let has_colors = said.kind == INTRA || !is_empty(1) || !is_empty(2);
        for plane in 0..if self.frame.has_alpha { PLANES } else { 3 } {
            if plane == 1 && said.kind == RESIDUAL {
                out.flag(has_colors);
            }
            if chroma(plane) == 0 {
                tell_the_blocks(said.parts[plane].coded, known.seen[which][plane].0, out);
                if !(self.frame.flags.wide_dc() && said.parts[plane].coded == 0) {
                    out.flag(said.parts[plane].is_first);
                }
                self.tell_the_averages::<4>(at, plane, said, out);
            } else if has_colors {
                out.flag(false);
                out.put(said.parts[plane].coded.into(), 4);
                out.flag(said.parts[plane].is_first);
                self.tell_the_averages::<2>(at, plane, said, out);
            } else {
                continue;
            }
            out.copy(words.data, said.parts[plane].from as usize, said.parts[plane].to as usize);
        }
    }

    /// Writes how far each average is from its guess, in steps, and keeps what the decoder will find.
    fn tell_the_averages<const N: usize>(&mut self, at: At, plane: usize, said: &Said, out: &mut Out) {
        let mb_cols = self.frame.layout.mb_cols;
        let is_intra = said.kind == INTRA;
        let (least, most) = self.frame.averages(is_intra);
        let scale = i64::from(DC_SCALE[(said.q as usize).max(8)]);
        let mut steps = [0i32; 16];
        for (i, step) in steps.iter_mut().enumerate().take(N * N) {
            let (x, y) = place(i);
            let (x, y) = (N * at.1 + x, N * at.0 + y);
            let guess = guess::<N>(&self.slice.planes[plane], self.slice.mbs, mb_cols, is_intra, at, (x, y));
            let want = i32::from(said.averages[plane][i]).clamp(least, most);
            let shown = |size: i32| {
                let value = ((i64::from(size) * scale + 512) >> 10) as i32;
                (guess + if want < guess { -value } else { value }).clamp(least, most)
            };
            let near = (i64::from((want - guess).abs()) * 1024 / scale).min(i64::from(MOST_STEPS) - 1) as i32;
            let is_next_nearer = (shown(near + 1) - want).abs() < (shown(near) - want).abs();
            let size = near + i32::from(is_next_nearer);
            *step = if want < guess { -size } else { size };
            self.slice.planes[plane].dcs[y * N * mb_cols + x] = shown(size) as i16;
        }
        out.flag(steps != [0; 16]);
        if steps != [0; 16] {
            for step in &steps[..N * N] {
                out.size(step.unsigned_abs(), 3);
                if *step != 0 {
                    out.flag(*step < 0);
                }
            }
        }
    }

    /// The pixels of each row of a macroblock in a plane.
    fn rows_of(&self, plane: usize, (y, x): At) -> impl Iterator<Item = Range<usize>> + use<> {
        let (side, pitch) = (side(plane), self.slice.planes[plane].pitch);
        let first = (y * pitch + x) * side;
        (0..side).map(move |row| first + row * pitch..first + row * pitch + side)
    }

    /// Where a block of a macroblock is among those of its plane.
    fn block(&self, (row, col): At, plane: usize, block: usize) -> usize {
        let (n, (x, y)) = (side(plane) / 8, place(block));
        (row * n + y) * n * self.frame.layout.mb_cols + col * n + x
    }

    /// Something of each block of a macroblock.
    fn blocks<T: Copy + Default>(&self, at: At, plane: usize, get: impl Fn(&Plane, usize) -> T) -> [T; 16] {
        let mut all = [T::default(); 16];
        let blocks = all.iter_mut().enumerate().take((side(plane) / 8).pow(2));
        blocks.for_each(|(i, one)| *one = get(&self.slice.planes[plane], self.block(at, plane, i)));
        all
    }

    fn averages(&self, at: At, plane: usize) -> [i16; 16] {
        self.blocks(at, plane, |plane, block| plane.dcs[block])
    }

    fn look(&self, at: At, planes: usize, square: &mut Square) {
        for (plane, square) in square.iter_mut().enumerate().take(planes) {
            let rows = self.rows_of(plane, at).zip(square.chunks_exact_mut(side(plane)));
            rows.for_each(|(range, row)| row.copy_from_slice(&self.slice.planes[plane].out[range]));
        }
    }

    fn show(&mut self, at: At, planes: usize, square: &Square) {
        for (plane, square) in square.iter().enumerate().take(planes) {
            let rows = self.rows_of(plane, at).zip(square.chunks_exact(side(plane)));
            rows.for_each(|(range, row)| self.slice.planes[plane].out[range].copy_from_slice(row));
        }
    }

    fn gap(&self, at: At, planes: usize, square: &Square) -> Gap {
        let (mut most, mut sum) = (0, 0);
        for (plane, square) in square.iter().enumerate().take(planes) {
            for (range, row) in self.rows_of(plane, at).zip(square.chunks_exact(side(plane))) {
                let own = &self.slice.planes[plane].out[range];
                most = own.iter().zip(row).fold(most, |most, (one, other)| most.max(one.abs_diff(*other)));
                sum += squares(own, row);
            }
        }
        Gap { most, squares: sum as f32 }
    }
}

/// Those above, on the left, and between both.
fn around(mbs: &[Mb], width: usize, (y, x): At) -> [Option<&Mb>; 3] {
    let here = y * width + x;
    [(1, 0), (0, 1), (1, 1)].map(|(up, left)| (y >= up && x >= left).then(|| &mbs[here - up * width - left]))
}

/// The quantisers that a macroblock has as long as it does not tell others.
fn quantisers(around: [Option<&Mb>; 3]) -> [i32; 2] {
    [0, 1].map(|which| match around {
        [Some(above), Some(left), Some(corner)] => median(above.q[which], left.q[which], corner.q[which]),
        [Some(mb), ..] | [_, Some(mb), _] => mb.q[which],
        _ => 16,
    })
}

/// Which of the two quantisers and of the two things that a row has seen a kind of macroblock uses.
fn coded(kind: u8) -> Option<usize> {
    match kind {
        INTRA => Some(0),
        RESIDUAL => Some(1),
        _ => None,
    }
}

/// The code of a kind of macroblock, and its length. The kind then has a shorter one.
fn kind_code(list: &mut [u8; 4], kind: u8) -> (u32, usize) {
    let place = list.iter().position(|&one| one == kind).unwrap_or_default();
    if place > 0 {
        list.swap(place, place - 1);
    }
    [(0b1, 1), (0b10, 2), (0, 3), (0b100, 3)][place]
}

/// Writes how far the movements are from those around.
fn tell_the_movement(v: &[Pair; 4], [above, left, corner]: [Option<&Mb>; 3], out: &mut Out) {
    let is_one = v.iter().all(|one| *one == v[0]);
    out.flag(is_one);
    for part in 0..2 {
        let of = |mb: &Mb, quarter: usize| mb.v[quarter][part];
        let v = v.map(|v| v[part]);
        let first = match (above, left, corner) {
            (Some(above), Some(left), Some(corner)) => median(of(above, 2), of(left, 1), of(corner, 3)),
            (Some(above), ..) => median(of(above, 0), of(above, 2), of(above, 3)),
            (_, Some(left), _) => median(of(left, 0), of(left, 1), of(left, 3)),
            _ => 0,
        };
        out.difference(v[0] - first);
        if is_one {
            continue;
        }
        let beside = |left: &Mb| median(of(left, 1), of(left, 3), v[0]);
        let (second, third) = match (above, left) {
            (Some(above), left) => {
                let third = left.map_or_else(|| median(of(above, 2), v[0], v[1]), beside);
                (median(of(above, 2), of(above, 3), v[0]), third)
            }
            (None, Some(left)) => (median(of(left, 1), v[0], v[2]), beside(left)),
            _ => (v[0], v[0]),
        };
        out.difference(v[1] - second);
        out.difference(v[2] - third);
        out.difference(v[3] - median(v[0], v[1], v[2]));
    }
}

/// Writes which blocks of a plane that is not one of the colors have levels.
fn tell_the_blocks(coded: u16, seen: u32, out: &mut Out) {
    let ones = seen.count_ones();
    let (sent, ones) = if ones >= 8 { (!coded, 16 - ones) } else { (coded, ones) };
    let sent = u32::from(sent);
    out.flag(sent == 0);
    if sent != 0 && ones > 3 {
        out.put(sent, 16);
    } else if sent != 0 {
        for four in [0, 4, 8, 12].map(|at| sent >> at & 15) {
            out.flag(four == 0);
            if four != 0 {
                out.put(four, 4);
            }
        }
    }
}

fn squares(one: &[u8], other: &[u8]) -> u32 {
    one.iter().zip(other).map(|(one, other)| u32::from(one.abs_diff(*other)).pow(2)).sum()
}

/// How far some pixels are from the averages of their planes, in squares.
fn spread(square: &Square, planes: usize) -> f32 {
    let of = |(plane, pixels): (usize, &[u8; 1024])| {
        let count = side(plane).pow(2);
        let sum: u32 = pixels[..count].iter().map(|&value| u32::from(value)).sum();
        let squares: u32 = pixels[..count].iter().map(|&value| u32::from(value).pow(2)).sum();
        squares as f32 - (sum as f32).powi(2) / count as f32
    };
    square.iter().enumerate().take(planes).map(of).sum()
}

impl Decoder {
    /// Writes the picture that was drawn last, from the notes of `draw`, and draws it in `to`. `is_changed` tells which
    /// macroblocks are not the official ones: those of the picture before, then those of this one.
    pub fn rewrite(
        &mut self,
        goal: &Goal,
        notes: &mut Notes,
        to: &mut Picture,
        is_changed: &mut Vec<bool>,
    ) -> Result<Vec<u8>, Fault> {
        // What does not change is already there.
        std::mem::swap(to, &mut notes.before);
        notes.mbs.clone_from(&self.mbs);
        let layout = self.layout.clone();
        let (flags, strings) = head(&layout, goal.packet)?;
        let has_alpha = self.setup.alpha && flags.constant_alpha().is_none();
        let frame = Frame { layout: &layout, flags, is_key: goal.is_key, from: goal.from, has_alpha };
        if goal.is_key {
            // It needs nothing of the picture before.
            is_changed.fill(false);
        }
        let mut is_same = vec![false; self.mbs.len()];
        let mut same = &mut is_same[..];
        let mut slices = Vec::with_capacity(strings.len());
        for (slice, &data) in self.slices(to).into_iter().zip(&strings) {
            let mbs = slice.first * layout.mb_cols..(slice.first + slice.rows) * layout.mb_cols;
            let mut out = Out::default();
            if slice.first == 0 {
                out.copy(data, 0, notes.start);
            }
            let is_same = cut(&mut same, mbs.len());
            let official = Official { data, mbs: &notes.mbs[mbs.clone()], notes: &notes.of[mbs] };
            let writer = Writer { frame: &frame, goal, slice, official, is_changed: &*is_changed, is_same, out };
            slices.push(writer.write()?);
        }
        if let Some(value) = flags.constant_alpha() {
            to.planes[3].fill(value);
        }
        self.smooth(&frame, &notes.marks, to);
        let changed = |mb: usize| {
            let (row, col) = (mb / layout.mb_cols, mb % layout.mb_cols);
            // The edges look at the macroblocks around.
            let near = |at: usize, count: usize| at.saturating_sub(1)..(at + 2).min(count);
            let is_safe = near(row, layout.mb_rows)
                .all(|row| near(col, layout.mb_cols).all(|col| is_same[row * layout.mb_cols + col]));
            let is_other = |plane: usize| {
                let (side, pitch) = (side(plane), to.pitch[plane]);
                (0..side)
                    .map(|y| (row * side + y) * pitch + col * side)
                    .any(|at| to.planes[plane][at..at + side] != goal.official.planes[plane][at..at + side])
            };
            !is_safe && (0..PLANES).filter(|&plane| exists(plane, self.setup.alpha)).any(is_other)
        };
        let all: Vec<_> = (0..is_same.len()).map(changed).collect();
        *is_changed = all;
        // The flags, where each slice but the first one starts, then the slices.
        let mut packet = goal.packet[..4].to_vec();
        let mut start = layout.head();
        for slice in &slices[..slices.len() - 1] {
            start += slice.len();
            packet.extend((start as u32).to_le_bytes());
        }
        packet.resize(layout.head(), 0);
        packet.extend(slices.concat());
        Ok(packet)
    }
}
