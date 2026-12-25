//! Every text of the game that can be translated, grouped the way the files of a translation are.

use std::cell::OnceCell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::sync::Arc;

use crate::captions;
use crate::charset::{self, FIXED_WIDTH, FULL_WIDTH, Style};
use crate::error::{Error, Result};
use crate::game::Game;
use crate::install::official;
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
    pub scripts: Vec<Script>,
    pub files: Vec<TextFile>,
    pub mails: Vec<Mail>,
    /// The glossary, in the order of the game.
    pub words: Vec<Word>,
    /// The pages of the message boards.
    pub pages: Vec<Page>,
    /// The pictures that have words.
    pub pictures: Arc<captions::Pictures>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Story,
    Interface,
    Phone,
    Tips,
    Boards,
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

impl TextFile {
    fn new(path: impl Into<String>, section: Section) -> Self {
        Self { path: path.into(), section, content: String::new(), units: Vec::new() }
    }

    /// An empty context is none.
    fn push(&mut self, context: &str, notes: &str, source: &str, target: Target) {
        let ends = [context, notes, source].map(|part| {
            self.content.push_str(part);
            self.content.len() as u32
        });
        let letters = source.chars().filter(|c| c.is_alphanumeric()).count() as u32;
        self.units.push(Stored { ends, letters, target });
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
    /// A speaker name, wherever it appears. This is the first string that has it.
    Speaker(StringId),
    /// Title of a glossary entry, how it is read if it is the same, and the key that sorts it.
    Title { title: StringId, reading: Option<StringId>, sort_key: StringId },
    /// A paragraph of a message board, with one string per line on screen.
    Lines(Box<Lines>),
    /// Words drawn in the pictures.
    Words(Box<[captions::Id]>),
}

impl Target {
    /// The strings that have the whole text.
    pub fn strings(&self) -> impl Iterator<Item = StringId> {
        let (first, reading, others) = match self {
            Self::Strings(first, others) => (Some(*first), None, &**others),
            Self::Title { title, reading, .. } => (Some(*title), *reading, &[][..]),
            Self::Speaker(_) | Self::Lines(_) | Self::Words(_) => (None, None, &[][..]),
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

pub const SYSTEM: &str = "_SYSTEM";
pub const TIPS: &str = "_TIPS";
pub const MAILS: &str = "_MAIL";
pub const BOARDS: &str = "_ATCH";

/// Strings shown by the menus. The music credits of `_SYSTEM` are left out.
const INTERFACE: [(&str, RangeInclusive<usize>); 9] = [
    (SYSTEM, 5..=25),
    (SYSTEM, 108..=150),
    ("_STARTUP_WIN", 0..=usize::MAX),
    ("MACROSYS", 0..=usize::MAX),
    ("MACROSYS2", 0..=usize::MAX),
    ("CLRFLG", 0..=usize::MAX),
    (TIPS, 0..=19),
    (TIPS, 29..=31),
    (MAILS, 0..=108),
];

/// Label of `_TIPS` that lists the glossary: `1, category, title, reading, sort key, pages…`, up to 255.
const TIPS_LABEL: usize = 3;
const TIPS_END: u16 = 255;
/// Label of `_MAIL` that lists the mails: fifteen numbers each, the last three being the strings of
/// the subject, the contact and the text.
const MAILS_LABEL: usize = 90;
const MAIL_FIELDS: usize = 15;
/// Labels of `_ATCH`, one per page: the strings of its lines, up to 0xFFFF.
const BOARDS_LABELS: RangeInclusive<usize> = 2..=28;
/// Widest line of the official texts, on the narrow and on the wide pages.
const BOARD_WIDTHS: [u32; 2] = [938, 1346];

impl Catalog {
    /// Reads the scripts, and lists the pictures that have words.
    pub fn read(game: &Game) -> Result<Self> {
        let mut archive = Archive::open(&official(game, SCRIPTS)?)?;
        let scripts = (0..archive.entries().len())
            .map(|index| Script::parse(&archive.entries()[index].name.clone(), archive.read(index)?))
            .collect::<Result<Vec<_>>>()?;
        let mut catalog = Self::new(scripts)?;
        catalog.pictures = Arc::new(captions::Pictures::of(game));
        if catalog.pictures.numbers().next().is_some() {
            catalog.files.push(words(catalog.pictures.numbers()));
        }
        Ok(catalog)
    }

    pub fn new(scripts: Vec<Script>) -> Result<Self> {
        let texts = Texts { scripts: &scripts };
        let mut files = Vec::new();
        let mut names = Names::new();
        for (script, _) in scripts.iter().enumerate() {
            let stem = texts.stem(script);
            let Some(chapter) = stem.strip_prefix("SG").and_then(|rest| rest.get(..2)?.parse::<usize>().ok()) else {
                continue;
            };
            let folder = CHAPTERS.get(chapter).copied().unwrap_or("other");
            let mut file = TextFile::new(format!("story/{folder}/{stem}"), Section::Story);
            texts.scene(script, &mut names, &mut file)?;
            if file.len() > 0 {
                files.push(file);
            }
        }
        files.push(speakers(names));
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
        Ok(Self { scripts, files, mails, words, pages, pictures: Arc::default() })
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
        message(&self.scripts[id.script()], id.index())
    }

    /// The script that has a name, without its extension.
    pub fn script(&self, stem: &str) -> Option<usize> {
        Texts { scripts: &self.scripts }.find(stem)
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
        message(&self.scripts[script], index)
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
            let speaker = message.speaker.map_or_default(speaker_text);
            file.push(&index.to_string(), &speaker, &text, Target::Strings(id, [].into()));
        }
        Ok(())
    }

    fn tips(&self, script: usize, list: &mut Vec<Word>) -> Result<TextFile> {
        let words = self.scripts[script].label_words(TIPS_LABEL)?;
        let id = |index: u16| StringId::new(script, index.into());
        let mut units = Units::new("tips", Section::Tips);
        let mut rest = words.as_slice();
        let mut number = 0;
        while let [pages, after @ ..] = rest
            && *pages != TIPS_END
        {
            let cut = || Error::game_file(&self.scripts[script].name, "glossary list cut short");
            let (entry, next) = after.split_at_checked(4 + usize::from(*pages)).ok_or_else(cut)?;
            rest = next;
            number += 1;
            let [category, title, reading, sort_key, texts @ ..] = entry else { return Err(cut()) };
            if entry.iter().any(|&index| usize::from(index) >= self.scripts[script].len()) {
                return Err(cut());
            }

            let heading = self.text(script, *title)?;
            units.shared("category", &self.text(script, *category)?, id(*category));
            let spoken = self.text(script, *reading)?;
            let is_same = spoken == heading;
            list.push(Word {
                category: usize::from(*category),
                title: usize::from(*title),
                reading: (!is_same).then(|| usize::from(*reading)),
                pages: texts.iter().map(|&text| usize::from(text)).collect(),
            });
            let reading_of_it = is_same.then(|| id(*reading));
            let target = Target::Title { title: id(*title), reading: reading_of_it, sort_key: id(*sort_key) };
            units.file.push(&format!("{number} title"), "", &heading, target);
            if !is_same {
                units.single(&format!("{number} reading"), &heading, &spoken, id(*reading));
            }
            for (page, &text) in texts.iter().enumerate() {
                let context = if page == 0 { format!("{number} text") } else { format!("{number} text {}", page + 1) };
                units.single(&context, &heading, &self.text(script, text)?, id(text));
            }
        }
        Ok(units.file)
    }

    fn mails(&self, script: usize, list: &mut Vec<Mail>) -> Result<TextFile> {
        let words = self.scripts[script].label_words(MAILS_LABEL)?;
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
            let lines: Vec<_> = words.into_iter().take_while(|&index| index != 0xFFFF).map(usize::from).collect();
            let consecutive = lines.windows(2).all(|pair| pair[1] == pair[0] + 1);
            if !consecutive || lines.last().is_some_and(|&last| last >= self.scripts[script].len()) {
                return Err(Error::game_file(&self.scripts[script].name, "message board out of order"));
            }
            let mut messages = Vec::with_capacity(lines.len());
            for &index in &lines {
                messages.push(self.message(script, index)?);
            }
            let widest = messages.iter().map(|message| message.glyphs().map(charset::width).sum()).max().unwrap_or(0);
            let is_wide = widest > BOARD_WIDTHS[0];
            let page_width = if is_wide { BOARD_WIDTHS[1].max(widest) } else { BOARD_WIDTHS[0] };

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
                let lines = Lines { first: StringId::new(script, string), used, available, indent, width };
                file.push(&context, &note, &source.join("\n"), Target::Lines(Box::new(lines)));
                start += used;
            }
            pages.push(Page { lines: texts.len(), is_wide, paragraphs });
        }
        Ok(file)
    }

    fn interface(&self) -> Result<TextFile> {
        let mut units = Units::new("interface", Section::Interface);
        for (stem, range) in INTERFACE {
            let Some(script) = self.find(stem) else { continue };
            let count = self.scripts[script].len();
            for index in *range.start()..count.min(range.end().saturating_add(1)) {
                let message = self.message(script, index)?;
                let text = message.text();
                // Phone numbers are written `080X417X806`.
                let has_words = text.chars().any(|c| c.is_alphabetic() && c != 'X');
                if has_words && !message.glyphs().any(charset::is_japanese) {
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
fn message(script: &Script, index: usize) -> Result<Message<'_>> {
    let tokens = Tokens::read(script.string(index))
        .map_err(|reason| Error::game_file(&script.name, format!("string {index}: {reason}")))?;
    let phone = script.name.starts_with(MAILS) || script.name.starts_with(BOARDS);
    Ok(Message::new(tokens, if phone { Style::Fixed } else { Style::Proportional }))
}

/// Words drawn in some pictures. Those that come back in the same place are together.
fn words(pictures: impl Iterator<Item = usize>) -> TextFile {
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
            places.push((number, words));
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
fn speakers(names: Names) -> TextFile {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|&(_, (_, count))| std::cmp::Reverse(count));
    let mut file = TextFile::new("names", Section::Story);
    for (name, (first, _)) in names {
        file.push("", "", &speaker_text(name), Target::Speaker(first));
    }
    file
}

fn speaker_text(name: Tokens) -> String {
    let style = style_of_name(name);
    markup::glyphs(name).filter_map(|glyph| charset::character(glyph, style)).collect()
}

pub fn style_of_name(name: Tokens) -> Style {
    charset::style_of(markup::glyphs(name)).unwrap_or(Style::Proportional)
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

fn indent_width(c: char) -> u32 {
    if c == ' ' { FIXED_WIDTH } else { FULL_WIDTH }
}
