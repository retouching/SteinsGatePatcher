//! Writes instructions of the game, and puts them in a script.
//!
//! The numbers and the priorities of the expressions are those that the scripts of the game have for the same
//! calculations. A block has names for its labels: they get a number, after those of the script, when it goes there.

use std::borrow::Cow;
use std::ops::Range;

use crate::sc3::Parts;

/// The name of a label of a block.
pub type Name = Cow<'static, str>;

/// Where a jump goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goal {
    /// A label of the block.
    Here(Name),
    /// A label of the script where the block goes.
    Script(u16),
}

impl<N: Into<Name>> From<N> for Goal {
    fn from(name: N) -> Self {
        Self::Here(name.into())
    }
}

/// Instructions that are not in a script yet.
#[derive(Debug, Clone, Default)]
pub struct Block {
    code: Vec<u8>,
    /// The names of its labels, in the order of their numbers, and where they are.
    labels: Vec<(Name, usize)>,
    /// Where the number of a label is missing.
    jumps: Vec<(usize, Goal)>,
    /// Where the number of the place that a call comes back to is missing. This place is just after.
    calls: Vec<usize>,
}

/// The label that ends a block.
const END: &str = "end";

/// A number, as the expressions have it: its first byte tells its length.
pub fn number(value: i32) -> Vec<u8> {
    let [low, middle, high, _] = value.to_le_bytes();
    match value {
        -0x10..0x10 => vec![0x80 | low & 0x1F],
        -0x1000..0x1000 => vec![0xA0 | middle & 0x1F, low],
        -0x10_0000..0x10_0000 => vec![0xC0 | high & 0x1F, low, middle],
        _ => [&[0xE0], &value.to_le_bytes()[..]].concat(),
    }
}

/// A number alone, as an expression.
pub fn constant(value: i32) -> Vec<u8> {
    [&number(value)[..], &[0, 0]].concat()
}

/// A variable alone, as an expression.
pub fn variable(name: i32) -> Vec<u8> {
    [&[0x28, 0x0A], &number(name)[..], &[0x14, 0]].concat()
}

/// A variable in a calculation.
fn operand(name: i32) -> Vec<u8> {
    [&[0x28, 0x1E], &number(name)[..], &[0x28]].concat()
}

/// A question about variables.
#[derive(Debug, Clone)]
pub struct Condition(Vec<u8>);

fn compared(name: i32, operator: u8, value: i32) -> Condition {
    Condition([&operand(name)[..], &[operator, 0x15], &number(value), &[0x15, 0]].concat())
}

pub fn is(name: i32, value: i32) -> Condition {
    compared(name, 0x0C, value)
}

pub fn is_less(name: i32, value: i32) -> Condition {
    compared(name, 0x10, value)
}

pub fn is_more(name: i32, value: i32) -> Condition {
    compared(name, 0x11, value)
}

pub fn is_the_same(name: i32, other: i32) -> Condition {
    let first = [&[0x28, 0x0A], &number(name)[..], &[0x14, 0x0C, 0x01]].concat();
    Condition([&first[..], &variable(other)].concat())
}

/// Whether a variable of the thread is the same as one of all the scripts.
pub fn is_local(local: i32, name: i32) -> Condition {
    let first = [&[0x2D, 0x1E], &number(local)[..], &[0x28, 0x0C, 0x15]].concat();
    Condition([&first[..], &operand(name), &[0]].concat())
}

pub fn is_before(name: i32, other: i32) -> Condition {
    Condition([&operand(name)[..], &[0x10, 0x15], &operand(other), &[0]].concat())
}

/// Whether a variable is less than another one without `by`.
pub fn is_far_before(name: i32, other: i32, by: i32) -> Condition {
    let last = [&[0x28, 0x32], &number(other)[..], &[0x3C, 0x04, 0x2F], &number(by), &[0x2F, 0]].concat();
    Condition([&operand(name)[..], &[0x10, 0x15], &last].concat())
}

impl Block {
    pub fn len(&self) -> usize {
        self.code.len()
    }

    pub fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.code.extend_from_slice(bytes);
        self
    }

    pub fn label(&mut self, name: impl Into<Name>) -> &mut Self {
        let name = name.into();
        debug_assert!(self.labels.iter().all(|(other, _)| *other != name), "{name} is there twice");
        self.labels.push((name, self.code.len()));
        self
    }

    /// The number that a label gets in a script that had `labels` of them.
    pub fn number_of(&self, name: &str, labels: usize) -> Option<u16> {
        let place = self.labels.iter().position(|(label, _)| *label == name)?;
        u16::try_from(labels + place).ok()
    }

    pub fn goal(&mut self, goal: impl Into<Goal>) -> &mut Self {
        self.jumps.push((self.code.len(), goal.into()));
        self.raw(&[0xFF; 2])
    }

    fn place(&mut self) -> &mut Self {
        self.calls.push(self.code.len());
        self.raw(&[0xFF; 2])
    }

    /// Lets the game show some pictures.
    pub fn wait(&mut self, pictures: i32) -> &mut Self {
        self.raw(&[0x00, 0x05]).raw(&constant(pictures))
    }

    pub fn jump(&mut self, goal: impl Into<Goal>) -> &mut Self {
        self.raw(&[0x00, 0x07]).goal(goal)
    }

    pub fn jump_if(&mut self, condition: &Condition, goal: impl Into<Goal>) -> &mut Self {
        self.raw(&[0x00, 0x0A, 0x01]).raw(&condition.0).goal(goal)
    }

    #[cfg(test)]
    pub fn jump_if_flag(&mut self, flag: i32, goal: impl Into<Goal>) -> &mut Self {
        self.raw(&[0x00, 0x10, 0x01]).raw(&constant(flag)).goal(goal)
    }

    /// Goes somewhere else when the player clicks.
    pub fn jump_if_click(&mut self, goal: impl Into<Goal>) -> &mut Self {
        self.raw(&[0x00, 0x15, 0x03]).raw(&constant(5)).raw(&constant(1)).goal(goal)
    }

    pub fn call(&mut self, goal: impl Into<Goal>) -> &mut Self {
        self.raw(&[0x00, 0x0B]).goal(goal).place()
    }

    /// Calls a label of another script, by the number of its place in memory.
    pub fn call_far(&mut self, memory: i32, label: u16) -> &mut Self {
        self.raw(&[0x00, 0x0D]).raw(&constant(memory)).raw(&label.to_le_bytes()).place()
    }

    pub fn back(&mut self) -> &mut Self {
        self.raw(&[0x00, 0x0E])
    }

    /// Runs a label at the same time as this script.
    pub fn run(&mut self, memory: i32, goal: impl Into<Goal>) -> &mut Self {
        const GROUP: i32 = 5;
        self.raw(&[0x00, 0x01]).raw(&constant(GROUP)).raw(&constant(memory)).goal(goal)
    }

    /// Ends what `run` started.
    pub fn stop_running(&mut self) -> &mut Self {
        self.raw(&[0x00, 0x00])
    }

    pub fn flag(&mut self, flag: i32, is_set: bool) -> &mut Self {
        self.raw(&[0x00, if is_set { 0x12 } else { 0x13 }]).raw(&constant(flag))
    }

    fn assign(&mut self, name: i32, value: &[u8]) -> &mut Self {
        self.raw(&[0xFE, 0x28, 0x0A]).raw(&number(name)).raw(&[0x14, 0x14, 0x00]).raw(value)
    }

    pub fn set(&mut self, name: i32, value: i32) -> &mut Self {
        self.assign(name, &constant(value))
    }

    /// Gives a variable the value of an expression that a script of the game has.
    pub fn set_to(&mut self, name: i32, expression: &[u8]) -> &mut Self {
        self.assign(name, expression)
    }

    pub fn copy(&mut self, name: i32, from: i32) -> &mut Self {
        self.assign(name, &variable(from))
    }

    /// Keeps a value in a variable that each thread has for itself.
    pub fn copy_to_local(&mut self, local: i32, from: i32) -> &mut Self {
        self.raw(&[0xFE, 0x2D, 0x0A]).raw(&number(local)).raw(&[0x14, 0x14, 0x00]).raw(&variable(from))
    }

    pub fn count(&mut self, name: i32) -> &mut Self {
        self.raw(&[0xFE, 0x28, 0x0A]).raw(&number(name)).raw(&[0x14, 0x20, 0, 0])
    }

    fn calculate(&mut self, name: i32, from: i32, [operator, priority]: [u8; 2], last: &[u8]) -> &mut Self {
        self.assign(name, &[&operand(from)[..], &[operator, priority], last, &[0]].concat())
    }

    pub fn times(&mut self, name: i32, from: i32, by: i32) -> &mut Self {
        self.calculate(name, from, [0x01, 0x1D], &[&number(by)[..], &[0x1D]].concat())
    }

    pub fn divide(&mut self, name: i32, from: i32, by: i32) -> &mut Self {
        self.calculate(name, from, [0x02, 0x1D], &[&number(by)[..], &[0x1D]].concat())
    }

    pub fn divide_by(&mut self, name: i32, from: i32, by: i32) -> &mut Self {
        self.calculate(name, from, [0x02, 0x1D], &operand(by))
    }

    pub fn add(&mut self, name: i32, from: i32, by: i32) -> &mut Self {
        self.calculate(name, from, [0x03, 0x1B], &[&number(by)[..], &[0x1B]].concat())
    }

    pub fn add_to(&mut self, name: i32, from: i32, by: i32) -> &mut Self {
        self.calculate(name, from, [0x03, 0x1B], &operand(by))
    }

    pub fn subtract(&mut self, name: i32, from: i32, by: i32) -> &mut Self {
        self.calculate(name, from, [0x04, 0x1B], &operand(by))
    }

    /// Reads the number of a table that is `after` places after the one that a variable tells.
    pub fn read(&mut self, name: i32, table: &'static str, place: i32, after: i32) -> &mut Self {
        self.raw(&[0xFE, 0x28, 0x0A]).raw(&number(name)).raw(&[0x14, 0x14, 0x00, 0x2A, 0x0A, 0x2B, 0x1E, 0xC0]);
        self.goal(table).raw(&[0x28, 0x28, 0x1E]).raw(&number(place)).raw(&[0x28]);
        if after > 0 {
            self.raw(&[0x03, 0x1B]).raw(&number(after)).raw(&[0x1B]);
        }
        self.raw(&[0])
    }

    /// Adds a table. The game reads its numbers at places that are multiples of four, and so is the start of the block.
    pub fn table(&mut self, name: &'static str, numbers: impl IntoIterator<Item = i32>) -> &mut Self {
        self.code.resize(self.code.len().next_multiple_of(4), 0);
        self.label(name);
        numbers.into_iter().for_each(|number| self.code.extend(number.to_le_bytes()));
        self
    }

    /// Goes to what follows the block in its script.
    pub fn leave(&mut self) -> &mut Self {
        self.jump(END)
    }
}

/// Puts blocks in the place of some bytes of a script. What follows them keeps its place modulo four, because the game
/// reads its tables this way. Fails when a jump goes to the middle of what is replaced.
pub fn put(parts: &mut Parts, mut changes: Vec<(Range<usize>, Block)>) -> Result<(), &'static str> {
    changes.sort_by_key(|(range, _)| (range.start, range.end));
    if changes.windows(2).any(|pair| pair[0].0.end > pair[1].0.start) {
        return Err("two changes at the same place");
    }
    let mut code = Vec::with_capacity(parts.code.len() * 5 / 4);
    let (labels, places) = (parts.labels.len(), parts.places.len());
    let (mut new_labels, mut new_places) = (Vec::new(), Vec::new());
    // Where each change ends in the script as it was, and how far it moves what follows.
    let mut shifts: Vec<(Range<usize>, isize)> = Vec::new();
    let mut at = 0;
    for (range, mut block) in changes {
        code.extend_from_slice(parts.code.get(at..range.start).ok_or("a change after the end of the script")?);
        at = range.end;
        let is_at_the_end = range.start == parts.code.len();
        if is_at_the_end {
            code.resize(code.len().next_multiple_of(4), 0);
        } else {
            // Nothing runs these zeros: the block ends with a jump.
            let length = block.code.len() + (range.len() + 4 - block.code.len() % 4) % 4;
            block.code.resize(length, 0);
            block.label(END);
        }
        let start = code.len();
        for (place, goal) in &block.jumps {
            let label = match goal {
                Goal::Script(label) => *label,
                Goal::Here(name) => {
                    block.number_of(name, labels + new_labels.len()).ok_or("a jump to a label that is not there")?
                }
            };
            block.code[*place..][..2].copy_from_slice(&label.to_le_bytes());
        }
        for place in &block.calls {
            let number = u16::try_from(places + new_places.len()).map_err(|_| "too many places")?;
            block.code[*place..][..2].copy_from_slice(&number.to_le_bytes());
            new_places.push(start + place + 2);
        }
        new_labels.extend(block.labels.iter().map(|(_, place)| start + place));
        code.extend_from_slice(&block.code);
        shifts.push((range.clone(), code.len() as isize - range.end as isize));
    }
    code.extend_from_slice(&parts.code[at..]);
    let moved = |place: usize| -> Result<usize, &'static str> {
        if shifts.iter().any(|(range, _)| range.start < place && place < range.end) {
            return Err("a jump to the middle of a change");
        }
        // What starts where bytes are replaced comes before the new ones.
        let last = shifts.iter().rfind(|(range, _)| range.end <= place && range.start < place);
        Ok(place.saturating_add_signed(last.map_or(0, |(_, by)| *by)))
    };
    for place in parts.labels.iter_mut().chain(&mut parts.places) {
        *place = moved(*place)?;
    }
    parts.labels.extend(new_labels);
    parts.places.extend(new_places);
    parts.code = code;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sc3;

    /// Twenty bytes with a label every four of them, but the second one, and two places.
    fn parts() -> Parts {
        Parts { labels: vec![0, 6, 8, 12, 16], code: (0..20).collect(), places: vec![6, 19], strings: vec![] }
    }

    fn block(length: usize) -> Block {
        let mut block = Block::default();
        block.raw(&vec![0xAA; length]).leave();
        block
    }

    #[test]
    fn what_follows_a_block_keeps_its_place_modulo_four() {
        for length in 0..9 {
            for range in [4..6, 5..6, 6..6, 6..8, 0..3, 9..12] {
                let (mut changed, before) = (parts(), parts());
                put(&mut changed, vec![(range.clone(), block(length))]).unwrap();
                let by = changed.code.len() - 20;
                assert_eq!(by % 4, 0);
                assert_eq!(changed.code[..range.start], before.code[..range.start]);
                assert_eq!(changed.code[range.end + by..], before.code[range.end..]);
                let moved = |at: &usize| if *at > range.start { *at + by } else { *at };
                let labels: Vec<_> = before.labels.iter().map(moved).chain([range.end + by]).collect();
                assert_eq!((changed.labels, changed.places), (labels, before.places.iter().map(moved).collect()));
                // The block ends with a jump to what follows it.
                assert_eq!(changed.code[range.start + length..][..4], [0x00, 0x07, 5, 0]);
            }
        }
    }

    #[test]
    fn labels_and_places_get_the_next_numbers() {
        let mut first = Block::default();
        first.label("start").call("start").call_far(6, 2).jump(Goal::Script(3)).leave();
        let mut last = Block::default();
        last.jump("table").table("table", [1, -2]);
        assert_eq!(
            (first.number_of("start", 5), first.number_of("end", 5), last.number_of("table", 7)),
            (Some(5), None, Some(7))
        );
        let mut changed = parts();
        put(&mut changed, vec![(20..20, last), (4..5, first)]).unwrap();
        // The label of the first block, its end, then the table.
        assert_eq!(changed.labels.len(), 8);
        let start = changed.labels[5];
        assert_eq!(start, 4);
        let code = &changed.code[start..];
        assert_eq!(code[..6], [0x00, 0x0B, 5, 0, 2, 0]);
        assert_eq!(code[6..15], [0x00, 0x0D, 0x86, 0, 0, 2, 0, 3, 0]);
        assert_eq!(code[15..23], [0x00, 0x07, 3, 0, 0x00, 0x07, 6, 0]);
        assert_eq!(changed.places[2..], [start + 6, start + 15]);
        let table = changed.labels[7];
        assert_eq!(table % 4, 0);
        assert_eq!(changed.code[table..], [[1, 0, 0, 0], [254, 255, 255, 255]].concat());
    }

    #[test]
    fn a_change_that_would_break_the_script_is_refused() {
        // A label is in the middle of it.
        assert!(put(&mut parts(), vec![(4..9, block(1))]).is_err());
        assert!(put(&mut parts(), vec![(0..3, block(1)), (2..4, block(1))]).is_err());
        assert!(put(&mut parts(), vec![(30..31, block(1))]).is_err());
        let mut lost = Block::default();
        lost.jump("nowhere");
        assert!(put(&mut parts(), vec![(4..6, lost)]).is_err());
        assert_eq!(put(&mut parts(), vec![]), Ok(()));
    }

    #[test]
    fn numbers_are_read_as_they_are_written() {
        for value in [0, 1, 15, 16, -16, -17, 4095, 4096, -4096, 1_048_575, 1_048_576, -1_048_577, i32::MAX, i32::MIN] {
            let written = number(value);
            assert_eq!(sc3::operand(&written), Some((value, written.len())), "{value}");
        }
    }
}
