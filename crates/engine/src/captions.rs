//! The words drawn in the pictures of the game, listed in `captions.toml`, and their translations.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use ab_glyph::{Font, FontArc};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::drawing::FontFile;
use crate::image::Image;
use crate::mpk::Archive;
use crate::patch::PICTURES;
use crate::report::ProblemKind;
use crate::retouch::{self, Align, Area, Look, Place};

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
    /// Fingerprint of the picture that the words were measured on.
    sha256: String,
    /// Where the player sees it.
    #[serde(rename = "where")]
    pub screen: String,
    pub words: Vec<Words>,
}

/// Words that are together in a picture.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    pub text: String,
    look: String,
    pub at: Area,
    pub room: Area,
    #[serde(default)]
    align: Align,
}

/// Some words of the table: the number of the picture, then their own.
pub type Id = (usize, usize);

pub static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let read = |text: &str| toml::from_str::<Table>(text).expect("the table of the captions is valid");
    let table = read(include_str!("captions.toml"));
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

    /// Whether the picture of the game is the one that the words were measured on.
    pub fn is(&self, official: &[u8]) -> bool {
        self.sha256 == fingerprint(official)
    }

    /// Puts words in the place of the official ones, in the official picture.
    pub fn write(&self, picture: &mut Image, translations: &BTreeMap<usize, String>, font: Option<&FontFile>) {
        let whole = Area(0, 0, picture.width as i32, picture.height as i32);
        self.write_part(picture, whole, translations, font);
    }

    /// The same, in a part of the picture. Words that are only partly in it are left out.
    pub fn write_part(
        &self,
        part: &mut Image,
        area: Area,
        translations: &BTreeMap<usize, String>,
        font: Option<&FontFile>,
    ) {
        let words = translations.iter().filter_map(|(&number, text)| Some((self.words.get(number)?, text)));
        let words: Vec<_> = words
            .filter(|(words, _)| words.room.shared(area) == words.room)
            .map(|(words, text)| (words, words.place().moved(-area.0, -area.1), text))
            .collect();
        for (words, place, _) in &words {
            retouch::erase(part, place, words.look());
        }
        for (words, place, text) in &words {
            retouch::write(part, place, words.look(), text, &font_for(words, text, font));
        }
    }
}

impl Words {
    fn look(&self) -> &'static Look {
        &TABLE.looks[&self.look]
    }

    fn place(&self) -> Place {
        Place { at: self.at, room: self.room, align: self.align }
    }
}

/// Finds a picture of an archive, from its name without extension.
pub fn find(archive: &Archive, stem: &str) -> Option<usize> {
    ["DDS", "PNG"].iter().find_map(|extension| archive.find(&format!("{stem}.{extension}")))
}

/// What tells a picture of the game from another version of it.
pub fn fingerprint(official: &[u8]) -> String {
    Sha256::digest(official).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Translated words as they are written: on one line, with accented letters in one piece.
pub fn tidy(translation: &str) -> String {
    translation.split_whitespace().collect::<Vec<_>>().join(" ").nfc().collect()
}

/// The font of some words, or that of the translation when it lacks one of their letters.
fn font_for(words: &Words, text: &str, own: Option<&FontFile>) -> FontArc {
    let font = words.look().face.font();
    match own {
        Some(own) if lacks(&font, text).is_some() => own.font().clone(),
        _ => font,
    }
}

fn lacks(font: &FontArc, text: &str) -> Option<char> {
    text.chars().find(|&c| !c.is_whitespace() && font.glyph_id(c).0 == 0)
}

/// Says what is wrong with some translated words.
pub fn check((picture, words): Id, text: &str, own: Option<&FontFile>) -> Option<ProblemKind> {
    /// Letters smaller than this compared with the official ones are too hard to read.
    const SMALLEST: f32 = 0.7;
    let words = &TABLE.pictures[picture].words[words];
    let font = font_for(words, text, own);
    if let Some(c) = lacks(&font, text) {
        return Some(ProblemKind::MissingCharacter(c));
    }
    let height = retouch::height(&words.place(), words.look(), text, &font);
    (height < SMALLEST).then(|| ProblemKind::WordsTooLong((SMALLEST / height * 100.0) as u32 - 100))
}

/// Where some translated words go in their picture.
pub fn area((picture, words): Id, text: &str, own: Option<&FontFile>) -> Area {
    let words = &TABLE.pictures[picture].words[words];
    retouch::area(&words.place(), words.look(), text, &font_for(words, text, own))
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
    fn says_what_is_wrong_with_some_words() {
        let picture = TABLE.pictures.iter().position(|picture| picture.name == "system/SIGN").unwrap();
        let check = |text| check((picture, 0), text, None);
        assert_eq!(check("OUVERT"), None);
        assert_eq!(check("漢字"), Some(ProblemKind::MissingCharacter('漢')));
        assert!(matches!(check(&"OUVERT ".repeat(6)), Some(ProblemKind::WordsTooLong(percent)) if percent > 0));
        assert_eq!(tidy(" De\u{301}ja\n vu "), "Déja vu");
    }
}
