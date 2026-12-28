//! The versions of the game: Steam installs one of them, for the language chosen in its properties.
//!
//! Each one has its own texts, its own font and some pictures of its own. The rest of the files are the same.

use serde::{Deserialize, Serialize};

use crate::catalog::SYSTEM;
use crate::charset::{Alphabet, Style};
use crate::markup;
use crate::sc3::{Script, Tokens};

/// The language of an official version of the game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edition {
    #[default]
    English,
    Japanese,
    SimplifiedChinese,
    TraditionalChinese,
}

/// A string of `_SYSTEM` that every version has at the same place: what the glossary says of a word that nobody read.
const UNREAD: usize = 25;

impl Edition {
    pub const ALL: [Self; 4] = [Self::English, Self::Japanese, Self::SimplifiedChinese, Self::TraditionalChinese];

    /// What `patch.toml` calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "english",
            Self::Japanese => "japanese",
            Self::SimplifiedChinese => "simplified-chinese",
            Self::TraditionalChinese => "traditional-chinese",
        }
    }

    pub fn is_english(&self) -> bool {
        *self == Self::English
    }

    /// One of its alphabets.
    pub const fn alphabet(self, style: Style) -> Alphabet {
        Alphabet { edition: self, style }
    }

    /// The version that some scripts come from. Their fonts are not in the same order: only the right one gives a word.
    pub(crate) fn of(scripts: &[Script]) -> Self {
        let system = scripts.iter().find(|script| script.name.split('.').next() == Some(SYSTEM));
        let Some(system) = system.filter(|system| system.len() > UNREAD) else { return Self::default() };
        let Ok(string) = Tokens::read(system.string(UNREAD)) else { return Self::default() };
        let says = |edition: &Self| {
            let alphabet = edition.alphabet(Style::Proportional);
            let text: String = markup::glyphs(string).filter_map(|glyph| alphabet.character(glyph)).collect();
            text == edition.unread()
        };
        Self::ALL.into_iter().find(says).unwrap_or_default()
    }

    fn unread(self) -> &'static str {
        match self {
            Self::English => "Unread",
            Self::Japanese => "未読",
            Self::SimplifiedChinese => "未读",
            Self::TraditionalChinese => "未讀",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{plain, script};

    #[test]
    fn a_word_tells_the_version() {
        let game = |strings: &[Vec<u8>]| [Script::parse("_SYSTEM.SCX", script(&[], strings)).unwrap()];
        for edition in Edition::ALL {
            let mut strings = vec![vec![0xFF]; UNREAD];
            strings.push(plain(edition.unread(), edition.alphabet(Style::Proportional)));
            assert_eq!(Edition::of(&game(&strings)), edition);
            assert_eq!(Edition::of(&game(&strings[..UNREAD])), Edition::English, "too short to tell");
            assert_eq!(toml::Value::try_from(edition).unwrap().as_str(), Some(edition.name()));
        }
        assert_eq!(Edition::of(&[]), Edition::English);
    }
}
