//! The part added to `MACROSYS` that shows the plates during the videos.
//!
//! The game has no text above its videos, but its backgrounds can be there. The follower keeps the time of the video
//! and goes through a table: at such a time, such a background shows such a cell of its plate. A silent sound is its
//! clock, because the pictures of the game do not come at a regular rate. Without any sound, it counts them.
//!
//! Its labels are `prepare` or `choose` before a video, `start` with it, then `step` at each picture or `thread` for all
//! of it, and `clean` after. It does nothing for a video without a line: `ACTIVE` tells it to who plays the video.

use std::collections::BTreeMap;

use super::code::{
    Block, Condition, Name, constant, is, is_before, is_far_before, is_less, is_local, is_more, is_the_same, variable,
};

/// Where the game keeps this script in memory.
pub const MEMORY: i32 = 6;
/// The backgrounds that show the plates. The scenes with a video behind them only use the first three, and the video
/// before a time leap has the last one.
pub const SLOTS: [i32; 4] = [3, 4, 5, 6];
/// Times are counted in these, the pictures of the game at its usual rate.
pub const TICKS: f64 = 60.0;
/// The order to show a background takes effect after the picture of the video.
pub const EARLY: i32 = 2;
/// What a full opacity is. A background that fades has less.
pub const OPAQUE: i32 = 256;
/// The silent sound: this entry of `se.mpk`, which no script plays.
pub const SOUND: i32 = 132;

// Variables that no script of the game uses, in any of its versions.
/// Time of the video.
const NOW: i32 = 0x07;
/// Where the sound was at the last picture.
const SEEN: i32 = 0x08;
const ELAPSED: i32 = 0x09;
const FOURTH: i32 = ELAPSED;
const HERE: i32 = 0x0A;
/// The video that is about to start, for `prepare` and `choose`.
pub const VIDEO: i32 = HERE;
/// Time of the sound when the video started.
const BASE: i32 = 0x16;
/// The time in thousandths, to count the pictures of the game.
const COUNTED: i32 = 0x17;
const WHOLE: i32 = 0x18;
const FIRST: i32 = WHOLE;
const PLACE: i32 = 0x19;
const SECOND: i32 = PLACE;
/// For how long the sound has not moved.
const IDLE: i32 = 0x1A;
/// How many times the sound was started.
const TRIES: i32 = 0x1B;
const VALUE: i32 = 0x1C;
/// Where the follower is in the table.
const ROW: i32 = 0x1D;
/// Changes with each video, for what follows an old one to stop.
const TURN: i32 = 0x1E;
/// Nothing is shown (0), the video plays once (1), or again and again (2).
pub const ACTIVE: i32 = 0x1F;
/// Whether a plate was loaded since the last picture (1): the time can jump. Behind a scene, the first ones wait (2).
const LOADED: i32 = 0x20;
const WAITS: i32 = 2;
const THIRD: i32 = 0x21;
/// When the video ends, or starts again.
pub const END: i32 = 0x22;
/// The row where the table goes on when the video starts again.
const AGAIN: i32 = 0x23;
/// The priority of the video. What shows above it has more.
pub const RANK: i32 = 0x24;

/// The `TURN` that a thread follows. Each thread has its own, and no script of the game uses this one.
const MINE: i32 = 0x47;

/// Where the game writes the length of the sound of this channel, and where it is.
const SOUND_LENGTH: i32 = 0xEBA;
const SOUND_PLACE: i32 = 0xEBB;
/// Milliseconds of the silent sound, in a unit that nobody knows: this is its length in ticks.
const SOUND_TICKS: i32 = 300 * 60;
/// How far a picture of the game goes without a sound, in thousandths of a tick: it shows 62.5 of them each second.
const PACE: i32 = 960;
const FAR: i32 = 1_000_000;
/// A sound that goes back by more than this started again.
const BACK: i32 = 120;
/// The game stopped for longer than this: someone moves its window. The video stopped too, but not the sound.
const JUMP: i32 = 30;
/// How long the sound can stay at the same place before it is started again.
const PATIENCE: i32 = 100;
/// How long the first plates of a video that is behind a scene wait for the sound.
const SOON: i32 = 12;

/// Set on the title screen.
const TITLE: i32 = 1240;
/// This flag and the next ones show the backgrounds.
const SHOWN: i32 = 2400;
/// The first variable of the first background. The next one is 40 variables further.
const BACKGROUNDS: i32 = 0x1194;
/// The priority of a background that shows nothing.
const USUAL_RANK: i32 = 14;
/// A picture that is not there: what the scripts load to free a background.
const NOTHING: i32 = -16_777_216;

/// What happens to a slot at some time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Loads an entry of `bg.mpk`.
    Load(i32),
    Hide,
    /// The width of the cell, in units, and the place of the slot above the video, from 1.
    Size(i32, i32),
    Opacity(i32),
    /// The left and the top of the cell.
    Show(i32, i32),
}

/// A row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// In ticks. What is at 0 happens before the video.
    pub at: i32,
    /// Place in `SLOTS`.
    pub slot: usize,
    pub action: Action,
}

/// Everything that shows during a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reel {
    /// In the order of their times.
    pub rows: Vec<Row>,
    pub end: i32,
    /// Where the table goes on when the video starts again. Nothing for a video that plays once.
    pub again: Option<usize>,
    /// How many pictures the game shows before the video, to load the first plates.
    pub wait: i32,
}

/// The kinds of actions, by their place in `Action`.
const LOAD: i32 = 0;
const HIDE: i32 = 1;
const SIZE: i32 = 2;
const OPACITY: i32 = 3;
const SHOW: i32 = 4;
const KINDS: i32 = 5;
/// How many actions a row can tell apart.
const ACTIONS: i32 = 64;
/// More than any value of an action.
const WIDE: i32 = 8192;
/// How many numbers each video has in `films`.
const COLUMNS: i32 = 5;
const NEVER: i32 = i32::MAX / ACTIONS;

impl Row {
    fn numbers(self) -> [i32; 2] {
        let (kind, [first, second]) = match self.action {
            Action::Load(entry) => (LOAD, [entry, 0]),
            Action::Hide => (HIDE, [0; 2]),
            Action::Size(width, above) => (SIZE, [width, above]),
            Action::Opacity(opacity) if opacity >= OPAQUE => (OPACITY, [0; 2]),
            Action::Opacity(opacity) => (OPACITY, [opacity, 1]),
            Action::Show(left, top) => (SHOW, [left, top]),
        };
        [self.at * ACTIONS + kind + KINDS * self.slot as i32, first * WIDE + second]
    }
}

/// A variable of a background.
fn of(slot: i32, name: i32) -> i32 {
    BACKGROUNDS + 40 * slot + name
}

const LEFT: i32 = 2;
const TOP: i32 = 3;
const WIDTH: i32 = 5;
const HEIGHT: i32 = 6;
const PRIORITY: i32 = 8;
/// Whether only a cell of the image is shown.
const HAS_A_CELL: i32 = 9;
const ALPHA: i32 = 10;
const FADES: i32 = 11;

fn load(block: &mut Block, slot: i32, entry: &[u8]) {
    block.raw(&[0x10, 0x01]).raw(&constant(1 << slot)).raw(entry);
}

fn play(block: &mut Block) {
    let loops = |block: &mut Block, loops: i32| {
        block.raw(&[0x00, 0x23, 0x02, 0x00]).raw(&constant(SOUND)).raw(&constant(loops));
    };
    let number = block.len();
    let [again, done]: [Name; 2] = ["again", "done"].map(|name| format!("{name} {number}").into());
    block.jump_if(&is_more(ACTIVE, 1), again.clone());
    loops(block, 0);
    block.jump(done.clone()).label(again);
    loops(block, 1);
    block.label(done);
}

/// The follower, with the reel of each video that has lines, by its number.
pub fn write(reels: &BTreeMap<usize, Reel>) -> Block {
    let mut block = Block::default();
    let it = &mut block;
    before(it);
    start(it);
    // For a scene that goes on during the video: the plates load meanwhile.
    it.label("thread").copy_to_local(MINE, TURN).jump_if(&is(LOADED, WAITS), "wait").call("rows").jump("wait");
    it.label("wait").wait(1).jump_if(&is_local(MINE, TURN), "mine");
    it.label("over").stop_running();
    it.label("mine").jump_if(&is(ACTIVE, 0), "over").jump_if_flag(TITLE, "title");
    it.call("step").jump("wait");
    // Someone left during the video. The title does not hide what it does not use, and `clean` comes with a scene.
    it.label("title");
    SLOTS.iter().for_each(|slot| _ = it.flag(SHOWN + slot, false));
    it.jump("over");
    step(it);
    rows(it);
    clean(it);

    let mut films = Vec::new();
    let mut table = Vec::new();
    for number in 0..crate::movies::NAMES.len() {
        let Some(reel) = reels.get(&number) else {
            films.extend([0; COLUMNS as usize]);
            continue;
        };
        let first = table.len() as i32;
        let again = first + 2 * reel.again.unwrap_or_default() as i32;
        films.extend([1 + i32::from(reel.again.is_some()), first, reel.end, again, reel.wait]);
        table.extend(reel.rows.iter().flat_map(|row| row.numbers()));
        table.extend([NEVER * ACTIONS, 0]);
    }
    it.table("films", films).table("table", table);
    block
}

/// Gets ready for a video: this one, or none.
fn choose(it: &mut Block) {
    it.count(TURN);
    for slot in SLOTS {
        it.flag(SHOWN + slot, false);
        (0..7).chain([ALPHA, FADES]).for_each(|name| _ = it.set(of(slot, name), 0));
    }
    it.times(VALUE, VIDEO, COLUMNS).read(ACTIVE, "films", VALUE, 0);
    for (at, name) in (1..).zip([ROW, END, AGAIN]) {
        it.read(name, "films", VALUE, at);
    }
    it.set(NOW, 0).set(LOADED, 0).copy_to_local(MINE, TURN);
}

/// The calls of the game cannot go deep: what `prepare` and `choose` share is there twice.
fn before(it: &mut Block) {
    it.label("choose");
    choose(it);
    // The time starts with the sound, and the loads take some: they come after.
    it.set(LOADED, WAITS).back();
    // Before a video that has the screen for itself: it waits for the first plates.
    it.label("prepare");
    choose(it);
    it.jump_if(&is(ACTIVE, 0), "ready").call("rows").times(VALUE, VIDEO, COLUMNS).read(VALUE, "films", VALUE, 4);
    it.label("loading").jump_if(&is_less(VALUE, 1), "ready").wait(1).add(VALUE, VALUE, -1).jump("loading");
    it.label("ready").back();
}

fn start(it: &mut Block) {
    it.label("start").set(IDLE, 0).set(NOW, EARLY).set(COUNTED, 1000 * EARLY);
    it.set(TRIES, 1).set(BASE, FAR).copy(SEEN, SOUND_PLACE);
    play(it);
    it.back();
}

/// The time is the one of the sound if it moves. If not, it is the number of pictures of the game.
fn step(it: &mut Block) {
    it.label("step").add(COUNTED, COUNTED, PACE).divide(NOW, COUNTED, 1000);
    it.jump_if(&is_more(TRIES, 2), "rows");
    it.copy(WHOLE, SOUND_LENGTH).copy(PLACE, SOUND_PLACE);
    it.jump_if(&is_less(WHOLE, 1), "idle").jump_if(&is_the_same(PLACE, SEEN), "idle");
    it.copy(SEEN, PLACE).set(IDLE, 0);
    // The numbers of the game have 32 bits, and the sound can be counted in milliseconds as in bytes.
    it.jump_if(&is_less(WHOLE, i32::MAX / SOUND_TICKS), "short").jump_if(&is_less(WHOLE, 2_000_000), "middle");
    it.times(HERE, PLACE, 20).add(VALUE, WHOLE, 450).divide(VALUE, VALUE, SOUND_TICKS / 20);
    it.divide_by(HERE, HERE, VALUE).jump("known");
    it.label("middle").times(HERE, PLACE, SOUND_TICKS / 100).divide(VALUE, WHOLE, 100);
    it.divide_by(HERE, HERE, VALUE).jump("known");
    it.label("short").times(HERE, PLACE, SOUND_TICKS).divide_by(HERE, HERE, WHOLE);

    it.label("known").subtract(ELAPSED, HERE, BASE).jump_if(&is_far_before(ELAPSED, NOW, BACK), "rebase");
    it.jump_if(&is(LOADED, 1), "sure").jump_if(&is_far_before(NOW, ELAPSED, JUMP), "rebase");
    it.label("sure").set(LOADED, 0).copy(NOW, ELAPSED).times(COUNTED, NOW, 1000).jump("rows");
    // The first time, or the sound went back to its start, or the video was stopped: the time goes on from here.
    it.label("rebase").subtract(BASE, HERE, NOW).set(LOADED, 0).jump("rows");
    it.label("idle").count(IDLE).jump_if(&is_less(LOADED, WAITS), "silent").jump_if(&is_less(IDLE, SOON), "enough");
    it.set(LOADED, 0).label("silent").jump_if(&is_less(IDLE, PATIENCE), "rows");
    it.set(IDLE, 0).count(TRIES).set(BASE, FAR).jump_if(&is_more(TRIES, 2), "rows").copy(SEEN, SOUND_PLACE);
    play(it);
    it.jump("rows");
}

/// Everything whose time has come.
fn rows(it: &mut Block) {
    it.label("rows").read(VALUE, "table", ROW, 0).divide(FIRST, VALUE, ACTIONS);
    it.jump_if(&is_before(NOW, FIRST), "later");
    it.times(FIRST, FIRST, ACTIONS).subtract(SECOND, VALUE, FIRST);
    it.read(VALUE, "table", ROW, 1).divide(THIRD, VALUE, WIDE);
    it.times(FOURTH, THIRD, WIDE).subtract(FOURTH, VALUE, FOURTH).add(ROW, ROW, 2);
    let actions = || (0..KINDS).rev().flat_map(|kind| (0..SLOTS.len() as i32).map(move |slot| (kind, slot)));
    let name = |(kind, slot): (i32, i32)| -> Name { format!("action {}", kind + KINDS * slot).into() };
    for (kind, slot) in actions() {
        it.jump_if(&is(SECOND, kind + KINDS * slot), name((kind, slot)));
    }
    it.jump("rows");
    for (kind, place) in actions() {
        let slot = SLOTS[place as usize];
        it.label(name((kind, place)));
        match kind {
            SHOW => {
                it.copy(of(slot, LEFT), THIRD).copy(of(slot, TOP), FOURTH).flag(SHOWN + slot, true);
            }
            OPACITY => {
                it.copy(of(slot, ALPHA), THIRD).copy(of(slot, FADES), FOURTH);
            }
            SIZE => {
                it.copy(of(slot, WIDTH), THIRD).times(VALUE, THIRD, 9).divide(of(slot, HEIGHT), VALUE, 16);
                it.add_to(of(slot, PRIORITY), RANK, FOURTH).set(of(slot, HAS_A_CELL), 1);
            }
            HIDE => {
                it.flag(SHOWN + slot, false);
            }
            _ => {
                load(it, slot, &variable(THIRD));
                it.set(LOADED, 1);
                // The game can go on during a load, and start another video.
                it.jump_if(&is_local(MINE, TURN), "rows").back();
                continue;
            }
        }
        it.jump("rows");
    }
    it.label("later").jump_if(&is_less(ACTIVE, 2), "enough").jump_if(&is_before(NOW, END), "enough");
    // The video starts again.
    it.subtract(NOW, NOW, END).add_to(BASE, BASE, END).times(COUNTED, NOW, 1000).copy(ROW, AGAIN).jump("rows");
    it.label("enough").back();
}

fn clean(it: &mut Block) {
    it.label("clean").jump_if(&is(ACTIVE, 0), "cleaned").set(ACTIVE, 0).count(TURN);
    it.raw(&[0x00, 0x24, 0x02]);
    for slot in SLOTS {
        it.flag(SHOWN + slot, false);
        load(it, slot, &constant(NOTHING));
        for name in [LEFT, TOP, HAS_A_CELL, ALPHA, FADES] {
            it.set(of(slot, name), 0);
        }
        it.set(of(slot, PRIORITY), USUAL_RANK);
    }
    it.label("cleaned").back();
}

/// Whether the video goes on.
pub fn goes_on() -> Condition {
    is_before(NOW, END)
}
