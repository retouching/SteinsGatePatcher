//! The texts of the launcher that takes the place of the one of the game.
//!
//! The patcher leaves those of the translation in `launcher.toml`. A text that is not there shows in the language of
//! the game.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::edition::Edition;
use crate::error::{At, Error, Result};
use crate::install::FOLDER;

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
