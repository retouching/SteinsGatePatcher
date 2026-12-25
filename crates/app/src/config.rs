//! What the program remembers from one launch to the next, and what its windows and its agents share.

use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sgp_engine::{Game, Progress, Result};

use crate::language::Language;

const FOLDER: &str = "SteinsGatePatcher";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Option<Language>,
    /// Folder of the game, when the player chose it.
    pub game: Option<PathBuf>,
    /// Translations added by the player: folders and zip files.
    pub translations: Vec<PathBuf>,
    /// The last text opened in the studio, for each translation: its file and its number.
    last: BTreeMap<String, (String, usize)>,
    /// Where the settings are saved.
    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Config {
    /// A missing or damaged file gives the default settings.
    pub fn load() -> Self {
        let file = folder().map(|folder| folder.join("config.toml"));
        let text = file.as_ref().and_then(|file| fs::read_to_string(file).ok()).unwrap_or_default();
        Self { file, ..toml::from_str(&text).unwrap_or_default() }
    }

    /// Reads the settings again: an agent may have changed them.
    pub fn renew(&mut self) {
        if self.file.is_some() {
            *self = Self::load();
        }
    }

    /// Changes the settings, as they are now on the disk.
    pub fn change(&mut self, change: impl FnOnce(&mut Self)) {
        self.renew();
        change(self);
        self.save();
    }

    /// Losing the settings is no reason to disturb the player: errors are left aside.
    fn save(&self) {
        let (Some(file), Ok(text)) = (&self.file, toml::to_string(self)) else { return };
        let draft = file.with_extension("tmp");
        if fs::write(&draft, text).is_ok() {
            let _ = fs::rename(draft, file);
        }
    }

    /// The game that the player chose, or the one of the Steam libraries.
    pub fn find_game(&self) -> Option<Game> {
        self.game.as_deref().and_then(|folder| Game::open(folder).ok()).or_else(Game::find)
    }

    /// Adds a translation to the list of the player.
    pub fn add(&mut self, path: &Path) {
        if !self.translations.iter().any(|known| known == path) {
            self.change(|config| config.translations.push(path.to_owned()));
        }
    }

    /// The last text opened in the studio for a translation.
    pub fn last(&self, folder: &Path) -> Option<(&str, usize)> {
        self.last.get(&*folder.to_string_lossy()).map(|(file, line)| (file.as_str(), *line))
    }

    pub fn set_last(&mut self, folder: &Path, file: &str, line: usize) {
        if self.last(folder) != Some((file, line)) {
            let place = (file.to_owned(), line);
            self.change(|config| _ = config.last.insert(folder.to_string_lossy().into_owned(), place));
        }
    }

    pub fn turns(&self) -> Turns {
        Turns { folder: self.file.as_ref().and_then(|file| file.parent()).map(Path::to_owned) }
    }
}

/// Keeps the window and the agents from changing the same files together.
#[derive(Debug, Clone, Default)]
pub struct Turns {
    /// Nothing for the tests, which are alone.
    folder: Option<PathBuf>,
}

/// Held during some work. The other programs wait for its end.
#[must_use]
pub struct Turn {
    _file: Option<File>,
}

impl Turns {
    /// To look at the files of the game, or to change them.
    pub fn game(&self, progress: &Progress) -> Result<Turn> {
        self.wait("game.lock", || progress.check())
    }

    /// To write the texts of a translation. It takes an instant: a program that keeps its turn is stuck.
    pub fn texts(&self) -> Turn {
        let start = Instant::now();
        let is_patient = || if start.elapsed() < Duration::from_secs(3) { Ok(()) } else { Err(()) };
        self.wait("texts.lock", is_patient).unwrap_or(Turn { _file: None })
    }

    /// Waits until the other programs are done, or until `check` fails.
    fn wait<E>(&self, name: &str, check: impl Fn() -> std::result::Result<(), E>) -> std::result::Result<Turn, E> {
        // Without a place for the file, the work still has to be done.
        let file = self.folder.as_ref().and_then(|folder| File::create(folder.join(name)).ok());
        while let Some(Err(TryLockError::WouldBlock)) = file.as_ref().map(File::try_lock) {
            check()?;
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(Turn { _file: file })
    }
}

/// Held while the program is open. Two of them would write the same files.
pub struct Lock {
    _file: Option<File>,
}

impl Lock {
    /// Nothing if another window of the program has it.
    pub fn take() -> Option<Self> {
        let file = folder().and_then(|folder| File::create(folder.join("lock")).ok());
        match file.as_ref().map(File::try_lock) {
            Some(Err(TryLockError::WouldBlock)) => None,
            // Without a place for the lock, the program still has to work.
            _ => Some(Self { _file: file }),
        }
    }
}

/// The folder of the settings, created if needed.
fn folder() -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let parent = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        std::env::home_dir()?.join("Library/Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))?
    };
    let folder = parent.join(FOLDER);
    fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_setting() {
        let mut config = Config {
            language: Some(Language::French),
            game: Some("/games/STEINS;GATE".into()),
            translations: vec!["/home/me/fr.zip".into()],
            ..Config::default()
        };
        config.set_last(Path::new("/home/me/fr"), "tips", 12);
        let read = toml::from_str::<Config>(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(read, config);
        assert_eq!(read.last(Path::new("/home/me/fr")), Some(("tips", 12)));
        assert_eq!(toml::from_str::<Config>("translations = []").unwrap(), Config::default());
    }

    #[test]
    fn each_program_waits_for_its_turn() {
        let folder = sgp_engine::testing::Folder::temporary();
        let turns = Turns { folder: Some(folder.path.clone()) };
        let (progress, turn) = (Progress::default(), turns.game(&Progress::default()).unwrap());
        progress.cancel();
        assert!(turns.game(&progress).is_err(), "the player stopped waiting");
        // The texts have their own turn.
        drop(turns.texts());
        let other = std::thread::spawn({
            let turns = turns.clone();
            move || turns.game(&Progress::default()).is_ok()
        });
        std::thread::sleep(Duration::from_millis(60));
        assert!(!other.is_finished());
        drop(turn);
        assert!(other.join().unwrap());
    }
}
