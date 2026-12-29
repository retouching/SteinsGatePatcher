//! What tells whether some files changed, without reading them: their sizes and their dates.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::error::Result;
use crate::game::Game;
use crate::install::official_files;
use crate::translation::{Files, Location};

/// Size and date of a file. Nothing if it does not exist.
pub(crate) type Stamp = Option<(u64, u64)>;

pub(crate) fn stamp(path: &Path) -> Stamp {
    fs::metadata(path).ok().as_ref().map(size_and_date)
}

pub(crate) fn size_and_date(metadata: &fs::Metadata) -> (u64, u64) {
    (metadata.len(), modified(metadata))
}

/// Date of a file, in milliseconds.
pub(crate) fn modified(metadata: &fs::Metadata) -> u64 {
    let since = metadata.modified().ok().and_then(|date| date.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| since.as_millis() as u64)
}

/// Some files at a given moment. They are the same later if nobody wrote in them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot(u64);

impl Snapshot {
    /// The files of a translation.
    pub fn of(translation: &Location) -> Result<Self> {
        let mut state = DefaultHasher::new();
        if translation.is_folder() {
            let files = Files::open(translation)?;
            files.all().for_each(|path| (path, files.stamp(path)).hash(&mut state));
        } else {
            stamp(&translation.path).hash(&mut state);
        }
        Ok(Self(state.finish()))
    }

    /// All that `check` reads: it says the same thing again as long as this is the same. The official files keep
    /// their dates when a translation takes their place.
    pub fn of_a_check(game: &Game, translation: &Location) -> Result<Self> {
        let mut state = DefaultHasher::new();
        (Self::of(translation)?.0, game.root()).hash(&mut state);
        for path in official_files(game)? {
            stamp(&path).hash(&mut state);
        }
        Ok(Self(state.finish()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, Folder};
    use crate::{Info, Progress};

    const SCENE: &str = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";

    #[test]
    fn tells_when_a_check_would_say_something_else() {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        let translation = testing::translation(&folder, "fr", SCENE);
        let look = || Snapshot::of_a_check(&game, &translation).unwrap();
        let mut last = look();
        assert_eq!(look(), last);
        let mut has_changed = || std::mem::replace(&mut last, look()) != look();

        // What the patcher does in the folder of the game leaves the official files as they were.
        crate::install(&game, &translation, &Info::default(), None, &Progress::default()).unwrap();
        assert!(!has_changed());
        crate::restore(&game).unwrap();
        assert!(!has_changed());

        folder.write("fr/text/story/SG00_01.po", SCENE.replace("là", "là-bas"));
        assert!(has_changed());
        folder.write("fr/text/names.po", "");
        assert!(has_changed());
        fs::rename(folder.path.join("fr/text/names.po"), folder.path.join("fr/text/other.po")).unwrap();
        assert!(has_changed());
        // Steam updates the game.
        let mut pictures = folder.read("STEINS;GATE/USRDIR/system.mpk");
        pictures.extend([0; 16]);
        folder.write("STEINS;GATE/USRDIR/system.mpk", pictures);
        assert!(has_changed());

        let file = testing::share(&game, &translation);
        let shared = testing::file_at(&file);
        let before = Snapshot::of(&shared).unwrap();
        assert_eq!(Snapshot::of(&shared).unwrap(), before);
        folder.write("fr/text/names.po", "# Names\n");
        testing::share(&game, &translation);
        assert_ne!(Snapshot::of(&shared).unwrap(), before);
        fs::remove_dir_all(&translation.path).unwrap();
        assert!(Snapshot::of(&translation).is_err());
    }
}
