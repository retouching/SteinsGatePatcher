//! Creates the folder a translator starts from.

use std::fs;
use std::path::Path;

use crate::catalog::{Catalog, TextFile};
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::image::{self, Texture};
use crate::install::official;
use crate::mpk::Archive;
use crate::patch::{PICTURES, SCRIPTS, SYSTEM};
use crate::po;
use crate::progress::Progress;
use crate::translation::{Info, MANIFEST};

const GITIGNORE: &str = "# Pictures of the game, for reference. They must not be shared.\n/originals/\n";
/// Archives whose pictures hold texts to translate.
const WITH_TEXTS: [&str; 2] = [SYSTEM, "manual"];

/// Writes the texts of the game as files to translate, and its pictures as models.
pub fn create(game: &Game, folder: &Path, info: &Info, all_pictures: bool, progress: &Progress) -> Result<()> {
    if fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some()) {
        return Err(Error::FolderNotEmpty(folder.to_owned()));
    }
    let result = fill(game, folder, info, all_pictures, progress);
    if result.is_err() {
        // The folder was empty: all it holds was written just now, and is of no use.
        let _ = fs::remove_dir_all(folder);
    }
    result
}

fn fill(game: &Game, folder: &Path, info: &Info, all_pictures: bool, progress: &Progress) -> Result<()> {
    progress.stage(0.0, 0.1, 1);
    let catalog = Catalog::read(&mut Archive::open(&official(game, SCRIPTS)?)?)?;
    write(folder, MANIFEST, info.to_toml().as_bytes())?;
    write(folder, ".gitignore", GITIGNORE.as_bytes())?;
    for file in &catalog.files {
        write(folder, &format!("text/{}.po", file.path), text_file(file, &info.language).as_bytes())?;
    }

    let mut archives = Vec::new();
    for name in PICTURES.into_iter().filter(|name| all_pictures || WITH_TEXTS.contains(name)) {
        archives.push((name, Archive::open(&official(game, name)?)?));
    }
    let total = archives.iter().flat_map(|(_, archive)| archive.entries()).map(|entry| entry.size).sum();
    progress.stage(0.1, 1.0, total);
    for (name, archive) in &mut archives {
        for index in 0..archive.entries().len() {
            let entry = archive.entries()[index].clone();
            let data = archive.read(index)?;
            let (stem, extension) = entry.name.rsplit_once('.').unwrap_or((&entry.name, ""));
            let path = format!("originals/{name}/{stem}.png");
            if extension.eq_ignore_ascii_case("png") {
                write(folder, &path, &data)?;
            } else if extension.eq_ignore_ascii_case("dds") {
                let texture = Texture::parse(&data).map_err(|reason| Error::game_file(&entry.name, reason))?;
                let picture = texture.decode();
                write(folder, &path, &image::encode_png(picture.width, picture.height, &picture.pixels))?;
            }
            progress.advance(entry.size)?;
        }
    }
    Ok(())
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

fn write(folder: &Path, path: &str, data: &[u8]) -> Result<()> {
    let path = folder.join(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs::write(&path, data).at(&path)
}
