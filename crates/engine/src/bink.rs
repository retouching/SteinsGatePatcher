//! Reads the videos of the game, which are Bink 2 files: their pictures and their sound.
//!
//! The files that have another author at their top come from binkr 0.5.0, under the version 3 of the GNU GPL. Its text is
//! in `bink/LICENSE`, and `scripts/licenses.py` puts it in the list that the program shows.

mod decoder;
mod file;
mod film;
#[cfg(test)]
mod game_tests;
#[cfg(any(test, feature = "testing"))]
pub(crate) mod maker;
mod picture;
mod pixels;
#[cfg(test)]
mod plain;
mod rewriter;
mod samples;
mod sound;
mod tables;
#[cfg(test)]
mod tests;
pub mod trace;

pub(crate) use decoder::ink::Ink;
pub use file::Header;
pub(crate) use file::copy::Copy;
pub use film::{Film, Still};
pub(crate) use rewriter::{Above, Rewriter};
pub use samples::{Loading, Sound};

use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

use crate::error::{At, Error, Result};

/// What is wrong in a video, before anyone says in which file.
#[derive(Debug)]
pub(crate) enum Fault {
    Io(io::Error),
    Bad(&'static str),
}

impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::UnexpectedEof { Self::Bad("the file is cut short") } else { Self::Io(error) }
    }
}

impl Fault {
    pub(crate) fn of(self, path: &Path) -> Error {
        match self {
            Self::Io(source) => Error::Io { path: path.to_owned(), source },
            Self::Bad(reason) => {
                Error::game_file(&path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(), reason)
            }
        }
    }
}

/// What the header says about the pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Setup {
    width: usize,
    height: usize,
    flags: u32,
    alpha: bool,
}

pub(crate) type Video = file::Video<BufReader<File>>;

pub(crate) fn open(path: &Path) -> Result<Video> {
    Video::open(BufReader::new(File::open(path).at(path)?)).map_err(|fault| fault.of(path))
}
