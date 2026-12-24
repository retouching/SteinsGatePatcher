//! The folder of the game.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::mpk::Archive;
use crate::steam;

/// A scene that only this game of the series has.
const SCENE: &str = "SG00_01.SCX";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub(crate) root: PathBuf,
}

impl Game {
    /// Looks for the game in the Steam libraries of this computer.
    pub fn find() -> Option<Self> {
        steam::game_folders().into_iter().find(|folder| is_game(folder)).map(|root| Self { root })
    }

    /// Opens the folder chosen by the player: the game, something inside it, or the library around it.
    pub fn open(path: &Path) -> Result<Self> {
        let around = path.ancestors().take(3).map(Path::to_owned);
        let below = ["STEINS;GATE", "common/STEINS;GATE", "steamapps/common/STEINS;GATE"].map(|below| path.join(below));
        around
            .chain(below)
            .find(|root| is_game(root))
            .map(|root| Self { root })
            .ok_or_else(|| Error::NotAGame(path.to_owned()))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path of an archive, from its name without extension.
    pub(crate) fn archive(&self, name: &str) -> PathBuf {
        self.root.join("USRDIR").join(format!("{name}.mpk"))
    }

    /// Whether the game is open: its files must not change under it.
    pub fn is_running(&self) -> bool {
        is_running(self)
    }
}

fn is_game(root: &Path) -> bool {
    let game = Game { root: root.to_owned() };
    game.archive("system").is_file()
        && Archive::open(&game.archive("script")).is_ok_and(|scripts| scripts.find(SCENE).is_some())
}

/// Wine keeps the Windows path of the program, so the process is recognised by its folder.
#[cfg(target_os = "linux")]
fn is_running(game: &Game) -> bool {
    let root = game.root.canonicalize().unwrap_or_else(|_| game.root.clone());
    let folder = root.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|process| {
        let command = std::fs::read(process.path().join("cmdline")).unwrap_or_default();
        let program = command.split(|&byte| byte == 0).next().unwrap_or_default();
        let program = String::from_utf8_lossy(program).replace('\\', "/").to_lowercase();
        let from_game = || std::fs::read_link(process.path().join("cwd")).is_ok_and(|cwd| cwd.starts_with(&root));
        program.ends_with(&format!("{folder}/game.exe"))
            || program.rsplit('/').next() == Some("game.exe") && from_game()
    })
}

/// The game keeps its archives open, and Windows refuses to share them for writing.
#[cfg(windows)]
fn is_running(game: &Game) -> bool {
    use std::os::windows::fs::OpenOptionsExt;

    const SHARING_VIOLATION: i32 = 32;
    ["script", "system"].iter().any(|name| {
        let alone = std::fs::OpenOptions::new().read(true).share_mode(0).open(game.archive(name));
        alone.is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION))
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn is_running(_: &Game) -> bool {
    false
}
