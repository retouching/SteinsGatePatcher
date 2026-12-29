//! A game made of nothing but its scripts, to see what the plates show without it. It only knows the instructions that
//! are around the videos.

use std::collections::BTreeMap;

use super::follower::{SLOTS, SOUND};
use crate::sc3::{Parts, operand};

/// What the machine does with the sound, the pictures and the player.
#[derive(Debug, Clone)]
pub struct Setting {
    /// Seconds between two pictures of the game, again and again.
    pub paces: &'static [f64],
    /// How many units the sound has each second.
    pub unit: f64,
    /// The place of the sound changes this often, in seconds.
    pub grain: f64,
    /// How long the game still has the length and the place of another sound.
    pub delay: f64,
    /// How many times the sound does not start.
    pub failures: usize,
    /// How long a load takes. The thread waits, the video does not.
    pub load: f64,
    /// Someone holds the window from this time of the video, for some time. Only the sound goes on.
    pub held: Option<(f64, f64)>,
    /// When the player clicks, in the time of the video.
    pub click: Option<f64>,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            paces: &[1.0 / 62.5],
            unit: 1000.0,
            grain: 0.0,
            delay: 0.0,
            failures: 0,
            load: 0.0,
            held: None,
            click: None,
        }
    }
}

/// A background that shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub entry: i32,
    pub place: [i32; 2],
    pub width: i32,
    pub opacity: i32,
    pub priority: i32,
}

/// A picture of the game during a video.
#[derive(Debug, Clone)]
pub struct Picture {
    /// Time of the video.
    pub at: f64,
    /// From the lowest background to the highest.
    pub shown: Vec<Shown>,
}

#[derive(Debug, Clone)]
struct Thread {
    memory: i32,
    at: usize,
    calls: Vec<(i32, usize)>,
    /// Pictures to wait for.
    sleep: i32,
    /// The time when a load ends.
    ready: f64,
    locals: BTreeMap<i32, i32>,
}

pub struct Machine {
    /// By their place in memory, with the number of labels that they had without us: the machine leaves out the calls
    /// to these ones.
    scripts: BTreeMap<i32, (Parts, usize)>,
    setting: Setting,
    pub variables: BTreeMap<i32, i32>,
    pub flags: BTreeMap<i32, bool>,
    threads: Vec<Thread>,
    now: f64,
    count: usize,
    /// When the sound started, and whether it starts again when it ends.
    sound: Option<(f64, bool)>,
    /// The video, when it started, and for how long it was stopped.
    pub video: Option<(i32, f64, f64)>,
    /// How long each video is, and those that start again.
    lengths: BTreeMap<i32, (f64, bool)>,
    /// What each background has loaded.
    loaded: BTreeMap<i32, i32>,
    pub pictures: Vec<Picture>,
    pub deepest: usize,
}

/// Whether the video plays.
const PLAYS: i32 = 1851;

const LOCAL: u8 = 0x2D;
const FLAG: u8 = 0x29;
const VARIABLE: u8 = 0x28;
const LABEL: u8 = 0x2B;
const DATA: u8 = 0x2A;

#[derive(Debug, Clone)]
enum Tree {
    Number(i32),
    Of(u8, Box<Tree>),
    Data(Box<Tree>, Box<Tree>),
    Both(u8, Box<Tree>, Box<Tree>),
}

/// Reads an expression with the priorities that are in its bytes, and gives its length.
fn tree(code: &[u8]) -> (Tree, usize) {
    let (mut at, mut tokens) = (0, Vec::new());
    while code[at] != 0 {
        if code[at] & 0x80 == 0 {
            tokens.push((Err(code[at]), code[at + 1]));
            at += 2;
        } else {
            let (value, length) = operand(&code[at..]).unwrap();
            tokens.push((Ok(value), code[at + length]));
            at += length + 1;
        }
    }
    fn first(tokens: &[(Result<i32, u8>, u8)], at: &mut usize) -> Tree {
        let (token, priority) = tokens[*at];
        *at += 1;
        match token {
            Ok(value) => Tree::Number(value),
            Err(DATA) => {
                let label = first(tokens, at);
                Tree::Data(label.into(), whole(tokens, at, priority + 1).into())
            }
            Err(kind) => {
                assert!([VARIABLE, FLAG, LOCAL, LABEL].contains(&kind), "{kind:x}");
                Tree::Of(kind, whole(tokens, at, priority + 1).into())
            }
        }
    }
    fn whole(tokens: &[(Result<i32, u8>, u8)], at: &mut usize, least: u8) -> Tree {
        let mut tree = first(tokens, at);
        while let Some(&(Err(operator), priority)) = tokens.get(*at)
            && priority >= least
            && ![VARIABLE, FLAG, LOCAL, LABEL, DATA].contains(&operator)
        {
            *at += 1;
            let other = if operator == 0x20 { Tree::Number(1) } else { whole(tokens, at, priority + 1) };
            tree = Tree::Both(operator, tree.into(), other.into());
        }
        tree
    }
    let mut used = 0;
    let tree = whole(&tokens, &mut used, 0);
    assert_eq!(used, tokens.len(), "{tokens:?}");
    (tree, at + 1)
}

impl Machine {
    pub fn new() -> Self {
        Self {
            scripts: BTreeMap::new(),
            setting: Setting::default(),
            variables: BTreeMap::new(),
            flags: BTreeMap::from([(2400, false)]),
            threads: Vec::new(),
            now: 0.0,
            count: 0,
            sound: None,
            video: None,
            lengths: BTreeMap::new(),
            loaded: BTreeMap::new(),
            pictures: Vec::new(),
            deepest: 0,
        }
    }

    /// How things go, with the videos: their numbers, their lengths, and whether they start again.
    pub fn set(&mut self, setting: Setting, videos: impl IntoIterator<Item = (usize, f64, bool)>) {
        self.setting = setting;
        self.lengths.extend(videos.into_iter().map(|(video, length, loops)| (video as i32, (length, loops))));
    }

    /// Puts a script in memory. `labels` is how many of them it has without us.
    pub fn load(&mut self, memory: i32, parts: Parts, labels: usize) {
        self.scripts.insert(memory, (parts, labels));
    }

    fn value(&mut self, thread: usize, tree: &Tree) -> i32 {
        match tree {
            Tree::Number(value) => *value,
            Tree::Of(kind, name) => {
                let name = self.value(thread, name);
                match *kind {
                    VARIABLE => self.variables.get(&name).copied().unwrap_or(0),
                    LOCAL => self.threads[thread].locals.get(&name).copied().unwrap_or(0),
                    FLAG => self.flags.get(&name).copied().unwrap_or(false).into(),
                    _ => self.scripts[&self.threads[thread].memory].0.labels[name as usize] as i32,
                }
            }
            Tree::Data(label, place) => {
                let at = self.value(thread, label) + 4 * self.value(thread, place);
                assert_eq!(at % 4, 0, "the game reads its tables at multiples of four");
                let code = &self.scripts[&self.threads[thread].memory].0.code;
                i32::from_le_bytes(code[at as usize..][..4].try_into().unwrap())
            }
            Tree::Both(operator @ (0x14 | 0x17 | 0x18 | 0x20), name, value) => {
                let mut value = self.value(thread, value);
                match operator {
                    0x14 => {}
                    0x18 => value = self.value(thread, name) - value,
                    _ => value = self.value(thread, name).checked_add(value).unwrap(),
                }
                let Tree::Of(kind, name) = &**name else { panic!("{name:?}") };
                let name = self.value(thread, name);
                match *kind {
                    VARIABLE => _ = self.variables.insert(name, value),
                    LOCAL => _ = self.threads[thread].locals.insert(name, value),
                    _ => _ = self.flags.insert(name, value != 0),
                }
                value
            }
            Tree::Both(operator, one, other) => {
                let (one, other) = (self.value(thread, one), self.value(thread, other));
                let whole = match operator {
                    0x01 => one.checked_mul(other),
                    0x02 => one.checked_div(other),
                    0x03 => one.checked_add(other),
                    0x04 => one.checked_sub(other),
                    0x06 => one.checked_shl(other as u32),
                    0x07 => one.checked_shr(other as u32),
                    0x08 => Some(one & other),
                    0x0C => Some((one == other).into()),
                    0x0D => Some((one != other).into()),
                    0x10 => Some((one < other).into()),
                    0x11 => Some((one > other).into()),
                    _ => panic!("operator {operator:x}"),
                };
                whole.unwrap_or_else(|| panic!("{one} {operator:x} {other}"))
            }
        }
    }

    /// Time of the video, which stops with the game.
    fn time(&self) -> Option<f64> {
        self.video.map(|(_, start, stopped)| self.now - start - stopped)
    }

    /// Runs a thread until it waits. Says no when it ends.
    fn run(&mut self, thread: usize) -> bool {
        loop {
            let memory = self.threads[thread].memory;
            let (parts, _) = &self.scripts[&memory];
            let start = self.threads[thread].at;
            let code = parts.code[start..(start + 80).min(parts.code.len())].to_vec();
            let mut at = 2;
            let expression = |machine: &mut Self, at: &mut usize| {
                let (tree, length) = tree(&code[*at..]);
                *at += length;
                machine.value(thread, &tree)
            };
            let word = |at: &mut usize| {
                *at += 2;
                usize::from(u16::from_le_bytes([code[*at - 2], code[*at - 1]]))
            };
            let mut goal = None;
            match [code[0], code[1]] {
                [0xFE, _] => {
                    at = 1;
                    expression(self, &mut at);
                }
                [0x00, 0x00] => return false,
                [0x00, 0x05] => {
                    self.threads[thread].sleep = expression(self, &mut at);
                    self.threads[thread].at = start + at;
                    return true;
                }
                [0x00, 0x07] => goal = Some(word(&mut at)),
                [0x00, 0x0A] => {
                    assert_eq!(code[2], 1);
                    at = 3;
                    let is_true = expression(self, &mut at) != 0;
                    let label = word(&mut at);
                    goal = is_true.then_some(label);
                }
                [0x00, kind @ (0x0B | 0x0D)] => {
                    let to = if kind == 0x0D { expression(self, &mut at) } else { memory };
                    let (label, back) = (word(&mut at), word(&mut at));
                    assert_eq!(parts_of(self, memory).places[back], start + at, "a call comes back after itself");
                    if label >= self.scripts.get(&to).map_or(usize::MAX, |script| script.1) {
                        let place = parts_of(self, to).labels[label];
                        let caller = &mut self.threads[thread];
                        caller.calls.push((memory, start + at));
                        self.deepest = self.deepest.max(caller.calls.len());
                        (caller.memory, caller.at) = (to, place);
                        continue;
                    }
                }
                [0x00, 0x0E] => {
                    let caller = &mut self.threads[thread];
                    (caller.memory, caller.at) = caller.calls.pop().unwrap();
                    continue;
                }
                [0x00, 0x01] => {
                    let (group, memory) = (expression(self, &mut at), expression(self, &mut at));
                    let label = word(&mut at);
                    assert_eq!(group, 5);
                    if label >= self.scripts[&memory].1 {
                        self.start(memory, label);
                    }
                }
                [0x00, 0x10] => {
                    let wanted = code[2] == 1;
                    at = 3;
                    let flag = expression(self, &mut at);
                    let label = word(&mut at);
                    goal = (self.flag(flag) == wanted).then_some(label);
                }
                [0x00, kind @ (0x12 | 0x13)] => {
                    let flag = expression(self, &mut at);
                    self.flags.insert(flag, kind == 0x12);
                }
                [0x00, 0x15] => {
                    assert_eq!(code[2], 3);
                    at = 3;
                    assert_eq!([expression(self, &mut at), expression(self, &mut at)], [5, 1]);
                    let label = word(&mut at);
                    let has_clicked = self.time().zip(self.setting.click).is_some_and(|(time, click)| time >= click);
                    goal = has_clicked.then_some(label);
                }
                [0x00, 0x23] if code[2] == 2 => {
                    at = 4;
                    assert_eq!(expression(self, &mut at), SOUND);
                    let loops = expression(self, &mut at) == 1;
                    self.sound = (self.setting.failures == 0).then_some((self.now, loops));
                    self.setting.failures = self.setting.failures.saturating_sub(1);
                }
                [0x00, 0x24] => {
                    assert_eq!(code[2], 2);
                    at = 3;
                    self.sound = None;
                }
                [0x10, 0x01] => {
                    let (bit, entry) = (expression(self, &mut at), expression(self, &mut at));
                    self.put(bit.trailing_zeros() as i32, entry);
                    if self.setting.load > 0.0 && entry >= 0 {
                        self.threads[thread].ready = self.now + self.setting.load;
                        self.threads[thread].at = start + at;
                        return true;
                    }
                }
                [0x01, 0x22] => {
                    at = self.way(&code, thread);
                    let video = expression(self, &mut at);
                    expression(self, &mut at);
                    self.video = Some((video, self.now, 0.0));
                }
                [0x01, 0x24] => {
                    let video = expression(self, &mut at);
                    self.video = Some((video, self.now, 0.0));
                }
                [0x01, 0x26] => {
                    at = self.way(&code, thread);
                    expression(self, &mut at);
                }
                // Something of the menus.
                [0x10, 0x3F] => at = 3,
                [0x01, 0x23] => {
                    at = 3;
                    match code[2] {
                        0 if self.flag(PLAYS) => return true,
                        0 | 2 => self.video = None,
                        mode => assert_eq!(mode, 3),
                    }
                }
                other => panic!("instruction {other:02x?} at {start:x} in {memory}"),
            }
            self.threads[thread].at = goal.map_or(start + at, |label| parts_of(self, memory).labels[label]);
        }
    }

    /// Reads the mode and the plane of a video, and gives where the next number is.
    fn way(&mut self, code: &[u8], thread: usize) -> usize {
        /// Both are expressions after this one.
        const LOADED: u8 = 0x63;
        if code[2] != LOADED {
            assert!([0, 2].contains(&code[3]));
            return 4;
        }
        let (_, first) = tree(&code[3..]);
        let (plane, second) = tree(&code[3 + first..]);
        assert!([0, 2].contains(&self.value(thread, &plane)));
        3 + first + second
    }

    fn flag(&self, flag: i32) -> bool {
        if flag == PLAYS {
            let length = self.video.map(|(video, ..)| self.lengths[&video]);
            return self.time().zip(length).is_some_and(|(time, (length, loops))| loops || time < length);
        }
        self.flags.get(&flag).copied().unwrap_or(false)
    }

    /// The game can lose what was set for a background when it loads another picture.
    fn put(&mut self, slot: i32, entry: i32) {
        assert!(SLOTS.contains(&slot), "{slot} is for the scenes");
        assert!(!self.flag(2400 + slot), "a background that shows is loaded");
        self.loaded.insert(slot, entry);
        for name in 0..12 {
            self.variables.insert(0x1194 + 40 * slot + name, 0);
        }
    }

    pub fn start(&mut self, memory: i32, label: usize) {
        let at = self.scripts[&memory].0.labels[label];
        self.start_at(memory, at);
    }

    pub fn start_at(&mut self, memory: i32, at: usize) {
        self.threads.push(Thread { memory, at, calls: Vec::new(), sleep: 0, ready: 0.0, locals: BTreeMap::new() });
    }

    /// Gives the first thread a variable of its own.
    pub fn keep(&mut self, name: i32, value: i32) {
        self.threads[0].locals.insert(name, value);
    }

    /// Plays until the first thread ends, then until the others see it. They have this many seconds to do it.
    pub fn play(&mut self, most: f64) {
        while self.picture() {
            assert!(self.now < most, "the script does not end");
        }
        for _ in 0..3 {
            self.picture();
        }
        assert!(self.threads.is_empty(), "something still follows the video");
        assert!(self.sound.is_none(), "the sound goes on");
    }

    /// Runs the threads, then shows a picture. Says whether the first thread goes on.
    pub fn picture(&mut self) -> bool {
        let mut goes_on = !self.threads.is_empty();
        let mut ended = Vec::new();
        for thread in 0..self.threads.len() {
            let it = &mut self.threads[thread];
            it.sleep -= 1;
            if it.sleep <= 0 && it.ready <= self.now && !self.run(thread) {
                goes_on &= thread > 0;
                ended.push(thread);
            }
        }
        ended.into_iter().rev().for_each(|thread| _ = self.threads.remove(thread));

        let mut pace = self.setting.paces[self.count % self.setting.paces.len()];
        self.count += 1;
        if let Some(at) = self.time() {
            self.pictures.push(Picture { at, shown: self.shown() });
            if let Some((_, length)) = self.setting.held.take_if(|(start, _)| at >= *start) {
                pace += length;
                self.video.as_mut().unwrap().2 += length;
            }
        } else {
            assert_eq!(self.shown(), [], "something shows after the video");
        }
        self.now += pace;
        self.listen();
        goes_on
    }

    /// Where the sound is, as the game tells it.
    fn listen(&mut self) {
        const LENGTH: f64 = 300.0;
        let Some((start, loops)) = self.sound else { return };
        let mut place = self.now - start;
        if place < self.setting.delay {
            self.variables.extend([(0xEBA, 120_000), (0xEBB, 54_000)]);
            return;
        }
        place = if loops { place % LENGTH } else { place.min(LENGTH) };
        if self.setting.grain > 0.0 {
            place -= place % self.setting.grain;
        }
        let unit = self.setting.unit;
        self.variables.extend([(0xEBA, (LENGTH * unit) as i32), (0xEBB, (place * unit) as i32)]);
    }

    fn shown(&self) -> Vec<Shown> {
        let slots = SLOTS.iter().filter(|&&slot| self.flag(2400 + slot));
        let mut shown: Vec<_> = slots
            .map(|slot| {
                let of = |name: i32| self.variables.get(&(0x1194 + 40 * slot + name)).copied().unwrap_or(0);
                assert_eq!((of(9), of(6) * 16), (1, of(5) * 9), "a cell has the shape of the screen");
                assert_eq!((of(0), of(1), of(4)), (0, 0, 0));
                assert!((0..=1280 - of(5)).contains(&of(2)) && (0..=2160 - of(6)).contains(&of(3)));
                Shown {
                    entry: self.loaded[slot],
                    place: [of(2), of(3)],
                    width: of(5),
                    opacity: if of(11) == 0 { 256 } else { of(10) },
                    priority: of(8),
                }
            })
            .collect();
        shown.sort_by_key(|shown| shown.priority);
        shown
    }
}

fn parts_of(machine: &Machine, memory: i32) -> &Parts {
    &machine.scripts[&memory].0
}
