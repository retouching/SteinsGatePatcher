//! The pictures that a translation puts in the place of those of the game.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::bridge::Bridge;
use crate::captions::{find, fingerprint, numbered};
use crate::edition::Edition;
use crate::error::{At, Error, Result};
use crate::format::{self, SIDE, encode_with};
use crate::game::Game;
use crate::image::Image;
use crate::install::{open_official, write_soon};
use crate::mpk::Archive;
use crate::patch::PICTURES;
use crate::report::{ProblemKind, Report};
use crate::snapshot::Stamp;
use crate::translation::Files;

/// Says which picture of the game each picture of the translation was made from.
const FINGERPRINTS: &str = "images/fingerprints.toml";

/// A picture of a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub archive: &'static str,
    /// The entry it takes the place of, and its name.
    pub entry: usize,
    pub name: String,
    /// File of the translation.
    pub path: String,
}

impl Picture {
    /// Its archive and its name without extension: `system/CONFIG`.
    pub fn key(&self) -> String {
        key(self.archive, &self.name)
    }

    /// Its number in the table of the captions.
    pub fn captions(&self, edition: Edition) -> Option<usize> {
        numbered(&self.key(), edition).map(|(number, _)| number)
    }

    /// The picture in the format of the official one.
    pub fn make(png: Vec<u8>, official: &[u8]) -> Result<Vec<u8>, String> {
        let mut source = format::Source::new(Cursor::new(&png))?;
        let area = source.area();
        if official.starts_with(b"DDS ") {
            let (mut texture, mut result) = (official.to_vec(), Ok(()));
            let (mut rows, mut top) = (Image { width: source.width, height: 0, pixels: Vec::new() }, 0);
            // Whole blocks, or what is left at the bottom.
            let mut put = |rows: &mut Image| {
                result =
                    std::mem::replace(&mut result, Ok(())).and_then(|()| format::put(&mut texture, rows, (0, top)));
                top += rows.height;
                rows.height = 0;
                rows.pixels.clear();
            };
            source.rows(area, |row| {
                rows.pixels.extend_from_slice(row.as_flattened());
                rows.height += 1;
                if rows.height == SIDE {
                    put(&mut rows);
                }
            })?;
            put(&mut rows);
            return result.map(|()| texture);
        }
        if format::is_plain_png(&png) {
            format::check_png(&png)?;
            return Ok(png);
        }
        encode_with(&mut source, &[])
    }
}

pub fn key(archive: &str, name: &str) -> String {
    format!("{archive}/{}", name.rsplit_once('.').map_or(name, |(stem, _)| stem))
}

/// Matches the files `images/<archive>/<name>.png` with the pictures of the game. `bridge` is for a translation made
/// from another version of it.
pub fn list(game: &Game, files: &Files, bridge: Option<&Bridge>, report: &mut Report) -> Result<Vec<Picture>> {
    let fingerprints = Fingerprints::read(files)?;
    let mut pictures = Vec::new();
    let mut opened: Option<(&str, Archive)> = None;
    for path in files.list("images", &["png"]) {
        let mut parts = path.split('/').skip(1);
        let folder = parts.next().unwrap_or_default();
        let stem = path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map_or("", |(stem, _)| stem);
        let Some(name) = PICTURES.into_iter().find(|name| name.eq_ignore_ascii_case(folder)) else {
            report.add(path, 0, ProblemKind::UnknownFile);
            continue;
        };
        if opened.as_ref().is_none_or(|(known, _)| *known != name) {
            opened = Some((name, open_official(game, name)?));
        }
        let Some((_, archive)) = &mut opened else { continue };
        let Some(entry) = find(archive, stem) else {
            report.add(path, 0, ProblemKind::UnknownFile);
            continue;
        };
        let picture =
            Picture { archive: name, entry, name: archive.entries()[entry].name.to_uppercase(), path: path.to_owned() };
        let problem = check_size(size(archive, entry)?, &files.read_start(path, format::START)?);
        let key = picture.key();
        let made_from = fingerprints.0.get(&key).map(String::as_str);
        let is_other = match (bridge.and_then(|bridge| bridge.is_other(&key, made_from)), made_from) {
            (Some(true), _) => Err(ProblemKind::PictureOfAnotherVersion(key)),
            (None, Some(made_from)) if made_from != fingerprint_of(archive, entry)? => {
                Err(ProblemKind::PictureChanged(key))
            }
            _ => Ok(()),
        };
        let problem = is_other.and(problem);
        match problem {
            Err(problem) => report.add(path, 0, problem),
            Ok(()) => pictures.push(picture),
        }
    }
    Ok(pictures)
}

/// Size of a picture of the game, from its first bytes.
pub fn size(archive: &mut Archive, entry: usize) -> Result<(usize, usize)> {
    let start = archive.read_start(entry, format::START)?;
    format::size(&start).map_err(|reason| Error::game_file(&archive.entries()[entry].name, reason))
}

/// The fingerprints of the pictures of the game that were computed so far, and the archives that they come from. On an
/// old computer, those of the whole game take half a second.
static KNOWN: Mutex<BTreeMap<(PathBuf, Stamp, usize), String>> = Mutex::new(BTreeMap::new());

/// What tells a picture of the game from another version of it.
pub fn fingerprint_of(archive: &mut Archive, entry: usize) -> Result<String> {
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (archive.path().to_owned(), archive.stamp(), entry);
    if let Some(found) = known().get(&key) {
        return Ok(found.clone());
    }
    let found = fingerprint(archive.entry(entry)).at(&key.0)?;
    known().insert(key, found.clone());
    Ok(found)
}

/// Checks that a PNG file can take the place of a picture of this size, from its first bytes.
pub fn check_size(wanted: (usize, usize), png: &[u8]) -> Result<(), ProblemKind> {
    match format::png_size(png) {
        Err(reason) => Err(ProblemKind::BadPicture(reason)),
        Ok(size) if size != wanted => Err(ProblemKind::PictureSize(wanted, size)),
        Ok(_) => Ok(()),
    }
}

/// What each picture of the translation was made from. A picture without fingerprint is taken as it is.
#[derive(Default)]
pub struct Fingerprints(pub BTreeMap<String, String>);

impl Fingerprints {
    pub fn read(files: &Files) -> Result<Self> {
        if !files.list("images", &["toml"]).any(|path| path == FINGERPRINTS) {
            return Ok(Self::default());
        }
        let text = String::from_utf8_lossy(&files.read(FINGERPRINTS)?).into_owned();
        let bad = |error: toml::de::Error| Error::translation(FINGERPRINTS, error.message());
        Ok(Self(toml::from_str(&text).map_err(bad)?))
    }

    pub fn write(&self, folder: &Path) -> Result<()> {
        const HEADER: &str = "# The pictures of the game that these ones were made from.\n\
                              # SteinsGatePatcher writes this file, to know when the game changes one of them.\n\n";
        let text = toml::to_string(&self.0).expect("a list of names is valid TOML");
        write_soon(format!("{HEADER}{text}").as_bytes(), &folder.join(FINGERPRINTS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::decode;
    use crate::progress::Progress;
    use crate::testing::{self, Folder};
    use crate::{Info, Report, install};

    const DOOR: &str = "msgctxt \"Door\"\nmsgid \"OPEN\"\nmsgstr \"OUVERT\"\n";
    const SYSTEM: &str = "STEINS;GATE/USRDIR/system.mpk";

    /// Installs a translation of the small game and reads its sign.
    fn installed(files: &[(&str, &[u8])]) -> (Image, Report) {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        let translation = testing::translation(&folder, "fr", "");
        files.iter().for_each(|(path, data)| folder.write(&format!("fr/{path}"), data));
        let info = Info { name: "fr".into(), ..Info::default() };
        let report =
            install(&game, &translation, &info, None, crate::videos::Way::Burned, &Progress::default()).unwrap();
        let mut archive = Archive::open(&folder.path.join(SYSTEM)).unwrap();
        (decode(&archive.read_named("SIGN.DDS").unwrap()).unwrap(), report)
    }

    fn official() -> Image {
        decode(&testing::sign().0).unwrap()
    }

    /// The rows where two pictures are not the same.
    fn rows(a: &Image, b: &Image) -> Option<(usize, usize)> {
        let rows = a.pixels.chunks(a.width * 4).zip(b.pixels.chunks(b.width * 4)).enumerate();
        let rows = rows.filter(|(_, (a, b))| a != b).map(|(row, _)| row);
        rows.fold(None, |found, row| Some((found.map_or(row, |(first, _)| first), row)))
    }

    #[test]
    fn writes_the_translated_words_in_their_picture() {
        let (sign, report) = installed(&[("text/pictures.po", DOOR.as_bytes())]);
        assert_eq!(report.problems, []);
        let (first, last) = rows(&sign, &official()).unwrap();
        assert!(first >= 8 && last < 60, "only the first words change: {first} to {last}");

        // The same words as the official ones change nothing.
        let same = DOOR.replace("OUVERT", "OPEN");
        assert_eq!(rows(&installed(&[("text/pictures.po", same.as_bytes())]).0, &official()), None);
    }

    #[test]
    fn a_picture_goes_before_the_words() {
        let own = Image::filled(320, 160, [200, 30, 90, 255]);
        let png = own.to_png();
        let words = ("text/pictures.po", DOOR.as_bytes());
        let (sign, report) = installed(&[words, ("images/system/any/sign.png", &png)]);
        assert_eq!((report.problems.as_slice(), report.pictures), (&[][..], 1));
        assert!(sign.pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[0].abs_diff(200) < 9));

        // It was made from another version of the picture: the official one stays, with its words.
        let old = format!("\"system/SIGN\" = \"{}\"", "0".repeat(64));
        let files = [words, ("images/system/sign.png", &png), ("images/fingerprints.toml", old.as_bytes())];
        let (sign, report) = installed(&files);
        let problems: Vec<_> = report.problems.into_iter().map(|problem| problem.kind).collect();
        assert_eq!(problems, [ProblemKind::PictureChanged("system/SIGN".into())]);
        assert!(rows(&sign, &official()).is_some_and(|(_, last)| last < 60));
    }

    #[test]
    fn leaves_the_words_of_another_version_of_the_game_alone() {
        let menu = ["SAVE", "LOAD"]
            .map(|word| format!("msgctxt \"Menu and key guide\"\nmsgid \"{word}\"\nmsgstr \"MOT\"\n\n"));
        let (_, report) = installed(&[("text/pictures.po", menu.concat().as_bytes())]);
        let problems: Vec<_> = report.problems.into_iter().map(|problem| (problem.line, problem.kind)).collect();
        assert_eq!(problems, [(2, ProblemKind::PictureChanged("system/DATA01".into()))]);
    }

    #[test]
    fn remembers_what_the_pictures_were_made_from() {
        let folder = Folder::temporary();
        folder.write("images/system/A.png", "");
        let files = || Files::open(&crate::Location::new(folder.path.clone())).unwrap();
        assert!(Fingerprints::read(&files()).unwrap().0.is_empty());
        let list = Fingerprints([("system/A".to_owned(), "12ab".to_owned())].into());
        list.write(&folder.path).unwrap();
        assert_eq!(Fingerprints::read(&files()).unwrap().0, list.0);
        folder.write("images/fingerprints.toml", "= broken");
        assert!(Fingerprints::read(&files()).is_err());
    }
}
