//! The words drawn in the pictures of the game, listed in `captions.toml`, and their translations.
//!
//! The other versions of the game have a few pictures of their own, with the same words in the same places: `captions/`
//! has a file for each version, that only tells what changes.

use std::collections::BTreeMap;
use std::io::{self, Read, Seek};
use std::sync::{LazyLock, OnceLock};

use ab_glyph::{Font, FontArc};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::drawing::Fonts;
use crate::edition::Edition;
use crate::error::Result as Tried;
use crate::format::{SIDE, Source};
use crate::game::Game;
use crate::image::{Area, Image};
use crate::install::official;
use crate::mpk::Archive;
use crate::patch::PICTURES;
use crate::pictures::fingerprint_of;
use crate::report::ProblemKind;
use crate::retouch::{self, Align, Look, Place};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    #[serde(rename = "look")]
    looks: BTreeMap<String, Look>,
    #[serde(rename = "picture")]
    pub pictures: Vec<Picture>,
}

/// A picture with words.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    /// Its archive and its name: `system/CONFIG`.
    pub name: String,
    /// Fingerprint of the picture that the words were measured on, and its width and height.
    sha256: String,
    pub size: (usize, usize),
    /// Where the player sees it.
    #[serde(rename = "where")]
    pub screen: String,
    pub words: Vec<Words>,
    /// The version of the game that has it. The others share theirs with the English one.
    #[serde(skip)]
    edition: Edition,
}

/// Words that are together in a picture.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    pub text: String,
    look: String,
    pub at: Area,
    pub room: Area,
    #[serde(default)]
    align: Align,
    /// The box of the official words, when they are not capitals.
    ink: Option<Area>,
    /// Whether the picture does not have them. The translated ones are only added.
    #[serde(skip)]
    are_new: bool,
    /// Where the English words are, when they are others.
    #[serde(skip)]
    english: Option<Area>,
}

/// The pictures of another version of the game.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Others {
    #[serde(default, rename = "picture")]
    pictures: Vec<Other>,
}

/// A picture of another version of the game.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Other {
    name: String,
    sha256: String,
    /// In the order of those of the English picture.
    words: Vec<OtherWords>,
    /// Those that the English picture does not have.
    #[serde(default)]
    more: Vec<Words>,
}

/// Words that take the place of English ones. Those that are the same have nothing.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct OtherWords {
    text: Option<String>,
    /// Without it, the picture does not have what the English one adds to it.
    ink: Option<Area>,
    /// Where the capitals of translated words would be, when it is not on the same line as in the English picture.
    at: Option<Area>,
    room: Option<Area>,
}

impl Other {
    /// The picture, with what the English one says of it.
    fn like(self, english: &Picture, edition: Edition) -> Picture {
        assert_eq!(self.words.len(), english.words.len(), "{} has the same words", self.name);
        let words = english.words.iter().zip(self.words).map(|(english, own)| own.like(english));
        let words = words.chain(self.more).collect();
        let (size, screen) = (english.size, english.screen.clone());
        Picture { name: self.name, sha256: self.sha256, size, screen, words, edition }
    }
}

impl OtherWords {
    fn like(self, english: &Words) -> Words {
        let mut words = english.clone();
        let Some(text) = self.text else { return words };
        words.text = text;
        words.english = Some(english.at);
        words.are_new = self.ink.is_none();
        words.ink = self.ink;
        if let Some(ink) = self.ink {
            // Translated words are as high as in the English picture.
            words.at = self.at.unwrap_or(Area(ink.0, english.at.1, ink.2, english.at.3));
            words.room = self.room.unwrap_or(words.room).with(ink);
        }
        words
    }
}

/// A part of a picture that changes with its translated words. Whatever is erased and written for them is in it.
#[derive(Debug, PartialEq, Eq)]
pub struct Edit<'a> {
    pub area: Area,
    /// The number of the words in the picture, and their translation.
    pub words: Vec<(usize, &'a str)>,
}

/// Some words of the table: the number of the picture, then their own.
pub type Id = (usize, usize);

/// The pictures of the table that a game has.
#[derive(Debug, Default)]
pub struct Pictures {
    game: Option<Game>,
    edition: Edition,
    /// Whether each one is the picture that its words were measured on. It takes a while to tell, so nobody looks
    /// before it matters.
    known: BTreeMap<usize, OnceLock<bool>>,
}

impl Pictures {
    /// Without its archives, the game has other problems than the words of its pictures.
    pub fn of(game: &Game, edition: Edition) -> Self {
        let (mut archives, mut known) = (BTreeMap::new(), BTreeMap::new());
        let is_its_own = |(number, picture): &(usize, &Picture)| numbered(&picture.name, edition).unwrap().0 == *number;
        for (number, picture) in TABLE.pictures.iter().enumerate().filter(is_its_own) {
            let open = |name: &&str| official(game, name).and_then(|path| Archive::open(&path));
            let archive = archives.entry(picture.archive()).or_insert_with_key(open);
            if archive.as_ref().is_ok_and(|archive| picture.find_in(archive).is_some()) {
                known.insert(number, OnceLock::new());
            }
        }
        Self { game: Some(game.clone()), edition, known }
    }

    /// A picture of the table, from its name, and its number there.
    pub fn numbered(&self, name: &str) -> Option<(usize, &'static Picture)> {
        numbered(name, self.edition)
    }

    pub fn numbers(&self) -> impl Iterator<Item = usize> {
        self.known.keys().copied()
    }

    /// Whether the game has the picture that the words of the table were measured on.
    pub fn is_known(&self, picture: usize) -> Tried<bool> {
        let (Some(game), Some(known)) = (&self.game, self.known.get(&picture)) else { return Ok(false) };
        if let Some(&is_known) = known.get() {
            return Ok(is_known);
        }
        let picture = &TABLE.pictures[picture];
        let mut archive = Archive::open(&official(game, picture.archive())?)?;
        let is_known = match picture.find_in(&archive) {
            Some(entry) => picture.is(&mut archive, entry)?,
            None => false,
        };
        Ok(*known.get_or_init(|| is_known))
    }

    /// Whether someone already looked and found another picture.
    pub fn is_other(&self, picture: usize) -> bool {
        self.known.get(&picture).is_none_or(|known| known.get() == Some(&false))
    }
}

pub static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let read = |text: &str| toml::from_str::<Table>(text).expect("the table of the captions is valid");
    let mut table = read(include_str!("captions.toml"));
    for (edition, text) in [
        (Edition::Japanese, include_str!("captions/japanese.toml")),
        (Edition::SimplifiedChinese, include_str!("captions/simplified-chinese.toml")),
        (Edition::TraditionalChinese, include_str!("captions/traditional-chinese.toml")),
    ] {
        let others: Others = toml::from_str(text).expect("the tables of the captions are valid");
        let find = |name: &str| table.pictures.iter().find(|picture| picture.name == name).expect("it is known");
        let own = others.pictures.into_iter().map(|other| (find(&other.name), other));
        let own: Vec<_> = own.map(|(english, other)| other.like(english, edition)).collect();
        table.pictures.extend(own);
    }
    #[cfg(any(test, feature = "testing"))]
    let table = {
        let (mut table, sign) = (table, read(&crate::testing::sign().1));
        table.looks.extend(sign.looks);
        table.pictures.extend(sign.pictures);
        table
    };
    table
});

impl Picture {
    /// The archive that holds it.
    pub fn archive(&self) -> &'static str {
        let folder = self.name.split('/').next().unwrap_or_default();
        PICTURES.into_iter().find(|&name| name == folder).unwrap_or_default()
    }

    pub fn find_in(&self, archive: &Archive) -> Option<usize> {
        find(archive, self.name.rsplit('/').next().unwrap_or_default())
    }

    /// Whether an entry of the game is the picture that the words were measured on.
    pub fn is(&self, archive: &mut Archive, entry: usize) -> Tried<bool> {
        Ok(fingerprint_of(archive, entry)? == self.sha256)
    }

    /// What to change in a part of the picture. The words that are only partly there keep their official text.
    pub fn edits<'a>(&self, part: Area, translations: &'a BTreeMap<usize, String>) -> Vec<Edit<'a>> {
        // They have whole blocks of the textures, which are never shared with another edit.
        let down = |side: i32| side.div_euclid(SIDE as i32) * SIDE as i32;
        let mut edits: Vec<Edit> = Vec::new();
        for (number, words) in self.words.iter().enumerate() {
            let Area(left, top, right, bottom) = words.room.grown(words.look().reach());
            let area = Area(down(left), down(top), down(right - 1), down(bottom - 1));
            let area = Area(area.0, area.1, area.2 + SIDE as i32, area.3 + SIDE as i32);
            let text = translations.get(&number).filter(|_| part.holds(words.room));
            let mut edit = Edit { area, words: text.map(|text| (number, text.as_str())).into_iter().collect() };
            // Words that are close to each other go together, translated or not: the edits always have the same area.
            while let Some(at) = edits.iter().position(|other| !other.area.shared(edit.area).is_empty()) {
                let other = edits.swap_remove(at);
                edit.area = edit.area.with(other.area);
                edit.words.extend(other.words);
            }
            edits.push(edit);
        }
        edits.retain(|edit| !edit.words.is_empty());
        edits.iter_mut().for_each(|edit| edit.words.sort_unstable());
        edits
    }

    /// Makes the parts of the official picture that change, and says where they go.
    pub fn make<R: Read + Seek>(
        &self,
        official: &mut Source<R>,
        edits: &[Edit],
        fonts: &Fonts,
    ) -> Result<Vec<(Area, Image)>, String> {
        let areas: Vec<_> = edits.iter().map(|edit| edit.area.shared(official.area())).collect();
        if areas.iter().any(|area| area.is_empty()) {
            return Err("unexpected size".into());
        }
        let mut parts = official.parts(&areas)?;
        for ((part, area), edit) in parts.iter_mut().zip(&areas).zip(edits) {
            let corner = (area.0, area.1);
            let words = || edit.words.iter().map(|&(number, text)| (&self.words[number], text));
            for (words, _) in words() {
                retouch::erase(part, corner, &words.place(), words.look());
            }
            for (words, text) in words() {
                retouch::write(part, corner, &words.place(), words.look(), text, &font_for(words, text, fonts));
            }
        }
        Ok(areas.into_iter().zip(parts).collect())
    }
}

impl Words {
    /// Whether they are in a part of the picture, wherever the version of the game puts them there.
    pub fn is_in(&self, part: Area) -> bool {
        part.holds(self.english.unwrap_or(self.at))
    }

    fn look(&self) -> &'static Look {
        &TABLE.looks[&self.look]
    }

    fn place(&self) -> Place {
        let ink = (!self.are_new).then(|| self.ink.unwrap_or(self.at));
        Place { at: self.at, ink, room: self.room, align: self.align }
    }
}

/// A picture of a version of the game, from its name, and its number in the table.
pub fn numbered(name: &str, edition: Edition) -> Option<(usize, &'static Picture)> {
    let find = |edition: Edition| {
        TABLE.pictures.iter().enumerate().find(|(_, picture)| picture.name == name && picture.edition == edition)
    };
    find(edition).or_else(|| find(Edition::English))
}

/// Finds a picture of an archive, from its name without extension.
pub fn find(archive: &Archive, stem: &str) -> Option<usize> {
    ["DDS", "PNG"].iter().find_map(|extension| archive.find(&format!("{stem}.{extension}")))
}

/// What tells a picture or an archive from another version of it.
pub fn fingerprint(mut content: impl Read) -> io::Result<String> {
    let (mut hasher, mut buffer) = (Sha256::new(), vec![0; 1 << 16]);
    loop {
        match content.read(&mut buffer)? {
            0 => return Ok(written(hasher)),
            length => hasher.update(&buffer[..length]),
        }
    }
}

fn written(hasher: Sha256) -> String {
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The fingerprint of many small things, one after the other.
#[derive(Default)]
pub struct Seal(Sha256);

impl Seal {
    /// The same letters cut elsewhere are something else.
    pub fn add<const PARTS: usize>(&mut self, parts: [&str; PARTS]) {
        for part in parts {
            self.0.update((part.len() as u64).to_le_bytes());
            self.0.update(part);
        }
    }

    pub fn close(self) -> String {
        written(self.0)
    }
}

/// Translated words as they are written: on one line, with accented letters in one piece.
pub fn tidy(translation: &str) -> String {
    translation.split_whitespace().collect::<Vec<_>>().join(" ").nfc().collect()
}

/// The font of some words, or one of the translation when it lacks one of their letters.
fn font_for(words: &Words, text: &str, fonts: &Fonts) -> FontArc {
    let font = words.look().face.font();
    let has_them = |font: &FontArc| lacks(font, text).is_none();
    if has_them(&font) { font } else { fonts.for_words(has_them).cloned().unwrap_or(font) }
}

fn lacks(font: &FontArc, text: &str) -> Option<char> {
    text.chars().find(|&c| !c.is_whitespace() && font.glyph_id(c).0 == 0)
}

/// Says what is wrong with some translated words.
pub fn check((picture, words): Id, text: &str, fonts: &Fonts) -> Option<ProblemKind> {
    /// Letters smaller than this compared with the official ones are too hard to read.
    const SMALLEST: f32 = 0.7;
    let words = &TABLE.pictures[picture].words[words];
    let font = font_for(words, text, fonts);
    if lacks(&font, text).is_some() {
        // A letter that no font has comes first: it is the one to look for.
        let usual = words.look().face.font();
        let is_missing = |c: &char| lacks(&usual, c.encode_utf8(&mut [0; 4])).is_some() && !fonts.have(*c);
        return Some(text.chars().find(is_missing).map_or(ProblemKind::NoFontForWords, ProblemKind::MissingCharacter));
    }
    let height = retouch::height(&words.place(), words.look(), text, &font);
    (height < SMALLEST).then(|| ProblemKind::WordsTooLong((SMALLEST / height * 100.0) as u32 - 100))
}

/// Where some translated words go in their picture.
pub fn area((picture, words): Id, text: &str, fonts: &Fonts) -> Area {
    let words = &TABLE.pictures[picture].words[words];
    retouch::area(&words.place(), words.look(), text, &font_for(words, text, fonts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_in_their_room() {
        for picture in &TABLE.pictures {
            assert!(PICTURES.contains(&picture.archive()), "{}", picture.name);
            for words in &picture.words {
                let name = format!("{} in {}", words.text, picture.name);
                assert!(TABLE.looks.contains_key(&words.look), "{name}");
                assert!(words.at.width() > 5 && words.at.height() > 5, "{name}");
                assert_eq!(words.at.shared(words.room), words.at, "{name}");
                assert_eq!(tidy(&words.text), words.text, "{name}");
            }
        }
    }

    #[test]
    fn each_version_has_its_pictures() {
        for edition in Edition::ALL.into_iter().filter(|edition| !edition.is_english()) {
            let (number, own) = numbered("system/CONFIG", edition).unwrap();
            let (english, theirs) = numbered("system/CONFIG", Edition::English).unwrap();
            assert!(number != english && own.edition == edition && own.words.len() == theirs.words.len());
            assert_ne!(own.words[0].text, theirs.words[0].text);
            // They have most pictures in common.
            assert_eq!(numbered("system/TITLE_CHIP", edition).unwrap().1.edition, Edition::English);
        }
        // The Japanese pictures have nothing to erase where the others explain a title.
        let titles = numbered("system/CLEARLIST", Edition::Japanese).unwrap().1;
        assert_eq!(titles.words[1].place().ink, None);
        assert_eq!(titles.words[1].at, numbered("system/CLEARLIST", Edition::English).unwrap().1.words[1].at);
        // The parts of a picture are cut where the English words are.
        let choice = &numbered("system/CONFIG", Edition::Japanese).unwrap().1.words[62];
        assert!(choice.text == "する" && choice.is_in(Area(1922, 156, 1978, 190)), "{}", choice.text);
    }

    #[test]
    fn the_changes_of_a_picture_are_apart() {
        for picture in &TABLE.pictures {
            let translations = (0..picture.words.len()).map(|number| (number, "WORD".to_owned())).collect();
            let whole = Area(0, 0, 8192, 8192);
            let edits = picture.edits(whole, &translations);
            assert_eq!(edits.iter().map(|edit| edit.words.len()).sum::<usize>(), picture.words.len());
            for (number, edit) in edits.iter().enumerate() {
                let sides: [i32; 4] = edit.area.into();
                assert!(sides.iter().all(|side| side % SIDE as i32 == 0), "{}: {:?}", picture.name, edit.area);
                assert!(edit.words.iter().all(|&(words, _)| edit.area.holds(picture.words[words].room)));
                assert!(edits[..number].iter().all(|other| other.area.shared(edit.area).is_empty()));
            }
            // One translated word changes the same part, whether the others are translated or not.
            let (number, room) = (0, picture.words[0].room);
            let alone = [(number, "WORD".to_owned())].into();
            let [edit] = &picture.edits(whole, &alone)[..] else { panic!("{}", picture.name) };
            assert_eq!(edit.words, [(number, "WORD")]);
            assert!(edits.iter().any(|other| other.area == edit.area));
            // Nothing changes where a part of the room is not shown.
            assert_eq!(picture.edits(Area(room.0 + 1, 0, 8192, 8192), &alone), []);
        }
    }

    #[test]
    fn says_what_is_wrong_with_some_words() {
        let picture = TABLE.pictures.iter().position(|picture| picture.name == "system/SIGN").unwrap();
        let check = |text| check((picture, 0), text, &Fonts::default());
        assert_eq!(check("OUVERT"), None);
        assert_eq!(check("漢字"), Some(ProblemKind::MissingCharacter('漢')));
        assert!(matches!(check(&"OUVERT ".repeat(6)), Some(ProblemKind::WordsTooLong(percent)) if percent > 0));
        assert_eq!(tidy(" De\u{301}ja\n vu "), "Déja vu");
    }

    /// All the letters of some words come from the same font. A letter that is in another one is not missing.
    #[test]
    fn says_when_no_font_has_all_the_letters() {
        const SERIF: &[u8] = include_bytes!("../assets/fonts/serif.ttf");
        const RED_HAT: &[u8] = include_bytes!("../../app/assets/fonts/RedHatText-Regular.otf");
        let picture = TABLE.pictures.iter().position(|picture| picture.name == "system/SIGN").unwrap();
        let mut fonts = Fonts::default();
        assert!([SERIF, RED_HAT].iter().all(|font| fonts.add("font", font.to_vec())));
        // The first font has the Greek letter, and the second one has the other.
        assert_eq!(check((picture, 0), "ʻA", &fonts), None);
        assert_eq!(check((picture, 0), "λʻ", &fonts), Some(ProblemKind::NoFontForWords));
        assert_eq!(check((picture, 0), "λʻ漢", &fonts), Some(ProblemKind::MissingCharacter('漢')));
    }
}
