//! Everything a translation changes in the archives of the game.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::Path;

use crate::bridge::Bridge;
use crate::captions::{self, TABLE};
use crate::catalog::Catalog;
use crate::drawing::{Fonts, Sheet};
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::format::{self, encode_with};
use crate::game::Game;
use crate::install::open_official;
use crate::launcher::{self, LAUNCHER, LauncherWords};
use crate::movies::Movie;
use crate::mpk::{Archive, Change, Changes};
use crate::pictures::{self, Picture};
use crate::progress::Progress;
use crate::report::{Problem, ProblemKind, Report};
use crate::texts::Texts;
use crate::translation::{Files, Info, Location};
use crate::videos::{GameLines, SILENCE, Show, Way, silence};

pub const SCRIPTS: &str = "script";
pub const SYSTEM: &str = "system";
pub const BACKGROUNDS: &str = "bg";
pub const SOUNDS: &str = "se";
/// Archives that hold pictures.
pub const PICTURES: [&str; 5] = [SYSTEM, "manual", BACKGROUNDS, "chara", "mask"];
/// The font, left-aligned then centred.
pub const FONTS: [&str; 2] = ["FONT.PNG", "FONT2.PNG"];

pub struct Patch {
    pub report: Report,
    /// Whether the launcher of the game can be replaced.
    pub has_a_known_launcher: bool,
    files: Files,
    catalog: Catalog,
    texts: Texts,
    pictures: Vec<Picture>,
    fonts: Fonts,
    lines: GameLines,
}

impl Patch {
    /// Reads a translation and checks it against the official files. Nothing is written.
    /// `way` is how the lines get in the videos: without it, the report has what is wrong with each one.
    pub fn prepare(game: &Game, translation: &Location, way: Option<Way>, progress: &Progress) -> Result<Self> {
        let files = Files::open(translation)?;
        let mut report = Report::default();
        progress.advance(1)?;
        let mut catalog = Catalog::read(game)?;
        let bridge = Bridge::between(files.info()?.edition, &catalog)?;
        if let Some(bridge) = &bridge {
            catalog = bridge.cross(catalog, &files)?;
        }
        progress.advance(1)?;
        let mut pictures = pictures::list(game, &files, bridge.as_ref(), &mut report)?;
        // The words of a picture that turns out to be damaged go on the official one, as the studio shows them.
        let mut damaged = Vec::new();
        for (at, picture) in
            pictures.iter().enumerate().filter(|(_, picture)| picture.captions(catalog.edition).is_some())
        {
            if let Err(reason) = format::check_png(&files.read(&picture.path)?) {
                report.add(&picture.path, 0, ProblemKind::BadPicture(reason));
                damaged.push(at);
            }
        }
        damaged.into_iter().rev().for_each(|at| _ = pictures.remove(at));
        report.pictures = pictures.len();
        let replaced = pictures.iter().filter_map(|picture| picture.captions(catalog.edition)).collect();

        let own = pictures.iter().find(|picture| picture.archive == SYSTEM && picture.name == FONTS[0]);
        let own = own.map(|own| Ok::<_, Error>((own.path.as_str(), files.read(&own.path)?))).transpose()?;
        let sheet = letters_of_the_game(game, own, catalog.edition)?;
        progress.advance(1)?;
        let mut fonts = Fonts::default();
        for path in files.list("font", &["ttf", "otf"]) {
            if !fonts.add(path, files.read(path)?) {
                report.add(path, 0, ProblemKind::BadFont);
            }
        }
        let launcher = launcher::hash_of_the_official(game)?;
        let has_a_known_launcher = launcher.as_ref().is_some_and(|hash| launcher::is_official(hash));
        if launcher.is_some() && !has_a_known_launcher {
            report.add(LAUNCHER, 0, ProblemKind::UnknownLauncher);
        }
        let mut texts = Texts::build(&catalog, &files, &sheet, &fonts, &replaced, &mut report)?;
        let scripts = (catalog.edition, &catalog.scripts[..]);
        let lines = GameLines::read(game, &files, scripts, (&fonts, way), &mut report)?;
        report.problems.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        // The pictures and the fonts are long to read: their sizes are enough.
        let mut seal = std::mem::take(&mut texts.seal);
        for path in pictures.iter().map(|picture| &*picture.path).chain(files.list("font", &["ttf", "otf"])) {
            seal.add([path, &files.size(path)?.to_string()]);
        }
        lines.content().for_each(|content| seal.add(content));
        report.content = seal.close();
        progress.advance(1)?;
        Ok(Self { report, has_a_known_launcher, files, catalog, texts, pictures, fonts, lines })
    }

    /// Leaves in the folder of the game what the launcher has to say.
    pub fn write_for_the_launcher(&self, game: &Path, info: &Info) -> Result<()> {
        LauncherWords::new(info, self.texts.launcher.clone()).write(game, &self.files, &self.fonts)
    }

    /// Reads the pictures to their end. The installation would be the first to find out that one is damaged.
    pub fn look_for_damaged_pictures(&mut self) -> Result<()> {
        for picture in &self.pictures {
            if let Err(reason) = format::check_png(&self.files.read(&picture.path)?) {
                self.report.add(&picture.path, 0, ProblemKind::BadPicture(reason));
                self.report.pictures -= 1;
            }
        }
        Ok(())
    }

    /// Steps `prepare` counts in the progress.
    pub const STEPS: u64 = 4;

    /// Names of the archives to write.
    pub fn archives(&self) -> BTreeSet<&'static str> {
        let mut names: BTreeSet<_> = self.pictures.iter().map(|picture| picture.archive).collect();
        if self.texts.has_strings() {
            names.insert(SCRIPTS);
        }
        if !self.texts.glyphs.is_empty() {
            names.insert(SYSTEM);
        }
        names.extend(self.texts.words.keys().map(|&picture| TABLE.pictures[picture].archive()));
        if !self.lines.is_empty() {
            names.extend([SCRIPTS, BACKGROUNDS, SOUNDS]);
        }
        names
    }

    /// What the archives take on the disk in more than those of the game, or a bit less than this.
    pub fn added_size(&self) -> u64 {
        self.lines.size()
    }

    /// The videos that get lines in their pictures.
    pub fn videos(&self) -> &[(Movie, Show)] {
        self.lines.burned()
    }

    /// Changes to make to an archive. A picture that turns out to be damaged is added to `problems`.
    pub fn changes<'a>(&'a self, archive: &Archive, name: &str, problems: &'a RefCell<Vec<Problem>>) -> Changes<'a> {
        let mut changes = Changes::new();
        if name == SCRIPTS {
            for (number, script) in self.catalog.scripts.iter().enumerate() {
                let strings = move || self.texts.strings_of(&self.catalog, number);
                let script = self.lines.script(number).unwrap_or(script);
                changes.insert(number, Box::new(move |_| Ok(script.with_strings(&strings()?))));
            }
        }
        for picture in self.pictures.iter().filter(|picture| picture.archive == name) {
            let make = move |official: Vec<u8>| {
                Picture::make(self.files.read(&picture.path)?, &official).or_else(|reason| {
                    let kind = ProblemKind::BadPicture(reason);
                    problems.borrow_mut().push(Problem { file: picture.path.clone(), line: 0, kind });
                    Ok(official)
                })
            };
            changes.insert(picture.entry, Box::new(make));
        }
        if name == BACKGROUNDS {
            // No script of the game shows the pictures that they replace.
            changes.extend(
                self.lines.plates().map(|(entry, plate)| -> (usize, Change) {
                    (entry, Box::new(move |_| Ok(self.lines.draw(plate))))
                }),
            );
        }
        if name == SOUNDS && archive.entries().len() > SILENCE && !self.lines.is_empty() {
            changes.insert(SILENCE, Box::new(|_| Ok(silence())));
        }
        for (&number, words) in &self.texts.words {
            let picture = &TABLE.pictures[number];
            if picture.archive() == name
                && let Some(entry) = picture.find_in(archive)
            {
                changes.insert(entry, Box::new(move |official| write_words(picture, official, words, &self.fonts)));
            }
        }
        if name == SYSTEM && !self.texts.glyphs.is_empty() {
            for (font, centred) in FONTS.into_iter().zip([false, true]) {
                let Some(entry) = archive.find(font) else { continue };
                // The translation may bring its own sheet: the missing letters go on top of it.
                let base = changes.remove(&entry);
                let draw = move |official: Vec<u8>| {
                    let base = if let Some(base) = base { base(official)? } else { official };
                    let mut sheet = Sheet::whole(font, Cursor::new(base))?;
                    self.texts.glyphs.draw_on(&mut sheet, centred);
                    Ok(sheet.encode())
                };
                changes.insert(entry, Box::new(draw));
            }
        }
        changes
    }
}

/// The usual letters of the font, from the sheet that the translation puts in the place of the one of the game or
/// from this one.
pub fn letters_of_the_game(game: &Game, own: Option<(&str, Vec<u8>)>, edition: Edition) -> Result<Sheet> {
    if let Some((path, own)) = own {
        return Sheet::common(FONTS[0], Cursor::new(own), edition).map_err(|error| match error {
            Error::BadGameFile { reason, .. } => Error::translation(path, &reason),
            error => error,
        });
    }
    let mut archive = open_official(game, SYSTEM)?;
    let entry = archive.find_named(FONTS[0])?;
    Sheet::common(FONTS[0], archive.entry(entry), edition)
}

/// The official picture with translated words.
fn write_words(
    picture: &captions::Picture,
    mut official: Vec<u8>,
    words: &BTreeMap<usize, String>,
    fonts: &Fonts,
) -> Result<Vec<u8>> {
    let mut write = || {
        let mut source = format::Source::new(Cursor::new(&official))?;
        let edits = picture.edits(source.area(), words);
        let parts = picture.make(&mut source, &edits, fonts)?;
        if !source.is_texture {
            return encode_with(&mut source, &parts);
        }
        for (area, part) in &parts {
            format::put(&mut official, part, (area.0 as usize, area.1 as usize))?;
        }
        Ok(std::mem::take(&mut official))
    };
    write().map_err(|reason| Error::game_file(&picture.name, reason))
}
