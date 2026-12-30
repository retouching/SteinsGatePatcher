//! The bits of a picture that is written: the opposite of `Bits`.

use super::{Bits, RUN_CODES, RUN_END, RUN_ESCAPE, RUN_SEVEN, VECTOR_CODES};

/// Bits, the first one lowest.
#[derive(Clone, Default)]
pub struct Out {
    bytes: Vec<u8>,
    /// Those that are not in `bytes` yet, and how many there are: less than 32.
    last: u64,
    more: usize,
}

/// A level: its block, its place in the order of the stream, its value.
pub type Level = (u8, u8, i16);

impl Out {
    pub fn clear(&mut self) {
        self.bytes.clear();
        (self.last, self.more) = (0, 0);
    }

    pub fn count(&self) -> usize {
        8 * self.bytes.len() + self.more
    }

    /// 32 bits at most.
    #[inline(always)]
    pub fn put(&mut self, value: u32, count: usize) {
        self.last |= (u64::from(value) & ((1 << count) - 1)) << self.more;
        self.more += count;
        if self.more >= 32 {
            self.bytes.extend_from_slice(&(self.last as u32).to_le_bytes());
            self.last >>= 32;
            self.more -= 32;
        }
    }

    #[inline(always)]
    pub fn flag(&mut self, is_set: bool) {
        self.put(is_set.into(), 1);
    }

    /// Bits that are written somewhere else.
    pub fn copy(&mut self, data: &[u8], from: usize, to: usize) {
        let mut bits = Bits { data, at: from };
        while bits.at < to {
            let count = (to - bits.at).min(32);
            let value = bits.take(count);
            self.put(value, count);
        }
    }

    pub fn append(&mut self, other: &Self) {
        self.copy(&other.bytes, 0, 8 * other.bytes.len());
        self.put(other.last as u32, other.more);
    }

    /// Lends the bytes. Behind the last bit, there are only zeros.
    pub fn read<T>(&mut self, read: impl FnOnce(&[u8]) -> T) -> T {
        let length = self.bytes.len();
        self.bytes.extend_from_slice(&self.last.to_le_bytes());
        let result = read(&self.bytes);
        self.bytes.truncate(length);
        result
    }

    /// The bytes, four by four.
    pub fn finish(mut self) -> Vec<u8> {
        if self.more > 0 {
            self.bytes.extend_from_slice(&(self.last as u32).to_le_bytes());
        }
        self.bytes
    }

    /// The number of steps of an average, where `few` is 3, or the size of a level less one, where `few` is 2.
    #[inline(always)]
    pub fn size(&mut self, size: u32, few: u32) {
        if size <= few {
            return self.put((1 << size) - 1, size as usize + 1);
        }
        let rest = size - (few - 1);
        let more = rest.ilog2();
        self.put((1 << (more + few)) - 1, (more + few) as usize + 1);
        self.put(rest - (1 << more), more as usize);
    }

    /// How far a movement is from the one that its neighbours let guess.
    pub fn difference(&mut self, gap: i32) {
        if let Some(&(value, length, _)) = VECTOR_CODES.iter().find(|code| code.2 == gap) {
            return self.put(value, length as usize);
        }
        let value = (if gap >= 0 { 2 * gap } else { -2 * gap - 1 }) as u32 + 1;
        let zeros = value.ilog2() - 4;
        self.put(0, 4);
        self.put(1 << zeros, zeros as usize + 1);
        self.put(value - (1 << (zeros + 4)), zeros as usize + 4);
    }

    /// The levels of a block, with the first code or the second one.
    pub fn levels(&mut self, levels: &[Level], is_first: bool) {
        let codes = &RUN_CODES[usize::from(!is_first)];
        let mut at = 0;
        symbols(levels, |symbol, zeros, count| {
            let (value, length) = codes[symbol];
            self.put(value, length as usize);
            if symbol == RUN_ESCAPE {
                self.put(zeros as u32, 6);
            }
            for &(_, _, level) in &levels[at..at + count] {
                self.size(u32::from(level.unsigned_abs()) - 1, 2);
                self.flag(level < 0);
            }
            at += count;
        });
    }
}

/// Whether the first code is the shorter one for the levels of some blocks.
pub fn is_first_shorter(levels: &[Level]) -> bool {
    let mut gain = 0;
    for block in levels.chunk_by(|one, other| one.0 == other.0) {
        let length = |code: usize, symbol: usize| i64::from(RUN_CODES[code][symbol].1);
        symbols(block, |symbol, _, _| gain += length(1, symbol) - length(0, symbol));
    }
    gain > 0
}

/// Tells each symbol of a block, the zeros before its first level, and how many levels follow it.
#[inline(always)]
fn symbols(levels: &[Level], mut tell: impl FnMut(usize, usize, usize)) {
    let (mut at, mut place) = (0, 1);
    while let Some(level) = levels.get(at) {
        let zeros = usize::from(level.1) - place;
        let is_seven = zeros == 0 && levels.get(at + 6).is_some_and(|last| last.1 == level.1 + 6);
        let (symbol, count) = match zeros {
            0 if is_seven => (RUN_SEVEN, 7),
            0..=10 => (zeros, 1),
            _ => (RUN_ESCAPE, 1),
        };
        tell(symbol, zeros, count);
        at += count;
        place = usize::from(levels[at - 1].1) + 1;
    }
    if place < 64 {
        tell(RUN_END, 0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::difference;
    use super::*;

    #[test]
    fn is_the_opposite_of_reading() {
        let mut out = Out::default();
        for gap in (-3000..3000).chain([-32_000, 32_000]) {
            out.difference(gap);
        }
        let mut other = Out::default();
        other.put(0b101, 3);
        other.append(&out);
        assert_eq!(other.count(), out.count() + 3);
        let data = other.finish();
        assert_eq!(data.len() % 4, 0);
        let mut copy = Out::default();
        copy.copy(&data, 3, out.count() + 3);
        assert!(copy.finish() == out.finish());
        let mut bits = Bits { data: &data, at: 0 };
        assert_eq!(bits.take(3), 0b101);
        for gap in (-3000..3000).chain([-32_000, 32_000]) {
            assert_eq!(difference(&mut bits).unwrap(), gap);
        }
    }
}
