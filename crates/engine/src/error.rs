//! What can go wrong, in a form the window can turn into a sentence.

use std::io;
use std::path::{Path, PathBuf};

use crate::edition::Edition;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: not a STEINS;GATE folder", .0.display())]
    NotAGame(PathBuf),
    #[error("the game is running")]
    GameRunning,
    #[error("{file} is damaged or not supported: {reason}")]
    BadGameFile { file: String, reason: String },
    #[error("the texts do not match this version of the game ({matching} of {total})")]
    WrongGameVersion { matching: usize, total: usize },
    /// The translation was made for a version of the game, and another one is installed.
    #[error("made for the version of the game in {}, and the one installed is in {}", wanted.name(), found.name())]
    WrongEdition { wanted: Edition, found: Edition },
    #[error("{}: no translation found", .0.display())]
    NotATranslation(PathBuf),
    #[error("{}: made for a newer version of the patcher", .0.display())]
    NewerFormat(PathBuf),
    #[error("{file}: {reason}")]
    BadTranslation { file: String, reason: String },
    /// A file of texts that someone has to repair before anything is written in it. Line 0 is all of the file.
    #[error("{file}: line {line} cannot be read")]
    BadText { file: String, line: usize },
    #[error("{}: {needed} bytes needed, {available} available", path.display())]
    DiskFull { path: PathBuf, needed: u64, available: u64 },
    #[error("the original files are missing from {}", .0.display())]
    BackupMissing(PathBuf),
    #[error("{}: the folder is not empty", .0.display())]
    FolderNotEmpty(PathBuf),
    #[error("cancelled")]
    Cancelled,
}

impl Error {
    pub(crate) fn game_file(file: &str, reason: impl Into<String>) -> Self {
        Self::BadGameFile { file: file.to_owned(), reason: reason.into() }
    }

    pub(crate) fn translation(file: &str, reason: impl Into<String>) -> Self {
        Self::BadTranslation { file: file.to_owned(), reason: reason.into() }
    }
}

/// Whether the system refused a file, or another program has it. Windows has two more ways to say that.
pub fn is_held(error: &io::Error) -> bool {
    /// Another program uses the file, or a part of it.
    const SHARING: [i32; 2] = [32, 33];
    let is_shared = || cfg!(windows) && error.raw_os_error().is_some_and(|code| SHARING.contains(&code));
    error.kind() == io::ErrorKind::PermissionDenied || is_shared()
}

/// Attaches the path to an I/O error.
pub(crate) trait At<T> {
    fn at(self, path: &Path) -> Result<T>;
}

impl<T> At<T> for io::Result<T> {
    fn at(self, path: &Path) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.to_owned(), source })
    }
}
