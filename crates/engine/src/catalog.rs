//! Every text of the game that can be translated, grouped the way the files of a translation are.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::sync::Arc;

use crate::captions;
use crate::charset::{self, Alphabet, FIXED_WIDTH, FULL_WIDTH, Style};
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::game::Game;
use crate::install::official;
use crate::launcher::{self, LAUNCHER};
use crate::markup::{self, Message};
use crate::mpk::Archive;
use crate::patch::SCRIPTS;
use crate::sc3::{Script, Tokens};

/// A string of a script: their numbers have 16 bits in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StringId {
    script: u16,
    index: u16,
}

impl StringId {
    pub fn new(script: usize, index: usize) -> Self {
        Self { script: script as u16, index: index as u16 }
    }

    pub fn script(self) -> usize {
        self.script.into()
    }

    pub fn index(self) -> usize {
        self.index.into()
    }
}

#[derive(Debug)]
pub struct Catalog {
    /// The version of the game that the texts come from.
    pub edition: Edition,
    pub scripts: Vec<Script>,
    pub files: Vec<TextFile>,
    pub mails: Vec<Mail>,
    /// The glossary, in the order of the game.
    pub words: Vec<Word>,
    /// The pages of the message boards.
    pub pages: Vec<Page>,
    /// The pictures that have words.
    pub pictures: Arc<captions::Pictures>,
    /// For a translation made from another version of the game: the messages that have other lines there.
    pub joins: Vec<Join>,
    /// For the same translations: the tags of the symbols that the font of the game does not have at the same place, and
    /// the characters that they show.
    pub symbols: &'static [(&'static str, &'static str)],
}

/// The lines of a message in another version of the game, and those that it has here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Join {
    /// The numbers that stand for the lines of the other version. The blank ones have none.
    pub parts: Vec<Option<StringId>>,
    pub lines: Vec<StringId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Story,
    Interface,
    Phone,
    Tips,
    Boards,
    /// The program that starts the game.
    Launcher,
}

/// A mail, with its strings of `_MAIL`.
#[derive(Debug, Clone, Copy)]
pub struct Mail {
    pub is_sent: bool,
    /// The month and the day: 728 for July 28.
    pub date: u16,
    /// The hour and the minute: 1254.
    pub time: u16,
    pub subject: usize,
    pub contact: usize,
    pub text: usize,
}

/// A word of the glossary, with its strings of `_TIPS`.
#[derive(Debug)]
pub struct Word {
    pub category: usize,
    pub title: usize,
    /// How it is read, when its title does not tell.
    pub reading: Option<usize>,
    pub pages: Vec<usize>,
}

/// A page of the message boards.
#[derive(Debug)]
pub struct Page {
    /// Number of its lines, with the blank ones.
    pub lines: usize,
    pub is_wide: bool,
    pub paragraphs: Vec<Paragraph>,
}

/// A paragraph of a page, with its first string of `_ATCH`.
#[derive(Debug)]
pub struct Paragraph {
    pub string: usize,
    /// Number of its first line in the page.
    pub line: usize,
    /// Lines of the official text, then those that a translation may use.
    pub used: usize,
    pub available: usize,
    /// Width of what its lines start with, then of their text, in 1/32 of the font size.
    pub indent: u32,
    pub width: u32,
}

/// A file of texts. All of them are in one string: the game has 33 000.
#[derive(Debug)]
pub struct TextFile {
    /// Path in the `text` folder of a translation, without its extension.
    pub path: String,
    pub section: Section,
    /// The context of each text, its notes and the text itself.
    content: String,
    units: Vec<Stored>,
    /// What finds each text without its source: for those of the launcher, and for a translation made from another
    /// version of the game, whose texts are not there.
    keys: Option<HashMap<u32, usize>>,
}

/// Where a text is in its file.
#[derive(Debug)]
struct Stored {
    /// Ends of its context, of its notes, then of the text itself. It starts where the one before ends.
    ends: [u32; 3],
    letters: u32,
    target: Target,
}

/// A text to translate. It can appear in several strings of the game.
#[derive(Debug, Clone, Copy)]
pub struct Unit<'a> {
    /// What tells it from the others of its file, unless the text is enough.
    pub context: Option<&'a str>,
    /// What helps to translate it, on a line each.
    pub notes: &'a str,
    pub source: &'a str,
    /// Its letters: what it counts for in the coverage of a translation.
    pub letters: u32,
    pub target: &'a Target,
}

/// A number that stands for a text and its context.
pub fn key_of(context: Option<&str>, source: &str) -> u32 {
    let bytes = context.unwrap_or_default().bytes().chain([0]).chain(source.bytes());
    hash(bytes)
}

/// The letters of a text: what it counts for in the coverage of a translation.
pub fn letters(text: &str) -> u32 {
    text.chars().filter(|c| c.is_alphanumeric()).count() as u32
}

/// The hash of Fowler, Noll and Vo.
pub fn hash(bytes: impl Iterator<Item = u8>) -> u32 {
    bytes.fold(0x811C_9DC5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

impl TextFile {
    pub fn new(path: impl Into<String>, section: Section) -> Self {
        Self { path: path.into(), section, content: String::new(), units: Vec::new(), keys: None }
    }

    /// Adds a text of another version of the game, that only its key tells.
    pub fn push_key(&mut self, key: u32, context: &str, letters: u32, target: Target) {
        self.keys.get_or_insert_default().insert(key, self.units.len());
        self.push(context, "", "", target);
        self.units.last_mut().expect("it was just added").letters = letters;
    }

    /// An empty context is none.
    fn push(&mut self, context: &str, notes: &str, source: &str, target: Target) {
        let ends = [context, notes, source].map(|part| {
            self.content.push_str(part);
            self.content.len() as u32
        });
        self.units.push(Stored { ends, letters: letters(source), target });
    }

    /// Adds a text that its context is enough to find, whatever its source was when it was translated.
    pub fn push_named(&mut self, context: &str, notes: &str, source: &str, target: Target) {
        self.keys.get_or_insert_default().insert(key_of(Some(context), ""), self.units.len());
        self.push(context, notes, source, target);
    }

    /// The file name alone.
    pub fn stem(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn unit(&self, number: usize) -> Unit<'_> {
        let Stored { ends: [context, notes, source], letters, target } = &self.units[number];
        let start = if number == 0 { 0 } else { self.units[number - 1].ends[2] };
        let part = |start: u32, end: u32| &self.content[start as usize..end as usize];
        let known = part(start, *context);
        Unit {
            context: (!known.is_empty()).then_some(known),
            notes: part(*context, *notes),
            source: part(*notes, *source),
            letters: *letters,
            target,
        }
    }

    pub fn units(&self) -> impl Iterator<Item = Unit<'_>> {
        (0..self.len()).map(|number| self.unit(number))
    }
}

/// Finds the texts of a file from their context and their source.
pub struct Finder<'a> {
    file: &'a TextFile,
    /// The text after the last one that was found. The files of a translation have the texts in the same order.
    next: usize,
    numbers: OnceCell<HashMap<(Option<&'a str>, &'a str), usize>>,
}

impl<'a> Finder<'a> {
    pub fn new(file: &'a TextFile) -> Self {
        Self { file, next: 0, numbers: OnceCell::new() }
    }

    pub fn find(&mut self, key: (Option<&str>, &str)) -> Option<usize> {
        if let Some(keys) = &self.file.keys {
            // Where the context is enough, the key does not have the text.
            return [key.1, ""].iter().find_map(|source| keys.get(&key_of(key.0, source)).copied());
        }
        let is_next = self.next < self.file.len() && self.file.unit(self.next).key() == key;
        let units = || self.file.units().enumerate().map(|(number, unit)| (unit.key(), number)).collect();
        let found = if is_next { self.next } else { *self.numbers.get_or_init(units).get(&key)? };
        self.next = found + 1;
        Some(found)
    }
}

impl<'a> Unit<'a> {
    pub fn key(&self) -> (Option<&'a str>, &'a str) {
        (self.context, self.source)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// Strings that hold exactly this text: the first one, then the others.
    Strings(StringId, Box<[StringId]>),
    /// A speaker name, wherever it appears. This is the first string that has it, then the same for its other names:
    /// another version of the game may have a single one.
    Speaker(StringId, Box<[StringId]>),
    /// Title of a glossary entry, how it is read if it is the same, and the key that sorts it.
    Title { title: StringId, reading: Option<StringId>, sort_key: StringId },
    /// A paragraph of a message board, with one string per line on screen.
    Lines(Box<Lines>),
    /// Words drawn in the pictures.
    Words(Box<[captions::Id]>),
    /// A text of the launcher, by its name.
    Launcher(&'static str),
    /// The game does not have this text of another version.
    Nowhere,
}

impl Target {
    /// The strings that have the whole text.
    pub fn strings(&self) -> impl Iterator<Item = StringId> {
        let (first, reading, others) = match self {
            Self::Strings(first, others) => (Some(*first), None, &**others),
            Self::Title { title, reading, .. } => (Some(*title), *reading, &[][..]),
            Self::Speaker(..) | Self::Lines(_) | Self::Words(_) | Self::Launcher(_) | Self::Nowhere => {
                (None, None, &[][..])
            }
        };
        first.into_iter().chain(reading).chain(others.iter().copied())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    pub first: StringId,
    /// Lines of the official text.
    pub used: usize,
    /// Lines the translation may use.
    pub available: usize,
    /// Characters at the start of every line, not shown to the translator.
    pub indent: String,
    /// Width of a line without its indent, in 1/32 of the font size.
    pub width: u32,
    /// Whether the game has no text of its own there: they are laid out as in another version.
    pub is_new: bool,
}

/// Folder of each chapter. The scene scripts are named after their chapter: `SG03_07` is in the third.
const CHAPTERS: [&str; 12] = [
    "00-prologue",
    "01-time-travel-paranoia",
    "02-interpreter-rendezvous",
    "03-butterfly-effects-divergence",
    "04-chaos-theory-homeostasis",
    "05-dogma-in-event-horizon",
    "06-metaphysics-necrosis",
    "07-made-in-complex",
    "08-fractal-androgynous",
    "09-endless-apoptosis",
    "10-paradox-meltdown",
    "11-open-the-steins-gate",
];

/// The scripts of the scenes, whose names start so.
pub const SCENES: &str = "SG";
pub const SYSTEM: &str = "_SYSTEM";
pub const TIPS: &str = "_TIPS";
pub const MAILS: &str = "_MAIL";
pub const BOARDS: &str = "_ATCH";

/// Questions and messages of the system.
pub const MESSAGES: &str = "_STARTUP_WIN";
/// Dialogues that the game never shows, in the menu of those who made it.
const UNUSED: &str = "ZZZ";

/// Strings shown by the menus. The music credits of `_SYSTEM` are left out.
fn interface(edition: Edition) -> Vec<(&'static str, RangeInclusive<usize>)> {
    const ALL: RangeInclusive<usize> = 0..=usize::MAX;
    // The glossary has a heading for each group of titles, which only suits the language of the game. Those that
    // come after the letters suit all of them.
    let headings = match edition {
        Edition::English | Edition::SimplifiedChinese => 29..=31,
        Edition::Japanese | Edition::TraditionalChinese => 30..=34,
    };
    let mut list = vec![(SYSTEM, 5..=25), (SYSTEM, 108..=150)];
    list.extend(messages(edition).iter().map(|&(first, last)| (MESSAGES, first..=last)));
    list.extend([("MACROSYS", ALL), ("MACROSYS2", ALL), ("CLRFLG", ALL)]);
    list.extend([(TIPS, 0..=19), (TIPS, headings), (MAILS, 0..=108)]);
    list
}

/// The first and last strings of each part of `_STARTUP_WIN` that can be shown. The others are those of a console, in Japanese in every version.
fn messages(edition: Edition) -> &'static [(usize, usize)] {
    match edition {
        // Those in Japanese are told by their letters.
        Edition::English => &[(0, usize::MAX)],
        Edition::Japanese => &[(0, 3), (30, 48), (52, 58), (63, usize::MAX)],
        Edition::SimplifiedChinese | Edition::TraditionalChinese => {
            &[(0, 3), (30, 48), (52, 58), (63, 97), (100, usize::MAX)]
        }
    }
}

/// Label of `_TIPS` that lists the glossary: the number of pages, then the strings of each word, up to 255.
pub const TIPS_LABEL: usize = 3;
pub const TIPS_END: u16 = 255;

/// The strings of a word of the glossary.
#[derive(Debug, Clone)]
pub struct Entries {
    pub category: u16,
    pub title: u16,
    pub reading: u16,
    pub sort_key: u16,
    pub pages: Vec<u16>,
}

/// Reads the list of the glossary.
pub fn glossary(script: &Script) -> Result<Vec<Entries>> {
    let words = script.label_words(TIPS_LABEL)?;
    let cut = || Error::game_file(&script.name, "glossary list cut short");
    let (mut entries, mut rest) = (Vec::new(), words.as_slice());
    while let [pages, after @ ..] = rest
        && *pages != TIPS_END
    {
        let (entry, next) = after.split_at_checked(4 + usize::from(*pages)).ok_or_else(cut)?;
        let &[category, title, reading, sort_key, ref pages @ ..] = entry else { return Err(cut()) };
        if entry.iter().any(|&index| usize::from(index) >= script.len()) {
            return Err(cut());
        }
        entries.push(Entries { category, title, reading, sort_key, pages: pages.to_vec() });
        rest = next;
    }
    Ok(entries)
}

/// The last label of `_MAIL` lists the mails: fifteen numbers each, the last three being the strings of the subject, the
/// contact and the text.
const MAIL_FIELDS: usize = 15;
/// Labels of `_ATCH`, one per page: the strings of its lines, up to 0xFFFF.
pub const BOARDS_LABELS: RangeInclusive<usize> = 2..=28;
pub const PAGE_END: u16 = 0xFFFF;
/// The first wide page. The computer shows it and those after it, and the phone those before.
const FIRST_WIDE_PAGE: usize = 23;
/// Widest line of the English texts, on the narrow and on the wide pages.
const BOARD_WIDTHS: [u32; 2] = [938, 1346];

/// Room of the lines of a page of the message boards.
pub fn page_width(page: usize) -> u32 {
    BOARD_WIDTHS[usize::from(page >= FIRST_WIDE_PAGE)]
}

impl Catalog {
    /// Reads the scripts, and lists the pictures that have words.
    pub fn read(game: &Game) -> Result<Self> {
        let mut archive = Archive::open(&official(game, SCRIPTS)?)?;
        let scripts = (0..archive.entries().len())
            .map(|index| Script::parse(&archive.entries()[index].name.clone(), archive.read(index)?))
            .collect::<Result<Vec<_>>>()?;
        let mut catalog = Self::new(scripts)?;
        catalog.pictures = Arc::new(captions::Pictures::of(game, catalog.edition));
        if catalog.pictures.numbers().next().is_some() {
            catalog.files.push(words(catalog.pictures.numbers(), Some));
        }
        if game.root().join(LAUNCHER).is_file() {
            catalog.files.push(launcher::text_file(catalog.edition));
        }
        Ok(catalog)
    }

    pub fn new(scripts: Vec<Script>) -> Result<Self> {
        let edition = Edition::of(&scripts);
        let texts = Texts { edition, scripts: &scripts };
        let mut files = Vec::new();
        let mut names = Names::new();
        for (script, _) in scripts.iter().enumerate() {
            let stem = texts.stem(script);
            let Some(chapter) = stem.strip_prefix(SCENES).and_then(|rest| rest.get(..2)?.parse::<usize>().ok()) else {
                continue;
            };
            let folder = CHAPTERS.get(chapter).copied().unwrap_or("other");
            let mut file = TextFile::new(format!("story/{folder}/{stem}"), Section::Story);
            texts.scene(script, &mut names, &mut file)?;
            if file.len() > 0 {
                files.push(file);
            }
        }
        files.push(speakers(names, edition));
        let (mut mails, mut words, mut pages) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(script) = texts.find(TIPS) {
            files.push(texts.tips(script, &mut words)?);
        }
        if let Some(script) = texts.find(MAILS) {
            files.push(texts.mails(script, &mut mails)?);
        }
        if let Some(script) = texts.find(BOARDS) {
            files.push(texts.boards(script, &mut pages)?);
        }
        files.push(texts.interface()?);
        for file in &mut files {
            file.content.shrink_to_fit();
            file.units.shrink_to_fit();
        }
        let (pictures, joins, symbols) = (Arc::default(), Vec::new(), &[][..]);
        Ok(Self { edition, scripts, files, mails, words, pages, pictures, joins, symbols })
    }

    /// The file that a file of a translation is for. The name alone tells: translators may move it.
    pub fn file_of(&self, path: &str) -> Option<usize> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        self.files.iter().position(|file| file.stem().eq_ignore_ascii_case(stem))
    }

    /// The file of a translation that has the texts of each file of the game: the one in the usual place, or the
    /// one with the shortest path, since a copy adds to a name. The others are copies.
    pub fn choose<'p>(&self, paths: impl IntoIterator<Item = &'p str>) -> Vec<Option<&'p str>> {
        let mut chosen: Vec<Option<&str>> = vec![None; self.files.len()];
        for path in paths {
            let Some(file) = self.file_of(path) else { continue };
            let rank = |path: &str| (path != format!("text/{}.po", self.files[file].path), path.len());
            if chosen[file].is_none_or(|other| rank(path) < rank(other)) {
                chosen[file] = Some(path);
            }
        }
        chosen
    }

    pub fn message(&self, id: StringId) -> Result<Message<'_>> {
        message(&self.scripts[id.script()], id.index(), self.edition)
    }

    /// Whether the game never shows a string. It still has some of its first version, in Japanese.
    pub fn is_never_shown(&self, id: StringId, message: &Message) -> bool {
        if self.edition.is_english() {
            return message.glyphs().any(charset::is_japanese) && charset::style_of(message.glyphs()).is_none();
        }
        match self.texts().stem(id.script()) {
            UNUSED => true,
            MESSAGES => !messages(self.edition).iter().any(|&(first, last)| (first..=last).contains(&id.index())),
            _ => false,
        }
    }

    fn texts(&self) -> Texts<'_> {
        Texts { edition: self.edition, scripts: &self.scripts }
    }

    /// A translated text with the symbols of the font of the game.
    pub fn with_symbols<'t>(&self, translation: &'t str) -> Cow<'t, str> {
        if self.symbols.is_empty() || !translation.contains("{glyph ") {
            return translation.into();
        }
        self.symbols.iter().fold(translation.to_owned(), |text, (tag, symbol)| text.replace(tag, symbol)).into()
    }

    /// The script that has a name, without its extension.
    pub fn script(&self, stem: &str) -> Option<usize> {
        self.texts().find(stem)
    }

    /// Strings that list the characters that cannot start a line, and those that cannot end one.
    pub fn line_rules(&self) -> [Option<StringId>; 2] {
        let script = self.script(SYSTEM).filter(|&script| self.scripts[script].len() > 1);
        [0, 1].map(|index| script.map(|script| StringId::new(script, index)))
    }
}

/// The names of the characters, the first string that has each one, and how many do.
type Names<'a> = BTreeMap<Tokens<'a>, (StringId, usize)>;

/// Reads the texts out of the scripts.
struct Texts<'a> {
    edition: Edition,
    scripts: &'a [Script],
}

impl<'a> Texts<'a> {
    fn stem(&self, script: usize) -> &'a str {
        let name = self.scripts[script].name.as_str();
        name.split('.').next().unwrap_or(name)
    }

    fn find(&self, stem: &str) -> Option<usize> {
        (0..self.scripts.len()).find(|&script| self.stem(script).eq_ignore_ascii_case(stem))
    }

    fn message(&self, script: usize, index: usize) -> Result<Message<'a>> {
        message(&self.scripts[script], index, self.edition)
    }

    fn text(&self, script: usize, index: u16) -> Result<String> {
        Ok(self.message(script, index.into())?.text())
    }

    fn scene(&self, script: usize, names: &mut Names<'a>, file: &mut TextFile) -> Result<()> {
        let mut text = String::new();
        for index in 0..self.scripts[script].len() {
            let message = self.message(script, index)?;
            if message.glyphs().next().is_none() {
                continue;
            }
            let id = StringId::new(script, index);
            if let Some(name) = message.speaker {
                names.entry(name).or_insert((id, 0)).1 += 1;
            }
            text.clear();
            message.push_text(&mut text);
            let speaker = message.speaker.map_or_default(|name| speaker_text(name, self.edition));
            file.push(&index.to_string(), &speaker, &text, Target::Strings(id, [].into()));
        }
        Ok(())
    }

    fn tips(&self, script: usize, list: &mut Vec<Word>) -> Result<TextFile> {
        let id = |index: u16| StringId::new(script, index.into());
        let mut units = Units::new("tips", Section::Tips);
        for (number, entry) in (1..).zip(glossary(&self.scripts[script])?) {
            let Entries { category, title, reading, sort_key, pages } = entry;
            let heading = self.text(script, title)?;
            units.shared("category", &self.text(script, category)?, id(category));
            let spoken = self.text(script, reading)?;
            let is_same = spoken == heading;
            list.push(Word {
                category: usize::from(category),
                title: usize::from(title),
                reading: (!is_same).then(|| usize::from(reading)),
                pages: pages.iter().map(|&text| usize::from(text)).collect(),
            });
            let reading_of_it = is_same.then(|| id(reading));
            let target = Target::Title { title: id(title), reading: reading_of_it, sort_key: id(sort_key) };
            units.file.push(&format!("{number} title"), "", &heading, target);
            if !is_same {
                units.single(&format!("{number} reading"), &heading, &spoken, id(reading));
            }
            for (page, &text) in pages.iter().enumerate() {
                let context = if page == 0 { format!("{number} text") } else { format!("{number} text {}", page + 1) };
                units.single(&context, &heading, &self.text(script, text)?, id(text));
            }
        }
        Ok(units.file)
    }

    fn mails(&self, script: usize, list: &mut Vec<Mail>) -> Result<TextFile> {
        let words = self.scripts[script].label_words(self.scripts[script].labels().saturating_sub(1))?;
        let id = |index: u16| StringId::new(script, index.into());
        let mut units = Units::new("phone/mails", Section::Phone);
        for (number, mail) in words.as_chunks::<MAIL_FIELDS>().0.iter().enumerate() {
            let &[sent, date, time, .., subject, contact, text] = mail;
            if usize::from(subject.max(contact).max(text)) >= self.scripts[script].len() {
                break;
            }
            let [subject_of_it, contact_of_it, text_of_it] = [subject, contact, text].map(usize::from);
            list.push(Mail {
                is_sent: sent & 1 == 1,
                date,
                time,
                subject: subject_of_it,
                contact: contact_of_it,
                text: text_of_it,
            });
            let [subject_text, contact_text] = [self.text(script, subject)?, self.text(script, contact)?];
            units.shared("contact", &contact_text, id(contact));
            units.shared("subject", &subject_text, id(subject));
            let note =
                if subject_text.is_empty() { contact_text } else { format!("{contact_text}, “{subject_text}”") };
            units.numbered(&format!("{} text", number + 1), &note, &self.text(script, text)?, id(text));
        }
        Ok(units.file)
    }

    /// Groups the lines of the message boards into paragraphs.
    fn boards(&self, script: usize, pages: &mut Vec<Page>) -> Result<TextFile> {
        let mut file = TextFile::new("phone/boards", Section::Boards);
        for (page, label) in BOARDS_LABELS.enumerate() {
            let words = self.scripts[script].label_words(label)?;
            let lines: Vec<_> = words.into_iter().take_while(|&index| index != PAGE_END).map(usize::from).collect();
            let consecutive = lines.windows(2).all(|pair| pair[1] == pair[0] + 1);
            if !consecutive || lines.last().is_some_and(|&last| last >= self.scripts[script].len()) {
                return Err(Error::game_file(&self.scripts[script].name, "message board out of order"));
            }
            let mut messages = Vec::with_capacity(lines.len());
            for &index in &lines {
                messages.push(self.message(script, index)?);
            }
            let (is_wide, page_width) = (page >= FIRST_WIDE_PAGE, page_width(page));

            let texts: Vec<_> = messages.iter().map(Message::text).collect();
            let mut paragraphs = Vec::new();
            let mut start = 0;
            while start < texts.len() {
                let used = texts[start..].iter().take_while(|text| !text.is_empty()).count();
                if used == 0 {
                    start += 1;
                    continue;
                }
                let blank = texts[start + used..].iter().take_while(|text| text.is_empty()).count();
                // One blank line stays before the next paragraph.
                let last = start + used + blank == texts.len();
                let available = used + if last { blank } else { blank.saturating_sub(1) };
                let paragraph = &texts[start..start + used];
                let indent = common_indent(paragraph);
                let indent_width = indent.chars().map(indent_width).sum::<u32>();
                let width = page_width - indent_width;
                let string = lines[start];
                paragraphs.push(Paragraph { string, line: start, used, available, indent: indent_width, width });
                let source: Vec<_> = paragraph.iter().map(|line| &line[indent.len()..]).collect();
                let context = format!("page {} line {}", page + 1, start + 1);
                let note = format!("{available} lines of {} characters at most", width / FIXED_WIDTH);
                let lines =
                    Lines { first: StringId::new(script, string), used, available, indent, width, is_new: false };
                file.push(&context, &note, &source.join("\n"), Target::Lines(Box::new(lines)));
                start += used;
            }
            pages.push(Page { lines: texts.len(), is_wide, paragraphs });
        }
        Ok(file)
    }

    fn interface(&self) -> Result<TextFile> {
        let mut units = Units::new("interface", Section::Interface);
        for (stem, range) in interface(self.edition) {
            let Some(script) = self.find(stem) else { continue };
            let count = self.scripts[script].len();
            for index in *range.start()..count.min(range.end().saturating_add(1)) {
                let message = self.message(script, index)?;
                let text = message.text();
                // Phone numbers are written `080X417X806`.
                let has_words = text.chars().any(|c| c.is_alphabetic() && c != 'X');
                let is_left_over = self.edition.is_english() && message.glyphs().any(charset::is_japanese);
                if has_words && !is_left_over {
                    units.shared("", &text, StringId::new(script, index));
                }
            }
        }
        Ok(units.file)
    }
}

/// A file under construction. A text that comes back with the same context is kept once.
struct Units {
    file: TextFile,
    known: HashMap<(String, String), usize>,
}

impl Units {
    fn new(path: &str, section: Section) -> Self {
        Self { file: TextFile::new(path, section), known: HashMap::new() }
    }

    /// A text without a number of its own.
    fn shared(&mut self, context: &str, source: &str, string: StringId) {
        if !self.joins(context, source, string) {
            self.single(context, "", source, string);
        }
    }

    /// A text with its own number. The same text under another number joins the first one.
    fn numbered(&mut self, context: &str, note: &str, source: &str, string: StringId) {
        if !self.joins("text", source, string) {
            self.single(context, note, source, string);
        }
    }

    fn single(&mut self, context: &str, note: &str, source: &str, string: StringId) {
        if !source.is_empty() {
            self.file.push(context, note, source, Target::Strings(string, [].into()));
        }
    }

    /// Adds a string to a text that is already there. Otherwise the text is the next one of the file.
    fn joins(&mut self, kind: &str, source: &str, string: StringId) -> bool {
        if source.is_empty() {
            return false;
        }
        match self.known.entry((kind.to_owned(), source.to_owned())) {
            Entry::Vacant(entry) => {
                entry.insert(self.file.len());
                false
            }
            Entry::Occupied(entry) => {
                if let Target::Strings(_, others) = &mut self.file.units[*entry.get()].target {
                    *others = others.iter().copied().chain([string]).collect();
                }
                true
            }
        }
    }
}

/// Reads a string of a script.
fn message(script: &Script, index: usize, edition: Edition) -> Result<Message<'_>> {
    let tokens = Tokens::read(script.string(index))
        .map_err(|reason| Error::game_file(&script.name, format!("string {index}: {reason}")))?;
    let is_in = |names: &[&str]| names.iter().any(|name| script.name.starts_with(name));
    let style = if is_in(&[MAILS, BOARDS]) { Style::Fixed } else { Style::Proportional };
    let mut message = Message::new(tokens, edition.alphabet(style));
    // The few Latin letters of a text in Japanese or in Chinese do not tell which ones suit a whole text.
    if !edition.is_english() && is_in(&[SCENES, MAILS, BOARDS]) {
        message.alphabet = edition.alphabet(style);
    }
    Ok(message)
}

/// Words drawn in some pictures. Those that come back in the same place are together. `place` says where the game has
/// them.
pub fn words(pictures: impl Iterator<Item = usize>, place: impl Fn(captions::Id) -> Option<captions::Id>) -> TextFile {
    let mut known = Vec::<((&str, &str), Vec<&str>, Vec<captions::Id>)>::new();
    for number in pictures {
        let picture = &captions::TABLE.pictures[number];
        for (words, content) in picture.words.iter().enumerate() {
            let key = (picture.screen.as_str(), content.text.as_str());
            let at = known.iter().position(|(other, ..)| *other == key).unwrap_or_else(|| {
                known.push((key, Vec::new(), Vec::new()));
                known.len() - 1
            });
            let (_, names, places) = &mut known[at];
            places.extend(place((number, words)));
            if !names.contains(&picture.name.as_str()) {
                names.push(&picture.name);
            }
        }
    }
    let mut file = TextFile::new("pictures", Section::Interface);
    for ((screen, words), names, places) in known {
        file.push(screen, &names.join("\n"), words, Target::Words(places.into()));
    }
    file
}

/// Speaker names, the most frequent first.
fn speakers(names: Names, edition: Edition) -> TextFile {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|&(_, (_, count))| std::cmp::Reverse(count));
    let mut file = TextFile::new("names", Section::Story);
    for (name, (first, _)) in names {
        file.push("", "", &speaker_text(name, edition), Target::Speaker(first, [].into()));
    }
    file
}

fn speaker_text(name: Tokens, edition: Edition) -> String {
    let alphabet = alphabet_of_name(name, edition);
    markup::glyphs(name).filter_map(|glyph| alphabet.character(glyph)).collect()
}

pub fn alphabet_of_name(name: Tokens, edition: Edition) -> Alphabet {
    edition.alphabet(charset::style_of(markup::glyphs(name)).unwrap_or(Style::Proportional))
}

/// Spaces that every line starts with.
fn common_indent(lines: &[String]) -> String {
    let spaces = |line: &String| line.chars().take_while(|&c| c == ' ' || c == '\u{3000}').collect::<String>();
    let mut indent = spaces(&lines[0]);
    while !lines.iter().all(|line| line.starts_with(&indent)) {
        indent.pop();
    }
    indent
}

pub fn indent_width(c: char) -> u32 {
    if c == ' ' { FIXED_WIDTH } else { FULL_WIDTH }
}
