//! What a translation covers, and what its author should look at.

use crate::catalog::Section;
use crate::po;
use crate::videos;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Translated part of each section of the game.
    pub sections: Vec<(Section, Coverage)>,
    /// Pictures replaced.
    pub pictures: usize,
    /// Lines that the videos show.
    pub lines: usize,
    /// Texts that are written and still to review: the game keeps the original.
    pub to_review: usize,
    pub problems: Vec<Problem>,
    /// What tells what goes in the game from what another state of the translation puts there. A folder and the file
    /// made from it have the same one.
    pub content: String,
}

/// Counted in letters of the official texts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Coverage {
    pub translated: u64,
    pub total: u64,
}

impl Coverage {
    pub(crate) fn add(&mut self, letters: u32, is_translated: bool) {
        self.translated += if is_translated { letters.into() } else { 0 };
        self.total += u64::from(letters);
    }

    /// From 0 to 1.
    pub fn share(self) -> f64 {
        if self.total == 0 { 0.0 } else { self.translated as f64 / self.total as f64 }
    }
}

impl Report {
    /// Translated part of the whole game.
    pub fn coverage(&self) -> Coverage {
        self.sections.iter().fold(Coverage::default(), |sum, (_, part)| Coverage {
            translated: sum.translated + part.translated,
            total: sum.total + part.total,
        })
    }

    /// Whether the game would stay as it is.
    pub fn is_empty(&self) -> bool {
        self.coverage().translated == 0 && self.pictures == 0 && self.lines == 0
    }

    /// Whether some videos have lines, even if the game has no way to show them.
    pub fn has_lines(&self) -> bool {
        let is_about_a_line =
            |kind| matches!(kind, &ProblemKind::Video(videos::Mistake::NotShown | videos::Mistake::TooMuch));
        self.lines > 0 || self.problems.iter().any(|problem| is_about_a_line(&problem.kind))
    }

    pub(crate) fn add(&mut self, file: &str, line: usize, kind: ProblemKind) {
        self.problems.push(Problem { file: file.to_owned(), line, kind });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Path from the folder of the translation.
    pub file: String,
    /// Line in the file, or 0 when the problem is the file itself.
    pub line: usize,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// The text file is not in UTF-8.
    NotUtf8,
    /// The text file cannot be read from this line on.
    Syntax(po::Mistake),
    /// The game has no text file, picture or archive of this name.
    UnknownFile,
    /// Another file of the translation has the texts of the same scene, and takes its place.
    SameTexts(String),
    /// The game does not have this text.
    UnknownText,
    /// `{` without `}`.
    OpenBrace,
    UnknownTag(String),
    /// `{tip}` without `{/tip}` after it.
    UnclosedTag(String),
    /// `{/tip}` without `{tip}` before it.
    UnopenedTag(String),
    /// A tag, then another one that starts before the first one ends.
    NestedTag(String, String),
    /// The launcher writes something in the place of this word, which is not in the text.
    MissingWord(&'static str),
    /// The game has a launcher that the patcher does not know. It stays, in its own language.
    UnknownLauncher,
    /// The links must be as many as in the official text.
    Links(usize),
    /// A message board only has room for a number of lines.
    BoardTooLong {
        lines: usize,
        room: usize,
    },
    /// The dialogue does not fit in its box.
    DialogueTooLong {
        lines: usize,
        room: usize,
    },
    /// A page of the glossary, longer than the longest official one by this percentage.
    PageTooLong(u32),
    /// Neither the game nor the translation has this character.
    MissingCharacter(char),
    /// The words of a picture have one font, and none has all their letters.
    NoFontForWords,
    BadPicture(String),
    /// This version of the game has another picture in the place of the one that was translated.
    PictureChanged(String),
    /// The translation was made from another version of the game, where the pieces of this picture have other places.
    PictureOfAnotherVersion(String),
    /// The translated words only fit in the picture with letters too small to read. They are too long
    /// by this percentage.
    WordsTooLong(u32),
    /// Size of the official picture, then of the translated one.
    PictureSize((usize, usize), (usize, usize)),
    BadFont,
    /// Something in the lines of a video.
    Video(videos::Mistake),
}

impl ProblemKind {
    pub(crate) fn is_a_bad_picture(&self) -> bool {
        matches!(self, Self::BadPicture(_))
    }

    /// Whether the game keeps the official text or picture, or does not show the line of a video.
    pub fn is_ignored(&self) -> bool {
        if let Self::Video(mistake) = self {
            return !mistake.is_a_warning();
        }
        !matches!(
            self,
            Self::DialogueTooLong { .. }
                | Self::PageTooLong(_)
                | Self::WordsTooLong(_)
                | Self::MissingCharacter(_)
                | Self::NoFontForWords
        )
    }
}
