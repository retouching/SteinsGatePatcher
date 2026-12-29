//! Puts the letters of a line next to each other.

use std::sync::LazyLock;

use ab_glyph::{Font, FontArc, OutlineCurve};

use super::line::Color;
use super::words::{Style, USUAL_SIZE, Words};
use crate::drawing::{Fonts, capital_height};
use crate::retouch::Face;

/// Height of a row of words, for letters of size 1.
const ROW: f64 = 1.22;
/// What is under the line where the letters stand.
const UNDER: f64 = 0.222;
/// How much the letters lean in a font that has no italics: 12 degrees.
const LEAN: f64 = 0.2126;
/// How far from the real curve the outlines can be, in pixels.
const PRECISION: f64 = 0.04;

type Point = [f64; 2];

/// The words of a line. The middle of their bottom is at `[0, 0]`.
#[derive(Debug, Clone, Default)]
pub struct Block {
    pub width: f64,
    pub height: f64,
    /// Size of the first letter.
    pub size: f64,
    /// Letters that look the same, one after the other.
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone)]
pub struct Run {
    pub color: Color,
    pub size: f64,
    /// The outlines of the letters.
    pub contours: Vec<Vec<Point>>,
}

/// The fonts of the program: the usual one, then the bold one.
static FACES: LazyLock<[FontArc; 2]> = LazyLock::new(|| [Face::Sans.font(), Face::SansBold.font()]);

/// The first letter that no font has.
pub fn missing(words: &Words, fonts: &Fonts) -> Option<char> {
    let has = |c: char| c.is_whitespace() || has(&FACES[0], c) || fonts.have(c);
    words.letters.iter().map(|&(c, _)| c).find(|&c| !has(c))
}

fn has(font: &FontArc, c: char) -> bool {
    font.glyph_id(c).0 != 0
}

/// Fonts of some words, from the one that suits them best.
struct Choice<'f> {
    fonts: &'f Fonts,
    /// Whether the font of the program has all the letters. Otherwise one of the translation is better for all of them.
    is_ours: bool,
    /// Height of the capitals of our font, for letters of size 1.
    capitals: f64,
}

impl<'f> Choice<'f> {
    fn new(words: &Words, fonts: &'f Fonts) -> Self {
        let font = &FACES[0];
        let is_ours = words.letters.iter().all(|&(c, _)| c.is_whitespace() || has(font, c));
        Self { fonts, is_ours, capitals: capitals(font) }
    }

    fn font(&self, words: &Words, c: char, is_bold: bool) -> &FontArc {
        let ours = &FACES[usize::from(is_bold)];
        if self.is_ours {
            return ours;
        }
        let has_all = |font: &FontArc| words.letters.iter().all(|&(c, _)| c.is_whitespace() || has(font, c));
        let other = self.fonts.for_words(has_all).filter(|font| c.is_whitespace() || has(font, c));
        other
            .or_else(|| Some(ours).filter(|font| has(font, c)))
            .or_else(|| self.fonts.for_words(|font| has(font, c)))
            .unwrap_or(ours)
    }

    /// Pixels for each unit of a font. The capitals of all the fonts have the same height.
    fn scale(&self, font: &FontArc, size: f64) -> f64 {
        size * self.capitals / capitals(font) / units(font)
    }
}

fn units(font: &FontArc) -> f64 {
    f64::from(font.units_per_em().unwrap_or(1000.0))
}

fn capitals(font: &FontArc) -> f64 {
    capital_height(font).map_or(0.7, |height| f64::from(height) / units(font)).max(0.1)
}

impl Block {
    pub fn new(words: &Words, fonts: &Fonts) -> Self {
        let choice = Choice::new(words, fonts);
        let mut block =
            Self { size: words.letters.first().map_or(USUAL_SIZE, |(_, style)| style.size), ..Self::default() };
        let rows: Vec<_> = words.letters.split(|(c, _)| *c == '\n').collect();
        if words.is_blank() {
            return block;
        }
        // An empty row is as high as the letters around it.
        let mut size = block.size;
        for row in rows {
            size = row.iter().map(|(_, style)| style.size).reduce(f64::max).unwrap_or(size);
            block.height += size * ROW;
            let bottom = block.height - size * UNDER;
            let first = block.runs.len();
            let width = block.add_row(words, row, bottom, &choice);
            block.width = block.width.max(width);
            let points = block.runs[first..].iter_mut().flat_map(|run| run.contours.as_mut_slice()).flatten();
            points.for_each(|point| point[0] -= width / 2.0);
        }
        let points = block.runs.iter_mut().flat_map(|run| run.contours.as_mut_slice()).flatten();
        points.for_each(|point| point[1] -= block.height);
        block
    }

    /// Size of the largest letter.
    pub fn largest(&self) -> f64 {
        self.runs.iter().map(|run| run.size).fold(0.0, f64::max)
    }

    /// Adds the letters of a row, from the left, and gives its width.
    fn add_row(&mut self, words: &Words, row: &[(char, Style)], bottom: f64, choice: &Choice) -> f64 {
        let first = self.runs.len();
        let mut x = 0.0;
        let mut before = None;
        // Spaces at the ends of a row would move its middle.
        let is_space = |letter: &&(char, Style)| letter.0.is_whitespace();
        let start = row.iter().take_while(is_space).count();
        let end = row.len() - row[start..].iter().rev().take_while(is_space).count();
        for &(c, style) in &row[start..end] {
            let font = choice.font(words, c, style.is_bold);
            let scale = choice.scale(font, style.size);
            let mut id = font.glyph_id(c);
            let mut advance = 1.0;
            if c.is_whitespace() && id.0 == 0 {
                id = font.glyph_id(' ');
                // The narrow ones.
                advance = if matches!(c, '\u{202F}' | '\u{2009}') { 0.5 } else { 1.0 };
            }
            let look = (style.size, style.is_bold);
            if let Some((other, _)) = before.filter(|&(_, other)| other == look) {
                x += f64::from(font.kern_unscaled(other, id)) * scale;
            }
            before = Some((id, look));
            let is_new = self.runs[first..].last().is_none_or(|run| run.color != style.color || run.size != style.size);
            if is_new {
                self.runs.push(Run { color: style.color, size: style.size, contours: Vec::new() });
            }
            if let (Some(outline), Some(run)) = (font.outline(id), self.runs.last_mut()) {
                let lean = if style.is_italic { LEAN } else { 0.0 };
                let place = |point: ab_glyph::Point| {
                    let (right, up) = (f64::from(point.x) * scale, f64::from(point.y) * scale);
                    [x + right + up * lean, bottom - up]
                };
                add_outline(&mut run.contours, &outline.curves, place);
            }
            x += f64::from(font.h_advance_unscaled(id)) * scale * advance;
        }
        x
    }
}

/// Adds the outline of a letter, with short straight lines in the place of its curves.
fn add_outline(contours: &mut Vec<Vec<Point>>, curves: &[OutlineCurve], place: impl Fn(ab_glyph::Point) -> Point) {
    let mut end = None;
    for curve in curves {
        let (start, last) = match curve {
            OutlineCurve::Line(a, b) | OutlineCurve::Quad(a, _, b) | OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
        };
        if end != Some(start) {
            contours.push(vec![place(start)]);
        }
        end = Some(last);
        let Some(contour) = contours.last_mut() else { continue };
        let mix = |points: &[Point], share: f64| {
            // The weights of the points of a curve.
            let weights: &[f64] = match points.len() {
                3 => &[1.0, 2.0, 1.0],
                _ => &[1.0, 3.0, 3.0, 1.0],
            };
            let last = points.len() as i32 - 1;
            let part = |axis: usize| {
                let one = |(at, point): (usize, &Point)| {
                    weights[at] * share.powi(at as i32) * (1.0 - share).powi(last - at as i32) * point[axis]
                };
                points.iter().enumerate().map(one).sum::<f64>()
            };
            [part(0), part(1)]
        };
        let points: Vec<_> = match curve {
            OutlineCurve::Line(..) => Vec::new(),
            OutlineCurve::Quad(a, b, c) => [a, b, c].map(|point| place(*point)).to_vec(),
            OutlineCurve::Cubic(a, b, c, d) => [a, b, c, d].map(|point| place(*point)).to_vec(),
        };
        // How far the curve can go from a straight line.
        let bend =
            points.windows(3).map(|p| (p[0][0] - 2.0 * p[1][0] + p[2][0]).hypot(p[0][1] - 2.0 * p[1][1] + p[2][1]));
        let bend = bend.fold(0.0, f64::max);
        let parts = if points.is_empty() { 1 } else { ((bend / PRECISION / 4.0).sqrt().ceil() as usize).clamp(2, 24) };
        contour.extend((1..parts).map(|part| mix(&points, part as f64 / parts as f64)));
        contour.push(place(last));
    }
}

#[cfg(test)]
mod tests {
    use super::super::plane::bounds;
    use super::*;

    fn block(text: &str) -> Block {
        Block::new(&Words::read(text).0, &Fonts::default())
    }

    fn ink(block: &Block) -> [f64; 4] {
        bounds(block.runs.iter().flat_map(|run| &run.contours).flatten())
    }

    #[test]
    fn the_middle_of_the_bottom_is_the_place() {
        let one = block("Un essai");
        assert!((one.height - 54.0 * ROW).abs() < 1e-9);
        let [left, top, right, bottom] = ink(&one);
        assert!((left + right).abs() < 6.0 && right - left < one.width && right - left > one.width * 0.9);
        assert!(top > -one.height && bottom < 0.0 && bottom > -54.0 * UNDER - 2.0, "it stands on its line");

        let two = block("Un essai\nplus long que le premier");
        assert!((two.height - 2.0 * one.height).abs() < 1e-9 && two.width > one.width);
        assert_eq!(block("  Un essai \n").width, one.width, "spaces at the ends do not move the middle");
        assert!((block("{size 27}Un essai").width * 2.0 - one.width).abs() < 1e-9);
        assert!((block("a\n\nb").height - 3.0 * one.height).abs() < 1e-9);
        assert_eq!(block(" {b}\n").runs.len(), 0);
    }

    #[test]
    fn letters_that_look_the_same_are_together() {
        let block = block("un {color #ff0000}deux {b}trois{/color}{size 30} quatre");
        let looks: Vec<_> = block.runs.iter().map(|run| (run.color, run.size)).collect();
        let red = Color([255, 0, 0, 255]);
        assert_eq!(looks, [(Color::WHITE, 54.0), (red, 54.0), (Color::WHITE, 30.0)]);
    }

    #[test]
    fn letters_can_be_missing() {
        let find = |text: &str| missing(&Words::read(text).0, &Fonts::default());
        assert_eq!(find("Déjà vu,\u{202F}« où » ?\n"), None);
        assert_eq!(find("Okabe 倫"), Some('倫'));
        assert!(!block("倫").runs[0].contours.is_empty(), "it shows that something is missing");
    }
}
