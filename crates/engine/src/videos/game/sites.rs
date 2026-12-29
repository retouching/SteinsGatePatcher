//! The places of the scripts that play a video, and what is put there.
//!
//! The scripts have the same instructions in all the versions of the game, but not always the same labels: these places
//! are found by their bytes. Without a line for their video, they still do what they did.
//!
//! The game plays most of its videos alone on the screen: nothing can show above them. Such a video is played as the
//! ones that are behind a scene are.

use std::collections::BTreeMap;
use std::ops::Range;

use super::code::{Block, Goal, constant, is, is_less, number, put, variable};
use super::follower::{self, ACTIVE, MEMORY, RANK, Reel, TITLE, VIDEO, goes_on};
use crate::sc3::{Parts, operand};

/// The script that has the follower.
pub const COMMON: &str = "MACROSYS.SCX";
const START: &str = "_STARTUP_WIN.SCX";
const MAIN: &str = "MAIN00.SCX";
const FIRST_SCENE: &str = "SG00_01.SCX";
const MACROS: &str = "MACROSYS2.SCX";
const PHONE_SCENE: &str = "SG05_01.SCX";

/// Above everything that a scene shows.
const TOP: i32 = 40;
/// The priority and the opacity of a video, when it is not alone on the screen.
const VIDEO_RANK: i32 = 0x18BA;
const VIDEO_OPACITY: i32 = 0x18C2;
/// The same priority for the videos that start in two steps.
const OTHER_RANK: i32 = 0x18BB;
/// The images of one color that hide the start and the end of the credits.
const VEILS: [(i32, i32); 2] = [(0x1146, TOP + 20), (0x113C, TOP + 21)];
/// The highest priority of a video whose lines still have room above it: no script of the game goes beyond 10000.
const HIGHEST: i32 = 9990;
/// The menu that shows above the title, its opacity, how much of it came in, and the flag that shows it.
const MENU: [(i32, i32); 3] = [(0x864, 9), (0x865, 256), (0x863, 32)];
const MENU_SHOWS: i32 = 1810;
/// The priority of a video of the gallery: the one that the script gives.
const GALLERY_RANK: i32 = 3000;

/// Show the words and the backgrounds of the scene.
const SCREEN: [i32; 2] = [3000, 3001];
/// Forbid the menus.
const MENUS: [i32; 4] = [1221, 1287, 1282, 2487];
/// Someone clicked to end the video.
const CLICKED: i32 = 1856;

/// Waits for the end of the video.
const WAIT: [u8; 3] = [0x01, 0x23, 0x00];
const STOP: [u8; 3] = [0x01, 0x23, 0x02];
/// Draws a picture of a video that is alone on the screen.
const DRAW: [u8; 3] = [0x01, 0x23, 0x03];
/// Goes to a label, whose number follows, while the video plays.
const ASK: [u8; 7] = [0x00, 0x10, 0x01, 0xA7, 0x3B, 0x00, 0x00];

/// The videos of the macro that shows a short one between two scenes.
const SHORT: [usize; 13] = [7, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 24];
const CREDITS: [usize; 7] = [1, 2, 3, 4, 5, 25, 26];
/// Those that are behind a scene or the title. The one of the phone is among them.
const BEHIND: [usize; 6] = [ON_THE_PHONE, 9, 23, 28, 36, 37];
const ON_THE_PHONE: usize = 6;
/// This one shows the phone itself.
const PHONE: usize = 8;
/// Those of the gallery, in its order. The list is in `Game.exe`.
const GALLERY: [usize; 12] = [32, 34, 35, 1, 3, 4, 5, 2, 25, 26, 0, 33];

/// A video that the script only waits for.
struct Waited {
    script: &'static str,
    /// The expression that tells which video it is.
    video: &'static [u8],
    videos: &'static [usize],
    menus: Menus,
}

/// What the script does with the menus before a video.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Menus {
    Forbidden,
    /// They have to be forbidden during the video.
    Allowed,
    /// The one of the gallery and the title show. They have to leave the screen.
    Shown,
}

const OPENING: &[u8] = &[0xA0, 0x20, 0, 0];

const WAITED: [Waited; 4] = [
    Waited { script: FIRST_SCENE, video: &[0xA0, 0x22, 0, 0], videos: &[34], menus: Menus::Allowed },
    Waited { script: MAIN, video: OPENING, videos: &[32], menus: Menus::Forbidden },
    Waited { script: START, video: OPENING, videos: &[32], menus: Menus::Forbidden },
    // V[8fd]
    Waited { script: START, video: &[0x28, 0x0A, 0xA8, 0xFD, 0x14, 0], videos: &GALLERY, menus: Menus::Shown },
];

/// Where the video plays: on the screen, or on the phone.
const SCREEN_PLANE: u8 = 0;
const PHONE_PLANE: u8 = 2;
/// The modes and the planes of the videos that are behind a scene.
const WAYS: [[u8; 2]; 4] = [[0x0D, SCREEN_PLANE], [0x05, SCREEN_PLANE], [0x02, SCREEN_PLANE], [0x05, PHONE_PLANE]];

/// The video that plays, its mode and its plane, which a save keeps. The first one is for those that start in two steps.
const SAVED: [i32; 4] = [0x18C0, 0x18BD, 0x18BE, 0x18BF];
/// Whether the player can end it.
const SAVED_CHOICE: [u8; 6] = [0x29, 0x0A, 0xA9, 0xBC, 0x14, 0];

/// A video that the script goes round with.
struct Watched {
    script: &'static str,
    /// The expression that tells which video it is.
    video: &'static [u8],
    videos: &'static [usize],
    menus: Menus,
    draws: usize,
    /// How many times it is stopped.
    stops: usize,
}

const WATCHED: [Watched; 4] = [
    Watched {
        script: FIRST_SCENE,
        video: &[0xA0, 0x23, 0, 0],
        videos: &[35],
        menus: Menus::Allowed,
        draws: 0,
        stops: 1,
    },
    Watched { script: FIRST_SCENE, video: &[0x8A, 0, 0], videos: &[10], menus: Menus::Forbidden, draws: 2, stops: 1 },
    // V[1]
    Watched {
        script: MACROS,
        video: &[0x28, 0x0A, 0x81, 0x14, 0],
        videos: &SHORT,
        menus: Menus::Forbidden,
        draws: 2,
        stops: 1,
    },
    // T[3f]
    Watched {
        script: MACROS,
        video: &[0x2D, 0x0A, 0xA0, 0x3F, 0x14, 0],
        videos: &CREDITS,
        menus: Menus::Allowed,
        draws: 3,
        stops: 2,
    },
];

/// The labels of the follower in its script.
#[derive(Debug, Clone, Copy)]
struct Follower {
    prepare: u16,
    choose: u16,
    start: u16,
    step: u16,
    thread: u16,
    clean: u16,
}

/// What the scripts need for the lines of some videos.
pub struct Reels {
    /// The follower, and its labels.
    block: Block,
    follower: Follower,
    videos: Vec<usize>,
}

/// Why a script cannot show the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// This video is not played where it should be.
    Missing(usize),
    Other(&'static str),
}

impl Reels {
    /// `labels` is how many of them the script that gets the follower has.
    pub fn new(reels: BTreeMap<usize, Reel>, labels: usize) -> Result<Self, &'static str> {
        let block = follower::write(&reels);
        let number = |name| block.number_of(name, labels).ok_or("too many labels");
        let follower = Follower {
            prepare: number("prepare")?,
            choose: number("choose")?,
            start: number("start")?,
            step: number("step")?,
            thread: number("thread")?,
            clean: number("clean")?,
        };
        Ok(Self { block, follower, videos: reels.into_keys().collect() })
    }

    /// Changes a script, if it has something to do with the videos. Gives those that it plays.
    pub fn put(&self, script: &str, parts: &mut Parts) -> Result<Option<Vec<usize>>, Failure> {
        let script = script.to_uppercase();
        let (changes, played) = changes(&script, parts, self.follower, &self.videos).map_err(Failure::Missing)?;
        // The follower first: its labels have to follow those of the script.
        if script == COMMON {
            let end = parts.code.len();
            put(parts, vec![(end..end, self.block.clone())]).map_err(Failure::Other)?;
        }
        let played = (!changes.is_empty()).then_some(played);
        put(parts, changes).map_err(Failure::Other)?;
        Ok(played)
    }
}

type Change = (Range<usize>, Block);

/// Whether someone can save the game during a video: the save keeps the numbers of the plates.
pub fn is_in_the_saves(video: usize) -> bool {
    BEHIND.contains(&video)
}

/// What to put in a script for some videos to show their lines, and those that it plays. Fails with a video whose place
/// is not in the script.
fn changes(
    script: &str,
    parts: &Parts,
    follower: Follower,
    videos: &[usize],
) -> Result<(Vec<Change>, Vec<usize>), usize> {
    let places = Places { code: &parts.code, follower };
    let mut changes: BTreeMap<usize, Change> = BTreeMap::new();
    let mut played = Vec::new();
    let mut add = |found: Vec<Change>| {
        // A video that stops at a place that has something to do already does it there.
        found.into_iter().for_each(|change| _ = changes.entry(change.0.start).or_insert(change));
    };
    if script == COMMON && !videos.is_empty() {
        // What empties the screen before a scene.
        let reset = [&STOP[..], &[0xFE, 0x28, 0x0A], &number(VIDEO_RANK)].concat();
        let start = places.only(0..parts.code.len(), &reset).ok_or(videos[0])?;
        let mut block = Block::default();
        block.raw(&STOP).call(Goal::Script(follower.clean)).leave();
        add(vec![(start..start + STOP.len(), block)]);
    }
    let is_there = |video: usize| videos.contains(&video);
    for site in WAITED.iter().filter(|site| site.script == script) {
        let Some(&video) = site.videos.iter().find(|&&video| is_there(video)) else { continue };
        match places.waited(site) {
            Some(found) => add(found),
            // Most of its videos are in a scene too, whose lines are worth more.
            None if site.menus == Menus::Shown => continue,
            None => return Err(video),
        }
        played.extend(site.videos.iter().copied().filter(|&video| is_there(video)));
    }
    for site in WATCHED.iter().filter(|site| site.script == script) {
        if let Some(&video) = site.videos.iter().find(|&&video| is_there(video)) {
            add(places.watched(site).ok_or(video)?);
            played.extend(site.videos.iter().copied().filter(|&video| is_there(video)));
        }
    }
    if script == PHONE_SCENE && is_there(PHONE) {
        add(places.phone().ok_or(PHONE)?);
        played.push(PHONE);
    }
    for video in BEHIND.into_iter().filter(|&video| is_there(video)) {
        let found = places.behind(video);
        played.extend((!found.is_empty()).then_some(video));
        add(found);
    }
    if script == START && !videos.is_empty() {
        // Someone can leave a scene during its video, or come back to it.
        add(places.stops());
        add(places.loaded());
    }
    Ok((changes.into_values().collect(), played))
}

struct Places<'c> {
    code: &'c [u8],
    follower: Follower,
}

impl Places<'_> {
    fn all(&self, range: Range<usize>, bytes: &[u8]) -> Vec<usize> {
        let end = range.end.min(self.code.len());
        let start = range.start.min(end);
        let found = self.code[start..end].windows(bytes.len()).enumerate();
        found.filter(|(_, there)| *there == bytes).map(|(at, _)| start + at).collect()
    }

    fn only(&self, range: Range<usize>, bytes: &[u8]) -> Option<usize> {
        match self.all(range, bytes)[..] {
            [at] => Some(at),
            _ => None,
        }
    }

    /// The first ones after a place, which are not far.
    fn next(&self, start: usize, bytes: &[u8], count: usize) -> Option<Vec<usize>> {
        const NEAR: usize = 600;
        let mut found = self.all(start..start + NEAR, bytes);
        found.truncate(count);
        (found.len() == count).then_some(found)
    }

    /// Plays a video above everything, if it has lines. `video` is an expression.
    fn play(&self, block: &mut Block, video: &[u8], menus: Menus) {
        let rank = if menus == Menus::Shown { GALLERY_RANK } else { TOP };
        block.set_to(VIDEO, video).set(RANK, rank).call_far(MEMORY, self.follower.prepare);
        block.jump_if(&is(ACTIVE, 0), "official");
        match menus {
            Menus::Forbidden => {}
            Menus::Allowed => MENUS.iter().for_each(|&flag| _ = block.flag(flag, true)),
            Menus::Shown => {
                block.flag(TITLE, false).flag(MENU_SHOWS, false);
                MENU.iter().for_each(|&(name, _)| _ = block.set(name, 0));
            }
        }
        SCREEN.iter().for_each(|&flag| _ = block.flag(flag, true));
        block.set(VIDEO_RANK, rank).set(VIDEO_OPACITY, 256);
        block.raw(&[0x01, 0x22, 0x05, 0x00]).raw(video).raw(&constant(0)).call_far(MEMORY, self.follower.start);
    }

    fn waited(&self, site: &Waited) -> Option<Vec<Change>> {
        /// What the gallery does before a video. Another part of the script has the same video, but nothing goes there.
        const GALLERY_STARTS: [u8; 3] = [0x10, 0x3F, 0x0A];
        let before: &[u8] = if site.menus == Menus::Shown { &GALLERY_STARTS } else { &[] };
        let official = [&[0x01, 0x22, 0x01, 0x00], site.video, &constant(1)].concat();
        let start = self.only(0..self.code.len(), &[before, &official].concat())? + before.len();
        let end = start + official.len();
        let wait = self.next(end, &WAIT, 1)?[0];
        let mut first = Block::default();
        self.play(&mut first, site.video, site.menus);
        first.leave().label("official").raw(&official).leave();

        let mut second = Block::default();
        second.jump_if(&is(ACTIVE, 0), "official").flag(CLICKED, false);
        second.label("playing").wait(1).jump_if_click("clicked").call_far(MEMORY, self.follower.step);
        second.jump_if(&goes_on(), "playing").jump("over");
        second.label("clicked").flag(CLICKED, true);
        second.label("over").raw(&STOP).call_far(MEMORY, self.follower.clean).flag(SCREEN[1], false);
        match site.menus {
            Menus::Forbidden => {}
            Menus::Allowed => MENUS.iter().for_each(|&flag| _ = second.flag(flag, false)),
            Menus::Shown => {
                MENU.iter().for_each(|&(name, value)| _ = second.set(name, value));
                // The menu must not see the click that ended the video.
                second.flag(TITLE, true).flag(MENU_SHOWS, true).wait(1);
            }
        }
        second.leave().label("official").raw(&WAIT).leave();
        Some(vec![(start..end, first), (wait..wait + WAIT.len(), second)])
    }

    fn watched(&self, site: &Watched) -> Option<Vec<Change>> {
        let official = [&[0x01, 0x22, 0x01, 0x00], site.video, &constant(0)].concat();
        let start = self.only(0..self.code.len(), &official)?;
        let end = start + official.len();
        let mut block = Block::default();
        self.play(&mut block, site.video, site.menus);
        if site.videos == CREDITS {
            VEILS.iter().for_each(|&(name, rank)| _ = block.set(name, rank));
        }
        block.run(MEMORY, Goal::Script(self.follower.thread)).leave();
        block.label("official").raw(&official).leave();
        let mut changes = vec![(start..end, block)];

        let stops = self.next(end, &STOP, site.stops)?;
        let draws = self.all(end..*stops.last()?, &DRAW);
        let ask = self.only(end..*stops.last()?, &ASK)?;
        if draws.len() != site.draws {
            return None;
        }
        for draw in draws {
            let mut block = Block::default();
            block.jump_if(&is(ACTIVE, 1), "end").raw(&DRAW).leave();
            changes.push((draw..draw + DRAW.len(), block));
        }
        let label = Goal::Script(u16::from_le_bytes(*self.code.get(ask + ASK.len()..)?.first_chunk()?));
        let mut block = Block::default();
        block.jump_if(&is(ACTIVE, 0), "official").jump_if(&goes_on(), label.clone()).leave();
        block.label("official").raw(&ASK).goal(label).leave();
        changes.push((ask..ask + ASK.len() + 2, block));
        for stop in stops {
            let mut block = Block::default();
            if site.menus == Menus::Allowed && site.videos != CREDITS {
                block.jump_if(&is(ACTIVE, 0), "official");
                MENUS.iter().for_each(|&flag| _ = block.flag(flag, false));
                block.label("official");
            }
            block.raw(&STOP).call_far(MEMORY, self.follower.clean).leave();
            changes.push((stop..stop + STOP.len(), block));
        }
        Some(changes)
    }

    /// The scene already shows this one above it. It starts in one of two ways, then waits.
    fn phone(&self) -> Option<Vec<Change>> {
        const RANK_THERE: i32 = 34;
        let video = constant(PHONE as i32);
        let whole = [&[0x01, 0x22, 0x04, 0x00], &video[..], &constant(0)].concat();
        let in_two = [&[0x01, 0x24], &video[..], &[0x01, 0x26, 0x04, 0x00], &constant(1)].concat();
        let mut changes = Vec::new();
        for official in [whole, in_two] {
            let start = self.only(0..self.code.len(), &official)?;
            let end = start + official.len();
            let wait = self.next(end, &WAIT, 1)?[0];
            let mut first = Block::default();
            first.set(VIDEO, PHONE as i32).set(RANK, RANK_THERE).call_far(MEMORY, self.follower.prepare);
            first.raw(&official).leave();
            let mut second = Block::default();
            second.call_far(MEMORY, self.follower.start);
            second.label("playing").wait(1).call_far(MEMORY, self.follower.step).jump_if(&goes_on(), "playing");
            second.raw(&WAIT).call_far(MEMORY, self.follower.clean).leave();
            changes.extend([(start..end, first), (wait..wait + WAIT.len(), second)]);
        }
        Some(changes)
    }

    /// The scene goes on during the video, until it stops it.
    fn behind(&self, video: usize) -> Vec<Change> {
        let expression = constant(video as i32);
        let everywhere = 0..self.code.len();
        let whole = WAYS.map(|[mode, plane]| [&[0x01, 0x22, mode, plane], &expression[..], &constant(0)].concat());
        let in_two = WAYS
            .map(|[mode, plane]| [&[0x01, 0x24], &expression[..], &[0x01, 0x26, mode, plane], &constant(0)].concat());
        let mut changes = Vec::new();
        for official in whole.into_iter().chain(in_two) {
            for start in self.all(everywhere.clone(), &official) {
                let end = start + official.len();
                let mut block = Block::default();
                block.set(VIDEO, video as i32);
                match (official[1] == 0x24).then(|| self.rank(end..end + 20)).flatten() {
                    Some(rank) => _ = block.set(RANK, rank),
                    None => self.stay_below(&mut block, VIDEO_RANK),
                }
                self.follow(&mut block, &official);
                changes.push((start..end, block));
            }
        }
        if !changes.is_empty() {
            changes.extend(self.stops());
        }
        changes
    }

    /// The lines get the priority of the video, which leaves them some room.
    fn stay_below(&self, block: &mut Block, name: i32) {
        block.jump_if(&is_less(name, HIGHEST + 1), "low").set(name, HIGHEST).label("low").copy(RANK, name);
    }

    /// Starts a video, with its lines if it has some, and lets the script go on.
    fn follow(&self, block: &mut Block, official: &[u8]) {
        block.call_far(MEMORY, self.follower.choose).jump_if(&is(ACTIVE, 0), "official");
        block.raw(official).call_far(MEMORY, self.follower.start);
        block.run(MEMORY, Goal::Script(self.follower.thread)).leave();
        block.label("official").raw(official).leave();
    }

    /// Wherever the script stops a video, its lines leave.
    fn stops(&self) -> Vec<Change> {
        let stop = |start: usize| {
            let mut block = Block::default();
            block.raw(&STOP).call_far(MEMORY, self.follower.clean).leave();
            (start..start + STOP.len(), block)
        };
        self.all(0..self.code.len(), &STOP).into_iter().map(stop).collect()
    }

    /// The game starts the video of a scene again when it loads a save, in one of two ways. The save also has the plates
    /// that showed: they leave the screen.
    fn loaded(&self) -> Vec<Change> {
        let [second, first, mode, plane] = SAVED.map(variable);
        let in_two = [&[0x01, 0x26, 0x63], &mode[..], &plane, &SAVED_CHOICE].concat();
        let whole = [&[0x01, 0x22, 0x63], &mode[..], &plane, &first, &SAVED_CHOICE].concat();
        let ways = [(in_two, second, OTHER_RANK), (whole, first, VIDEO_RANK)];
        let change = |(official, video, rank): (Vec<u8>, Vec<u8>, i32)| {
            let start = self.only(0..self.code.len(), &official)?;
            let mut block = Block::default();
            block.set_to(VIDEO, &video).copy(RANK, rank);
            self.follow(&mut block, &official);
            Some((start..start + official.len(), block))
        };
        ways.into_iter().filter_map(change).collect()
    }

    /// The priority that a script gives in some bytes to a video that starts in two steps.
    fn rank(&self, range: Range<usize>) -> Option<i32> {
        let given = variable(OTHER_RANK);
        let start = [&[0xFE], &given[..given.len() - 1], &[0x14, 0x00]].concat();
        let at = *self.all(range, &start).last()?;
        Some(operand(&self.code[at + start.len()..])?.0)
    }
}
