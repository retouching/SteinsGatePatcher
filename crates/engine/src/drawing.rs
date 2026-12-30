//! Draws the characters that the game font lacks: accents on its own letters first, then the
//! font file of the translation.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io::{Read, Seek};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use unicode_normalization::char::decompose_canonical;

use crate::charset::{self, Alphabet, Style};
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::format::{Fast, Source, encode_png};
use crate::image::{Area, Pixel};

/// Side of a glyph on the font sheet, in pixels.
pub const CELL: usize = 48;
/// Glyphs per row of a font sheet.
const COLUMNS: usize = charset::COLUMNS as usize;
/// Width of a font sheet, in pixels.
const WIDTH: usize = COLUMNS * CELL;
/// The first glyphs: nearly all that the English version writes, and the letters that the drawn ones are made of.
const COMMON: usize = 704;
/// Pixels per unit of `Edition::width`.
pub const UNIT: f32 = CELL as f32 / charset::FULL_WIDTH as f32;

/// Bottom of the letters.
const BASELINE: f32 = 42.5;
/// Height of the capitals.
const CAPITALS: f32 = 38.0;
/// Rows of the dot of `i` and `j`.
const DOT_ROWS: usize = 13;
/// Thickness of the accents, close to the thin strokes of the letters.
const PEN: f32 = 4.2;

/// A sheet of the game font: white glyphs, of which only the opacity matters.
pub struct Sheet {
    /// The first rows, or all of them.
    alpha: Vec<u8>,
    /// Another one each time that a sheet is read.
    pub number: usize,
}

impl Sheet {
    /// Reads the glyphs that the texts use the most. `cells` reads the others.
    pub fn common(name: &str, png: impl Read + Seek, edition: Edition) -> Result<Self> {
        // The texts of the other versions have glyphs from all the sheet.
        Self::read(name, png, if edition.is_english() { COMMON / COLUMNS } else { usize::MAX })
    }

    /// Reads the whole sheet, to change it.
    pub fn whole(name: &str, png: impl Read + Seek) -> Result<Self> {
        Self::read(name, png, usize::MAX)
    }

    /// Reads the first rows of glyphs, or as many as there are.
    fn read(name: &str, png: impl Read + Seek, rows: usize) -> Result<Self> {
        let mut alpha = Vec::new();
        read_rows(name, png, rows, |row| alpha.extend(row.iter().map(|pixel| pixel[3])))?;
        alpha.shrink_to_fit();
        Ok(Self { alpha, number: next_number() })
    }

    #[cfg(test)]
    pub fn blank() -> Self {
        let height = usize::from(Edition::English.glyphs()) / COLUMNS * CELL;
        Self { alpha: vec![0; WIDTH * height], number: next_number() }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut pixels = vec![[255; 4]; WIDTH];
        let rows = |put: &mut dyn FnMut(&[Pixel])| {
            for row in self.alpha.as_chunks::<WIDTH>().0 {
                pixels.iter_mut().zip(row).for_each(|(pixel, &alpha)| pixel[3] = alpha);
                put(&pixels);
            }
            Ok::<_, Infallible>(())
        };
        let Ok(png) = encode_png((WIDTH, self.alpha.len() / WIDTH), Fast::ToWrite, rows);
        png
    }

    /// Whether a glyph was read.
    pub fn has(&self, glyph: u16) -> bool {
        offset(glyph, CELL - 1) < self.alpha.len()
    }

    /// The rows of a glyph that was read.
    pub fn rows(&self, glyph: u16) -> impl Iterator<Item = &[u8]> {
        (0..CELL).map(move |y| &self.alpha[offset(glyph, y)..][..CELL])
    }

    pub fn cell(&self, glyph: u16) -> Cell {
        let mut cell = Cell::empty();
        cell.rows_mut().zip(self.rows(glyph)).for_each(|(row, known)| row.copy_from_slice(known));
        cell
    }

    pub fn set_cell(&mut self, glyph: u16, cell: &Cell) {
        for (y, row) in cell.rows().enumerate() {
            self.alpha[offset(glyph, y)..][..CELL].copy_from_slice(row);
        }
    }
}

/// Tells what was read from what is read later. It is never 0.
fn next_number() -> usize {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// Reads some glyphs of a sheet that may be far in it.
pub fn cells(name: &str, png: impl Read + Seek, glyphs: &[u16]) -> Result<HashMap<u16, Cell>> {
    let place = |glyph: u16| (usize::from(glyph) / COLUMNS, usize::from(glyph) % COLUMNS * CELL);
    let mut cells: HashMap<_, _> = glyphs.iter().map(|&glyph| (glyph, Cell { alpha: Vec::new() })).collect();
    let last = glyphs.iter().map(|&glyph| place(glyph).0 + 1).max().unwrap_or(0);
    let mut y = 0;
    read_rows(name, png, last, |row| {
        for (&glyph, cell) in cells.iter_mut().filter(|(glyph, _)| place(**glyph).0 == y / CELL) {
            cell.alpha.extend(row[place(glyph).1..][..CELL].iter().map(|pixel| pixel[3]));
        }
        y += 1;
    })?;
    Ok(cells)
}

/// Gives the pixels of the first rows of glyphs.
fn read_rows(name: &str, png: impl Read + Seek, rows: usize, take: impl FnMut(&[Pixel])) -> Result<()> {
    let bad = |reason: String| Error::game_file(name, reason);
    let mut source = Source::new(png).map_err(bad)?;
    let known = Edition::ALL.map(|edition| usize::from(edition.glyphs()) / COLUMNS);
    let all = source.height / CELL;
    if source.width != WIDTH || source.height % CELL != 0 || !known.contains(&all) {
        return Err(bad("unexpected font size".into()));
    }
    source.rows(Area(0, 0, WIDTH as i32, (rows.min(all) * CELL) as i32), take).map_err(bad)
}

/// Position of a row of a glyph in the sheet.
fn offset(glyph: u16, y: usize) -> usize {
    let (row, column) = (usize::from(glyph) / COLUMNS, usize::from(glyph) % COLUMNS);
    (row * CELL + y) * WIDTH + column * CELL
}

/// The opacity of the pixels of one glyph.
#[derive(Clone, PartialEq, Eq)]
pub struct Cell {
    alpha: Vec<u8>,
}

/// Smallest rectangle that holds the ink of a glyph. The right and bottom edges are excluded.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bounds {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

type Point = (f32, f32);

impl Cell {
    pub fn empty() -> Self {
        Self { alpha: vec![0; CELL * CELL] }
    }

    #[cfg(test)]
    pub fn alpha(&self) -> &[u8] {
        &self.alpha
    }

    pub fn rows(&self) -> impl Iterator<Item = &[u8; CELL]> {
        self.alpha.as_chunks().0.iter()
    }

    fn rows_mut(&mut self) -> impl Iterator<Item = &mut [u8; CELL]> {
        self.alpha.as_chunks_mut().0.iter_mut()
    }

    fn bounds(&self) -> Option<Bounds> {
        let inked = |x: usize, y: usize| self.alpha[y * CELL + x] > 80;
        let mut columns = (0..CELL).filter(|&x| (0..CELL).any(|y| inked(x, y)));
        let mut rows = (0..CELL).filter(|&y| (0..CELL).any(|x| inked(x, y)));
        let (left, top) = (columns.next()?, rows.next()?);
        let (right, bottom) = (columns.next_back().unwrap_or(left) + 1, rows.next_back().unwrap_or(top) + 1);
        Some(Bounds { left: left as f32, right: right as f32, top: top as f32, bottom: bottom as f32 })
    }

    fn overlay(&mut self, other: &Self) {
        self.alpha.iter_mut().zip(&other.alpha).for_each(|(alpha, &over)| *alpha = (*alpha).max(over));
    }

    /// The glyph with every row resampled: the pixel `x` covers `from(x)..from(x + 1)`.
    fn resample_rows(&self, from: impl Fn(f32) -> f32) -> Self {
        let mut out = Self::empty();
        for (source, target) in self.rows().zip(out.rows_mut()) {
            for (x, alpha) in target.iter_mut().enumerate() {
                *alpha = average(source, from(x as f32), from(x as f32 + 1.0));
            }
        }
        out
    }

    fn transposed(&self) -> Self {
        let mut out = Self::empty();
        for y in 0..CELL {
            for x in 0..CELL {
                out.alpha[x * CELL + y] = self.alpha[y * CELL + x];
            }
        }
        out
    }

    fn moved(&self, dx: f32, dy: f32) -> Self {
        self.resample_rows(|x| x - dx).transposed().resample_rows(|y| y - dy).transposed()
    }

    fn scaled_x(&self, factor: f32) -> Self {
        self.resample_rows(|x| x / factor)
    }

    /// The glyph with the part above the baseline squeezed.
    fn lowered(&self, factor: f32) -> Self {
        let from = |y: f32| if y < BASELINE { BASELINE - (BASELINE - y) / factor } else { y };
        self.transposed().resample_rows(from).transposed()
    }

    fn cut_after(&self, x: f32) -> Self {
        let mut out = self.clone();
        out.rows_mut().for_each(|row| row[x.round() as usize..].fill(0));
        out
    }

    fn turned(&self) -> Self {
        Self { alpha: self.alpha.iter().rev().copied().collect() }
    }

    /// Draws a line through the points, with square ends.
    fn stroke(&mut self, points: &[Point], thickness: f32) {
        for (index, pair) in points.windows(2).enumerate() {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            let length = (x1 - x0).hypot(y1 - y0).max(0.01);
            let (ux, uy) = ((x1 - x0) / length, (y1 - y0) / length);
            // Consecutive segments overlap, so that the joints are filled.
            let before = if index > 0 { thickness / 2.0 } else { 0.0 };
            let after = if index + 2 < points.len() { thickness / 2.0 } else { 0.0 };
            self.paint(|x, y| {
                let along = (x - x0) * ux + (y - y0) * uy;
                let across = ((y - y0) * ux - (x - x0) * uy).abs();
                let end = (along + before).min(length + after - along);
                let side = if along < 0.0 {
                    (x - x0).hypot(y - y0)
                } else if along > length {
                    (x - x1).hypot(y - y1)
                } else {
                    across
                };
                (thickness / 2.0 + 0.5 - side).min(end + 0.5)
            });
        }
    }

    fn square(&mut self, (x, y): Point, width: f32, height: f32) {
        self.stroke(&[(x - width / 2.0, y), (x + width / 2.0, y)], height);
    }

    fn ring(&mut self, (cx, cy): Point, radius: f32, thickness: f32) {
        self.paint(|x, y| thickness / 2.0 + 0.5 - ((x - cx).hypot(y - cy) - radius).abs());
    }

    /// Adds ink given the coverage at the centre of each pixel.
    fn paint(&mut self, coverage: impl Fn(f32, f32) -> f32) {
        for (index, alpha) in self.alpha.iter_mut().enumerate() {
            let (x, y) = ((index % CELL) as f32 + 0.5, (index / CELL) as f32 + 0.5);
            *alpha = (*alpha).max((coverage(x, y).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
}

/// Mean of the values between two positions. Outside of the row there is no ink.
fn average(row: &[u8], from: f32, to: f32) -> u8 {
    let (first, last) = (from.max(0.0), to.min(row.len() as f32));
    if last <= first {
        return 0;
    }
    let mut sum = 0.0;
    let mut at = first;
    while at < last {
        let next = (at.floor() + 1.0).min(last);
        sum += f32::from(row[at as usize]) * (next - at);
        at = next;
    }
    (sum / (to - from)).round() as u8
}

/// A drawn character and the space it takes on the line, in pixels.
#[derive(Clone)]
pub struct Drawn {
    cell: Cell,
    advance: f32,
}

impl Drawn {
    /// Wanted width, in the units of `Edition::width`.
    pub fn width(&self) -> f32 {
        self.advance / UNIT
    }

    #[cfg(test)]
    pub fn natural(&self) -> Cell {
        self.cell.clone()
    }

    /// The glyph adjusted to the width of a slot of the font: narrowed if it is too wide, centred otherwise.
    pub fn fitted(&self, width: u32) -> Cell {
        let room = width as f32 * UNIT;
        if self.advance > room {
            self.cell.scaled_x(room / self.advance)
        } else {
            self.cell.moved(((room - self.advance) / 2.0).round(), 0.0)
        }
    }

    /// Moves the glyph and widens its space so that the ink stays inside.
    fn framed(mut self) -> Self {
        if let Some(Bounds { left, right, .. }) = self.cell.bounds() {
            let shift = (1.0 - left).max(0.0);
            if shift > 0.0 {
                self.cell = self.cell.moved(shift, 0.0);
            }
            self.advance = (self.advance + shift).max(right + shift + 1.0);
        }
        self
    }
}

/// `FONT2.PNG` holds the same glyphs as `FONT.PNG`, but these ones are in the middle of their cell.
pub fn is_centred(slot: u16) -> bool {
    slot >= 128
}

/// A glyph of some width in the middle of its cell.
pub fn centred(cell: &Cell, width: u32) -> Cell {
    cell.moved(((CELL as f32 - width as f32 * UNIT) / 2.0).round(), 0.0)
}

/// Builds missing characters from the letters of the game.
pub struct Composer<'a> {
    pub sheet: &'a Sheet,
    pub alphabet: Alphabet,
}

impl Composer<'_> {
    pub fn draw(&self, c: char) -> Option<Drawn> {
        if let Some(width) = blank_width(c) {
            return Some(Drawn { cell: Cell::empty(), advance: width as f32 * UNIT });
        }
        if let Some(drawn) = self.special(c) {
            return Some(drawn.framed());
        }
        let (mut base, mut marks) = (None, Vec::new());
        decompose_canonical(c, |part| if base.is_none() { base = Some(part) } else { marks.push(part) });
        let base = base?;
        if marks.is_empty() || marks.iter().any(|&mark| Mark::new(mark).is_none()) {
            return None;
        }
        let marks: Vec<_> = marks.into_iter().filter_map(Mark::new).collect();
        let mut drawn = self.letter(base).or_else(|| self.special(base))?;
        if matches!(base, 'i' | 'j') && marks.iter().any(|mark| mark.above()) {
            drawn.cell.alpha[..DOT_ROWS * CELL].fill(0);
        }
        self.add_marks(&mut drawn.cell, base, &marks);
        Some(drawn.framed())
    }

    fn letter(&self, c: char) -> Option<Drawn> {
        let glyph = self.alphabet.glyph(c)?;
        Some(Drawn { cell: self.sheet.cell(glyph), advance: self.alphabet.edition.width(glyph) as f32 * UNIT })
    }

    fn add_marks(&self, cell: &mut Cell, base: char, marks: &[Mark]) {
        const GAP: f32 = 2.9;
        const BETWEEN: f32 = 1.4;
        const TOP: f32 = 0.8;

        let Some(letter) = cell.bounds() else { return };
        let above: Vec<_> = marks.iter().filter(|mark| mark.above() && !mark.beside(base)).collect();
        let mut top = letter.top;
        if !above.is_empty() {
            let height: f32 = above.iter().map(|mark| mark.height()).sum::<f32>() + BETWEEN * (above.len() - 1) as f32;
            let lowest_top = TOP + height + GAP;
            if top < lowest_top {
                *cell = cell.lowered((BASELINE - lowest_top) / (BASELINE - top));
                top = lowest_top;
            }
        }
        let centre = (letter.left + letter.right) / 2.0;
        let mut bottom = top - GAP;
        for mark in above {
            mark.draw(cell, (centre, bottom), &letter);
            bottom -= mark.height() + BETWEEN;
        }
        for mark in marks.iter().filter(|mark| !mark.above()) {
            mark.draw(cell, (centre, BASELINE), &letter);
        }
        if marks.iter().any(|mark| mark.beside(base)) {
            let x = letter.right + 3.2;
            cell.stroke(&[(x + 0.8, letter.top + 0.5), (x - 0.8, letter.top + 9.0)], 3.4);
        }
    }

    /// Characters without a canonical decomposition.
    fn special(&self, c: char) -> Option<Drawn> {
        let join = |left: char, right: char, overlap: f32| {
            let (mut drawn, right) = (self.letter(left)?, self.letter(right)?);
            let (ink, right_ink) = (drawn.cell.bounds()?, right.cell.bounds()?);
            let shift = ink.right - overlap - right_ink.left;
            if left == 'O' {
                // The stem of the E replaces the right side of the O.
                drawn.cell = drawn.cell.cut_after(ink.right - overlap + 3.0);
            }
            // The pair can be wider than a cell: it is narrowed before the letters are joined.
            let wanted = shift + right.advance;
            let factor = (CELL as f32 / wanted).min(1.0);
            drawn.cell = drawn.cell.scaled_x(factor);
            drawn.cell.overlay(&right.cell.resample_rows(|x| x / factor - shift));
            drawn.advance = wanted * factor;
            Some(drawn)
        };
        let crossed = |letter: char, line: &dyn Fn(&Bounds) -> [Point; 2], thickness: f32| {
            let mut drawn = self.letter(letter)?;
            let line = line(&drawn.cell.bounds()?);
            drawn.cell.stroke(&line, thickness);
            Some(drawn)
        };
        let paths = |advance: f32, thickness: f32, curves: &[Path]| {
            let mut cell = Cell::empty();
            curves.iter().for_each(|path| cell.stroke(&path.points(), thickness));
            let fixed =
                if self.alphabet.style == Style::Fixed { charset::FIXED_WIDTH as f32 * UNIT / advance } else { 1.0 };
            Some(Drawn { cell: cell.scaled_x(fixed.min(1.0)), advance: advance * fixed.min(1.0) })
        };
        let slash = |ink: &Bounds| [(ink.left - 0.5, ink.bottom + 1.0), (ink.right + 0.5, ink.top - 1.0)];
        let bar_right = |ink: &Bounds| [(ink.right - 15.0, ink.top + 6.0), (ink.right + 2.5, ink.top + 6.0)];
        let bar_left = |ink: &Bounds| [(ink.left - 3.0, 23.5), (ink.left + 13.0, 23.5)];

        match c {
            'œ' => join('o', 'e', 5.0),
            'Œ' => join('O', 'E', 11.0),
            'æ' => join('a', 'e', 5.0),
            'Æ' => join('A', 'E', 13.0),
            'ø' | 'Ø' => crossed(if c == 'ø' { 'o' } else { 'O' }, &slash, 3.2),
            'ł' | 'Ł' => {
                crossed(if c == 'ł' { 'l' } else { 'L' }, &|ink| [(ink.left - 3.5, 28.5), (ink.left + 8.5, 19.5)], 3.4)
            }
            'đ' => crossed('d', &bar_right, 3.4),
            'Đ' | 'Ð' => crossed('D', &bar_left, 3.6),
            'ħ' => crossed('h', &|ink| [(ink.left - 3.0, 10.0), (ink.left + 14.0, 10.0)], 3.4),
            'Ħ' => crossed('H', &|ink| [(ink.left - 2.5, 13.0), (ink.right + 2.5, 13.0)], 3.4),
            'ŧ' | 'Ŧ' => crossed(
                if c == 'ŧ' { 't' } else { 'T' },
                &|ink| [((ink.left + ink.right) / 2.0 - 7.0, 27.0), ((ink.left + ink.right) / 2.0 + 7.0, 27.0)],
                3.4,
            ),
            '€' => {
                let mut drawn = crossed('C', &|ink| [(ink.left - 3.0, 20.0), (ink.left + 17.0, 20.0)], 3.2)?;
                let left = drawn.cell.bounds()?.left;
                drawn.cell.stroke(&[(left, 27.0), (left + 19.0, 27.0)], 3.2);
                Some(drawn)
            }
            'ı' => {
                let mut drawn = self.letter('i')?;
                drawn.cell.alpha[..DOT_ROWS * CELL].fill(0);
                Some(drawn)
            }
            'þ' => {
                let mut drawn = self.letter('p')?;
                let ascender = self.letter('b')?.cell;
                let shift = drawn.cell.bounds()?.left - ascender.bounds()?.left;
                drawn.cell.overlay(&ascender.moved(shift, 0.0));
                Some(drawn)
            }
            'ð' => {
                let mut drawn = self.letter('o')?;
                drawn.cell.stroke(&Path::from((8.0, 6.5)).curve((17.0, 8.5), (25.0, 16.0), (25.0, 29.0)).points(), PEN);
                drawn.cell.stroke(&[(8.5, 14.5), (21.0, 7.0)], 3.2);
                Some(drawn)
            }
            '¿' | '¡' => {
                let drawn = self.letter(if c == '¿' { '?' } else { '!' })?;
                let turned = drawn.cell.turned();
                let (before, after) = (drawn.cell.bounds()?, turned.bounds()?);
                Some(Drawn { cell: turned.moved(before.left - after.left, 10.0 - after.top), ..drawn })
            }
            '‚' | '„' => {
                let drawn = self.letter(if c == '‚' { '’' } else { '”' })?;
                let down = 38.0 - drawn.cell.bounds()?.top;
                Some(Drawn { cell: drawn.cell.moved(0.0, down), ..drawn })
            }
            '«' => paths(24.0, 3.4, &[chevron(12.0, 4.0), chevron(20.5, 12.5)]),
            '»' => paths(24.0, 3.4, &[chevron(3.5, 11.5), chevron(12.0, 20.0)]),
            '‹' => paths(15.0, 3.4, &[chevron(11.5, 3.5)]),
            '›' => paths(15.0, 3.4, &[chevron(3.5, 11.5)]),
            'ß' => paths(
                30.0,
                4.8,
                &[Path::from((5.7, 42.0))
                    .line((5.7, 15.5))
                    .curve((5.7, 9.0), (9.8, 6.4), (14.6, 6.4))
                    .curve((19.6, 6.4), (22.9, 9.2), (22.9, 13.4))
                    .curve((22.9, 18.6), (15.6, 19.4), (15.6, 23.6))
                    .curve((15.6, 28.2), (26.0, 27.8), (26.0, 34.6))
                    .curve((26.0, 38.8), (22.6, 40.9), (18.4, 40.9))
                    .curve((15.8, 40.9), (13.6, 40.2), (12.0, 39.2))],
            ),
            'Þ' => paths(
                30.0,
                4.8,
                &[
                    Path::from((6.2, 5.0)).line((6.2, 42.0)),
                    Path::from((6.2, 13.6))
                        .line((15.4, 13.6))
                        .curve((21.6, 13.6), (25.0, 16.8), (25.0, 22.4))
                        .curve((25.0, 28.0), (21.6, 31.2), (15.4, 31.2))
                        .line((6.2, 31.2)),
                ],
            ),
            _ => None,
        }
    }
}

/// Spaces that keep the words around them on the same line.
pub fn blank_width(c: char) -> Option<u32> {
    match c {
        '\u{00A0}' => Some(17),
        '\u{202F}' | '\u{2009}' => Some(9),
        _ => None,
    }
}

fn chevron(outer: f32, tip: f32) -> Path {
    Path::from((outer, 20.0)).line((tip, 27.0)).line((outer, 34.0))
}

/// A line made of straight and curved parts.
struct Path(Vec<Point>);

impl Path {
    fn from(start: Point) -> Self {
        Self(vec![start])
    }

    fn line(mut self, to: Point) -> Self {
        self.0.push(to);
        self
    }

    fn curve(mut self, (ax, ay): Point, (bx, by): Point, (x1, y1): Point) -> Self {
        const STEPS: u16 = 10;
        let (x0, y0) = self.0[self.0.len() - 1];
        for step in 1..=STEPS {
            let t = f32::from(step) / f32::from(STEPS);
            let u = 1.0 - t;
            let mix = |p0: f32, p1: f32, p2: f32, p3: f32| {
                u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
            };
            self.0.push((mix(x0, ax, bx, x1), mix(y0, ay, by, y1)));
        }
        self
    }

    fn points(&self) -> Vec<Point> {
        self.0.clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Grave,
    Acute,
    Circumflex,
    Tilde,
    Macron,
    Breve,
    Dot,
    Diaeresis,
    Hook,
    Ring,
    DoubleAcute,
    Caron,
    Horn,
    DotBelow,
    CommaBelow,
    Cedilla,
    Ogonek,
}

impl Mark {
    fn new(c: char) -> Option<Self> {
        Some(match c {
            '\u{0300}' => Self::Grave,
            '\u{0301}' => Self::Acute,
            '\u{0302}' => Self::Circumflex,
            '\u{0303}' => Self::Tilde,
            '\u{0304}' => Self::Macron,
            '\u{0306}' => Self::Breve,
            '\u{0307}' => Self::Dot,
            '\u{0308}' => Self::Diaeresis,
            '\u{0309}' => Self::Hook,
            '\u{030A}' => Self::Ring,
            '\u{030B}' => Self::DoubleAcute,
            '\u{030C}' => Self::Caron,
            '\u{031B}' => Self::Horn,
            '\u{0323}' => Self::DotBelow,
            '\u{0326}' => Self::CommaBelow,
            '\u{0327}' => Self::Cedilla,
            '\u{0328}' => Self::Ogonek,
            _ => return None,
        })
    }

    fn above(self) -> bool {
        !matches!(self, Self::Horn | Self::DotBelow | Self::CommaBelow | Self::Cedilla | Self::Ogonek)
    }

    /// Tall letters take the caron as an apostrophe on their right: ď, ľ, ť.
    fn beside(self, base: char) -> bool {
        self == Self::Caron && matches!(base, 'd' | 'l' | 'L' | 't')
    }

    fn height(self) -> f32 {
        match self {
            Self::Grave | Self::Acute | Self::DoubleAcute | Self::Hook => 7.6,
            Self::Circumflex | Self::Caron => 6.8,
            Self::Ring => 8.4,
            Self::Breve => 5.6,
            Self::Tilde => 5.2,
            Self::Dot | Self::Diaeresis => 4.6,
            Self::Macron => 3.6,
            _ => 0.0,
        }
    }

    /// Draws the mark over (or under) `at`, the middle of its bottom (or top) edge.
    fn draw(self, cell: &mut Cell, (x, y): Point, letter: &Bounds) {
        let half = PEN / 2.0;
        let top = y - self.height();
        match self {
            Self::Grave => cell.stroke(&[(x + 2.8, y - 0.6), (x - 3.4, top + 0.6)], PEN),
            Self::Acute => cell.stroke(&[(x - 2.8, y - 0.6), (x + 3.4, top + 0.6)], PEN),
            Self::DoubleAcute => {
                cell.stroke(&[(x - 5.4, y - 0.6), (x - 1.8, top + 0.6)], 3.6);
                cell.stroke(&[(x + 1.4, y - 0.6), (x + 5.0, top + 0.6)], 3.6);
            }
            Self::Circumflex => cell.stroke(&[(x - 6.0, y - 0.8), (x, top + 1.8), (x + 6.0, y - 0.8)], 3.7),
            Self::Caron => cell.stroke(&[(x - 6.0, top + 0.8), (x, y - 1.8), (x + 6.0, top + 0.8)], 3.7),
            Self::Tilde => {
                let wave = Path::from((x - 7.0, y - 1.4))
                    .curve((x - 4.6, top - 0.6), (x - 1.6, top + 0.6), (x, y - 2.6))
                    .curve((x + 1.6, y - 0.2), (x + 4.6, y + 0.6), (x + 7.0, top + 1.0));
                cell.stroke(&wave.points(), 3.4);
            }
            Self::Macron => cell.square((x, y - 1.8), 12.0, 3.6),
            Self::Breve => {
                let arc = Path::from((x - 5.4, top + 0.4)).curve(
                    (x - 4.4, y - 0.2),
                    (x + 4.4, y - 0.2),
                    (x + 5.4, top + 0.4),
                );
                cell.stroke(&arc.points(), 3.5);
            }
            Self::Dot => cell.square((x, y - 2.3), 5.0, 4.6),
            Self::Diaeresis => {
                cell.square((x - 5.0, y - 2.3), 4.8, 4.6);
                cell.square((x + 5.0, y - 2.3), 4.8, 4.6);
            }
            Self::Hook => {
                let hook = Path::from((x - 2.6, top + 1.4))
                    .curve((x + 0.4, top - 0.2), (x + 4.0, top + 1.0), (x + 3.0, top + 3.4))
                    .curve((x + 2.4, top + 4.8), (x, top + 4.6), (x, y));
                cell.stroke(&hook.points(), 2.8);
            }
            Self::Ring => cell.ring((x, y - 4.2), 3.0, 2.4),
            Self::Horn => {
                let (right, top) = (letter.right, letter.top);
                let horn = Path::from((right - 3.0, top + 3.6)).curve(
                    (right + 1.0, top + 3.4),
                    (right + 3.4, top + 0.6),
                    (right + 2.6, top - 3.4),
                );
                cell.stroke(&horn.points(), 3.0);
            }
            Self::DotBelow => cell.square((x, y + 3.2), 4.6, 4.0),
            Self::CommaBelow => cell.stroke(&[(x + 1.0, y + 1.2), (x - 1.2, y + 5.4)], 3.2),
            Self::Cedilla => {
                let tail = Path::from((x, y - half)).line((x - 0.4, y + 1.2)).curve(
                    (x + 4.4, y + 1.2),
                    (x + 4.0, y + 4.4),
                    (x - 3.4, y + 4.2),
                );
                cell.stroke(&tail.points(), 2.3);
            }
            Self::Ogonek => {
                let x = letter.right - 3.4;
                let tail = Path::from((x, y - 1.6)).curve((x - 4.6, y + 1.8), (x - 3.4, y + 4.8), (x + 2.6, y + 3.6));
                cell.stroke(&tail.points(), 2.5);
            }
        }
    }
}

/// The fonts that a translation adds, in the order of their names. A letter comes from the first one that has it.
#[derive(Debug, Clone, Default)]
pub struct Fonts(Vec<FontFile>);

impl Fonts {
    /// Adds a TTF or OTF file, and says whether it can be read.
    pub fn add(&mut self, path: &str, data: Vec<u8>) -> bool {
        let font = FontFile::new(path, data);
        let is_readable = font.is_some();
        self.0.extend(font);
        is_readable
    }

    pub fn draw(&self, c: char) -> Option<Drawn> {
        self.0.iter().find_map(|font| font.draw(c))
    }

    /// Whether one of them has a letter.
    pub fn have(&self, c: char) -> bool {
        self.0.iter().any(|font| font.font.glyph_id(c).0 != 0)
    }

    /// The font of some words that all have the same one: the first that suits them, or the first of all.
    pub fn for_words(&self, suits: impl Fn(&FontArc) -> bool) -> Option<&FontArc> {
        let fonts = || self.0.iter().map(|font| &font.font);
        fonts().find(|font| suits(font)).or_else(|| fonts().next())
    }

    /// Path of the first font that has all these letters, or of the first of all.
    pub fn path_for(&self, letters: &[char]) -> Option<&str> {
        let has_them = |font: &&FontFile| letters.iter().all(|&letter| font.font.glyph_id(letter).0 != 0);
        self.0.iter().find(has_them).or(self.0.first()).map(|font| &*font.path)
    }

    /// What tells them from others, without reading them: their paths and their sizes.
    pub fn sizes(&self) -> impl Iterator<Item = (&str, usize)> {
        self.0.iter().map(|font| (&*font.path, font.size))
    }

    /// Another one each time that the fonts are read.
    pub fn number(&self) -> Option<usize> {
        self.0.first().map(|font| font.number)
    }
}

#[derive(Debug, Clone)]
struct FontFile {
    /// In the folder of the translation.
    path: Arc<str>,
    /// Size of the file.
    size: usize,
    font: FontArc,
    /// Scale that gives its capitals the height of the game's.
    letters: PxScale,
    /// Another one each time that a font is read.
    number: usize,
}

impl FontFile {
    fn new(path: &str, data: Vec<u8>) -> Option<Self> {
        let size = data.len();
        let font = FontArc::try_from_vec(data).ok()?;
        let height = capital_height(&font)?;
        let letters = PxScale::from(CAPITALS / height * font.height_unscaled());
        Some(Self { path: path.into(), size, font, letters, number: next_number() })
    }

    fn draw(&self, c: char) -> Option<Drawn> {
        let id = self.font.glyph_id(c);
        if id.0 == 0 {
            return None;
        }
        let wide = is_wide(c);
        let scale = if wide {
            PxScale::from(CELL as f32 * 0.94 / self.font.units_per_em()? * self.font.height_unscaled())
        } else {
            self.letters
        };
        let scaled = self.font.as_scaled(scale);
        let mut cell = Cell::empty();
        let advance = if wide { CELL as f32 } else { scaled.h_advance(id) };
        // A letter wider than a cell is narrowed instead of being cut.
        let factor = (CELL as f32 / advance).min(1.0);
        let outline = scaled.outline_glyph(
            id.with_scale_and_position(PxScale { x: scale.x * factor, y: scale.y }, point(0.0, BASELINE - 0.5)),
        );
        if let Some(outline) = outline {
            let ink = outline.px_bounds();
            let (dx, dy) = if wide {
                let centre = CELL as f32 / 2.0;
                ((centre - (ink.min.x + ink.max.x) / 2.0).round(), (centre - (ink.min.y + ink.max.y) / 2.0).round())
            } else {
                (0.0, 0.0)
            };
            outline.draw(|x, y, coverage| {
                let (x, y) = (ink.min.x + dx + x as f32, ink.min.y + dy + y as f32);
                if (0.0..CELL as f32).contains(&x) && (0.0..CELL as f32).contains(&y) {
                    cell.alpha[y as usize * CELL + x as usize] = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
                }
            });
        }
        Some(Drawn { cell, advance: advance * factor }.framed())
    }
}

/// Height of a capital H, or of what is as tall as it in a font without the Latin alphabet. A font that has none of
/// them gives the usual height of a capital.
pub fn capital_height(font: &FontArc) -> Option<f32> {
    let known = "HΗН口".chars().map(|c| font.glyph_id(c)).filter(|id| id.0 != 0);
    let height =
        known.filter_map(|id| font.outline(id)).map(|outline| outline.bounds.max.y - outline.bounds.min.y).next();
    height.map(f32::abs).or_else(|| Some(0.7 * font.units_per_em()?))
}

/// Characters that fill a square: Chinese, Japanese and Korean.
pub fn is_wide(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{115F}' | '\u{2E80}'..='\u{A4CF}' | '\u{AC00}'..='\u{D7A3}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FF60}' | '\u{20000}'..='\u{3FFFD}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::P;

    /// A sheet where every glyph is a plain block, as tall as a letter.
    fn sheet() -> Sheet {
        let mut sheet = Sheet::blank();
        for c in ('a'..='z').chain('A'..='Z') {
            let glyph = P.glyph(c).unwrap();
            let top = if c.is_uppercase() || "bdfhklt".contains(c) { 5.0 } else { 15.0 };
            let right = P.edition.width(glyph) as f32 * UNIT - 2.0;
            let mut cell = Cell::empty();
            cell.stroke(&[(2.0, (top + 42.0) / 2.0), (right, (top + 42.0) / 2.0)], 42.0 - top);
            if matches!(c, 'i' | 'j') {
                cell.square((6.0, 7.0), 5.0, 5.0);
            }
            sheet.set_cell(glyph, &cell);
        }
        sheet
    }

    fn draw(c: char) -> Drawn {
        Composer { sheet: &sheet(), alphabet: P }.draw(c).unwrap_or_else(|| panic!("{c} not drawn"))
    }

    /// Whether a blank row separates the accent from the letter.
    fn has_gap(cell: &Cell, mut rows: std::ops::Range<usize>) -> bool {
        rows.any(|y| cell.alpha[y * CELL..][..CELL].iter().all(|&alpha| alpha < 60))
    }

    #[test]
    fn every_latin_alphabet_can_be_drawn() {
        let letters = "éèêëàâäáãåāăąçćčċďđðéěėęēğġģħíìîïīįıķłľļñńňņóòôöõøőōœæŕřśšşșßťţțŧúùûüůűūųẁẃŵẅýÿŷžźżþ\
                       ÉÈÊËÀÂÄÁÃÅĄÇĆČĎĐÐĞĦÍÌÎÏİŁÑŃŇÓÒÔÖÕØŐŒÆŘŚŠŞȘŤŢȚŦÚÙÛÜŮŰÝŸŽŹŻÞạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ¿¡«»‹›„‚€";
        for c in letters.chars().filter(|&c| !"¿¡„‚".contains(c)) {
            let drawn = draw(c);
            let ink = drawn.cell.bounds().unwrap_or_else(|| panic!("{c} has no ink"));
            assert!(ink.left >= 0.0 && ink.right <= drawn.advance + 0.5, "{c}: {ink:?} in {}", drawn.advance);
        }
    }

    #[test]
    fn accents_sit_above_the_letter() {
        let (plain, accented) = (Composer { sheet: &sheet(), alphabet: P }.letter('e').unwrap(), draw('é'));
        let (before, after) = (plain.cell.bounds().unwrap(), accented.cell.bounds().unwrap());
        assert!(after.top < before.top - 6.0 && after.bottom == before.bottom);
        assert_eq!(accented.width(), 20.0);
        // A capital is lowered to make room.
        let capital = draw('É').cell;
        assert!(capital.bounds().unwrap().top < 3.0);
        assert!(has_gap(&capital, 8..12));
    }

    #[test]
    fn an_accent_replaces_the_dot() {
        assert!(has_gap(&draw('î').cell, 12..15));
    }

    #[test]
    fn glyphs_fit_their_slot() {
        let drawn = draw('é');
        for (width, room) in [(20, 30.0), (17, 25.5), (32, 48.0)] {
            let ink = drawn.fitted(width).bounds().unwrap();
            assert!(ink.right <= room, "{width}: {ink:?}");
        }
        assert!(is_centred(190) && !is_centred(100));
        let cell = drawn.fitted(20);
        assert_eq!(centred(&cell, 20).bounds().unwrap().left, cell.bounds().unwrap().left + 9.0);
    }
}
