//! The videos of the game.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::bink::{Film, Sound};
use crate::error::{Error, Result};
use crate::game::Game;
use crate::install::videos::{MOVIES, Originals};

/// The list that is in `Game.exe`. The scripts call a video by its place in it.
pub(crate) const NAMES: [&str; 38] = [
    "ar",
    "ending_c",
    "ending_f",
    "ending_m",
    "ending_r",
    "ending_s",
    "imv001",
    "imv002",
    "imv003",
    "imv004",
    "imv005",
    "imv006",
    "imv007",
    "imv008",
    "imv009",
    "imv010",
    "imv018",
    "imv023",
    "imv027",
    "imv034",
    "imv034b",
    "imv036",
    "imv037",
    "imv038",
    "imv039",
    "imv041",
    "imv042",
    "imv043",
    "imv047",
    "imv049",
    "imv050",
    "imv051",
    "op",
    "op2",
    "prologue01",
    "prologue02",
    "timeleapbg",
    "title",
];
/// Those that nobody sees, in any version of the game. `imv049` has no file. No scene plays the others, and they are not
/// in the gallery either: only the menu of those who made the game has some of them.
const UNSEEN: [&str; 5] = ["imv036", "imv043", "imv049", "imv050", "imv051"];

/// The two files of each video. The launcher of the game says which ones it plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// 1280 × 720.
    Standard,
    /// 1920 × 1080.
    High,
}

impl Quality {
    const FOLDERS: [&str; 2] = ["1280x720", "1920x1080"];
}

/// A video of the game, as it is without a translation. Its files are only opened when something is asked of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movie {
    /// Its place in the list of the game, from 0.
    pub number: usize,
    /// In lower case, whatever the names of its files are: they change with the language of the game.
    pub name: &'static str,
    files: [Option<File>; 2],
}

/// A file of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    /// What it is called in an installation.
    pub name: String,
    /// The official file: the one of the game, or the one that was kept when a translation has written in it.
    pub path: PathBuf,
}

impl Movie {
    /// All the videos that the game shows, in its order. Those whose files are missing are there too.
    pub fn all(game: &Game) -> Vec<Self> {
        let folder = inside(&game.root.join("USRDIR"), MOVIES);
        let folders = Quality::FOLDERS.map(|name| folder.as_ref().and_then(|folder| inside(folder, name)));
        let files = folders.map(|folder| folder.map_or_else(Vec::new, |folder| names(&folder)));
        let originals = Originals::of(game);
        let of = |(number, name): (usize, &'static str)| {
            let file = format!("{name}.bk2");
            let files = files.each_ref().map(|files| {
                let (name, path) = originals.find(&find(files, &file)?)?;
                Some(File { name, path })
            });
            Self { number, name, files }
        };
        NAMES.into_iter().enumerate().filter(|(_, name)| !UNSEEN.contains(name)).map(of).collect()
    }

    /// The file of this quality, or else the other one.
    pub fn path(&self, quality: Quality) -> Result<&Path> {
        let [standard, high] = self.files.each_ref().map(|file| file.as_ref().map(|file| &*file.path));
        let file = if quality == Quality::High { high.or(standard) } else { standard.or(high) };
        file.ok_or_else(|| Error::game_file(&format!("{}.bk2", self.name), "missing"))
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = &File> {
        self.files.iter().flatten()
    }

    /// Opens the video to draw its pictures.
    pub fn film(&self, quality: Quality) -> Result<Film> {
        Film::open(self.path(quality)?)
    }

    /// The whole sound, if there is one. Between the two files, it can be longer by a picture.
    pub fn sound(&self, quality: Quality) -> Result<Option<Arc<Sound>>> {
        Sound::read(self.path(quality)?)
    }
}

/// What a folder has, always in the same order.
fn names(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    paths.sort();
    paths
}

fn find(paths: &[PathBuf], name: &str) -> Option<PathBuf> {
    paths.iter().find(|path| path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name))).cloned()
}

fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    find(&names(folder), name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, Folder};

    #[test]
    fn the_scripts_know_a_video_by_its_place() {
        let place = |name| NAMES.iter().position(|&known| known == name);
        // Seen in the game.
        assert_eq!([place("imv006"), place("prologue01"), place("prologue02")], [Some(11), Some(34), Some(35)]);
        assert!(UNSEEN.iter().all(|&name| place(name).is_some()));
        assert!(NAMES.is_sorted_by(|one, other| one < other));
    }

    #[test]
    fn finds_the_files_whatever_their_case() {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        assert!(Movie::all(&game).iter().all(|movie| movie.path(Quality::High).is_err()));
        for file in ["1280x720/IMV005.bk2", "1920X1080/imv005.BK2", "1920X1080/OP.bk2", "1280x720/readme.txt"] {
            folder.write(&format!("STEINS;GATE/USRDIR/Movie/{file}"), "");
        }
        let movies = Movie::all(&game);
        assert_eq!(movies.len(), 33);
        let name = |number: usize, quality| {
            let movie = movies.iter().find(|movie| movie.number == number).unwrap();
            Some(movie.path(quality).ok()?.strip_prefix(game.root()).unwrap().to_str()?.replace('\\', "/"))
        };
        assert_eq!(name(10, Quality::Standard).unwrap(), "USRDIR/Movie/1280x720/IMV005.bk2");
        assert_eq!(name(10, Quality::High).unwrap(), "USRDIR/Movie/1920X1080/imv005.BK2");
        // Only one of its files is there.
        assert_eq!(name(32, Quality::Standard).unwrap(), "USRDIR/Movie/1920X1080/OP.bk2");
        assert_eq!(name(34, Quality::Standard), None);
        assert!(matches!(movies[0].film(Quality::High), Err(Error::BadGameFile { file, .. }) if file == "ar.bk2"));
    }

    #[test]
    fn a_damaged_video_leaves_the_others() {
        let folder = Folder::temporary();
        let game = testing::game_with_videos(&folder);
        let movies: Vec<_> = Movie::all(&game).into_iter().filter(|movie| movie.path(Quality::High).is_ok()).collect();
        assert_eq!(movies.iter().map(|movie| movie.name).collect::<Vec<_>>(), ["imv005", "prologue01"]);
        fs::write(movies[0].path(Quality::Standard).unwrap(), "KB2j, and then nothing").unwrap();
        assert!(matches!(movies[0].film(Quality::Standard), Err(Error::BadGameFile { .. })));
        assert!(matches!(movies[0].sound(Quality::Standard), Err(Error::BadGameFile { .. })));
        assert_eq!(movies[0].film(Quality::High).unwrap().header().width(), 192);
        assert_eq!(movies[1].film(Quality::Standard).unwrap().header().width(), 128);
        assert!(movies[1].sound(Quality::High).unwrap().is_some());
    }
}
