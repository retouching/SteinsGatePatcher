//! Everything a translation changes in the archives of the game.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::catalog::Catalog;
use crate::drawing::{FontFile, Sheet};
use crate::error::{Error, Result};
use crate::image::{self, Texture};
use crate::mpk::{Archive, Changes};
use crate::progress::Progress;
use crate::report::{Problem, ProblemKind, Report};
use crate::texts::Texts;
use crate::translation::{Files, Location};

pub const SCRIPTS: &str = "script";
pub const SYSTEM: &str = "system";
/// Archives that hold pictures.
pub const PICTURES: [&str; 5] = [SYSTEM, "manual", "bg", "chara", "mask"];
/// The font, left-aligned then centred.
const FONTS: [&str; 2] = ["FONT.PNG", "FONT2.PNG"];

/// Finds the official version of an archive.
pub type Source<'a> = &'a dyn Fn(&str) -> Result<PathBuf>;

pub struct Patch {
    pub report: Report,
    files: Files,
    catalog: Catalog,
    texts: Texts,
    pictures: Vec<Picture>,
}

/// A picture that takes the place of an entry of an archive.
struct Picture {
    archive: &'static str,
    entry: usize,
    name: String,
    /// File of the translation.
    path: String,
}

impl Patch {
    /// Reads a translation and checks it against the official files. Nothing is written.
    pub fn prepare(official: Source, translation: &Location, progress: &Progress) -> Result<Self> {
        let files = Files::open(translation)?;
        let mut report = Report::default();
        progress.advance(1)?;
        let catalog = Catalog::read(&mut Archive::open(&official(SCRIPTS)?)?)?;
        progress.advance(1)?;
        let pictures = Picture::list(official, &files, &mut report)?;
        report.pictures = pictures.len();

        let sheet = match pictures.iter().find(|picture| picture.archive == SYSTEM && picture.name == FONTS[0]) {
            Some(picture) => files.read(&picture.path)?,
            None => Archive::open(&official(SYSTEM)?)?.read_named(FONTS[0])?,
        };
        let sheet = Sheet::decode(FONTS[0], &sheet)?;
        progress.advance(1)?;
        let mut font = None;
        for path in files.list("font", &["ttf", "otf"]) {
            let read = FontFile::new(files.read(path)?);
            if read.is_none() {
                report.add(path, 0, ProblemKind::BadFont);
            }
            font = font.or(read);
        }
        let texts = Texts::build(&catalog, &files, &sheet, font.as_ref(), &mut report)?;
        report.problems.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        progress.advance(1)?;
        Ok(Self { report, files, catalog, texts, pictures })
    }

    /// Steps `prepare` counts in the progress.
    pub const STEPS: u64 = 4;

    /// Names of the archives to write.
    pub fn archives(&self) -> BTreeSet<&'static str> {
        let mut names: BTreeSet<_> = self.pictures.iter().map(|picture| picture.archive).collect();
        if !self.texts.strings.is_empty() {
            names.insert(SCRIPTS);
        }
        if !self.texts.glyphs.is_empty() {
            names.insert(SYSTEM);
        }
        names
    }

    /// Changes to make to an archive. A picture that turns out to be damaged is added to `problems`.
    pub fn changes<'a>(&'a self, archive: &Archive, name: &str, problems: &'a RefCell<Vec<Problem>>) -> Changes<'a> {
        let mut changes = Changes::new();
        if name == SCRIPTS {
            for (&script, strings) in &self.texts.strings {
                changes.insert(script, Box::new(move |_| Ok(self.catalog.scripts[script].with_strings(strings))));
            }
        }
        for picture in self.pictures.iter().filter(|picture| picture.archive == name) {
            let make = move |official: Vec<u8>| {
                picture.make(&self.files.read(&picture.path)?, &official).or_else(|reason| {
                    let kind = ProblemKind::BadPicture(reason);
                    problems.borrow_mut().push(Problem { file: picture.path.clone(), line: 0, kind });
                    Ok(official)
                })
            };
            changes.insert(picture.entry, Box::new(make));
        }
        if name == SYSTEM && !self.texts.glyphs.is_empty() {
            for (font, centred) in FONTS.into_iter().zip([false, true]) {
                let Some(entry) = archive.find(font) else { continue };
                // The translation may bring its own sheet: the missing letters go on top of it.
                let base = changes.remove(&entry);
                let draw = move |official: Vec<u8>| {
                    let base = if let Some(base) = base { base(official)? } else { official };
                    let mut sheet = Sheet::decode(font, &base)?;
                    self.texts.glyphs.draw_on(&mut sheet, centred);
                    Ok(sheet.encode())
                };
                changes.insert(entry, Box::new(draw));
            }
        }
        changes
    }
}

impl Picture {
    /// Matches the files `images/<archive>/<entry>.png` with the pictures of the game.
    fn list(official: Source, files: &Files, report: &mut Report) -> Result<Vec<Self>> {
        let mut pictures = Vec::<Self>::new();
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
                opened = Some((name, Archive::open(&official(name)?)?));
            }
            let Some((_, archive)) = &mut opened else { continue };
            let entry = ["DDS", "PNG"].iter().find_map(|extension| archive.find(&format!("{stem}.{extension}")));
            let Some(entry) = entry else {
                report.add(path, 0, ProblemKind::UnknownFile);
                continue;
            };
            let wanted = picture_size(&archive.read_start(entry, 128)?)
                .map_err(|reason| Error::game_file(&archive.entries()[entry].name, reason))?;
            match image::png_size(&files.read(path)?) {
                Err(reason) => report.add(path, 0, ProblemKind::BadPicture(reason)),
                Ok(size) if size != wanted => report.add(path, 0, ProblemKind::PictureSize(wanted, size)),
                Ok(_) => pictures.push(Self {
                    archive: name,
                    entry,
                    name: archive.entries()[entry].name.to_uppercase(),
                    path: path.to_owned(),
                }),
            }
        }
        Ok(pictures)
    }

    /// The picture in the format of the official one.
    fn make(&self, png: &[u8], official: &[u8]) -> Result<Vec<u8>, String> {
        let picture = image::decode_png(png)?;
        if official.starts_with(b"DDS ") {
            return Ok(Texture::parse(official)?.with_pixels(&picture));
        }
        if image::is_plain_png(png) {
            return Ok(png.to_vec());
        }
        Ok(image::encode_png(picture.width, picture.height, &picture.pixels))
    }
}

/// Size of an official picture, from its first bytes.
fn picture_size(data: &[u8]) -> Result<(usize, usize), String> {
    if data.starts_with(b"DDS ") { image::dds_size(data) } else { image::png_size(data) }
}
