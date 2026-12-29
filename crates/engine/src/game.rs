//! The folder of the game.

use std::path::{Path, PathBuf};

use crate::catalog::SYSTEM;
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::install::official;
use crate::mpk::Archive;
use crate::patch::SCRIPTS;
use crate::sc3::Script;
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
        let places: Vec<_> = around.chain(below).collect();
        if let Some(root) = places.iter().find(|root| is_game(root)) {
            return Ok(Self { root: root.clone() });
        }
        Err(places.iter().find_map(|root| damage(root)).unwrap_or_else(|| Error::NotAGame(path.to_owned())))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path of an archive, from its name without extension.
    pub(crate) fn archive(&self, name: &str) -> PathBuf {
        self.root.join("USRDIR").join(format!("{name}.mpk"))
    }

    /// A file of an archive, as it is in the game now.
    pub fn file(&self, archive: &str, name: &str) -> Result<Vec<u8>> {
        let mut archive = Archive::open(&self.archive(archive))?;
        let entry = archive.find_named(name)?;
        archive.read(entry)
    }

    /// Which version of the game Steam installed. A translation that took its place does not change the answer.
    pub fn edition(&self) -> Result<Edition> {
        let mut scripts = Archive::open(&official(self, SCRIPTS)?)?;
        let name = format!("{SYSTEM}.SCX");
        let Some(entry) = scripts.find(&name) else { return Ok(Edition::default()) };
        Ok(Edition::of(&[Script::parse(&name, scripts.read(entry)?)?]))
    }

    /// Whether the game or its launcher is open: their files must not change under them.
    pub fn is_running(&self) -> bool {
        is_running(self)
    }
}

fn is_game(root: &Path) -> bool {
    let game = Game { root: root.to_owned() };
    game.archive("system").is_file()
        && Archive::open(&game.archive("script")).is_ok_and(|scripts| scripts.find(SCENE).is_some())
}

/// What is wrong in the right folder, when Steam has to repair the game.
fn damage(root: &Path) -> Option<Error> {
    let game = Game { root: root.to_owned() };
    match Archive::open(&game.archive("script")) {
        // Only the other archive is missing.
        Ok(scripts) => scripts.find(SCENE).map(|_| Error::game_file("system.mpk", "missing")),
        Err(error @ Error::BadGameFile { .. }) => root.join("Game.exe").is_file().then_some(error),
        Err(_) => None,
    }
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
        let (place, name) = program.rsplit_once('/').unwrap_or(("", &program));
        matches!(name, "game.exe" | "launcher.exe") && (place.ends_with(&folder) || from_game())
    })
}

/// The game keeps its archives open, and Windows refuses to share them for writing. It does not let anyone write in a
/// program that runs either.
#[cfg(windows)]
fn is_running(game: &Game) -> bool {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;

    use crate::launcher::LAUNCHER;

    const SHARING_VIOLATION: i32 = 32;
    let is_held = |file: std::io::Result<_>| {
        file.is_err_and(|error: std::io::Error| error.raw_os_error() == Some(SHARING_VIOLATION))
    };
    let mut archives = ["script", "system"].iter().map(|name| game.archive(name));
    archives.any(|path| is_held(OpenOptions::new().read(true).share_mode(0).open(path)))
        || is_held(OpenOptions::new().write(true).open(game.root.join(LAUNCHER)))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn is_running(_: &Game) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testing::{self, Folder};

    #[test]
    fn says_what_steam_has_to_repair() {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        folder.write("STEINS;GATE/Game.exe", "");
        for place in [game.root().to_owned(), game.root().join("USRDIR"), folder.path.clone()] {
            assert_eq!(Game::open(&place).unwrap(), game);
        }
        let scripts = game.archive("script");
        let whole = fs::read(&scripts).unwrap();
        fs::write(&scripts, &whole[..20]).unwrap();
        assert!(matches!(Game::open(game.root()), Err(Error::BadGameFile { .. })));
        fs::write(&scripts, whole).unwrap();
        fs::remove_file(game.archive("system")).unwrap();
        assert!(matches!(Game::open(game.root()), Err(Error::BadGameFile { .. })));
        folder.write("another game/Game.exe", "");
        assert!(matches!(Game::open(&folder.path.join("another game")), Err(Error::NotAGame(_))));
    }
}
