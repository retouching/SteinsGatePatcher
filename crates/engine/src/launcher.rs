//! The launcher that takes the place of the one of the game, and its texts.
//!
//! The patcher leaves those of the translation in `launcher.toml`. A text that is not there shows in the language of
//! the game.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::captions::fingerprint;
use crate::catalog::{Section, Target, TextFile};
use crate::drawing::Fonts;
use crate::edition::Edition;
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::install::{FOLDER, official, remove, write_whole};
use crate::report::ProblemKind;
use crate::translation::{Files, Info};

/// The program that Steam starts, in the folder of the game.
pub(crate) const LAUNCHER: &str = "Launcher.exe";
/// SHA-256 of the one of each version of the game, in the order of the versions. Another one is not replaced: nobody
/// knows what it does.
const OFFICIAL: [&str; 4] = [
    "ab5016345fbdaa2b2ba9f661c63c9417cc9bdcc0e37a67ecf4f1991d6fa0e014",
    "db89509ecdc6743322db6243ad7b708e819ded28f7fa3086558fbc08499ff01a",
    "1fa66ef72e8331626c36833adcb3aca9cc8592dd7f58eb4a98d6587f9bfb7436",
    "11469171c73359443728775eb941a2d03d947ac2ae0ad0102c61da6a8afaeea5",
];

/// The texts of the translation, in the folder of the patcher.
const TEXTS: &str = "launcher.toml";
/// A font of the translation, for the alphabets that the launcher does not have.
const FONT: &str = "launcher-font";
/// What the launcher did the last time, in the folder of the game.
pub const LAUNCHER_LOG: &str = "SteinsGatePatcher/launcher.log";
/// A larger file is not ours.
const LARGEST: u64 = 40_000_000;

/// The texts, in the order of the window, and where each one shows.
pub const LAUNCHER_TEXTS: [(&str, &str); 51] = [
    ("play", "First page"),
    ("settings", "First page"),
    ("quit", "First page"),
    ("translated_by", "First page. {authors} is the list of the authors"),
    ("not_started", "First page, when the game cannot start"),
    ("closed", "First page, when the game stops right after it started"),
    ("screen", "Settings, title of the page of the screen"),
    ("controller", "Settings, title of the page of the controller"),
    ("back", "Settings"),
    ("default", "Settings, puts the usual ones back"),
    ("no_settings", "Settings, when the game has no file for them"),
    ("not_saved", "Settings, when their file cannot be written"),
    ("display", "Screen"),
    ("full_screen", "Screen, a choice of Display"),
    ("window", "Screen, a choice of Display"),
    ("size", "Screen"),
    ("videos", "Screen"),
    ("high", "Screen, a choice of Video quality"),
    ("standard", "Screen, a choice of Video quality"),
    ("help", "Controller"),
    ("confirm", "Controller, what a button does"),
    ("confirm_help", "Controller, what Confirm is"),
    ("cancel", "Controller, what a button does"),
    ("cancel_help", "Controller, what Cancel is"),
    ("auto", "Controller, what a button does"),
    ("auto_help", "Controller, what Auto mode is"),
    ("skip", "Controller, what a button does"),
    ("skip_help", "Controller, what Skip is"),
    ("menu", "Controller, what a button does"),
    ("menu_help", "Controller, what Menu is"),
    ("tips", "Controller, what a button does"),
    ("tips_help", "Controller, what TIPS is"),
    ("skip_all", "Controller, what a button does"),
    ("skip_all_help", "Controller, what Skip all is"),
    ("backlog", "Controller, what a button does"),
    ("backlog_help", "Controller, what Backlog is"),
    ("quick_save", "Controller, what a button does"),
    ("quick_save_help", "Controller, what Quick save is"),
    ("zoom_out", "Controller, what a button does"),
    ("zoom_out_help", "Controller, what the button of the phone that zooms out is"),
    ("zoom_in", "Controller, what a button does"),
    ("zoom_in_help", "Controller, what the button of the phone that zooms in is"),
    ("nothing", "Controller, for a button without any use"),
    ("not_set", "Controller. {actions} is the list of what no button does"),
    ("change_controller", "Controller, for a click on its name when there are several"),
    ("choose_controller", "Controller, when the one of the settings is not connected"),
    ("no_controller", "Controller, when none is connected"),
    ("search", "Controller, for a click on the round arrow"),
    ("searching", "Controller, while it looks for them"),
    ("new_controller", "Controller. {controller} is the name of the one that was found"),
    ("no_new_controller", "Controller, when nothing new was found"),
];

/// Whether a file is the launcher of a version of the game, from its SHA-256.
pub(crate) fn is_official(hash: &str) -> bool {
    #[cfg(any(test, feature = "testing"))]
    if fingerprint(crate::testing::OFFICIAL_LAUNCHER).is_ok_and(|known| known == hash) {
        return true;
    }
    OFFICIAL.contains(&hash)
}

/// SHA-256 of the launcher that Steam installed. Nothing if the game has none.
pub(crate) fn hash_of_the_official(game: &Game) -> Result<Option<String>> {
    let path = official(game, LAUNCHER)?;
    if !path.is_file() {
        return Ok(None);
    }
    File::open(&path).and_then(fingerprint).at(&path).map(Some)
}

/// The texts to translate.
pub(crate) fn text_file(edition: Edition) -> TextFile {
    let texts = official_texts(edition);
    let mut file = TextFile::new("launcher", Section::Launcher);
    for (key, note) in LAUNCHER_TEXTS {
        // Its name is enough to find it: a translation is for every version of the game.
        file.push_named(key, note, &texts[key], Target::Launcher(key));
    }
    file
}

/// Says what is wrong with a translated text.
pub(crate) fn check(key: &str, translation: &str) -> Result<(), ProblemKind> {
    let word = launcher_word(key);
    let mut rest = translation;
    while let Some((_, after)) = rest.split_once('{') {
        let (tag, after) = after.split_once('}').ok_or(ProblemKind::OpenBrace)?;
        if word != Some(&format!("{{{tag}}}")) {
            return Err(ProblemKind::UnknownTag(tag.to_owned()));
        }
        rest = after;
    }
    match word.filter(|word| !translation.contains(word)) {
        Some(word) => Err(ProblemKind::MissingWord(word)),
        None => Ok(()),
    }
}

/// The word in braces that the launcher replaces in a text.
pub fn launcher_word(key: &str) -> Option<&'static str> {
    match key {
        "translated_by" => Some("{authors}"),
        "not_set" => Some("{actions}"),
        "new_controller" => Some("{controller}"),
        _ => None,
    }
}

/// The texts that a version of the game has, by their names.
pub fn official_texts(edition: Edition) -> BTreeMap<String, String> {
    let texts = match edition {
        Edition::English => include_str!("launcher/english.toml"),
        Edition::Japanese => include_str!("launcher/japanese.toml"),
        Edition::SimplifiedChinese => include_str!("launcher/simplified-chinese.toml"),
        Edition::TraditionalChinese => include_str!("launcher/traditional-chinese.toml"),
    };
    toml::from_str(texts).expect("the tests read these files")
}

/// What a translation gives to the launcher.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherWords {
    pub name: String,
    pub authors: Vec<String>,
    pub texts: BTreeMap<String, String>,
}

impl LauncherWords {
    pub(crate) fn new(info: &Info, texts: BTreeMap<String, String>) -> Self {
        Self { name: info.name.clone(), authors: info.authors.clone(), texts }
    }

    /// Leaves them in the folder of the game, with a font of the translation if the launcher needs one.
    pub(crate) fn write(&self, game: &Path, files: &Files) -> Result<()> {
        let folder = game.join(FOLDER);
        // Texts and lists of texts always have a TOML form.
        write_whole(toml::to_string(self).expect("plain values").as_bytes(), &folder.join(TEXTS))?;
        match self.choose_font(files)? {
            Some(font) => write_whole(font.as_slice(), &folder.join(FONT)),
            None => remove(&folder.join(FONT)),
        }
    }

    /// The first font that has the letters that the launcher lacks, or the first of all.
    fn choose_font(&self, files: &Files) -> Result<Option<Vec<u8>>> {
        let texts = self.texts.values().chain(&self.authors);
        let rare: Vec<_> = texts.flat_map(|text| text.chars()).filter(|&letter| !is_in_the_launcher(letter)).collect();
        if rare.is_empty() {
            return Ok(None);
        }
        let mut first = None;
        for path in files.list("font", &["ttf", "otf"]) {
            let (data, mut font) = (files.read(path)?, Fonts::default());
            if !font.add(data.clone()) {
                continue;
            }
            if rare.iter().all(|&letter| font.have(letter)) {
                return Ok(Some(data));
            }
            first = first.or(Some(data));
        }
        Ok(first)
    }

    /// Reads what the patcher left in the folder of the game. Nothing is there without a translation.
    pub fn read(game: &Path) -> Result<Self> {
        let Some(data) = read(game, TEXTS)? else { return Ok(Self::default()) };
        let bad = |reason: String| Error::translation(TEXTS, reason);
        let text = String::from_utf8(data).map_err(|error| bad(error.to_string()))?;
        toml::from_str(&text).map_err(|error: toml::de::Error| bad(error.message().to_owned()))
    }

    /// The font that goes with them.
    pub fn font(game: &Path) -> Option<Vec<u8>> {
        read(game, FONT).ok().flatten()
    }

    /// The title of the window.
    pub fn title(&self) -> String {
        const GAME: &str = "Steins;Gate";
        let name = one_line(&self.name);
        if name.is_empty() { GAME.to_owned() } else { format!("{GAME} - {name}") }
    }

    /// Who made the translation.
    pub fn authors(&self) -> Option<String> {
        let authors: Vec<_> =
            self.authors.iter().map(|author| one_line(author)).filter(|name| !name.is_empty()).collect();
        (!authors.is_empty()).then(|| authors.join(", "))
    }

    /// The translation of a text, unless it is empty or without the word that the launcher has to write in it.
    pub fn text(&self, key: &str) -> Option<&str> {
        let text = self.texts.get(key)?.trim();
        (!text.is_empty() && launcher_word(key).is_none_or(|word| text.contains(word))).then_some(text)
    }
}

/// Takes away what goes with the launcher.
pub(crate) fn clean(game: &Path) -> Result<()> {
    [TEXTS, FONT].iter().try_for_each(|name| remove(&game.join(FOLDER).join(name)))?;
    remove(&game.join(LAUNCHER_LOG))
}

/// Whether the fonts of the launcher have a letter: they have the alphabets of Europe, Vietnamese, and signs.
fn is_in_the_launcher(letter: char) -> bool {
    matches!(letter, '\0'..='\u{52F}' | '\u{1E00}'..='\u{2BFF}')
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read(game: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let path = game.join(FOLDER).join(name);
    if fs::metadata(&path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return Ok(None);
    }
    let mut data = Vec::new();
    File::open(&path).at(&path)?.take(LARGEST).read_to_end(&mut data).at(&path)?;
    Ok(Some(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn every_version_has_every_text() {
        for edition in Edition::ALL {
            let texts = official_texts(edition);
            let words = LauncherWords { texts: texts.clone(), ..LauncherWords::default() };
            for (key, _) in LAUNCHER_TEXTS {
                assert_eq!(words.text(key), texts.get(key).map(String::as_str), "{key}, {edition:?}");
            }
            assert_eq!(texts.len(), LAUNCHER_TEXTS.len(), "{edition:?}");
        }
    }

    #[test]
    fn reads_what_the_patcher_left() {
        let folder = Folder::temporary();
        let game = &folder.path;
        assert_eq!(LauncherWords::read(game).unwrap(), LauncherWords::default());
        assert_eq!(LauncherWords::default().title(), "Steins;Gate");
        folder.write(
            "SteinsGatePatcher/launcher.toml",
            "name = \"Patch\\n FR\"\nauthors = [\"Okabe\", \" \", \"Daru\"]\nlater = 1\n\
            [texts]\nplay = \" Jouer\"\nquit = \" \"\nnot_set = \"Rien\"\n",
        );
        let words = LauncherWords::read(game).unwrap();
        assert_eq!(
            (words.title().as_str(), words.authors().as_deref()),
            ("Steins;Gate - Patch FR", Some("Okabe, Daru"))
        );
        assert_eq!(["play", "quit", "not_set", "back"].map(|key| words.text(key)), [Some("Jouer"), None, None, None]);
        assert_eq!(LauncherWords::font(game), None);
        folder.write("SteinsGatePatcher/launcher-font", b"font");
        assert_eq!(LauncherWords::font(game).unwrap(), b"font");
        for damaged in [&b"name = "[..], b"\xFF"] {
            folder.write("SteinsGatePatcher/launcher.toml", damaged);
            assert!(LauncherWords::read(game).is_err());
        }
    }
}
