//! Makes small videos for the tests, in the format of those of the game. Each picture is brighter than the one before
//! and made from it, so its brightness tells its number. It can have squares that go to the left, for what follows them.
//! The sound is a tone that comes and goes.

use std::ops::Range;
use std::time::Duration;

/// Pictures in a number of seconds, as in most videos of the game.
const RATE: (u32, u32) = (30_000, 1001);
/// Samples of a channel in a second.
const SOUND: u32 = 48_000;
/// Samples of a channel in each block of sound.
const BLOCK: u32 = 1920;
/// Brightness of the first picture, and of the last one before it starts again.
const DARKEST: i32 = 16;
const STEPS: usize = 100;
/// Pictures between two moves of the squares.
const PAUSE: usize = 3;

/// What the video is like.
pub(crate) struct Recipe<'a> {
    pub size: (u32, u32),
    pub count: usize,
    /// The pictures that need nothing before them, after the first one.
    pub keys: &'a [usize],
    /// The levels of blue and of red of the pictures, from -64 to 63.
    pub tint: (i32, i32),
    /// How many pictures have squares of eight pixels, which go one pixel to the left every `PAUSE` pictures. One of
    /// `keys` takes them away.
    pub squares: usize,
    /// Whether something is heard at some time, if there is a sound.
    pub sound: Option<fn(Duration) -> bool>,
}

/// Brightness of a picture of these videos.
pub(crate) fn brightness(number: usize) -> u8 {
    (DARKEST + 2 * (number % STEPS) as i32) as u8
}

/// How much brighter a square is than the darkest ones.
pub(super) fn square(column: usize, row: usize) -> i32 {
    // Not the same thing twice in what someone follows.
    2 * ((column * 37 + row * 91 + column * column * row * 13) % 47) as i32
}

/// Writes bits, the first one lowest.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    count: usize,
}

impl Bits {
    fn put(&mut self, value: u32, count: usize) {
        for bit in 0..count {
            if self.count.is_multiple_of(8) {
                self.bytes.push(0);
            }
            self.bytes[self.count / 8] |= ((value >> bit & 1) as u8) << (self.count % 8);
            self.count += 1;
        }
    }

    /// The averages of the blocks of a plane, compared with what is expected there.
    fn averages(&mut self, steps: &[i32]) {
        let is_sent = steps.iter().any(|&step| step != 0);
        self.put(is_sent.into(), 1);
        for &step in steps.iter().take(if is_sent { steps.len() } else { 0 }) {
            let size = step.unsigned_abs();
            if size <= 3 {
                self.put((1 << size) - 1, size as usize + 1);
            } else {
                let more = (size - 2).ilog2() as usize;
                self.put((1 << (more + 3)) - 1, more + 4);
                self.put(size - 2 - (1 << more), more);
            }
            if size > 0 {
                self.put(u32::from(step < 0), 1);
            }
        }
    }

    /// The same thing when all the blocks have the average of the first one.
    fn average(&mut self, step: i32, blocks: usize) {
        self.averages(&[&[step][..], &vec![0; blocks - 1]].concat());
    }

    fn align(&mut self) {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.count = 8 * self.bytes.len();
    }
}

impl Recipe<'_> {
    fn is_key(&self, number: usize) -> bool {
        number == 0 || self.keys.contains(&number)
    }

    pub fn make(&self) -> Vec<u8> {
        let track = self.sound.map(|_| (0u32, SOUND | 0b11 << 28, 0u32));
        let packets: Vec<_> = (0..self.count).map(|number| self.packet(number)).collect();
        let head = 48 + if track.is_some() { 12 } else { 0 } + 4 * (self.count + 1);
        let length = head + packets.iter().map(Vec::len).sum::<usize>();
        let largest = packets.iter().map(Vec::len).max().unwrap_or(0);
        let mut words = vec![length as u32 - 8, self.count as u32, largest as u32, self.count as u32];
        words.extend([self.size.0, self.size.1, RATE.0, RATE.1, 0, u32::from(track.is_some()), 0]);
        words.extend(track.into_iter().flat_map(|(largest, format, number)| [largest, format, number]));
        let mut at = head;
        for (number, packet) in packets.iter().enumerate() {
            words.push(at as u32 | u32::from(self.is_key(number)));
            at += packet.len();
        }
        words.push(at as u32);
        let mut file = b"KB2j".to_vec();
        file.extend(words.into_iter().flat_map(u32::to_le_bytes));
        file.extend(packets.concat());
        file
    }

    /// A picture, after the sound that comes with it.
    fn packet(&self, number: usize) -> Vec<u8> {
        let mut packet = Vec::new();
        if let Some(is_heard) = self.sound {
            let sound = sound(blocks_before(number)..blocks_before(number + 1), is_heard);
            packet.extend((sound.len() as u32).to_le_bytes());
            packet.extend(sound);
        }
        packet.extend(self.picture(number));
        packet
    }

    fn picture(&self, number: usize) -> Vec<u8> {
        /// Nothing is smoothed, and the averages can be anything.
        const FLAGS: u32 = 1 << 13 | 1 << 14 | 1 << 15 | 1 << 18;
        let columns = self.size.0.div_ceil(32);
        let rows = self.size.1.div_ceil(32);
        // Four rows or more make two slices.
        let slices = if rows < 4 { vec![rows] } else { vec![rows.div_ceil(2), rows / 2] };
        let level = |number: usize| i32::from(brightness(number));
        let mut first = 0;
        let strings = slices.into_iter().map(|rows| {
            let mut bits = Bits::default();
            let top = first;
            first += rows;
            for place in 0..rows * columns {
                let is_first = place == 0;
                if self.is_key(number) {
                    // The usual quantiser, then the averages of the three planes. Gray is expected at the start.
                    bits.put(1, 1);
                    bits.put(1, 1);
                    if number < self.squares {
                        let (column, row) = (place % columns, place / columns);
                        bits.averages(&squares(level(number), (column as usize, row as usize), top as usize));
                    } else {
                        bits.average(if is_first { (level(number) - 128) / 2 } else { 0 }, 16);
                    }
                    for step in [self.tint.1, self.tint.0] {
                        bits.put(1, 1);
                        bits.average(if is_first { step } else { 0 }, 4);
                    }
                } else {
                    // What it is: the second choice at the start of a row, then the last one again.
                    if place % columns == 0 {
                        bits.put(0b10, 2);
                    } else {
                        bits.put(1, 1);
                    }
                    // One movement across, the same everywhere, and nothing down. Then the usual quantiser.
                    bits.put(1, 1);
                    let moves = number < self.squares && number.is_multiple_of(PAUSE) && is_first;
                    let (movement, length) = if moves { (0x0c, 5) } else { (1, 1) };
                    bits.put(movement, length);
                    bits.put(0b11, 2);
                    bits.put(1, 1);
                    bits.average((level(number) - level(number - 1)) / 2, 16);
                    // Nothing for the colors.
                    bits.put(0, 1);
                }
            }
            bits.align();
            bits.bytes
        });
        let strings: Vec<_> = strings.collect();
        let second = if strings.len() > 1 { 8 + strings[0].len() as u32 } else { 0 };
        [&FLAGS.to_le_bytes()[..], &second.to_le_bytes(), &strings.concat()].concat()
    }
}

/// What the averages of a part of a picture with squares add to what is expected, in the order of the file.
fn squares(level: i32, (column, row): (usize, usize), top: usize) -> [i32; 16] {
    let value = |x: usize, y: usize| (level + square(x, 4 * top + y)) / 2;
    std::array::from_fn(|block| {
        let (x, y) = (4 * column + block / 4 % 2 * 2 + block % 2, 4 * row + block / 8 * 2 + block / 2 % 2);
        let limited = |value: i32, by: &[i32]| value.clamp(*by.iter().min().unwrap(), *by.iter().max().unwrap());
        let expected = match (x > 0, y > 0) {
            (true, true) => {
                let (above, left, corner) = (value(x, y - 1), value(x - 1, y), value(x - 1, y - 1));
                limited(above + left - corner, &[above, left, corner])
            }
            (false, true) => {
                let (above, next) = (value(x, y - 1), value(x + 1, y - 1));
                limited(2 * above - next, &[above, next])
            }
            (true, false) if x % 2 == 0 => {
                let (left, below) = (value(x - 1, y), value(x - 1, y + 1));
                limited(2 * left - below, &[left, below])
            }
            (true, false) => value(x - 1, y),
            (false, false) => 64,
        };
        value(x, y) - expected
    })
}

/// Blocks of sound that come before a picture.
fn blocks_before(number: usize) -> u64 {
    (number as u64 * u64::from(RATE.1) * u64::from(SOUND)).div_ceil(u64::from(RATE.0) * u64::from(BLOCK))
}

/// A tone of 445 Hz on the left and on the right, where it is heard.
fn sound(blocks: Range<u64>, is_heard: fn(Duration) -> bool) -> Vec<u8> {
    let mut bits = Bits::default();
    let samples = 2 * BLOCK * (blocks.end - blocks.start) as u32;
    if samples == 0 {
        return Vec::new();
    }
    for block in blocks {
        let time = Duration::from_micros(block * u64::from(BLOCK) * 1_000_000 / u64::from(SOUND));
        bits.put(0, 2);
        for _ in 0..2 {
            // The two lowest coefficients, then the scale of each band.
            bits.put(0, 29);
            bits.put(0, 29);
            (0..25).for_each(|_| bits.put(61, 8));
            // Four groups of eight coefficients without anything, then the one of the tone.
            (0..4).for_each(|_| bits.put(0, 5));
            bits.put(0, 1);
            bits.put(4, 4);
            for coefficient in 0..8 {
                let level = if coefficient == 4 && is_heard(time) { 15 } else { 0 };
                bits.put(level, 4);
                if level > 0 {
                    bits.put(0, 1);
                }
            }
            // Four times 64 groups without anything, the last ones after the end.
            (0..4).for_each(|_| bits.put(0b1_1111, 9));
        }
        bits.align();
    }
    [&(2 * samples).to_le_bytes()[..], &bits.bytes].concat()
}
