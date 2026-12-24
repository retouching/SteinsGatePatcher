//! What the window remembers from one launch to the next.

use std::fs::{self, File, TryLockError};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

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

    /// Losing the settings is no reason to disturb the player: errors are left aside.
    pub fn save(&self) {
        let (Some(file), Ok(text)) = (&self.file, toml::to_string(self)) else { return };
        let draft = file.with_extension("tmp");
        if fs::write(&draft, text).is_ok() {
            let _ = fs::rename(draft, file);
        }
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
        let config = Config {
            language: Some(Language::French),
            game: Some("/games/STEINS;GATE".into()),
            translations: vec!["/home/me/fr.zip".into()],
            file: None,
        };
        assert_eq!(toml::from_str::<Config>(&toml::to_string(&config).unwrap()).unwrap(), config);
        assert_eq!(toml::from_str::<Config>("translations = []").unwrap(), Config::default());
    }
}
