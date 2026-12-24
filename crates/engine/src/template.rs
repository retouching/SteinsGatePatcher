//! Creates the folder a translator starts from.

use std::fs;
use std::path::Path;

use crate::catalog::{Catalog, TextFile};
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::install::official;
use crate::po;
use crate::translation::{Info, MANIFEST};

const GITIGNORE: &str = "# Pictures of the game, for reference. They must not be shared.\n/originals/\n";

/// Writes the texts of the game as files to translate. The folder must be empty, or not exist.
pub fn create(game: &Game, folder: &Path, info: &Info) -> Result<()> {
    if fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some()) {
        return Err(Error::FolderNotEmpty(folder.to_owned()));
    }
    let catalog = Catalog::read(&|name| official(game, name))?;
    let result = write(folder, MANIFEST, &info.to_toml()).and_then(|()| {
        write(folder, ".gitignore", GITIGNORE)?;
        let mut files = catalog.files.iter();
        files.try_for_each(|file| write(folder, &format!("text/{}.po", file.path), &text_file(file, &info.language)))
    });
    if result.is_err() {
        // The folder was empty: all it holds was written just now, and is of no use.
        let _ = fs::remove_dir_all(folder);
    }
    result
}

/// A text file without any translation.
pub fn text_file(file: &TextFile, language: &str) -> String {
    let entry = |unit: &crate::catalog::Unit| po::Entry {
        notes: unit.notes.clone(),
        context: unit.context.clone(),
        source: unit.source.clone(),
        ..po::Entry::default()
    };
    po::write(language, &file.units.iter().map(entry).collect::<Vec<_>>())
}

fn write(folder: &Path, path: &str, text: &str) -> Result<()> {
    let path = folder.join(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs::write(&path, text).at(&path)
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
}
