//! Chooses which glyphs of the font hold the characters it lacks.
//!
//! The width of each glyph is set in the program of the game, so a new character goes to the
//! unused glyph whose width suits it best.

use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;

use unicode_normalization::UnicodeNormalization;

use crate::charset::{self, Style, Table};
use crate::drawing::{self, Cell, Composer, Drawn, FontFile, Sheet};

/// Glyphs that the English version does not use: blanks, Japanese punctuation and small syllables.
const SPARE: [RangeInclusive<u16>; 10] =
    [100..=126, 190..=191, 198..=200, 206..=207, 210..=221, 224..=225, 232..=253, 267..=268, 270..=272, 275..=276];
/// Glyphs as wide as the font size: placeholders first, then the Japanese characters.
const SPARE_WIDE: [RangeInclusive<u16>; 3] = [280..=350, 477..=624, 663..=charset::GLYPHS - 1];
/// Characters from this width on go straight to the wide glyphs.
const WIDE: f32 = 29.0;

/// What the texts of the game, once translated, need in the font.
pub struct Needs {
    /// How often they have each character that it lacks.
    lacking: BTreeMap<(Style, char), u32>,
    /// Whether they show each glyph.
    shown: Vec<bool>,
}

impl Needs {
    pub fn new() -> Self {
        // The number of a glyph has 15 bits.
        Self { lacking: BTreeMap::new(), shown: vec![false; 1 << 15] }
    }

    pub fn add(&mut self, c: char, style: Style) {
        match charset::glyph(c, style) {
            Some(glyph) => self.show(glyph),
            None => *self.lacking.entry((style, c)).or_default() += 1,
        }
    }

    /// Keeps a glyph as it is.
    pub fn show(&mut self, glyph: u16) {
        self.shown[usize::from(glyph)] = true;
    }
}

/// Where every character of the translation is in the font.
#[derive(Default)]
pub struct Glyphs {
    /// The glyphs of the characters that the font lacks, for each style.
    slots: [Table; 2],
    /// Glyphs to draw, with their new content.
    drawings: Vec<(u16, char, Drawn)>,
    /// Characters that nothing can draw.
    pub missing: Vec<char>,
}

struct Need {
    style: Style,
    c: char,
    count: u32,
    drawn: Drawn,
}

impl Glyphs {
    pub fn plan(needs: &Needs, sheet: &Sheet, font: Option<&FontFile>) -> Self {
        let mut plan = Self::default();
        let mut narrow = Vec::new();
        let is_free = |glyph: &u16| !needs.shown[usize::from(*glyph)];
        let mut wide = SPARE_WIDE.into_iter().flatten().filter(is_free);
        for (&(style, c), &count) in &needs.lacking {
            if plan.slots[style as usize].get(c).is_some() {
                continue;
            }
            let drawn = Composer { sheet, style }.draw(c).or_else(|| font?.draw(c));
            let Some(drawn) = drawn else {
                if !plan.missing.contains(&c) {
                    plan.missing.push(c);
                }
                continue;
            };
            if drawn.width() < WIDE {
                narrow.push(Need { style, c, count, drawn });
            } else if let Some(slot) = wide.next() {
                plan.slots[style as usize].insert(c, slot);
                if drawing::is_wide(c) {
                    // Chinese, Japanese and Korean characters look the same in both alphabets.
                    plan.slots.iter_mut().for_each(|slots| slots.insert(c, slot));
                }
                plan.drawings.push((slot, c, drawn));
            } else {
                plan.missing.push(c);
            }
        }

        let mut slots: Vec<_> = SPARE.into_iter().flatten().filter(is_free).collect();
        slots.extend(wide.take(narrow.len()));
        // Without a slot of its own, a rare character is written with its unaccented letter.
        narrow.sort_by_key(|need| std::cmp::Reverse(need.count));
        for need in narrow.split_off(narrow.len().min(slots.len())) {
            plan.missing.push(need.c);
        }
        let costs: Vec<Vec<i64>> =
            narrow.iter().map(|need| slots.iter().map(|&slot| cost(need, slot)).collect()).collect();
        for (need, column) in narrow.into_iter().zip(assign(&costs)) {
            plan.slots[need.style as usize].insert(need.c, slots[column]);
            plan.drawings.push((slots[column], need.c, need.drawn));
        }
        plan
    }

    /// The glyph of a character: the official one, the new one, or the closest that exists.
    pub fn of(&self, c: char, style: Style) -> u16 {
        let known = |c: char| charset::glyph(c, style).or_else(|| self.slots[style as usize].get(c));
        known(c).or_else(|| c.nfkd().next().and_then(known)).or_else(|| known('?')).unwrap_or_default()
    }

    /// The new character of a glyph.
    #[cfg(test)]
    pub fn character(&self, glyph: u16) -> Option<char> {
        self.drawings.iter().find(|(slot, ..)| *slot == glyph).map(|&(_, c, _)| c)
    }

    /// The new glyphs, as they look once in the font.
    pub fn cells(&self) -> impl Iterator<Item = (u16, Cell)> {
        self.drawings.iter().map(|(slot, _, drawn)| (*slot, drawn.fitted(*slot)))
    }

    /// Draws the new glyphs. `centred` is for the sheet that centres them in their cell.
    pub fn draw_on(&self, sheet: &mut Sheet, centred: bool) {
        for (slot, cell) in self.cells() {
            sheet.set_cell(slot, &if centred { drawing::centred(&cell, slot) } else { cell });
        }
    }

    /// Whether a character can be shown.
    pub fn has(&self, c: char, style: Style) -> bool {
        charset::glyph(c, style).or_else(|| self.slots[style as usize].get(c)).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.drawings.is_empty()
    }

    /// Updates a list of characters that cannot start (or end) a line. The game breaks a line
    /// next to a Japanese character, and the new letters take the place of such characters.
    pub fn update_line_rules(&self, list: &[u16], side: Side) -> Vec<u16> {
        let new: HashSet<u16> = self.drawings.iter().map(|&(slot, ..)| slot).collect();
        let kept = list.iter().copied().filter(|glyph| !new.contains(glyph));
        let added = self.drawings.iter().filter(|&&(_, c, _)| side.binds(c)).map(|&(slot, ..)| slot);
        kept.chain(added).collect()
    }
}

/// Side of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

impl Side {
    /// Whether a character must not be left alone on this side of a line.
    fn binds(self, c: char) -> bool {
        const OPENING: &str = "«‹„‚¿¡（「『【《〈［｛";
        const CLOSING: &str = "»›€％，。、！？；：）」』】》〉］｝～";
        match self {
            Self::Start => !OPENING.contains(c) && (CLOSING.contains(c) || !drawing::is_wide(c)),
            Self::End => !CLOSING.contains(c) && (OPENING.contains(c) || !drawing::is_wide(c)),
        }
    }
}

/// How badly a slot suits a character, weighted by the number of times it will be seen.
fn cost(need: &Need, slot: u16) -> i64 {
    let gap = charset::width(slot) as f32 - need.drawn.width();
    // Narrowing a letter shows more than spacing it out.
    let penalty = if gap < 0.0 { 1.5 * gap * gap } else { gap * gap };
    (penalty * 16.0) as i64 * i64::from(need.count.min(100_000))
}

/// The cheapest way to give each row its own column (Hungarian algorithm). There must be at least
/// as many columns as rows.
fn assign(costs: &[Vec<i64>]) -> Vec<usize> {
    let rows = costs.len();
    let columns = costs.first().map_or(0, Vec::len);
    // Row and column 0 are sentinels.
    let mut row_potential = vec![0; rows + 1];
    let mut column_potential = vec![0; columns + 1];
    let mut row_of = vec![0; columns + 1];
    for row in 1..=rows {
        let mut previous = vec![0; columns + 1];
        let mut slack = vec![i64::MAX; columns + 1];
        let mut visited = vec![false; columns + 1];
        let mut column = 0;
        row_of[0] = row;
        while row_of[column] != 0 {
            visited[column] = true;
            let current = row_of[column];
            let (mut delta, mut next) = (i64::MAX, 0);
            for candidate in 1..=columns {
                if visited[candidate] {
                    continue;
                }
                let reduced = costs[current - 1][candidate - 1] - row_potential[current] - column_potential[candidate];
                if reduced < slack[candidate] {
                    slack[candidate] = reduced;
                    previous[candidate] = column;
                }
                if slack[candidate] < delta {
                    delta = slack[candidate];
                    next = candidate;
                }
            }
            for candidate in 0..=columns {
                if visited[candidate] {
                    row_potential[row_of[candidate]] += delta;
                    column_potential[candidate] -= delta;
                } else if slack[candidate] != i64::MAX {
                    slack[candidate] -= delta;
                }
            }
            column = next;
        }
        while column != 0 {
            row_of[column] = row_of[previous[column]];
            column = previous[column];
        }
    }
    let mut column_of = vec![0; rows];
    for column in 1..=columns {
        if row_of[column] != 0 {
            column_of[row_of[column] - 1] = column - 1;
        }
    }
    column_of
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_the_cheapest_columns() {
        let costs = vec![vec![4, 1, 3, 9], vec![2, 0, 5, 9], vec![3, 2, 2, 9]];
        let columns = assign(&costs);
        let total: i64 = columns.iter().enumerate().map(|(row, &column)| costs[row][column]).sum();
        assert_eq!(total, 5);
        let mut unique = columns.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 3);
        assert!(assign(&[]).is_empty());
    }

    #[test]
    fn letters_hold_the_lines_together() {
        assert!(Side::Start.binds('é') && Side::End.binds('é'));
        assert!(Side::Start.binds('\u{A0}') && Side::End.binds('\u{A0}'));
        assert!(Side::Start.binds('»') && !Side::End.binds('»'));
        assert!(!Side::Start.binds('«') && Side::End.binds('«'));
        assert!(!Side::Start.binds('漢') && !Side::End.binds('漢'));
    }
}
