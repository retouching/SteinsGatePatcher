//! What the game shows outside of its scenes, put together again from its pictures and its texts.
//!
//! The code that lays the menus out is in `Game.exe`. Their pictures tell most of the places: the empty boxes, the
//! lists, the size of the buttons. The others are where they are likely to be.

mod boards;
mod glossary;
mod phone;
mod system;

use crate::catalog::{BOARDS, MAILS, MESSAGES, SYSTEM, Section, TIPS};
use crate::edition::Edition;
use crate::image::Area;
use crate::retouch::Align;
use crate::screen::{HEIGHT, PIXELS, WIDTH};

pub use self::boards::page;
pub use self::glossary::word;
pub use self::phone::{MAIL, mail};

/// What a menu is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Title,
    /// The one that opens during a scene, and what appears over a scene.
    Game,
    Options,
    Saves,
    Endings,
    Album,
    Movies,
    Music,
    Log,
    Messages,
    /// What the end of a route gives.
    Route,
    Help,
    Mails,
    /// The first menu of the phone.
    Phone,
    Mailbox,
    Settings,
    Ringtones,
    Wallpapers,
    Contacts,
    Calls,
    /// The words of the glossary, one by one.
    Words,
    /// The screen of the glossary without any word, and the messages about it.
    Glossary,
    /// A page of the message boards, from 1.
    Page(usize),
    /// The three pages of the launcher.
    LauncherHome,
    LauncherScreen,
    LauncherController,
    /// The texts that no screen shows.
    Others,
}

/// The screens of a menu.
#[derive(Debug)]
pub struct Group {
    pub kind: MenuKind,
    pub section: Section,
    pub screens: Vec<Layout>,
}

/// A screen. All its places are in pixels.
#[derive(Debug)]
pub struct Layout {
    pub size: (usize, usize),
    /// A text of the story whose scene shows behind: its script and its number.
    pub scene: Option<(&'static str, usize)>,
    /// From the back to the front.
    pub show: Vec<Item>,
    /// Where texts can be read. Something covers them elsewhere.
    pub window: Area,
}

#[derive(Debug, Clone)]
pub enum Item {
    /// A part of a picture, and where its top left corner goes.
    Piece {
        of: &'static str,
        from: Area,
        to: (i32, i32),
    },
    Fill([u8; 4], Area),
    /// Some texts, one after the other. `to` is where they start, end or have their middle, as the look says, then
    /// the middle of the capitals of their first line. `room` is the width of the lines, in 1/32 of the font size.
    Text {
        runs: Vec<Run>,
        look: Look,
        to: (i32, i32),
        room: u32,
    },
}

#[derive(Debug, Clone)]
pub enum Run {
    /// Nobody translates it, such as a number.
    Plain(String),
    /// A string of a script.
    String { script: &'static str, index: usize },
    /// The same, only there as an example: it has a screen of its own.
    Example { script: &'static str, index: usize },
}

/// How some letters look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// 1 for the letters of the dialogues.
    pub size: f32,
    pub color: [u8; 3],
    pub align: Align,
    /// From one line to the next, in pixels.
    pub line: i32,
}

/// The picture of the menu of the scenes, and of the keys that work in each menu.
const CHIPS: &str = "system/DATA01";
/// Scenes to show behind a menu.
const TALK: (&str, usize) = ("SG04_01", 20);
const LAB: (&str, usize) = ("SG02_05", 30);

const WHOLE: Area = Area(0, 0, WIDTH as i32, HEIGHT as i32);
const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [24, 24, 28];
const BLUE: [u8; 3] = [170, 210, 255];
const ORANGE: [u8; 3] = [255, 184, 92];

const MESSAGE: Look = Look::new(0.8, WHITE).centred();
const ANSWER: Look = Look::new(0.8, ORANGE).centred();

/// The menus, in the order that the player meets them. The mails, the words of the glossary and the pages of the
/// message boards are made one by one, from the lists of the game.
pub fn groups(edition: Edition) -> Vec<Group> {
    [system::groups(edition), phone::groups(edition), glossary::groups(edition)].into_iter().flatten().collect()
}

impl Layout {
    fn new(show: Vec<Item>) -> Self {
        Self { size: (WIDTH, HEIGHT), scene: None, show, window: WHOLE }
    }

    fn over(self, scene: (&'static str, usize)) -> Self {
        Self { scene: Some(scene), ..self }
    }

    fn sized(self, width: i32, height: i32) -> Self {
        Self { size: (width as usize, height as usize), window: Area(0, 0, width, height), ..self }
    }
}

impl Look {
    const fn new(size: f32, color: [u8; 3]) -> Self {
        Self { size, color, align: Align::Left, line: 0 }
    }

    const fn centred(self) -> Self {
        Self { align: Align::Center, ..self }
    }

    const fn right(self) -> Self {
        Self { align: Align::Right, ..self }
    }

    const fn lines(self, line: i32) -> Self {
        Self { line, ..self }
    }

    /// A width in pixels, in 1/32 of the font size.
    pub fn room(self, width: u32) -> u32 {
        (width as f32 / PIXELS / self.size) as u32
    }
}

fn piece(of: &'static str, from: Area, to: (i32, i32)) -> Item {
    Item::Piece { of, from, to }
}

/// The bar of the keys that work in a menu. Some are wider in the Japanese version, by a number of pixels.
fn keys(edition: Edition, of: &'static str, from: Area, to: (i32, i32), wider: i32) -> Item {
    let wider = if edition == Edition::Japanese { wider } else { 0 };
    piece(of, Area(from.0, from.1, from.2 + wider, from.3), (to.0 - wider, to.1))
}

/// The part of a picture that fills the screen.
fn background(of: &'static str) -> Item {
    piece(of, WHOLE, (0, 0))
}

fn text(runs: impl IntoIterator<Item = Run>, look: Look, to: (i32, i32)) -> Item {
    Item::Text { runs: runs.into_iter().collect(), look, to, room: u32::MAX }
}

/// A text broken into lines, whose width is in pixels.
fn paragraph(run: Run, look: Look, to: (i32, i32), width: u32) -> Item {
    Item::Text { runs: vec![run], look, to, room: look.room(width) }
}

/// How many words the glossary has.
fn words_of_the_glossary(edition: Edition) -> Run {
    plain(if edition.is_english() { "189" } else { "224" })
}

fn plain(text: impl Into<String>) -> Run {
    Run::Plain(text.into())
}

fn string(script: &'static str, index: usize) -> Run {
    Run::String { script, index }
}

/// A message of the system over a scene: its lines and the answers of the player, by number in a script.
fn message(script: &'static str, lines: &[usize], answers: &[usize], veil: u8) -> Layout {
    /// Height of the lines, and room for each answer.
    const LINE: i32 = 60;
    const ROOM: i32 = 420;
    let count = lines.len() as i32 + if answers.is_empty() { 0 } else { 2 };
    let (centre, middle) = (WHOLE.2 / 2, WHOLE.3 / 2);
    let line = |number: i32| middle + (2 * number - count + 1) * LINE / 2;
    let mut show = vec![Item::Fill([0, 0, 0, veil], WHOLE)];
    show.extend(
        (0..).zip(lines).map(|(number, &index)| text([string(script, index)], MESSAGE, (centre, line(number)))),
    );
    show.extend((0..).zip(answers).map(|(number, &index)| {
        let left = centre + (2 * number + 1 - answers.len() as i32) * ROOM / 2;
        text([string(script, index)], ANSWER, (left, line(count - 1)))
    }));
    Layout::new(show).over(LAB)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::captions;

    #[test]
    fn the_menus_only_name_what_exists() {
        for group in Edition::ALL.into_iter().flat_map(groups) {
            assert!(!group.screens.is_empty());
            for layout in &group.screens {
                let screen = Area(0, 0, layout.size.0 as i32, layout.size.1 as i32);
                for item in &layout.show {
                    let Item::Piece { of, from, to } = item else { continue };
                    let is_known = captions::numbered(of, Edition::English).is_some();
                    assert!(is_known || of.starts_with("system/"), "{:?}: {of}", group.kind);
                    assert!(from.0 < from.2 && from.1 < from.3, "{:?}: {from:?}", group.kind);
                    let place = Area(to.0, to.1, to.0 + from.width() as i32, to.1 + from.height() as i32);
                    assert!(place.shared(screen).width() > 0, "{:?}: {of} is outside of the screen", group.kind);
                }
            }
        }
    }
}
