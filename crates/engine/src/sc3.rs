//! SC3 scripts (`.SCX`): the code of a scene, followed by its strings.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use crate::error::{Error, Result};
use crate::mpk::u32_at;

/// Control codes found inside the strings.
pub mod code {
    pub const NEW_LINE: u8 = 0x00;
    pub const NAME: u8 = 0x01;
    pub const NAME_END: u8 = 0x02;
    pub const COLOR: u8 = 0x04;
    /// Starts a link, or some characters with how they are read above them.
    pub const LINK: u8 = 0x09;
    /// Between these characters and how they are read.
    pub const READING: u8 = 0x0A;
    pub const LINK_END: u8 = 0x0B;
    pub const SIZE: u8 = 0x0C;
    pub const CENTER: u8 = 0x0F;
    pub const TOP: u8 = 0x11;
    pub const LEFT: u8 = 0x12;
    pub const EVAL: u8 = 0x15;
    pub const END: u8 = 0xFF;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token<'a> {
    /// Position of a character in the font.
    Glyph(u16),
    /// A control code and its raw arguments.
    Code(u8, &'a [u8]),
}

/// A part of a string, made of whole tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tokens<'a>(&'a [u8]);

#[derive(Debug)]
pub struct Script {
    pub name: String,
    data: Vec<u8>,
    /// Position of the string offset table.
    table: usize,
    offsets: Vec<u32>,
}

impl Script {
    pub fn parse(name: &str, data: Vec<u8>) -> Result<Self> {
        let bad = |reason: &str| Error::game_file(name, reason);
        if data.len() < 0x10 || &data[..4] != b"SC3\0" {
            return Err(bad("not an SC3 script"));
        }
        let table = u32_at(&data, 4) as usize;
        let returns = u32_at(&data, 8) as usize;
        if table < 0x0C || returns < table || returns > data.len() || (returns - table) % 4 != 0 {
            return Err(bad("string table outside of the script"));
        }
        let offsets: Vec<_> = data[table..returns].as_chunks().0.iter().map(|raw| u32::from_le_bytes(*raw)).collect();
        // The scripts give their strings by numbers of 16 bits.
        if offsets.len() > usize::from(u16::MAX) {
            return Err(bad("too many strings"));
        }
        let ordered = offsets.windows(2).all(|pair| pair[0] < pair[1]);
        let inside = offsets.first().is_none_or(|&first| first as usize >= returns)
            && offsets.last().is_none_or(|&last| (last as usize) < data.len());
        if !ordered || !inside {
            return Err(bad("strings are not in order"));
        }
        Ok(Self { name: name.to_owned(), data, table, offsets })
    }

    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    /// A string, with its end code.
    pub fn string(&self, index: usize) -> &[u8] {
        let end = self.offsets.get(index + 1).map_or(self.data.len(), |&next| next as usize);
        &self.data[self.offsets[index] as usize..end]
    }

    /// The instructions, from the first label to the strings.
    pub fn code(&self) -> &[u8] {
        let first = u32_at(&self.data, 0x0C) as usize;
        self.data.get(first..self.table).unwrap_or_default()
    }

    /// Data between a label of the script and the next one.
    pub fn label(&self, index: usize) -> Result<&[u8]> {
        let bad = || Error::game_file(&self.name, format!("label {index} is missing"));
        let range = self.label_range(index).ok_or_else(bad)?;
        self.data.get(range).ok_or_else(bad)
    }

    /// Number of its labels.
    pub fn labels(&self) -> usize {
        self.data.get(0x0C..0x10).map_or(0, |raw| (u32_at(raw, 0) as usize).saturating_sub(0x0C) / 4)
    }

    fn label_range(&self, index: usize) -> Option<Range<usize>> {
        let at = |label: usize| self.data.get(0x0C + 4 * label..0x10 + 4 * label).map(|raw| u32_at(raw, 0) as usize);
        let count = self.labels();
        if index >= count {
            return None;
        }
        Some(at(index)?..if index + 1 < count { at(index + 1)? } else { self.table })
    }

    /// The label data as 16-bit numbers.
    pub fn label_words(&self, index: usize) -> Result<Vec<u16>> {
        Ok(self.label(index)?.as_chunks().0.iter().map(|raw| u16::from_le_bytes(*raw)).collect())
    }

    /// The script with some strings replaced. The code refers to the strings by number, so only
    /// the offset table changes. Identical strings are stored once to keep the script small.
    pub fn with_strings(&self, changes: &BTreeMap<usize, Vec<u8>>) -> Vec<u8> {
        if changes.is_empty() {
            return self.data.clone();
        }
        let mut data = Vec::with_capacity(self.data.len() * 5 / 4);
        data.extend_from_slice(&self.data[..self.offsets[0] as usize]);
        let mut written: HashMap<&[u8], u32> = HashMap::new();
        for index in 0..self.len() {
            let string = changes.get(&index).map_or_else(|| self.string(index), Vec::as_slice);
            let offset = *written.entry(string).or_insert_with(|| {
                let offset = data.len() as u32;
                data.extend_from_slice(string);
                offset
            });
            data[self.table + 4 * index..][..4].copy_from_slice(&offset.to_le_bytes());
        }
        data
    }
}

/// A script taken apart, to change something else than its strings. The positions start with the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// Where the code of each label starts.
    pub labels: Vec<usize>,
    pub code: Vec<u8>,
    /// Where the scene goes on after each call and from each save. The instructions have the numbers of these places.
    pub places: Vec<usize>,
    pub strings: Vec<Vec<u8>>,
}

impl Script {
    pub fn parts(&self) -> Result<Parts> {
        let bad = || Error::game_file(&self.name, "code outside of the script");
        let first = u32_at(&self.data, 0x0C) as usize;
        let labels = 0x0C..first.max(0x0C);
        let places = u32_at(&self.data, 8) as usize..self.offsets.first().map_or(self.data.len(), |&at| at as usize);
        let read = |range: Range<usize>| -> Option<Vec<usize>> {
            let raw = self.data.get(range)?.as_chunks().0;
            raw.iter().map(|raw| (u32::from_le_bytes(*raw) as usize).checked_sub(first)).collect()
        };
        Ok(Parts {
            labels: read(labels).ok_or_else(bad)?,
            code: self.data.get(first..self.table).ok_or_else(bad)?.to_vec(),
            places: read(places).ok_or_else(bad)?,
            strings: (0..self.len()).map(|index| self.string(index).to_vec()).collect(),
        })
    }

    /// Puts a script together again.
    pub fn from_parts(name: &str, parts: &Parts) -> Result<Self> {
        let first = 0x0C + 4 * parts.labels.len();
        let table = first + parts.code.len();
        let places = table + 4 * parts.strings.len();
        let mut data = b"SC3\0".to_vec();
        let push = |data: &mut Vec<u8>, value: usize| data.extend((value as u32).to_le_bytes());
        push(&mut data, table);
        push(&mut data, places);
        parts.labels.iter().for_each(|label| push(&mut data, first + label));
        data.extend_from_slice(&parts.code);
        let mut offset = places + 4 * parts.places.len();
        for string in &parts.strings {
            push(&mut data, offset);
            offset += string.len();
        }
        parts.places.iter().for_each(|place| push(&mut data, first + place));
        parts.strings.iter().for_each(|string| data.extend_from_slice(string));
        Self::parse(name, data)
    }
}

impl Parts {
    /// Gives a label other data. The labels after it move.
    pub fn replace(&mut self, label: usize, words: &[u16]) {
        let start = self.labels[label];
        let end = self.labels.get(label + 1).copied().unwrap_or(self.code.len());
        self.code.splice(start..end, words.iter().flat_map(|word| word.to_le_bytes()));
        let moved = |at: usize| at + 2 * words.len() + start - end;
        self.labels[label + 1..].iter_mut().for_each(|at| *at = moved(*at));
        self.places.iter_mut().filter(|at| **at >= end).for_each(|at| *at = moved(*at));
    }
}

impl<'a> Tokens<'a> {
    /// The tokens of a string, without its end code, or why it cannot be read.
    pub fn read(string: &'a [u8]) -> Result<Self, &'static str> {
        let mut at = 0;
        while *string.get(at).ok_or("string without an end")? != code::END {
            at += token(&string[at..])?.1;
        }
        Ok(Self(&string[..at]))
    }

    pub fn bytes(self) -> &'a [u8] {
        self.0
    }

    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    /// The first token, and the ones after it.
    pub fn first(self) -> Option<(Token<'a>, Self)> {
        let (token, length) = token(self.0).ok()?;
        Some((token, Self(&self.0[length..])))
    }

    pub fn iter(self) -> impl Iterator<Item = Token<'a>> {
        self.places().map(|(_, token)| token)
    }

    /// The tokens, and where each one ends.
    pub fn places(self) -> impl Iterator<Item = (usize, Token<'a>)> {
        let mut rest = self;
        std::iter::from_fn(move || {
            let (token, after) = rest.first()?;
            rest = after;
            Some((self.0.len() - after.0.len(), token))
        })
    }

    /// `at` is where a token ends.
    pub fn split_at(self, at: usize) -> (Self, Self) {
        let (before, after) = self.0.split_at(at);
        (Self(before), Self(after))
    }
}

/// The token that some bytes start with, and its length.
fn token(data: &[u8]) -> Result<(Token<'_>, usize), &'static str> {
    let (&first, after) = data.split_first().ok_or("string without an end")?;
    if first & 0x80 != 0 {
        let low = *after.first().ok_or("glyph cut short")?;
        return Ok((Token::Glyph(u16::from_be_bytes([first & 0x7F, low])), 2));
    }
    let arguments = match first {
        0x00..=0x03 | 0x08..=0x0B | 0x0E | 0x0F => 0,
        code::SIZE | code::TOP | code::LEFT | 0x13 => 2,
        code::COLOR | code::EVAL => expression_length(after)?,
        _ => return Err("unknown control code"),
    };
    Ok((Token::Code(first, after.get(..arguments).ok_or("control code cut short")?), 1 + arguments))
}

/// An expression is a list of operands and operators, each followed by a priority, ended by zero.
fn expression_length(data: &[u8]) -> Result<usize, &'static str> {
    let mut at = 0;
    loop {
        let first = *data.get(at).ok_or("expression without an end")?;
        if first == 0 {
            return Ok(at + 1);
        }
        let length = if first & 0x80 == 0 { 1 } else { operand(&data[at..]).ok_or("number cut short")?.1 };
        at += length + 1;
    }
}

/// A number of an expression, and its length. It has 5, 13, 21 or 32 bits, with a sign.
pub fn operand(data: &[u8]) -> Option<(i32, usize)> {
    let first = i32::from(*data.first()?);
    let byte = |at: usize| data.get(at).map(|&byte| i32::from(byte));
    let signed = |value: i32, bits: u32| value << (32 - bits) >> (32 - bits);
    let high = first & 0x1F;
    match first & 0xE0 {
        0x80 => Some((signed(high, 5), 1)),
        0xA0 => Some((signed(high << 8 | byte(1)?, 13), 2)),
        0xC0 => Some((signed(high << 16 | byte(2)? << 8 | byte(1)?, 21), 3)),
        0xE0 => Some((byte(4)? << 24 | byte(3)? << 16 | byte(2)? << 8 | byte(1)?, 5)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three labels of two, four and two bytes, with a place in each one.
    fn parts() -> Parts {
        Parts {
            labels: vec![0, 2, 6],
            code: vec![1, 0, 2, 0, 3, 0, 4, 0],
            places: vec![0, 2, 6],
            strings: vec![vec![code::NAME, code::END], vec![code::END]],
        }
    }

    #[test]
    fn a_script_can_be_taken_apart() {
        let script = Script::from_parts("SG00_01.SCX", &parts()).unwrap();
        assert_eq!(script.parts().unwrap(), parts());
        assert_eq!((script.labels(), script.len(), script.code()), (3, 2, &parts().code[..]));
        assert_eq!([0, 1].map(|index| script.string(index)), [&[code::NAME, code::END][..], &[code::END]]);
    }

    #[test]
    fn what_follows_a_label_moves_with_its_data() {
        for (words, moved) in [(&[7, 8, 9][..], 8), (&[7], 4), (&[], 2)] {
            let mut parts = parts();
            parts.replace(1, words);
            assert_eq!((&parts.labels[..], &parts.places[..]), (&[0, 2, moved][..], &[0, 2, moved][..]));
            let script = Script::from_parts("_TIPS.SCX", &parts).unwrap();
            assert_eq!([0, 1, 2].map(|label| script.label_words(label).unwrap()), [&[1][..], words, &[4]]);
        }
        let mut parts = parts();
        parts.replace(2, &[5, 6]);
        assert_eq!((parts.labels, parts.places), (vec![0, 2, 6], vec![0, 2, 6]));
    }
}
