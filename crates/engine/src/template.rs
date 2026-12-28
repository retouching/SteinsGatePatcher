//! Creates the folder that a translator starts from.

use std::fs;
use std::path::Path;

use crate::catalog::{Catalog, TextFile, Unit};
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::po;
use crate::translation::{Files, Info, Location, MANIFEST};

const GITIGNORE: &str = "# Pictures of the game, for reference. They must not be shared.\n/originals/\n";

/// The most that a file for the players can write in a folder.
const MOST: u64 = 4 << 30;

/// Writes the texts of the game as files to translate, and says in `patch.toml` which version of it they come from. The folder must be empty, or not exist.
pub fn create(game: &Game, folder: &Path, info: &Info) -> Result<()> {
    check_empty(folder)?;
    let catalog = Catalog::read(game)?;
    let info = Info { edition: catalog.edition, ..info.clone() };
    fill(folder, || {
        write(folder, MANIFEST, info.to_toml())?;
        let mut files = catalog.files.iter();
        files.try_for_each(|file| write(folder, &format!("text/{}.po", file.path), text_file(file, &info.language)))
    })
}

/// Writes the files of a translation that someone shared, to go on from it. The folder must be empty, or not exist.
pub fn unpack(translation: &Location, folder: &Path) -> Result<()> {
    check_empty(folder)?;
    let files = Files::open(translation)?;
    fill(folder, || {
        let mut room = MOST;
        files.shared().try_for_each(|path| {
            let data = files.read(path)?;
            room = room.checked_sub(data.len() as u64).ok_or_else(|| Error::translation(path, "file too large"))?;
            write(folder, path, data)
        })
    })
}

fn check_empty(folder: &Path) -> Result<()> {
    let is_full = fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some());
    if is_full { Err(Error::FolderNotEmpty(folder.to_owned())) } else { Ok(()) }
}

/// Writes all the files of an empty folder, or none.
fn fill(folder: &Path, write_all: impl FnOnce() -> Result<()>) -> Result<()> {
    let result = write_all().and_then(|()| write(folder, ".gitignore", GITIGNORE));
    if result.is_err() {
        // The folder was empty: all it holds was written just now, and is of no use.
        let _ = fs::remove_dir_all(folder);
    }
    result
}

/// A text file without any translation.
pub fn text_file(file: &TextFile, language: &str) -> String {
    po::write(language, file.units().map(entry))
}

/// A text without its translation.
pub fn entry(unit: Unit<'_>) -> po::Entry<'_> {
    let context = unit.context.map(Into::into);
    po::Entry { notes: unit.notes, context, source: unit.source.into(), ..po::Entry::default() }
}

fn write(folder: &Path, path: &str, content: impl AsRef<[u8]>) -> Result<()> {
    let path = folder.join(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs::write(&path, content).at(&path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, Folder};

    #[test]
    fn a_new_translation_has_every_text() {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        let new = folder.path.join("some/where");
        let info = Info { name: "New".into(), language: "fr".into(), version: "0.1".into(), ..Info::default() };
        create(&game, &new, &info).unwrap();
        let project = crate::Project::open(&game, &new, &crate::Progress::default()).unwrap();
        assert_eq!(project.info(), &info);
        assert!(project.documents().iter().all(|document| new.join(&document.path).is_file()));
        let scene = String::from_utf8(folder.read("some/where/text/story/00-prologue/SG00_01.po"));
        assert!(scene.unwrap().contains("msgid \"I open the door.\"\nmsgstr \"\"\n"));
        assert!(matches!(create(&game, &new, &info), Err(Error::FolderNotEmpty(_))));
    }

    #[test]
    fn someone_else_goes_on_from_a_shared_translation() {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        let scene = "msgctxt \"2\"\nmsgid \"“Me.”\"\nmsgstr \"« Moi. »\"\n";
        let first = testing::translation(&folder, "fr", scene);
        folder.write("fr/notes.md", "for us");
        folder.write("fr/font/LICENSE", "free");
        let project = crate::Project::open(&game, &first.path, &crate::Progress::default()).unwrap();
        let file = folder.path.join(project.file_name());
        assert_eq!(file.file_name().unwrap(), "steins-gate-fr-1.sgpatch");
        project.pack(&file).unwrap();
        let shared = crate::find_translations(&file).unwrap().remove(0).0;
        assert!(!shared.is_folder());

        let copy = folder.path.join("some/copy");
        unpack(&shared, &copy).unwrap();
        let project = crate::Project::open(&game, &copy, &crate::Progress::default()).unwrap();
        assert_eq!((project.info().name.as_str(), project.notes().unwrap().as_str()), ("fr", ""));
        let scene = project.file("SG00_01").unwrap();
        assert_eq!(&*project.documents()[scene].lines[2].translation, "« Moi. »");
        assert_eq!(folder.read("some/copy/font/LICENSE"), b"free");
        assert!(copy.join(".gitignore").is_file());
        assert!(matches!(unpack(&shared, &copy), Err(Error::FolderNotEmpty(_))));
    }
}
