//! A translation open in the studio: its texts, what is wrong with them, and how the game shows them.

mod menus;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use unicode_normalization::char::{decompose_compatible, is_combining_mark};

pub(crate) use self::menus::Menus;
pub use self::menus::{Menu, Spot};
use crate::captions::{self, TABLE};
use crate::catalog::{Catalog, Finder, Section, Target, TextFile, Unit, alphabet_of_name};
use crate::charset::{FIXED_WIDTH, Style};
use crate::drawing::Fonts;
use crate::edition::Edition;
use crate::error::{At, Error, Result};
use crate::format;
use crate::game::Game;
use crate::glyphs::Glyphs;
use crate::install::{official, write_soon};
use crate::launcher::LauncherPainter;
use crate::letters::{BOX_PICTURE, Letters, Overlay};
use crate::markup::{self, Piece};
use crate::mpk::Archive;
use crate::patch::{FONTS, PICTURES, SYSTEM, letters_of_the_game};
use crate::pictures::{self, Fingerprints};
use crate::po;
use crate::progress::Progress;
use crate::report::{Coverage, Problem, ProblemKind, Report};
use crate::sc3::Tokens;
use crate::scene::Shot;
use crate::screen::{Preview, Screen, Shown};
use crate::snapshot::{Stamp, stamp};
use crate::template::{entry, text_file};
use crate::texts;
use crate::translation::{Files, Info, Location, MANIFEST, NOTES, pack};

/// Width of the texts whose place on the screen is not known, in units of the font.
const PAGE_WIDTH: u32 = 900;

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
    /// What helps to translate it, on a line each.
    pub notes: &'a str,
    /// The most lines it can take, and the most letters on each, when the game keeps a place of a given size for it.
    pub room: Option<(usize, u32)>,
}

/// The translation of a text. The game has 33 000 texts: it is kept small.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub translation: Box<str>,
    /// Not finished: the game keeps the official text.
    pub is_draft: bool,
    pub problem: Option<Box<ProblemKind>>,
    former: Option<Box<str>>,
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
    /// Some lines are not saved yet. The window asks for it with each of its pictures.
    is_changed: bool,
    /// The file when it was read.
    stamp: Stamp,
}

/// A picture of the game, for the translator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Its archive and its name: `system/CONFIG`.
    pub name: String,
    /// The screen of the game that has it, if its words are among the texts to translate.
    pub screen: Option<&'static str>,
    /// The file of the translation that takes its place, or would without its problem.
    pub own: Option<PathBuf>,
    pub problem: Option<ProblemKind>,
}

impl Picture {
    /// Whether the one of the translation is in its place.
    pub fn is_replaced(&self) -> bool {
        self.own.is_some() && self.problem.is_none()
    }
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
    /// What draws the window of the launcher.
    painter: Option<Arc<dyn LauncherPainter>>,
}

/// The files of the translation that are not texts.
#[derive(Default)]
struct Others {
    pictures: Vec<pictures::Picture>,
    /// What is wrong with the pictures left out.
    problems: Vec<Problem>,
    /// The pictures with words that have another one in their place.
    replaced: BTreeSet<usize>,
    fonts: Fonts,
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
}

impl Project {
    /// Reads the texts of the game and those of a translation, which must be a folder.
    pub fn open(game: &Game, folder: &Path, progress: &Progress) -> Result<Self> {
        progress.stage(0.0, 1.0, 4);
        let catalog = Catalog::read(game)?;
        progress.advance(1)?;
        let (location, info) = translation(folder)?;
        info.check_edition(catalog.edition)?;
        let files = Files::open(&location)?;
        let (others, letters) = Others::read(game, &files, catalog.edition)?;
        progress.advance(1)?;

        let mut documents: Vec<_> = catalog.files.iter().map(Document::new).collect();
        for (document, path) in documents.iter_mut().zip(catalog.choose(files.list("text", &["po"]))) {
            document.path = path.map_or_else(|| document.path.clone(), str::to_owned);
        }
        for (document, file) in documents.iter_mut().zip(&catalog.files) {
            document.read(&files, file)?;
        }
        let (speakers, menus) = (Speakers::new(&catalog), Menus::new(&catalog));
        progress.advance(1)?;
        let (game, folder, shots) = (game.clone(), location.path, HashMap::new());
        let painter = None;
        let mut project =
            Self { game, folder, info, catalog, documents, letters, speakers, menus, others, shots, painter };
        project.look_for_problems()?;
        progress.advance(1)?;
        Ok(project)
    }

    /// Shows the pages of the launcher with this. Without it, there are only their texts.
    pub fn draw_the_launcher_with(&mut self, painter: Arc<dyn LauncherPainter>) {
        self.painter = Some(painter);
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The fonts that the translation adds.
    pub fn fonts(&self) -> &Fonts {
        &self.others.fonts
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
        // Only this file is known: the others may have changed since they were read.
        let stamp = self.files()?.stamp(MANIFEST);
        if let Some((_, known)) = self.others.stamps.iter_mut().find(|(path, _)| path == MANIFEST) {
            *known = stamp;
        }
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
        let (unit, section) = (self.unit(place), self.catalog.files[place.file].section);
        let speaks = section == Section::Story && unit.context.is_some();
        let speaker = unit.notes.lines().next().filter(|_| speaks);
        let room = match unit.target {
            Target::Lines(lines) => Some((lines.available, lines.width / FIXED_WIDTH)),
            _ => None,
        };
        let notes = if speaks { "" } else { unit.notes };
        Original { text: unit.source, speaker, context: unit.context, notes, room }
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
        let mut coverage = Coverage::default();
        for place in texts {
            let (unit, line) = (self.unit(place), self.line(place));
            let is_ignored = line.problem.as_deref().is_some_and(ProblemKind::is_ignored);
            let is_translated = line.is_done() && !is_ignored || texts::is_replaced(&unit, &self.others.replaced);
            coverage.add(unit.letters, is_translated);
        }
        coverage
    }

    /// Changes a translation. It goes to the disk with `save`.
    pub fn write(&mut self, place: Place, translation: &str, is_draft: bool) -> Result<()> {
        let document = &mut self.documents[place.file];
        let line = &mut document.lines[place.line];
        if (&*line.translation, line.is_draft) == (translation, is_draft) {
            return Ok(());
        }
        line.translation = translation.into();
        line.is_draft = is_draft;
        line.is_changed = true;
        document.is_changed = true;
        self.check(place)
    }

    /// Gives a place in the font to the letters of all the translations.
    fn learn_letters(&mut self) -> Result<()> {
        let translations = self.documents.iter().enumerate().flat_map(|(file, document)| {
            let lines = document.lines.iter().enumerate().filter(|(_, line)| !line.translation.is_empty());
            lines.map(move |(number, line)| (file, number, &*line.translation))
        });
        let glyphs = texts::plan(&self.catalog, translations, self.letters.sheet(), &self.others.fonts)?;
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
        // Someone who has just added a font is not told to add one.
        if self.others.has_bad_font {
            problem = problem.map(|problem| match problem {
                ProblemKind::MissingCharacter(_) | ProblemKind::NoFontForWords => ProblemKind::BadFont,
                problem => problem,
            });
        }
        self.documents[place.file].lines[place.line].problem = problem.map(Box::new);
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
            fonts: &self.others.fonts,
            replaced: &self.others.replaced,
        };
        texts::check(&checks, file, &file.unit(place.line), translation)
    }

    /// The texts that contain some words, in the original or in the translation. Capitals, accents and
    /// tags do not matter, unless a tag is looked for.
    pub fn search(&self, words: &str) -> Vec<Place> {
        let (wanted, has_tags) = (plain(words.trim(), true), words.contains('{'));
        let (mut found, mut simple) = (Vec::new(), String::new());
        if wanted.is_empty() {
            return found;
        }
        let mut has_them = |text: &str| {
            simple.clear();
            shown(text, has_tags).for_each(|(_, c)| push_plain(c, &mut simple));
            simple.contains(&wanted)
        };
        for (file, (texts, document)) in self.catalog.files.iter().zip(&self.documents).enumerate() {
            for (line, (unit, translated)) in texts.units().zip(&document.lines).enumerate() {
                if has_them(unit.source) || has_them(&translated.translation) {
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
        self.info.is_in(file)
    }

    /// Usual name of this file.
    pub fn file_name(&self) -> String {
        self.info.file_name()
    }

    pub fn is_changed(&self) -> bool {
        self.documents.iter().any(|document| document.is_changed)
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
            if document.is_changed {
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
        let files = self.files()?;
        // Translators move their files.
        for (document, path) in self.documents.iter_mut().zip(self.catalog.choose(files.list("text", &["po"]))) {
            if let Some(path) = path.filter(|path| *path != document.path) {
                (document.path, document.stamp) = (path.to_owned(), None);
            }
        }
        let (mut changed, mut result) = (Vec::new(), Ok(()));
        for (number, (document, file)) in self.documents.iter_mut().zip(&self.catalog.files).enumerate() {
            if document.stamp != files.stamp(&document.path) {
                match document.read(&files, file) {
                    Ok(()) => changed.push(number),
                    Err(error) => result = result.and(Err(error)),
                }
            }
        }
        *has_changed = !changed.is_empty();
        for &file in &changed {
            self.look_for_problems_in(file)?;
        }
        if self.others.stamps != stamps(&files) {
            self.read_others(&files)?;
            *has_changed = true;
        }
        result
    }

    /// Reads the files that are not texts, then looks for what they change in the texts.
    fn read_others(&mut self, files: &Files) -> Result<()> {
        let info = translation(&self.folder)?.1;
        if letters_in(&stamps(files)).eq(letters_in(&self.others.stamps)) {
            self.others.read_pictures(&self.game, files, self.catalog.edition)?;
            self.info = info;
            // The other texts have the same letters as before.
            return self.check_the_words();
        }
        (self.others, self.letters) = Others::read(&self.game, files, self.catalog.edition)?;
        self.info = info;
        self.look_for_problems()
    }

    /// Looks for what is wrong with the words of the pictures.
    fn check_the_words(&mut self) -> Result<()> {
        let words: BTreeSet<_> = self.menus.words.values().copied().collect();
        words.into_iter().try_for_each(|place| self.check(place))
    }

    /// A picture of the translation could not be read when it was drawn: only its first bytes were known until then. It
    /// is left out until its file changes, as it will be in the game. Tells whether it is one of those in place.
    pub fn leave_out(&mut self, file: &str) -> Result<bool> {
        let is_it = |own: &pictures::Picture| self.folder.join(&own.path).display().to_string() == file;
        let Some(at) = self.others.pictures.iter().position(is_it) else { return Ok(false) };
        let own = self.others.pictures.remove(at);
        self.others.problems.push(Problem { file: own.path, line: 0, kind: ProblemKind::BadPicture(String::new()) });
        self.others.look_at_the_words(self.catalog.edition);
        self.check_the_words()?;
        Ok(true)
    }

    fn unit(&self, place: Place) -> Unit<'_> {
        self.catalog.files[place.file].unit(place.line)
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
        if let Target::Words(places) = self.unit(place).target {
            let &(picture, words) = places.first().expect("some words are at least in one picture");
            let table = &TABLE.pictures[picture];
            let shown = self.shown(&table.name, is_translated);
            // The words of another picture may be anywhere.
            let focus = shown.own.is_none().then(|| table.words[words].at);
            return Ok(Preview::of_picture(Shown { focus, ..shown }, Vec::new()));
        }
        let text = self.draw(place, is_translated)?;
        Ok(match self.shot(place) {
            Some(shot) => Preview::of_scene(shot.clone(), text),
            None => Preview::of_page(text),
        })
    }

    /// What the screen shows behind a text, when it is known.
    fn shot(&mut self, place: Place) -> Option<&Shot> {
        let id = match self.unit(place).target {
            Target::Strings(id, _) if self.catalog.files[place.file].section == Section::Story => *id,
            Target::Speaker(id, _) => *id,
            _ => return None,
        };
        self.shot_at(id.script(), id.index())
    }

    /// Puts a text where the game shows it.
    fn draw(&self, place: Place, is_translated: bool) -> Result<Overlay> {
        let (unit, line) = (self.unit(place), self.line(place));
        let text = if is_translated && !line.translation.is_empty() { &line.translation } else { unit.source };
        // While a tag is being written, it is shown as it is.
        let read = |text: &str, alphabet| texts::read(&unit, text, alphabet).unwrap_or_else(|_| menus::plain(text));
        let picture = || self.shown(BOX_PICTURE, is_translated);
        match unit.target {
            Target::Speaker(id, _) => {
                let message = self.catalog.message(*id)?;
                let edition = self.catalog.edition;
                let alphabet = |name| alphabet_of_name(name, edition);
                let name = read(text, message.speaker.map_or(edition.alphabet(Style::Proportional), alphabet));
                let said = read(&message.text(), message.alphabet);
                Ok(self.letters.scene(&message, Some(&name), &said, &picture()))
            }
            Target::Lines(lines) => {
                let alphabet = self.catalog.message(lines.first)?.alphabet;
                Ok(self.letters.page(&read(text, alphabet), alphabet.style, lines.width).into())
            }
            Target::Strings(id, _) | Target::Title { title: id, .. } => {
                let message = self.catalog.message(*id)?;
                let pieces = read(text, message.alphabet);
                if self.catalog.files[place.file].section != Section::Story {
                    return Ok(self.letters.page(&pieces, message.alphabet.style, PAGE_WIDTH).into());
                }
                let name = message.speaker.map(|name| {
                    let translated = is_translated.then(|| self.translated_name(name)).flatten();
                    translated.unwrap_or_else(|| markup::glyphs(name).map(Piece::Glyph).collect())
                });
                Ok(self.letters.scene(&message, name.as_deref(), &pieces, &picture()))
            }
            Target::Launcher(_) => Ok(self.letters.page(&menus::plain(text), Style::Proportional, PAGE_WIDTH).into()),
            Target::Words(_) => unreachable!("words are drawn in their picture"),
            Target::Nowhere => unreachable!("a draft is for the version of the game"),
        }
    }

    fn translated_name(&self, name: Tokens) -> Option<Vec<Piece>> {
        let names = &self.catalog.files[self.speakers.file];
        let has_it = |id| self.catalog.message(id).is_ok_and(|message| message.speaker == Some(name));
        let is_it = |unit: Unit| matches!(unit.target, Target::Speaker(id, _) if has_it(*id));
        let line = names.units().position(is_it)?;
        let translation = &self.documents[self.speakers.file].lines[line];
        let pieces = || {
            texts::read(&names.unit(line), &translation.translation, alphabet_of_name(name, self.catalog.edition)).ok()
        };
        translation.is_done().then(pieces).flatten()
    }

    /// The pictures of an archive of the game: `system`, `manual`, `bg`, `chara` or `mask`.
    pub fn pictures(&self, archive: &str) -> Result<Vec<Picture>> {
        let Some(name) = PICTURES.into_iter().find(|&name| name == archive) else { return Ok(Vec::new()) };
        let archive = Archive::open(&official(&self.game, name)?)?;
        let is_picture = |extension: &str| matches!(extension.to_uppercase().as_str(), "DDS" | "PNG");
        let files = archive.entries().iter().map(|entry| entry.name.as_str());
        let pictures = files.filter(|file| file.rsplit_once('.').is_some_and(|(_, extension)| is_picture(extension)));
        Ok(pictures.map(|file| self.describe(pictures::key(name, file))).collect())
    }

    /// Width and height of a picture of the game. The list of the pictures does without them: on a hard disk, it would
    /// take seconds to go to each of them.
    pub fn size_of(&self, picture: &str) -> Result<(usize, usize)> {
        let (mut archive, entry) = self.find_picture(picture)?;
        pictures::size(&mut archive, entry)
    }

    fn find_picture(&self, picture: &str) -> Result<(Archive, usize)> {
        let missing = || Error::game_file(picture, "missing");
        let (folder, stem) = picture.split_once('/').ok_or_else(missing)?;
        let name = PICTURES.into_iter().find(|&name| name == folder).ok_or_else(missing)?;
        let archive = Archive::open(&official(&self.game, name)?)?;
        let entry = captions::find(&archive, stem).ok_or_else(missing)?;
        Ok((archive, entry))
    }

    /// Whether some pictures take the place of those of the game.
    pub fn has_pictures(&self) -> bool {
        !self.others.pictures.is_empty()
    }

    fn describe(&self, name: String) -> Picture {
        let own = self.others.pictures.iter().find(|own| own.key() == name).map(|own| own.path.as_str());
        let is_same = |path: &str| path.strip_prefix("images/").is_some_and(|path| is_png_of(path, &name));
        let problem = self.others.problems.iter().find(|problem| is_same(&problem.file));
        let own = own.or(problem.map(|problem| problem.file.as_str())).map(|path| self.folder.join(path));
        let screen = self.catalog.pictures.numbered(&name).map(|(_, picture)| picture.screen.as_str());
        Picture { screen, own, problem: problem.map(|problem| problem.kind.clone()), name }
    }

    /// A picture of the game, or what the translation makes of it.
    pub fn preview_of(&self, picture: &str, is_translated: bool) -> Preview {
        Preview::of_picture(self.shown(picture, is_translated), Vec::new())
    }

    fn shown(&self, picture: &str, is_translated: bool) -> Shown {
        let own = self.others.pictures.iter().find(|own| is_translated && own.key() == picture);
        let known = self.catalog.pictures.numbered(picture).filter(|_| is_translated);
        let words = known.map(|(number, _)| self.words(number));
        Shown {
            table: self.catalog.pictures.clone(),
            name: picture.to_owned(),
            own: own.map(|own| self.folder.join(&own.path)),
            words: Arc::new(words.unwrap_or_default()),
            fonts: self.others.fonts.clone(),
            focus: None,
        }
    }

    /// The texts that are words of a picture. A picture can show the same text twice.
    pub fn words_in(&self, picture: &str) -> Vec<Place> {
        let places = self.catalog.pictures.numbered(picture).into_iter().flat_map(|(number, _)| self.places_in(number));
        places.map(|(place, _)| place).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// The texts of a picture of the table, and which of its words they are.
    fn places_in(&self, picture: usize) -> impl Iterator<Item = (Place, usize)> {
        let words = 0..TABLE.pictures[picture].words.len();
        words.filter_map(move |word| Some((*self.menus.words.get(&(picture, word))?, word)))
    }

    /// The pictures that show a text: their names, and the screens where the player sees them.
    pub fn pictures_with(&self, place: Place) -> impl Iterator<Item = (&str, &str)> {
        let words = if let Target::Words(words) = self.unit(place).target { &**words } else { &[] };
        words.iter().map(|&(picture, _)| (&*TABLE.pictures[picture].name, &*TABLE.pictures[picture].screen))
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
        let png = Screen::new(&self.game).export(&self.shown(picture, is_translated))?;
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
        let (mut archive, entry) = self.find_picture(picture)?;
        let png = fs::read(file).at(file)?;
        let checked = pictures::check_size(pictures::size(&mut archive, entry)?, &png);
        let checked = checked.and_then(|()| format::check_png(&png).map_err(ProblemKind::BadPicture));
        if let Err(problem) = checked {
            return Ok(Err(problem));
        }
        self.put_files(picture, &[(self.folder.join(format!("images/{picture}.png")), png)])?;
        let mut fingerprints = Fingerprints::read(&self.files()?)?;
        fingerprints.0.insert(picture.to_owned(), pictures::fingerprint_of(&mut archive, entry)?);
        fingerprints.write(&self.folder)?;
        self.read_others(&self.files()?)?;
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
        self.read_others(&self.files()?)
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
        self.read_others(&self.files()?)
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
    fn read(game: &Game, files: &Files, edition: Edition) -> Result<(Self, Letters)> {
        let mut others = Self::default();
        others.read_pictures(game, files, edition)?;
        for path in files.list("font", &["ttf", "otf"]) {
            others.has_bad_font |= !others.fonts.add(path, files.read(path)?);
        }
        let own = others.pictures.iter().find(|picture| picture.archive == SYSTEM && picture.name == FONTS[0]);
        let data = own.map(|own| Ok::<_, Error>((own.path.as_str(), files.read(&own.path)?))).transpose()?;
        let sheet = letters_of_the_game(game, data, edition)?;
        let letters = Letters::new(sheet, own.map(|own| files.folder().join(&own.path)), Glyphs::of_the_game(edition));
        Ok((others, letters))
    }

    fn read_pictures(&mut self, game: &Game, files: &Files, edition: Edition) -> Result<()> {
        let mut report = Report::default();
        self.pictures = pictures::list(game, files, None, &mut report)?;
        self.look_at_the_words(edition);
        (self.problems, self.stamps) = (report.problems, stamps(files));
        Ok(())
    }

    fn look_at_the_words(&mut self, edition: Edition) {
        self.replaced = self.pictures.iter().filter_map(|picture| picture.captions(edition)).collect();
    }
}

impl Document {
    fn new(file: &TextFile) -> Self {
        Self {
            name: file.path.clone(),
            path: format!("text/{}.po", file.path),
            section: file.section,
            lines: vec![Line::default(); file.len()],
            error: None,
            is_changed: false,
            stamp: None,
        }
    }

    /// Reads the file. The changes that are not saved yet stay.
    fn read(&mut self, files: &Files, file: &TextFile) -> Result<()> {
        let (path, stamp) = (files.folder().join(&self.path), files.stamp(&self.path));
        let data = match fs::read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            data => data.at(&path)?,
        };
        (self.error, self.stamp) = (None, stamp);
        let text = String::from_utf8(data).unwrap_or_else(|_| {
            self.error = Some((0, ProblemKind::NotUtf8));
            String::new()
        });
        let entries = po::parse(&text).unwrap_or_else(|error| {
            self.error = Some((error.line, ProblemKind::Syntax(error.mistake)));
            Vec::new()
        });
        let mut lines = vec![Line::default(); self.lines.len()];
        let mut known = Finder::new(file);
        let mut unknown = Vec::new();
        for entry in &entries {
            let Some(number) = known.find(entry.key()) else {
                unknown.push(entry);
                continue;
            };
            let former = entry.former.as_deref().filter(|_| entry.draft).map(Into::into);
            let translation = entry.translation.as_ref().into();
            lines[number] = Line { translation, is_draft: entry.draft, former, ..Line::default() };
        }
        // The game has another text in the same place: the translation is to be looked at again.
        for entry in unknown.into_iter().filter(|entry| entry.context.is_some() && !entry.translation.is_empty()) {
            let is_there = |unit: &Unit| unit.context == entry.context.as_deref();
            let mut places = file.units().enumerate().filter(|(_, unit)| is_there(unit)).map(|(number, _)| number);
            // A place that has several texts does not tell which one changed.
            let number = places.next().filter(|_| places.next().is_none());
            if let Some(line) = number.map(|number| &mut lines[number]).filter(|line| line.translation.is_empty()) {
                let (translation, former) = (entry.translation.as_ref().into(), Some(entry.source.as_ref().into()));
                *line = Line { translation, is_draft: true, former, ..Line::default() };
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
        let entries = file.units().zip(&self.lines).map(|(unit, line)| po::Entry {
            translation: line.translation.as_ref().into(),
            draft: line.is_draft,
            former: line.former.as_deref().map(Into::into),
            ..entry(unit)
        });
        let entries: Vec<_> = entries.collect();
        let updated = po::update(&text, &entries, |number| self.lines[number].is_changed).map_err(|error| {
            self.error = Some((error.line, ProblemKind::Syntax(error.mistake)));
            Error::BadText { file: self.path.clone(), line: error.line }
        })?;
        create_parent(&path)?;
        let is_known = self.stamp == stamp(&path);
        write_soon(updated.as_bytes(), &path)?;
        self.is_changed = false;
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
    fn new(catalog: &Catalog) -> Self {
        let is_name = |unit: Unit| matches!(unit.target, Target::Speaker(..));
        let file = catalog.files.iter().position(|file| file.units().next().is_some_and(is_name)).unwrap_or_default();
        let names = catalog.files[file].units().enumerate();
        Self { file, numbers: names.map(|(number, unit)| (unit.source.to_owned(), number)).collect() }
    }
}

/// The files that are not texts.
fn stamps(files: &Files) -> Vec<(String, Stamp)> {
    let pictures = files.list("images", &["png", "toml"]);
    let paths = pictures.chain(files.list("font", &["ttf", "otf"])).chain([MANIFEST]);
    paths.map(|path| (path.to_owned(), files.stamp(path))).collect()
}

/// The files among them that change the letters: the fonts, and the sheet of the game if there is another one.
fn letters_in(stamps: &[(String, Stamp)]) -> impl Iterator<Item = &(String, Stamp)> {
    let sheet = pictures::key(SYSTEM, FONTS[0]);
    let is_sheet = move |path: &str| path.strip_prefix("images/").is_some_and(|path| is_png_of(path, &sheet));
    stamps.iter().filter(move |(path, _)| path.starts_with("font/") || is_sheet(path))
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
    /// What this tag has first is a part of the text. How it is read is not.
    const RUBY: &str = "{ruby ";
    // Where the tag ends. A `{` without `}` is a mistake, and hides nothing.
    let (mut end, mut is_ruby) = (0, false);
    text.char_indices().filter(move |&(at, c)| {
        if at >= end && !has_tags && (c == '{' || c == '|' && is_ruby) {
            let rest = &text[at..];
            // `{{` is the character `{`.
            if rest.starts_with("{{") {
                end = at + 2;
                return true;
            }
            is_ruby = rest.starts_with(RUBY);
            let last = rest.find('}').map_or(at, |length| at + length + 1);
            end = if is_ruby { at + RUBY.len() } else { last };
        }
        at >= end
    })
}

/// The same for a character. An accent alone gives nothing, and a ligature gives its letters.
fn push_plain(c: char, out: &mut String) {
    if c.is_ascii() {
        out.push(if c.is_whitespace() { ' ' } else { c.to_ascii_lowercase() });
        return;
    }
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
        assert_eq!(&*project.line(place(0)).translation, "« Qui est là ? »");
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
            project.line(place(1)).problem.as_deref().cloned()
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
        assert_eq!(&*project.line(place(0)).translation, "« Qui est là, à cette heure ? »");
        assert_eq!(&*project.line(place(1)).translation, "J'ouvre.");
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

    /// The details are saved while an agent puts a picture and a font in the folder.
    #[test]
    fn the_details_do_not_hide_what_someone_else_changed() {
        let bench = Bench::new("");
        let (mut window, mut agent) = (bench.open(), bench.open());
        let model = agent.export_picture("system/SIGN", false).unwrap();
        agent.import_picture("system/SIGN", &model).unwrap().unwrap();
        bench.folder.write("fr/font/font.ttf", "not a font");
        let old = window.info().clone();
        window.set_info(&old, &Info { version: "2".into(), ..old.clone() }).unwrap();
        assert!(window.refresh().0);
        let mut pictures = window.pictures("system").unwrap().into_iter();
        assert!(pictures.any(|picture| picture.name == "system/SIGN" && picture.is_replaced()));
        window.write(place(1), "J’ouvre la porte 漢.", false).unwrap();
        assert_eq!(window.line(place(1)).problem.as_deref(), Some(&ProblemKind::BadFont));
        // The program draws these letters without the help of a font.
        window.write(place(1), "Ça alors, où est la clé ?", false).unwrap();
        assert_eq!(window.line(place(1)).problem, None);
        assert!(!window.refresh().0, "its own change is known");
    }

    #[test]
    fn a_picture_leaves_the_letters_as_they_are() {
        let bench = Bench::new(SCENE);
        let mut project = bench.open();
        project.write(place(1), "漢", false).unwrap();
        let sign = project.export_picture("system/SIGN", false).unwrap();
        let problem = |project: &mut Project| {
            assert!(project.refresh().0);
            assert_eq!(&*project.line(place(0)).translation, "« Qui est là ? »");
            project.line(place(1)).problem.as_deref().cloned()
        };
        let missing = Some(ProblemKind::MissingCharacter('漢'));
        bench.folder.write("fr/images/system/SIGN.png", fs::read(&sign).unwrap());
        assert_eq!(problem(&mut project), missing);
        bench.folder.write("fr/font/damaged.ttf", "not a font");
        assert_eq!(problem(&mut project), Some(ProblemKind::BadFont));
        fs::remove_file(bench.folder.path.join("fr/images/system/SIGN.png")).unwrap();
        assert_eq!(problem(&mut project), Some(ProblemKind::BadFont));
        fs::remove_file(bench.folder.path.join("fr/font/damaged.ttf")).unwrap();
        assert_eq!(problem(&mut project), missing);

        let files = ["font/a.ttf", "images/system/font.png", "images/system/FONT2.png", "images/system/SIGN.png"];
        let stamps = files.map(|path| (path.to_owned(), None));
        assert_eq!(letters_in(&stamps).map(|(path, _)| path.as_str()).collect::<Vec<_>>(), files[..2]);
    }

    #[test]
    fn a_text_that_the_game_changed_is_to_be_looked_at_again() {
        let old = SCENE.replace("Who is it?", "Who is this?");
        let bench = Bench::new(&old);
        let mut project = bench.open();
        let line = project.line(place(0));
        assert_eq!((&*line.translation, line.is_draft), ("« Qui est là ? »", true));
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
        let mut screen = Screen::new(&bench.game);
        let mut drawn = |project: &mut Project, text: Place, is_translated: bool| {
            let preview = project.preview(text, is_translated).unwrap();
            let picture = screen.draw(&preview, (4000, 4000)).unwrap();
            assert_eq!(preview.size(), Some((picture.width, picture.height)));
            (picture, preview.is_page())
        };
        let [official, translated] = [false, true].map(|is_translated| drawn(&mut project, place(0), is_translated));
        assert_eq!((official.0.width, official.0.height, official.1), (1920, 1080, false));
        assert_ne!(official, translated);
        // A line without translation shows the official text.
        assert_eq!(drawn(&mut project, place(1), true), drawn(&mut project, place(1), false));

        // A text that no menu shows.
        let place = project.search("No data")[0];
        project.menus = Menus::new(&Catalog::new(Vec::new()).unwrap());
        assert!(!project.has_screen(place));
        let (name, is_page) = drawn(&mut project, place, false);
        assert!(is_page && name.width < 1920 / 2);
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
        assert_eq!((sign.screen, sign.own, sign.problem), (Some("Door"), None, None));
        assert_eq!(project.size_of("system/SIGN").unwrap(), (320, 160));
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
        assert!(matches!(project.line(words).problem.as_deref(), Some(ProblemKind::WordsTooLong(_))));

        // The model to draw from has the translated words.
        project.write(words, "OUVERT", false).unwrap();
        let model = project.export_picture("system/SIGN", true).unwrap();
        assert!(model.ends_with("originals/system/SIGN.png"));
        // What someone draws over a model stays, whatever is saved next.
        let save = |project: &Project| project.export_picture("system/SIGN", false).unwrap();
        assert!(save(&project).ends_with("originals/system/SIGN-2.png"));
        assert!(save(&project).ends_with("originals/system/SIGN-2.png"), "it is the same one");
        let small = bench.folder.path.join("small.png");
        fs::write(&small, crate::Image::filled(4, 4, [9; 4]).to_png()).unwrap();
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

        // A drawing program can leave half of a file. Nobody knows until it is drawn.
        let path = bench.folder.path.join(&files[0]);
        fs::write(&path, &written[0][..written[0].len() / 2]).unwrap();
        assert!(project.refresh().0);
        assert!(picture(&project).is_replaced());
        let error = screen.draw(&project.preview_of("system/SIGN", true), (320, 160)).unwrap_err();
        let Error::BadTranslation { file, .. } = error else { panic!("{error:?}") };
        let count = |project: &Project| project.coverage(words.file).translated;
        let before = count(&project);
        assert!(project.leave_out(&file).unwrap());
        assert_eq!(picture(&project).problem, Some(ProblemKind::BadPicture(String::new())));
        assert!(!picture(&project).is_replaced() && count(&project) < before);
        assert!(screen.draw(&project.preview_of("system/SIGN", true), (320, 160)).is_ok());
        assert!(!project.leave_out(&file).unwrap());
        // It comes back with its file.
        fs::write(&path, &written[0]).unwrap();
        assert!(project.refresh().0);
        assert!(picture(&project).is_replaced() && count(&project) == before);

        project.remove_picture("system/SIGN").unwrap();
        assert!(!project.has_pictures());
        assert_eq!(picture(&project), Picture { own: None, ..picture(&project) });
        assert!(!bench.folder.path.join("fr/images/system/SIGN.png").exists());
        assert_eq!(bench.folder.read("fr/images/fingerprints.toml").iter().filter(|&&byte| byte == b'=').count(), 0);
    }
}
