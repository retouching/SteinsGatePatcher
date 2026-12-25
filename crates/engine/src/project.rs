//! A translation open in the studio: its texts, what is wrong with them, and how the game shows them.

mod menus;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use unicode_normalization::char::{decompose_compatible, is_combining_mark};

pub(crate) use self::menus::Menus;
pub use self::menus::{Menu, Spot};
use crate::captions::{self, TABLE};
use crate::catalog::{Catalog, Section, StringId, Target, TextFile, Unit};
use crate::charset::FIXED_WIDTH;
use crate::drawing::{FontFile, Sheet};
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::glyphs::Glyphs;
use crate::image;
use crate::install::{modified, official, write_soon};
use crate::letters::{Letters, Overlay};
use crate::markup::Piece;
use crate::mpk::Archive;
use crate::patch::{FONTS, PICTURES, SYSTEM};
use crate::pictures::{self, Fingerprints};
use crate::po;
use crate::progress::Progress;
use crate::report::{Coverage, Problem, ProblemKind, Report};
use crate::scene::Shot;
use crate::screen::{Content, Preview, Screen, Shown};
use crate::template::text_file;
use crate::texts;
use crate::translation::{EXTENSION, Files, Info, Location, MANIFEST, NOTES, find, pack};

/// Width of the texts whose place on the screen is not known, in units of the font.
const PAGE_WIDTH: u32 = 900;

/// What tells whether a file changed: its size and its date. Nothing if it does not exist.
type Stamp = Option<(u64, u64)>;

/// A text of the game: its file, then its number in this file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub file: usize,
    pub line: usize,
}

/// A text of the game, for the translator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Original<'a> {
    pub text: &'a str,
    /// Who speaks, in English.
    pub speaker: Option<&'a str>,
    /// What tells it from the other texts of its file.
    pub context: Option<&'a str>,
    pub notes: &'a [String],
    /// The most lines it can take, and the most letters on each, when the game keeps a place of a given size for it.
    pub room: Option<(usize, u32)>,
}

/// The translation of a text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub translation: String,
    /// Not finished: the game keeps the official text.
    pub is_draft: bool,
    pub problem: Option<ProblemKind>,
    former: Option<String>,
    is_changed: bool,
}

impl Line {
    pub fn is_done(&self) -> bool {
        !self.is_draft && !self.translation.is_empty()
    }

    /// Whether someone has to look at the translation again. Without a translation, there is nothing to look at.
    pub fn is_to_review(&self) -> bool {
        self.is_draft && !self.translation.is_empty()
    }

    /// The text that was translated, when the game now has another one and nobody looked at it.
    pub fn former(&self) -> Option<&str> {
        self.former.as_deref().filter(|_| self.is_draft)
    }
}

/// A file of texts, with its translation.
#[derive(Debug)]
pub struct Document {
    /// Its usual place in the `text` folder, without the extension: `story/00-prologue/SG00_01`.
    pub name: String,
    /// Path in the folder of the translation. The file may not exist yet.
    pub path: String,
    pub section: Section,
    pub lines: Vec<Line>,
    /// Why the file cannot be read, and at which line. It is left alone until someone repairs it.
    pub error: Option<(usize, ProblemKind)>,
    /// The file when it was read.
    stamp: Stamp,
}

impl Document {
    pub fn is_changed(&self) -> bool {
        self.lines.iter().any(|line| line.is_changed)
    }
}

/// A picture of the game, for the translator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Its archive and its name: `system/CONFIG`.
    pub name: String,
    /// Width and height.
    pub size: (usize, usize),
    /// Its words are among the texts to translate.
    pub has_words: bool,
    /// The file of the translation that takes its place, or would without its problem.
    pub own: Option<PathBuf>,
    pub problem: Option<ProblemKind>,
}

/// What a translation had in the place of a picture.
#[derive(Debug)]
pub struct Kept {
    /// Name of the picture.
    pub picture: String,
    files: Vec<(PathBuf, Vec<u8>)>,
    fingerprint: Option<String>,
}

impl Kept {
    /// Whether the disk still has it.
    pub fn is_there(&self) -> bool {
        self.files.iter().all(|(path, png)| fs::read(path).is_ok_and(|known| known == *png))
    }
}

pub struct Project {
    game: Game,
    folder: PathBuf,
    info: Info,
    catalog: Catalog,
    documents: Vec<Document>,
    letters: Letters,
    speakers: Speakers,
    menus: Menus,
    others: Others,
    /// What the screen shows behind the texts of the scripts read so far.
    shots: HashMap<usize, BTreeMap<usize, Shot>>,
}

/// The files of the translation that are not texts.
struct Others {
    pictures: Vec<pictures::Picture>,
    /// What is wrong with the pictures left out.
    problems: Vec<Problem>,
    /// The pictures with words that have another one in their place.
    replaced: BTreeSet<usize>,
    font: Option<FontFile>,
    /// A font file cannot be read: the letters that it would bring are missing.
    has_bad_font: bool,
    /// The files when they were read.
    stamps: Vec<(String, Stamp)>,
}

/// The names of the characters.
struct Speakers {
    file: usize,
    /// Number of each name in the file.
    numbers: HashMap<String, usize>,
    /// The first text that each one says.
    first: HashMap<Vec<u16>, StringId>,
}

impl Project {
    /// Reads the texts of the game and those of a translation, which must be a folder.
    pub fn open(game: &Game, folder: &Path, progress: &Progress) -> Result<Self> {
        progress.stage(0.0, 1.0, 4);
        let catalog = Catalog::read(&|name| official(game, name))?;
        progress.advance(1)?;
        let (location, info) = translation(folder)?;
        let files = Files::open(&location)?;
        let (others, letters) = Others::read(game, &files, &location.path)?;
        progress.advance(1)?;

        let mut documents: Vec<_> = catalog.files.iter().map(Document::new).collect();
        for (document, path) in documents.iter_mut().zip(catalog.choose(files.list("text", &["po"]))) {
            document.path = path.map_or_else(|| document.path.clone(), str::to_owned);
        }
        for (document, file) in documents.iter_mut().zip(&catalog.files) {
            document.read(&location.path, file)?;
        }
        let (speakers, menus) = (Speakers::new(&catalog)?, Menus::new(&catalog));
        progress.advance(1)?;
        let (game, folder, shots) = (game.clone(), location.path, HashMap::new());
        let mut project = Self { game, folder, info, catalog, documents, letters, speakers, menus, others, shots };
        project.look_for_problems()?;
        progress.advance(1)?;
        Ok(project)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The game that the texts come from.
    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn info(&self) -> &Info {
        &self.info
    }

    /// Changes what `patch.toml` says, from what it said when someone began to change it. The rest stays.
    pub fn set_info(&mut self, old: &Info, new: &Info) -> Result<()> {
        // What someone wrote with a mistake stays, like in the texts, until someone repairs it.
        translation(&self.folder)?;
        let path = self.folder.join(MANIFEST);
        let text = fs::read_to_string(&path).at(&path)?;
        let text = Info::rewrite(&text, old, new).ok_or_else(|| Error::NotATranslation(self.folder.clone()))?;
        write_soon(text.as_bytes(), &path)?;
        self.info = translation(&self.folder)?.1;
        self.others.stamps = stamps(&self.folder)?;
        Ok(())
    }

    pub fn documents(&self) -> &[Document] {
        &self.documents
    }

    /// The file that has a name, or whose name ends with it: `SG00_01`.
    pub fn file(&self, name: &str) -> Option<usize> {
        let name = name.trim_start_matches("text/").trim_end_matches(".po");
        let is_same = |document: &Document| {
            let known = document.name.as_str();
            known.eq_ignore_ascii_case(name)
                || known.rsplit('/').next().is_some_and(|end| end.eq_ignore_ascii_case(name))
        };
        self.documents.iter().position(is_same)
    }

    pub fn line(&self, place: Place) -> &Line {
        &self.documents[place.file].lines[place.line]
    }

    pub fn original(&self, place: Place) -> Original<'_> {
        let file = &self.catalog.files[place.file];
        let unit = &file.units[place.line];
        let speaks = file.section == Section::Story && unit.context.is_some();
        let speaker = unit.notes.first().filter(|_| speaks).map(String::as_str);
        let notes = if speaks { &[][..] } else { &unit.notes };
        let room = match &unit.target {
            Target::Lines(lines) => Some((lines.available, lines.width / FIXED_WIDTH)),
            _ => None,
        };
        Original { text: &unit.source, speaker, context: unit.context.as_deref(), notes, room }
    }

    /// The translated name of a character, or the official one.
    pub fn speaker<'a>(&'a self, name: &'a str) -> &'a str {
        let line = self.speakers.numbers.get(name).map(|&line| &self.documents[self.speakers.file].lines[line]);
        line.filter(|line| line.is_done()).map_or(name, |line| &line.translation)
    }

    /// Translated part of a file.
    pub fn coverage(&self, file: usize) -> Coverage {
        self.coverage_of((0..self.documents[file].lines.len()).map(|line| Place { file, line }))
    }

    /// Translated part of some texts.
    pub fn coverage_of(&self, texts: impl IntoIterator<Item = Place>) -> Coverage {
        texts.into_iter().fold(Coverage::default(), |sum, place| {
            let (unit, line) = (self.unit(place), self.line(place));
            let letters = texts::letters_of(&unit.source);
            let is_ignored = line.problem.as_ref().is_some_and(ProblemKind::is_ignored);
            let is_in_the_game = line.is_done() && !is_ignored || texts::is_replaced(unit, &self.others.replaced);
            Coverage {
                translated: sum.translated + if is_in_the_game { letters } else { 0 },
                total: sum.total + letters,
            }
        })
    }

    /// Changes a translation. It goes to the disk with `save`.
    pub fn write(&mut self, place: Place, translation: &str, is_draft: bool) -> Result<()> {
        let line = &mut self.documents[place.file].lines[place.line];
        if (line.translation.as_str(), line.is_draft) == (translation, is_draft) {
            return Ok(());
        }
        line.translation = translation.to_owned();
        line.is_draft = is_draft;
        line.is_changed = true;
        self.check(place)
    }

    /// Gives a place in the font to the letters of all the translations.
    fn learn_letters(&mut self) -> Result<()> {
        let translations = self.documents.iter().enumerate().flat_map(|(file, document)| {
            let lines = document.lines.iter().enumerate().filter(|(_, line)| !line.translation.is_empty());
            lines.map(move |(number, line)| (file, number, line.translation.as_str()))
        });
        let glyphs = texts::plan(&self.catalog, translations, self.letters.sheet(), self.others.font.as_ref())?;
        self.letters.learn(glyphs);
        Ok(())
    }

    fn look_for_problems(&mut self) -> Result<()> {
        self.learn_letters()?;
        (0..self.documents.len()).try_for_each(|file| self.look_for_problems_in(file))
    }

    fn look_for_problems_in(&mut self, file: usize) -> Result<()> {
        for line in 0..self.documents[file].lines.len() {
            self.check(Place { file, line })?;
        }
        Ok(())
    }

    /// Looks for what is wrong with a translation. New letters join the font first.
    fn check(&mut self, place: Place) -> Result<()> {
        let mut problem = self.problem(place)?;
        let is_in_a_picture = matches!(self.unit(place).target, Target::Words(_));
        if let Some(ProblemKind::MissingCharacter(c)) = &problem
            && !is_in_a_picture
            && !self.letters.glyphs().missing.contains(c)
        {
            self.learn_letters()?;
            problem = self.problem(place)?;
        }
        self.documents[place.file].lines[place.line].problem = problem;
        Ok(())
    }

    fn problem(&self, place: Place) -> Result<Option<ProblemKind>> {
        let translation = &self.line(place).translation;
        if translation.is_empty() {
            return Ok(None);
        }
        let file = &self.catalog.files[place.file];
        let checks = texts::Checks {
            catalog: &self.catalog,
            glyphs: self.letters.glyphs(),
            font: self.others.font.as_ref(),
            replaced: &self.others.replaced,
        };
        let found = texts::check(&checks, file, &file.units[place.line], translation)?;
        // Someone who has just added a font is not told to add one.
        Ok(found.map(|problem| match problem {
            ProblemKind::MissingCharacter(_) if self.others.has_bad_font => ProblemKind::BadFont,
            problem => problem,
        }))
    }

    /// The texts that contain some words, in the original or in the translation. Capitals, accents and
    /// tags do not matter, unless a tag is looked for.
    pub fn search(&self, words: &str) -> Vec<Place> {
        let (wanted, has_tags) = (plain(words.trim(), true), words.contains('{'));
        let mut found = Vec::new();
        if wanted.is_empty() {
            return found;
        }
        for (file, (texts, document)) in self.catalog.files.iter().zip(&self.documents).enumerate() {
            for (line, (unit, translated)) in texts.units.iter().zip(&document.lines).enumerate() {
                if [&unit.source, &translated.translation].iter().any(|text| plain(text, has_tags).contains(&wanted)) {
                    found.push(Place { file, line });
                }
            }
        }
        found
    }

    /// What the translators write for themselves: names, tone, vocabulary.
    pub fn notes(&self) -> Result<String> {
        let path = self.folder.join(NOTES);
        match fs::read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            // Its unknown letters would be lost with the next note.
            data => String::from_utf8(data.at(&path)?).map_err(|_| Error::BadText { file: NOTES.into(), line: 0 }),
        }
    }

    pub fn set_notes(&self, notes: &str) -> Result<()> {
        write_soon(notes.as_bytes(), &self.folder.join(NOTES))
    }

    /// Puts the translation, as it was last saved, in a file for the players.
    pub fn pack(&self, file: &Path) -> Result<()> {
        pack(&self.folder, file)
    }

    /// Whether a file has this translation, in any of its versions.
    pub fn is_in(&self, file: &Path) -> bool {
        let is_ours = |info: &Info| (&info.name, &info.language) == (&self.info.name, &self.info.language);
        find(file).is_ok_and(|found| found.iter().any(|(_, info)| info.as_ref().is_ok_and(is_ours)))
    }

    /// Usual name of this file.
    pub fn file_name(&self) -> String {
        let plain = |text: &str| text.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "-");
        format!("steins-gate-{}-{}.{EXTENSION}", plain(&self.info.language.to_lowercase()), plain(&self.info.version))
    }

    pub fn is_changed(&self) -> bool {
        self.documents.iter().any(Document::is_changed)
    }

    /// Number of texts that are not saved yet.
    pub fn changes(&self) -> usize {
        self.documents.iter().flat_map(|document| &document.lines).filter(|line| line.is_changed).count()
    }

    /// Without its folder, a new one would take what is written, and nobody would know.
    fn check_folder(&self) -> Result<()> {
        fs::metadata(&self.folder).map(drop).at(&self.folder)
    }

    /// Writes the changes in the files. What someone else changed in them since stays.
    pub fn save(&mut self) -> Result<()> {
        if self.is_changed() {
            self.check_folder()?;
        }
        // A file that cannot be written must not keep the others from being saved.
        let mut result = Ok(());
        for (document, file) in self.documents.iter_mut().zip(&self.catalog.files) {
            if document.is_changed() {
                result = result.and(document.save(&self.folder, file, &self.info.language));
            }
        }
        result
    }

    /// Reads again the files that another program changed. Returns whether there were any, and why the others
    /// could not be read.
    pub fn refresh(&mut self) -> (bool, Result<()>) {
        let mut has_changed = false;
        let result = self.read_changes(&mut has_changed);
        (has_changed, result)
    }

    fn read_changes(&mut self, has_changed: &mut bool) -> Result<()> {
        // First: without its folder, the files would look deleted, and their texts would leave the memory.
        let found = stamps(&self.folder)?;
        // Translators move their files.
        let files = Files::open(&Location::new(self.folder.clone()))?;
        for (document, path) in self.documents.iter_mut().zip(self.catalog.choose(files.list("text", &["po"]))) {
            if let Some(path) = path.filter(|path| *path != document.path) {
                (document.path, document.stamp) = (path.to_owned(), None);
            }
        }
        let (mut changed, mut result) = (Vec::new(), Ok(()));
        for (number, (document, file)) in self.documents.iter_mut().zip(&self.catalog.files).enumerate() {
            if document.stamp != stamp(&self.folder.join(&document.path)) {
                match document.read(&self.folder, file) {
                    Ok(()) => changed.push(number),
                    Err(error) => result = result.and(Err(error)),
                }
            }
        }
        *has_changed = !changed.is_empty();
        for &file in &changed {
            self.look_for_problems_in(file)?;
        }
        if self.others.stamps != found {
            self.read_others()?;
            *has_changed = true;
            self.look_for_problems()?;
        }
        result
    }

    fn read_others(&mut self) -> Result<()> {
        let (location, info) = translation(&self.folder)?;
        (self.others, self.letters) = Others::read(&self.game, &Files::open(&location)?, &self.folder)?;
        self.info = info;
        Ok(())
    }

    fn unit(&self, place: Place) -> &Unit {
        &self.catalog.files[place.file].units[place.line]
    }

    /// Whether what the screen shows around a text is known.
    pub fn has_screen(&mut self, place: Place) -> bool {
        let is_in_a_picture = matches!(self.unit(place).target, Target::Words(_));
        is_in_a_picture || self.menus.screen_of(place).is_some() || self.shot(place).is_some()
    }

    /// What the game shows for the official text, or for its translation.
    pub fn preview(&mut self, place: Place, is_translated: bool) -> Result<Preview> {
        if let Some((menu, screen)) = self.menus.screen_of(place) {
            return self.preview_of_menu(menu, screen, is_translated);
        }
        if let Target::Words(places) = &self.unit(place).target {
            let &(picture, words) = places.first().expect("some words are at least in one picture");
            let table = &TABLE.pictures[picture];
            let shown = self.shown(&table.name, is_translated);
            // The words of another picture may be anywhere.
            let is_known = self.catalog.is_known(picture) && shown.own.is_none();
            let focus = is_known.then(|| table.words[words].at);
            return Ok(Preview::new(Content::Picture(Shown { focus, ..shown })));
        }
        let text = self.draw(place, is_translated)?;
        Ok(Preview::new(match self.shot(place) {
            Some(shot) => Content::Scene(shot.clone(), text),
            None => Content::Page(text),
        }))
    }

    /// What the screen shows behind a text, when it is known.
    fn shot(&mut self, place: Place) -> Option<&Shot> {
        let unit = &self.catalog.files[place.file].units[place.line];
        let id = match &unit.target {
            Target::Strings(strings) if self.catalog.files[place.file].section == Section::Story => *strings.first()?,
            Target::Speaker(name) => *self.speakers.first.get(name)?,
            _ => return None,
        };
        self.shot_at(id.script, id.index)
    }

    /// Draws a text the way the game shows it.
    fn draw(&self, place: Place, is_translated: bool) -> Result<Overlay> {
        let file = &self.catalog.files[place.file];
        let unit = &file.units[place.line];
        let line = self.line(place);
        let text = if is_translated && !line.translation.is_empty() { &line.translation } else { &unit.source };
        // While a tag is being written, it is shown as it is.
        let read =
            |unit: &Unit, text: &str, style| texts::read(unit, text, style).unwrap_or_else(|_| menus::plain(text));
        let name = |glyphs: &[u16]| -> Vec<Piece> {
            let translated = is_translated.then(|| self.translated_name(glyphs)).flatten();
            translated.unwrap_or_else(|| glyphs.iter().map(|&glyph| Piece::Glyph(glyph)).collect())
        };
        match &unit.target {
            Target::Speaker(glyphs) => {
                let style = texts::style_of_name(glyphs);
                let name = read(unit, text, style);
                let Some(&id) = self.speakers.first.get(glyphs) else {
                    return Ok(self.letters.page(&name, style, PAGE_WIDTH));
                };
                let message = self.catalog.message(id)?;
                let said = read(unit, &message.text(), message.style);
                Ok(self.letters.scene(&message, Some(&name), &said))
            }
            Target::Lines(lines) => {
                let style = self.catalog.message(lines.first)?.style;
                Ok(self.letters.page(&read(unit, text, style), style, lines.width))
            }
            Target::Strings(strings) | Target::Title { strings, .. } => {
                let message = self.catalog.message(strings[0])?;
                let pieces = read(unit, text, message.style);
                if file.section != Section::Story {
                    return Ok(self.letters.page(&pieces, message.style, PAGE_WIDTH));
                }
                let name = message.speaker.as_deref().map(name);
                Ok(self.letters.scene(&message, name.as_deref(), &pieces))
            }
            Target::Words(_) => unreachable!("words are drawn in their picture"),
        }
    }

    fn translated_name(&self, name: &[u16]) -> Option<Vec<Piece>> {
        let units = &self.catalog.files[self.speakers.file].units;
        let line = units.iter().position(|unit| matches!(&unit.target, Target::Speaker(known) if known == name))?;
        let translation = &self.documents[self.speakers.file].lines[line];
        let pieces = || texts::read(&units[line], &translation.translation, texts::style_of_name(name)).ok();
        translation.is_done().then(pieces).flatten()
    }

    /// The pictures of an archive of the game: `system`, `manual`, `bg`, `chara` or `mask`.
    pub fn pictures(&self, archive: &str) -> Result<Vec<Picture>> {
        let Some(name) = PICTURES.into_iter().find(|&name| name == archive) else { return Ok(Vec::new()) };
        let mut archive = Archive::open(&official(&self.game, name)?)?;
        let mut pictures = Vec::new();
        for entry in 0..archive.entries().len() {
            let is_picture = |extension: &str| matches!(extension.to_uppercase().as_str(), "DDS" | "PNG");
            let file = archive.entries()[entry].name.clone();
            if file.rsplit_once('.').is_some_and(|(_, extension)| is_picture(extension)) {
                let size = pictures::size(&mut archive, entry)?;
                pictures.push(self.describe(pictures::key(name, &file), size));
            }
        }
        Ok(pictures)
    }

    /// Whether some pictures take the place of those of the game.
    pub fn has_pictures(&self) -> bool {
        !self.others.pictures.is_empty()
    }

    fn describe(&self, name: String, size: (usize, usize)) -> Picture {
        let own = self.others.pictures.iter().find(|own| own.key() == name).map(|own| own.path.as_str());
        let is_same = |path: &str| path.strip_prefix("images/").is_some_and(|path| is_png_of(path, &name));
        let problem = self.others.problems.iter().find(|problem| is_same(&problem.file));
        let own = own.or(problem.map(|problem| problem.file.as_str())).map(|path| self.folder.join(path));
        let has_words = TABLE.pictures.iter().any(|picture| picture.name == name);
        Picture { size, has_words, own, problem: problem.map(|problem| problem.kind.clone()), name }
    }

    /// A picture of the game, or what the translation makes of it.
    pub fn preview_of(&self, picture: &str, is_translated: bool) -> Preview {
        Preview::new(Content::Picture(self.shown(picture, is_translated)))
    }

    fn shown(&self, picture: &str, is_translated: bool) -> Shown {
        let own = self.others.pictures.iter().find(|own| is_translated && own.key() == picture);
        let number = TABLE.pictures.iter().position(|known| known.name == picture);
        let is_known = number.is_some_and(|number| self.catalog.is_known(number));
        let words = number.filter(|_| is_translated && is_known).map(|number| self.words(number));
        Shown {
            name: picture.to_owned(),
            own: own.map(|own| self.folder.join(&own.path)),
            words: words.unwrap_or_default(),
            font: self.others.font.clone(),
            focus: None,
        }
    }

    /// The texts that are words of a picture. A picture can show the same text twice.
    pub fn words_in(&self, picture: &str) -> Vec<Place> {
        let number = TABLE.pictures.iter().position(|known| known.name == picture);
        let places = number.into_iter().flat_map(|number| self.places_in(number));
        let mut places: Vec<_> = places.map(|(place, _)| place).collect();
        places.dedup();
        places
    }

    /// The texts of a picture of the table, and which of its words they are.
    fn places_in(&self, picture: usize) -> impl Iterator<Item = (Place, usize)> {
        let files = self.catalog.files.iter().enumerate();
        let units = files.flat_map(|(file, texts)| {
            texts.units.iter().enumerate().map(move |(line, unit)| (Place { file, line }, &unit.target))
        });
        let words = units.filter_map(|(place, target)| match target {
            Target::Words(words) => Some((place, words)),
            _ => None,
        });
        words.flat_map(move |(place, words)| {
            words.iter().filter(move |(known, _)| *known == picture).map(move |&(_, word)| (place, word))
        })
    }

    /// The pictures that show a text.
    pub fn pictures_with(&self, place: Place) -> impl Iterator<Item = &str> {
        let words = match &self.unit(place).target {
            Target::Words(words) => words.as_slice(),
            _ => &[],
        };
        words.iter().map(|&(picture, _)| TABLE.pictures[picture].name.as_str())
    }

    /// The translated words of a picture of the table.
    fn words(&self, picture: usize) -> BTreeMap<usize, String> {
        let translated = self.places_in(picture).filter_map(|(place, word)| {
            let text = captions::tidy(&self.line(place).translation);
            (!text.is_empty() && text != self.unit(place).source).then_some((word, text))
        });
        translated.collect()
    }

    /// Saves a picture in the folder of the translation, as a model to draw another one from.
    pub fn export_picture(&self, picture: &str, is_translated: bool) -> Result<PathBuf> {
        let png = Screen::new(&self.game).picture(&self.preview_of(picture, is_translated))?.to_png();
        let names = std::iter::once(picture.to_owned()).chain((2..).map(|number| format!("{picture}-{number}")));
        let mut paths = names.map(|name| self.folder.join(format!("originals/{name}.png")));
        // Someone may be drawing over the model that was saved before.
        let is_free = |path: &PathBuf| !path.exists() || fs::read(path).is_ok_and(|known| known == png);
        let path = paths.find(is_free).expect("there is always a free name");
        self.check_folder()?;
        create_parent(&path)?;
        write_soon(png.as_slice(), &path)?;
        Ok(path)
    }

    /// Puts a PNG file in the place of a picture of the game, or says why it cannot be.
    pub fn import_picture(&mut self, picture: &str, file: &Path) -> Result<Result<(), ProblemKind>> {
        translation(&self.folder)?;
        let missing = || Error::game_file(picture, "missing");
        let (folder, stem) = picture.split_once('/').ok_or_else(missing)?;
        let name = PICTURES.into_iter().find(|&name| name == folder).ok_or_else(missing)?;
        let mut archive = Archive::open(&official(&self.game, name)?)?;
        let entry = captions::find(&archive, stem).ok_or_else(missing)?;
        let png = fs::read(file).at(file)?;
        let checked = pictures::check_size(pictures::size(&mut archive, entry)?, &png);
        let checked = checked.and_then(|()| image::decode_png(&png).map(|_| ()).map_err(ProblemKind::BadPicture));
        if let Err(problem) = checked {
            return Ok(Err(problem));
        }
        self.put_files(picture, &[(self.folder.join(format!("images/{picture}.png")), png)])?;
        let mut fingerprints = Fingerprints::read(&self.files()?)?;
        fingerprints.0.insert(picture.to_owned(), captions::fingerprint(&archive.read(entry)?));
        fingerprints.write(&self.folder)?;
        self.read_others()?;
        self.look_for_problems()?;
        Ok(Ok(()))
    }

    /// Goes back to the picture of the game.
    pub fn remove_picture(&mut self, picture: &str) -> Result<()> {
        translation(&self.folder)?;
        let mut fingerprints = Fingerprints::read(&self.files()?)?;
        if fingerprints.0.remove(picture).is_some() {
            fingerprints.write(&self.folder)?;
        }
        self.put_files(picture, &[])?;
        self.read_others()?;
        self.look_for_problems()
    }

    /// Reads what takes the place of a picture, to put it back later. Nothing if it is the one of the game.
    pub fn keep_picture(&self, picture: &str) -> Result<Option<Kept>> {
        let read = |path: PathBuf| fs::read(&path).at(&path).map(|png| (path, png));
        let files = self.files_of(picture)?.into_iter().map(read).collect::<Result<Vec<_>>>()?;
        let fingerprint = Fingerprints::read(&self.files()?)?.0.remove(picture);
        Ok((!files.is_empty()).then(|| Kept { picture: picture.to_owned(), files, fingerprint }))
    }

    /// Puts back what took the place of a picture.
    pub fn put_back(&mut self, Kept { picture, files, fingerprint }: &Kept) -> Result<()> {
        translation(&self.folder)?;
        self.put_files(picture, files)?;
        let mut fingerprints = Fingerprints::read(&self.files()?)?;
        fingerprints.0.remove(picture);
        fingerprints.0.extend(fingerprint.clone().map(|fingerprint| (picture.clone(), fingerprint)));
        fingerprints.write(&self.folder)?;
        self.read_others()?;
        self.look_for_problems()
    }

    /// Writes the files that take the place of a picture, then deletes those that did before: they stay if the
    /// new ones cannot be written.
    fn put_files(&self, picture: &str, files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
        let mut written = Vec::new();
        for (path, png) in files {
            create_parent(path)?;
            write_soon(png.as_slice(), path)?;
            written.push(path.canonicalize().at(path)?);
        }
        for path in self.files_of(picture)? {
            // Windows and macOS can give the same file with other capitals.
            if !written.contains(&path.canonicalize().at(&path)?) {
                fs::remove_file(&path).at(&path)?;
            }
        }
        Ok(())
    }

    /// The files that take the place of a picture.
    fn files_of(&self, picture: &str) -> Result<Vec<PathBuf>> {
        let files = self.files()?;
        let own = files.list("images", &["png"]).filter(|path| is_png_of(&path["images/".len()..], picture));
        Ok(own.map(|path| self.folder.join(path)).collect())
    }

    fn files(&self) -> Result<Files> {
        Files::open(&Location::new(self.folder.clone()))
    }
}

impl Others {
    fn read(game: &Game, files: &Files, folder: &Path) -> Result<(Self, Letters)> {
        let stamps = stamps(folder)?;
        let mut report = Report::default();
        let pictures = pictures::list(&|name| official(game, name), files, &mut report)?;
        let replaced = pictures.iter().filter_map(pictures::Picture::captions).collect();
        let (mut font, mut has_bad_font) = (None, false);
        for path in files.list("font", &["ttf", "otf"]) {
            let read = FontFile::new(files.read(path)?);
            has_bad_font |= read.is_none();
            font = font.or(read);
        }
        let mut system = Archive::open(&official(game, SYSTEM)?)?;
        let sheet = pictures.iter().find(|picture| picture.archive == SYSTEM && picture.name == FONTS[0]);
        let sheet = sheet.map_or_else(|| system.read_named(FONTS[0]), |picture| files.read(&picture.path))?;
        let letters = Letters::new(&mut system, Sheet::decode(FONTS[0], &sheet)?, Glyphs::default())?;
        Ok((Self { pictures, problems: report.problems, replaced, font, has_bad_font, stamps }, letters))
    }
}

impl Document {
    fn new(file: &TextFile) -> Self {
        Self {
            name: file.path.clone(),
            path: format!("text/{}.po", file.path),
            section: file.section,
            lines: vec![Line::default(); file.units.len()],
            error: None,
            stamp: None,
        }
    }

    /// Reads the file. The changes that are not saved yet stay.
    fn read(&mut self, folder: &Path, file: &TextFile) -> Result<()> {
        let path = folder.join(&self.path);
        let stamp = stamp(&path);
        let data = match fs::read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            data => data.at(&path)?,
        };
        (self.error, self.stamp) = (None, stamp);
        let entries = match String::from_utf8(data).map(|text| po::parse(&text)) {
            Ok(Ok(entries)) => entries,
            Ok(Err(error)) => {
                self.error = Some((error.line, ProblemKind::Syntax(error.mistake)));
                Vec::new()
            }
            Err(_) => {
                self.error = Some((0, ProblemKind::NotUtf8));
                Vec::new()
            }
        };
        let mut lines = vec![Line::default(); self.lines.len()];
        let numbers = file.numbers();
        let mut unknown = Vec::new();
        for entry in entries {
            match numbers.get(&entry.key()) {
                Some(&number) => {
                    lines[number] = Line {
                        former: entry.former.filter(|_| entry.draft),
                        translation: entry.translation,
                        is_draft: entry.draft,
                        ..Line::default()
                    }
                }
                None => unknown.push(entry),
            }
        }
        // The game has another text in the same place: the translation is to be looked at again.
        let mut contexts = HashMap::new();
        for (number, unit) in file.units.iter().enumerate() {
            // A place that has several texts does not tell which one changed.
            let known = contexts.entry(unit.context.as_deref()).or_insert(Some(number));
            known.take_if(|known| *known != number);
        }
        for entry in unknown.into_iter().filter(|entry| entry.context.is_some() && !entry.translation.is_empty()) {
            let number = contexts.get(&entry.context.as_deref()).copied().flatten();
            if let Some(line) = number.map(|number| &mut lines[number]).filter(|line| line.translation.is_empty()) {
                *line = Line {
                    translation: entry.translation,
                    is_draft: true,
                    former: Some(entry.source),
                    ..Line::default()
                };
            }
        }
        for (new, old) in lines.iter_mut().zip(&mut self.lines).filter(|(_, old)| old.is_changed) {
            std::mem::swap(new, old);
        }
        self.lines = lines;
        Ok(())
    }

    fn save(&mut self, folder: &Path, file: &TextFile, language: &str) -> Result<()> {
        let path = folder.join(&self.path);
        let text = match fs::read_to_string(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => text_file(file, language),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                self.error = Some((0, ProblemKind::NotUtf8));
                return Err(Error::BadText { file: self.path.clone(), line: 0 });
            }
            text => text.at(&path)?,
        };
        let entries: Vec<_> = file
            .units
            .iter()
            .zip(&self.lines)
            .map(|(unit, line)| po::Entry {
                notes: unit.notes.clone(),
                context: unit.context.clone(),
                source: unit.source.clone(),
                translation: line.translation.clone(),
                draft: line.is_draft,
                former: line.former.clone(),
                line: 0,
            })
            .collect();
        let updated = po::update(&text, &entries, |number| self.lines[number].is_changed).map_err(|error| {
            self.error = Some((error.line, ProblemKind::Syntax(error.mistake)));
            Error::BadText { file: self.path.clone(), line: error.line }
        })?;
        create_parent(&path)?;
        let is_known = self.stamp == stamp(&path);
        write_soon(updated.as_bytes(), &path)?;
        for line in &mut self.lines {
            line.is_changed = false;
            line.former.take_if(|_| !line.is_draft);
        }
        if is_known {
            self.stamp = stamp(&path);
        }
        Ok(())
    }
}

impl Speakers {
    fn new(catalog: &Catalog) -> Result<Self> {
        let is_name = |unit: &Unit| matches!(unit.target, Target::Speaker(_));
        let file = catalog.files.iter().position(|file| file.units.first().is_some_and(is_name)).unwrap_or_default();
        let names = catalog.files[file].units.iter().enumerate();
        let numbers = names.map(|(number, unit)| (unit.source.clone(), number)).collect();
        let mut first = HashMap::new();
        for file in catalog.files.iter().filter(|file| file.section == Section::Story) {
            for unit in &file.units {
                let Target::Strings(strings) = &unit.target else { continue };
                for &id in strings {
                    if let Some(name) = catalog.message(id)?.speaker {
                        first.entry(name).or_insert(id);
                    }
                }
            }
        }
        Ok(Self { file, numbers, first })
    }
}

fn stamp(path: &Path) -> Stamp {
    fs::metadata(path).ok().map(|metadata| (metadata.len(), modified(&metadata)))
}

/// The files that are not texts.
fn stamps(folder: &Path) -> Result<Vec<(String, Stamp)>> {
    let files = Files::open(&Location::new(folder.to_owned()))?;
    let pictures = files.list("images", &["png", "toml"]);
    let paths = pictures.chain(files.list("font", &["ttf", "otf"])).chain([MANIFEST]);
    Ok(paths.map(|path| (path.to_owned(), stamp(&folder.join(path)))).collect())
}

/// Whether a file `system/config.png` is for the picture `system/CONFIG`. Folders between the two do not matter.
fn is_png_of(path: &str, picture: &str) -> bool {
    let (Some((folder, rest)), Some((archive, name))) = (path.split_once('/'), picture.split_once('/')) else {
        return false;
    };
    let file = rest.rsplit('/').next().unwrap_or(rest);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    folder.eq_ignore_ascii_case(archive) && stem.eq_ignore_ascii_case(name)
}

/// A text without its capitals nor its accents, and with the quotes that keyboards have.
fn plain(text: &str, has_tags: bool) -> String {
    let mut out = String::with_capacity(text.len());
    shown(text, has_tags).for_each(|(_, c)| push_plain(c, &mut out));
    out
}

/// The characters of a text and where they are, with its tags or without them.
fn shown(text: &str, has_tags: bool) -> impl Iterator<Item = (usize, char)> {
    // Where the tag ends. A `{` without `}` is a mistake, and hides nothing.
    let mut end = 0;
    text.char_indices().filter(move |&(at, c)| {
        if c == '{' && at >= end && !has_tags {
            let rest = &text[at..];
            // `{{` is the character `{`.
            if rest.starts_with("{{") {
                end = at + 2;
                return true;
            }
            end = rest.find('}').map_or(at, |length| at + length + 1);
        }
        at >= end
    })
}

/// The same for a character. An accent alone gives nothing, and a ligature gives its letters.
fn push_plain(c: char, out: &mut String) {
    let mut push = |c: char| match c {
        '’' | '‘' => out.push('\''),
        '“' | '”' | '«' | '»' => out.push('"'),
        'œ' => out.push_str("oe"),
        'æ' => out.push_str("ae"),
        'ß' => out.push_str("ss"),
        c if c.is_whitespace() => out.push(' '),
        c => out.push(c),
    };
    decompose_compatible(c, |c| {
        if !is_combining_mark(c) {
            c.to_lowercase().for_each(&mut push);
        }
    });
}

/// Where some words are in a text, compared the way `Project::search` does it.
pub fn find_words(text: &str, words: &str) -> Option<Range<usize>> {
    let (wanted, has_tags) = (plain(words.trim(), true), words.contains('{'));
    if wanted.is_empty() {
        return None;
    }
    let mut simple = String::with_capacity(text.len());
    // The character that each byte of the plain text comes from.
    let mut origins = Vec::with_capacity(text.len());
    for (at, c) in shown(text, has_tags) {
        push_plain(c, &mut simple);
        origins.resize(simple.len(), at);
    }
    let start = simple.find(&wanted)?;
    let last = origins[start + wanted.len() - 1];
    Some(origins[start]..last + text[last..].chars().next().map_or(0, char::len_utf8))
}

fn create_parent(path: &Path) -> Result<()> {
    path.parent().map_or(Ok(()), |parent| fs::create_dir_all(parent).at(parent))
}

/// The translation of a folder.
fn translation(folder: &Path) -> Result<(Location, Info)> {
    let found = crate::translation::find(folder)?.into_iter().find(|(location, _)| location.path == folder);
    let (location, info) = found.ok_or_else(|| Error::NotATranslation(folder.to_owned()))?;
    if !folder.is_dir() {
        return Err(Error::NotATranslation(folder.to_owned()));
    }
    Ok((location, info?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, Folder};

    const SCENE: &str = "# A note.\nmsgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"« Qui est là ? »\"\n";

    struct Bench {
        folder: Folder,
        game: Game,
    }

    impl Bench {
        fn new(scene: &str) -> Self {
            let folder = Folder::temporary();
            let game = testing::game(&folder);
            testing::translation(&folder, "fr", scene);
            Self { folder, game }
        }

        fn open(&self) -> Project {
            Project::open(&self.game, &self.folder.path.join("fr"), &Progress::default()).unwrap()
        }

        fn scene(&self) -> String {
            String::from_utf8(self.folder.read("fr/text/story/SG00_01.po")).unwrap()
        }
    }

    fn place(line: usize) -> Place {
        Place { file: 0, line }
    }

    #[test]
    fn writes_and_saves_the_translations() {
        let bench = Bench::new(SCENE);
        let mut project = bench.open();
        assert_eq!(project.line(place(0)).translation, "« Qui est là ? »");
        assert_eq!(project.original(place(0)).speaker, Some("Rintaro"));
        assert_eq!((project.original(place(1)).text, project.original(place(1)).speaker), ("I open the door.", None));
        assert!(!project.is_changed());

        project.write(place(0), "« Qui est là ? »", false).unwrap();
        assert!(!project.is_changed(), "nothing is different");
        project.write(place(1), "J'ouvre la porte.", false).unwrap();
        project.write(place(2), "« Moi", true).unwrap();
        project.save().unwrap();
        assert!(!project.is_changed());
        assert_eq!(
            bench.scene(),
            format!(
                "{SCENE}\nmsgctxt \"1\"\nmsgid \"I open the door.\"\nmsgstr \"J'ouvre la porte.\"\n\n\
                 #. Mayuri\n#, fuzzy\nmsgctxt \"2\"\nmsgid \"“Me.”\"\nmsgstr \"« Moi\"\n"
            )
        );

        // A file that did not exist, and the name it gives to a character.
        let names = project.documents().iter().position(|document| document.path == "text/names.po").unwrap();
        let mayuri = project.speakers.numbers["Mayuri"];
        project.write(Place { file: names, line: mayuri }, "Mayūri", false).unwrap();
        project.save().unwrap();
        assert!(String::from_utf8(bench.folder.read("fr/text/names.po")).unwrap().contains("msgstr \"Mayūri\""));
        assert_eq!((project.speaker("Mayuri"), project.speaker("Rintaro")), ("Mayūri", "Rintaro"));
        let coverage = bench.open().coverage(0);
        assert_eq!((coverage.translated, coverage.total), (7 + 12, 7 + 12 + 2));
    }

    #[test]
    fn says_what_is_wrong_while_someone_types() {
        let bench = Bench::new("");
        let mut project = bench.open();
        let mut problem = |text: &str| {
            project.write(place(1), text, false).unwrap();
            project.line(place(1)).problem.clone()
        };
        assert_eq!(problem("J'ouvre"), None);
        assert_eq!(problem("Où ça ?"), None, "the letters it needs join the font");
        assert_eq!(problem("{tip}Où"), Some(ProblemKind::UnclosedTag("tip".into())));
        assert_eq!(problem("漢"), Some(ProblemKind::MissingCharacter('漢')));
        assert!(matches!(problem(&"mot ".repeat(120)), Some(ProblemKind::DialogueTooLong { room: 4, .. })));
        assert_eq!(problem(""), None);
        // Whatever is typed can be drawn.
        for text in ["", "{", "{tip}Où", "漢", "a\nb\nc\nd\ne\nf"] {
            project.write(place(1), text, true).unwrap();
            project.draw(place(1), true).unwrap();
        }
    }

    #[test]
    fn joins_the_changes_made_elsewhere() {
        let bench = Bench::new(SCENE);
        let mut project = bench.open();
        project.write(place(1), "J'ouvre.", false).unwrap();
        let longer = SCENE.replace("là ?", "là, à cette heure ?");
        bench.folder.write("fr/text/story/SG00_01.po", &longer);
        assert!(project.refresh().0);
        assert_eq!(project.line(place(0)).translation, "« Qui est là, à cette heure ? »");
        assert_eq!(project.line(place(1)).translation, "J'ouvre.");
        assert!(!project.refresh().0);
        project.save().unwrap();
        assert!(bench.scene().starts_with(&longer) && bench.scene().contains("J'ouvre."));
        assert!(!project.refresh().0, "its own changes are known");

        // A file with a mistake is not touched.
        bench.folder.write("fr/text/story/SG00_01.po", "msgid \"broken");
        assert!(project.refresh().0);
        assert_eq!(project.documents()[0].error, Some((1, ProblemKind::Syntax(po::Mistake::Quotes))));
        project.write(place(1), "Je sors.", false).unwrap();
        assert!(matches!(project.save(), Err(Error::BadText { line: 1, .. })));
        assert_eq!(project.changes(), 1);
        assert_eq!(bench.scene(), "msgid \"broken");
        assert!(project.is_changed());
        bench.folder.write("fr/text/story/SG00_01.po", SCENE);
        assert!(project.refresh().0);
        project.save().unwrap();
        assert!(bench.scene().starts_with(SCENE) && bench.scene().contains("Je sors."));
    }

    #[test]
    fn a_text_that_the_game_changed_is_to_be_looked_at_again() {
        let old = SCENE.replace("Who is it?", "Who is this?");
        let bench = Bench::new(&old);
        let mut project = bench.open();
        let line = project.line(place(0));
        assert_eq!((line.translation.as_str(), line.is_draft), ("« Qui est là ? »", true));
        assert_eq!(line.former(), Some("“Who is this?”"));
        assert_eq!(project.coverage(0).translated, 0);
        project.save().unwrap();
        assert_eq!(bench.scene(), old, "nothing changed yet");

        project.write(place(0), "« Qui est-ce ? »", false).unwrap();
        project.save().unwrap();
        assert_eq!(bench.scene(), SCENE.replace("est là", "est-ce"));
        assert_eq!((project.line(place(0)).former(), bench.open().line(place(0)).former()), (None, None));
    }

    #[test]
    fn draws_the_texts_where_the_game_shows_them() {
        let bench = Bench::new(SCENE);
        let mut project = bench.open();
        assert!(project.has_screen(place(0)));
        assert_eq!(project.shot(place(0)).unwrap().layers.len(), 1);
        let [official, translated] = [false, true].map(|is_translated| project.draw(place(0), is_translated).unwrap());
        assert_eq!((official.image.width, official.left), (1920, 0));
        assert_ne!(official.image, translated.image);
        // A line without translation shows the official text.
        assert_eq!(project.draw(place(1), true).unwrap(), project.draw(place(1), false).unwrap());

        // A text that no menu shows.
        let place = Place { file: project.speakers.file, line: 0 };
        project.speakers.first.clear();
        assert!(!project.has_screen(place));
        assert!(project.draw(place, false).unwrap().image.width < 1920);
        let preview = project.preview(place, false).unwrap();
        let drawn = Screen::new(&bench.game).draw(&preview, (4000, 4000)).unwrap();
        assert_eq!(preview.page(), Some((drawn.width, drawn.height)));
    }

    #[test]
    fn finds_words_across_the_tags() {
        let part = |text: &str, words: &str| find_words(text, words).map(|range| text[range].to_owned());
        assert_eq!(part("la {em}porte{/em} du labo", "porte du labo").as_deref(), Some("porte{/em} du labo"));
        assert_eq!(part("la {em}porte{/em} du labo", "la porte").as_deref(), Some("la {em}porte"));
        assert_eq!(part("quelqu’{em}un{/em}", "quelqu'un").as_deref(), Some("quelqu’{em}un"));
        assert_eq!(part("la {em}porte{/em}", "{em}").as_deref(), Some("{em}"));
        assert_eq!(part("la {em}porte{/em}", "em"), None, "a tag is not a word");
        assert_eq!(part("la {em porte", "porte").as_deref(), Some("porte"), "a mistake hides nothing");
        assert_eq!(part("{{a} b", "a} b").as_deref(), Some("a} b"));
        assert_eq!(part("Un Cœur battant", "coeur b").as_deref(), Some("Cœur b"));
        assert_eq!(part("Un cœur battant", "cœur").as_deref(), Some("cœur"));
        assert_eq!(part("Un cœur battant", "oe").as_deref(), Some("œ"));
        assert_eq!(part("Straße", "strasse").as_deref(), Some("Straße"));
    }

    #[test]
    fn finds_words_and_keeps_notes() {
        let bench = Bench::new(SCENE);
        let mut project = bench.open();
        project.write(place(1), "J’ouvre à l’ÉTÉ.", false).unwrap();
        assert_eq!(project.search("who IS"), [place(0)]);
        assert_eq!(project.search("l'ete"), [place(1)]);
        assert_eq!(project.search("\"qui est"), [], "a quote and its space are not the same");
        assert_eq!(project.search("est la"), [place(0)]);
        assert!(project.search("  ").is_empty() && project.search("nothing like this").is_empty());

        let found = |text: &'static str, words: &str| find_words(text, words).map(|place| &text[place]);
        assert_eq!(found("Le choix de Steins Gate", "STEINS g"), Some("Steins G"));
        assert_eq!(found("« Là, l’Été ! »", "l'ete"), Some("l’Été"));
        assert_eq!(found("Un œuf", "f"), Some("f"));
        assert_eq!([found("Rien", "tout"), found("Rien", " ")], [None; 2]);

        assert_eq!(project.notes().unwrap(), "");
        project.set_notes("Okabe says « tu » to everyone.").unwrap();
        assert_eq!(bench.open().notes().unwrap(), "Okabe says « tu » to everyone.");
    }

    #[test]
    fn replaces_a_picture_and_goes_back() {
        let bench = Bench::new("");
        let mut project = bench.open();
        let mut screen = Screen::new(&bench.game);
        let picture = |project: &Project| {
            let pictures = project.pictures("system").unwrap();
            pictures.into_iter().find(|picture| picture.name == "system/SIGN").unwrap()
        };
        let sign = picture(&project);
        assert_eq!((sign.size, sign.has_words, sign.own, sign.problem), ((320, 160), true, None, None));
        assert!(project.pictures("elsewhere").unwrap().is_empty());

        // The words of the picture are texts like the others.
        let is_on_the_sign = |place: &Place| project.original(*place).context == Some("Door");
        let words = project.search("OPEN").into_iter().find(is_on_the_sign).unwrap();
        let official = screen.draw(&project.preview(words, true).unwrap(), (320, 160)).unwrap();
        assert_eq!(project.words_in("system/SIGN").len(), 2);
        assert!(project.words_in("system/SIGN").contains(&words) && project.words_in("system/TITLE").is_empty());
        let are_listed_once = |picture: &str| project.words_in(picture).is_sorted_by(|a, b| a < b);
        assert!(TABLE.pictures.iter().all(|picture| are_listed_once(&picture.name)));
        project.write(words, "OUVERT", false).unwrap();
        assert_ne!(screen.draw(&project.preview(words, true).unwrap(), (320, 160)).unwrap(), official);
        assert_eq!(screen.draw(&project.preview(words, false).unwrap(), (320, 160)).unwrap(), official);
        project.write(words, &"OUVERT ".repeat(6), false).unwrap();
        assert!(matches!(project.line(words).problem, Some(ProblemKind::WordsTooLong(_))));

        // The model to draw from has the translated words.
        project.write(words, "OUVERT", false).unwrap();
        let model = project.export_picture("system/SIGN", true).unwrap();
        assert!(model.ends_with("originals/system/SIGN.png"));
        // What someone draws over a model stays, whatever is saved next.
        let save = |project: &Project| project.export_picture("system/SIGN", false).unwrap();
        assert!(save(&project).ends_with("originals/system/SIGN-2.png"));
        assert!(save(&project).ends_with("originals/system/SIGN-2.png"), "it is the same one");
        let small = bench.folder.path.join("small.png");
        fs::write(&small, image::encode_png(4, 4, &[9; 64])).unwrap();
        let refused = project.import_picture("system/SIGN", &small).unwrap();
        assert_eq!(refused, Err(ProblemKind::PictureSize((320, 160), (4, 4))));

        project.import_picture("system/SIGN", &model).unwrap().unwrap();
        assert_eq!(picture(&project).own, Some(bench.folder.path.join("fr/images/system/SIGN.png")));
        assert!(project.has_pictures());
        assert_eq!(project.coverage(words.file).translated, 4 + 6, "the picture has all its words");
        assert!(bench.open().line(words).problem.is_none());

        // Another version of the game has another picture there.
        bench.folder.write("fr/images/fingerprints.toml", format!("\"system/SIGN\" = \"{}\"", "0".repeat(64)));
        assert!(project.refresh().0);
        assert_eq!(picture(&project).problem, Some(ProblemKind::PictureChanged("system/SIGN".into())));
        project.import_picture("system/SIGN", &model).unwrap().unwrap();
        assert_eq!(picture(&project).problem, None);

        assert!(project.keep_picture("system/TITLE").unwrap().is_none());
        let kept = project.keep_picture("system/SIGN").unwrap().unwrap();
        let files = ["images/system/SIGN.png", "images/fingerprints.toml"].map(|path| format!("fr/{path}"));
        let written = files.each_ref().map(|path| bench.folder.read(path));
        // The disk refuses the new picture: the former one is still there.
        let in_the_way = bench.folder.path.join("fr/images/system/SIGN.tmp");
        fs::create_dir(&in_the_way).unwrap();
        assert!(project.import_picture("system/SIGN", &save(&project)).is_err());
        assert_eq!(files.each_ref().map(|path| bench.folder.read(path)), written);
        fs::remove_dir(&in_the_way).unwrap();
        project.remove_picture("system/SIGN").unwrap();
        project.put_back(&kept).unwrap();
        assert_eq!(files.each_ref().map(|path| bench.folder.read(path)), written);
        assert_eq!(picture(&project).problem, None);

        project.remove_picture("system/SIGN").unwrap();
        assert!(!project.has_pictures());
        assert_eq!(picture(&project), Picture { own: None, ..picture(&project) });
        assert!(!bench.folder.path.join("fr/images/system/SIGN.png").exists());
        assert_eq!(bench.folder.read("fr/images/fingerprints.toml").iter().filter(|&&byte| byte == b'=').count(), 0);
    }
}
