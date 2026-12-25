//! Every text of the game that can be translated, grouped the way the files of a translation are.

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

use crate::captions;
use crate::charset::{self, FIXED_WIDTH, FULL_WIDTH, Style};
use crate::error::{Error, Result};
use crate::markup::Message;
use crate::mpk::Archive;
use crate::patch::{SCRIPTS, Source};
use crate::sc3::{Script, tokens};

/// A string of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StringId {
    pub script: usize,
    pub index: usize,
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
    /// The pictures with words that the game has, and whether they are those whose words are known.
    pub pictures: BTreeMap<usize, bool>,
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

#[derive(Debug)]
pub struct TextFile {
    /// Path in the `text` folder of a translation, without its extension.
    pub path: String,
    pub section: Section,
    pub units: Vec<Unit>,
}

impl TextFile {
    /// The file name alone.
    pub fn stem(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// The number of each text, from what tells it from the others in a file of a translation.
    pub fn numbers(&self) -> HashMap<(Option<&str>, &str), usize> {
        self.units.iter().enumerate().map(|(number, unit)| (unit.key(), number)).collect()
    }
}

/// A text to translate. It can appear in several strings of the game.
#[derive(Debug)]
pub struct Unit {
    pub context: Option<String>,
    pub notes: Vec<String>,
    pub source: String,
    pub target: Target,
}

impl Unit {
    pub fn key(&self) -> (Option<&str>, &str) {
        (self.context.as_deref(), &self.source)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// Strings that hold exactly this text.
    Strings(Vec<StringId>),
    /// A speaker name, wherever it appears.
    Speaker(Vec<u16>),
    /// Title of a glossary entry, and the key that sorts it.
    Title { strings: Vec<StringId>, sort_key: StringId },
    /// A paragraph of a message board, with one string per line on screen.
    Lines(Lines),
    /// Words drawn in the pictures.
    Words(Vec<captions::Id>),
}

#[derive(Debug, PartialEq, Eq)]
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
    /// Reads the scripts, and looks at the pictures that have words.
    pub fn read(official: Source) -> Result<Self> {
        let mut archive = Archive::open(&official(SCRIPTS)?)?;
        let scripts = (0..archive.entries().len())
            .map(|index| Script::parse(&archive.entries()[index].name.clone(), archive.read(index)?))
            .collect::<Result<Vec<_>>>()?;
        let mut catalog = Self::new(scripts)?;
        catalog.add_pictures(official)?;
        Ok(catalog)
    }

    fn add_pictures(&mut self, official: Source) -> Result<()> {
        let mut archives = BTreeMap::new();
        for (number, picture) in captions::TABLE.pictures.iter().enumerate() {
            let archive = archives.entry(picture.archive()).or_insert_with_key(|name| Archive::open(&official(name)?));
            // Without this archive, the game has other problems than the words of its pictures.
            let Ok(archive) = archive else { continue };
            if let Some(entry) = picture.find_in(archive) {
                self.pictures.insert(number, picture.is(&archive.read(entry)?));
            }
        }
        if !self.pictures.is_empty() {
            let units = words(self.pictures.keys().copied());
            self.files.push(TextFile { path: "pictures".into(), section: Section::Interface, units });
        }
        Ok(())
    }

    pub fn new(scripts: Vec<Script>) -> Result<Self> {
        let texts = Texts { scripts: &scripts };
        let mut files = Vec::new();
        let mut names = BTreeMap::<Vec<u16>, usize>::new();
        for (script, _) in scripts.iter().enumerate() {
            let stem = texts.stem(script);
            let Some(chapter) = stem.strip_prefix("SG").and_then(|rest| rest.get(..2)?.parse::<usize>().ok()) else {
                continue;
            };
            let units = texts.scene(script, &mut names)?;
            if !units.is_empty() {
                let folder = CHAPTERS.get(chapter).copied().unwrap_or("other");
                files.push(TextFile { path: format!("story/{folder}/{stem}"), section: Section::Story, units });
            }
        }
        files.push(TextFile { path: "names".into(), section: Section::Story, units: speakers(names) });
        let (mut mails, mut words, mut pages) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(script) = texts.find(TIPS) {
            let units = texts.tips(script, &mut words)?;
            files.push(TextFile { path: "tips".into(), section: Section::Tips, units });
        }
        if let Some(script) = texts.find(MAILS) {
            let units = texts.mails(script, &mut mails)?;
            files.push(TextFile { path: "phone/mails".into(), section: Section::Phone, units });
        }
        if let Some(script) = texts.find(BOARDS) {
            let units = texts.boards(script, &mut pages)?;
            files.push(TextFile { path: "phone/boards".into(), section: Section::Boards, units });
        }
        files.push(TextFile { path: "interface".into(), section: Section::Interface, units: texts.interface()? });
        Ok(Self { scripts, files, mails, words, pages, pictures: BTreeMap::new() })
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
        message(&self.scripts[id.script], id.index)
    }

    /// The script that has a name, without its extension.
    pub fn script(&self, stem: &str) -> Option<usize> {
        Texts { scripts: &self.scripts }.find(stem)
    }

    /// Whether the game has the picture that the words of the table were measured on.
    pub fn is_known(&self, picture: usize) -> bool {
        self.pictures.get(&picture) == Some(&true)
    }

    /// Strings that list the characters that cannot start a line, and those that cannot end one.
    pub fn line_rules(&self) -> [Option<StringId>; 2] {
        let script = self.script(SYSTEM).filter(|&script| self.scripts[script].len() > 1);
        [0, 1].map(|index| script.map(|script| StringId { script, index }))
    }
}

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

    fn scene(&self, script: usize, names: &mut BTreeMap<Vec<u16>, usize>) -> Result<Vec<Unit>> {
        let mut units = Vec::new();
        for index in 0..self.scripts[script].len() {
            let message = self.message(script, index)?;
            if message.glyphs().next().is_none() {
                continue;
            }
            let notes = message.speaker.iter().map(|name| speaker_text(name)).collect();
            units.push(Unit {
                context: Some(index.to_string()),
                notes,
                source: message.text(),
                target: Target::Strings(vec![StringId { script, index }]),
            });
            if let Some(name) = message.speaker {
                *names.entry(name).or_default() += 1;
            }
        }
        Ok(units)
    }

    fn tips(&self, script: usize, list: &mut Vec<Word>) -> Result<Vec<Unit>> {
        let words = self.scripts[script].label_words(TIPS_LABEL)?;
        let id = |index: u16| StringId { script, index: index.into() };
        let mut units = Units::default();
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
            units.shared("category", vec![], self.text(script, *category)?, id(*category));
            let mut strings = vec![id(*title)];
            let spoken = self.text(script, *reading)?;
            if spoken == heading {
                strings.push(id(*reading));
            }
            list.push(Word {
                category: usize::from(*category),
                title: usize::from(*title),
                reading: (spoken != heading).then(|| usize::from(*reading)),
                pages: texts.iter().map(|&text| usize::from(text)).collect(),
            });
            units.list.push(Unit {
                context: Some(format!("{number} title")),
                notes: vec![],
                source: heading.clone(),
                target: Target::Title { strings, sort_key: id(*sort_key) },
            });
            if spoken != heading {
                units.single(format!("{number} reading"), vec![format!("Reading of: {heading}")], spoken, id(*reading));
            }
            for (page, &text) in texts.iter().enumerate() {
                let context = if page == 0 { format!("{number} text") } else { format!("{number} text {}", page + 1) };
                units.single(context, vec![heading.clone()], self.text(script, text)?, id(text));
            }
        }
        Ok(units.list)
    }

    fn mails(&self, script: usize, list: &mut Vec<Mail>) -> Result<Vec<Unit>> {
        let words = self.scripts[script].label_words(MAILS_LABEL)?;
        let id = |index: u16| StringId { script, index: index.into() };
        let mut units = Units::default();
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
            let note = if subject_text.is_empty() {
                contact_text.clone()
            } else {
                format!("{contact_text}, “{subject_text}”")
            };
            units.shared("contact", vec![], contact_text, id(contact));
            units.shared("subject", vec![], subject_text, id(subject));
            units.numbered(format!("{} text", number + 1), vec![note], self.text(script, text)?, id(text));
        }
        Ok(units.list)
    }

    /// Groups the lines of the message boards into paragraphs.
    fn boards(&self, script: usize, pages: &mut Vec<Page>) -> Result<Vec<Unit>> {
        let mut units = Vec::new();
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
                units.push(Unit {
                    context: Some(format!("page {} line {}", page + 1, start + 1)),
                    notes: vec![format!("{available} lines of {} characters at most", width / FIXED_WIDTH)],
                    source: source.join("\n"),
                    target: Target::Lines(Lines {
                        first: StringId { script, index: string },
                        used,
                        available,
                        indent,
                        width,
                    }),
                });
                start += used;
            }
            pages.push(Page { lines: texts.len(), is_wide, paragraphs });
        }
        Ok(units)
    }

    fn interface(&self) -> Result<Vec<Unit>> {
        let mut units = Units::default();
        for (stem, range) in INTERFACE {
            let Some(script) = self.find(stem) else { continue };
            let count = self.scripts[script].len();
            for index in *range.start()..count.min(range.end().saturating_add(1)) {
                let message = self.message(script, index)?;
                let text = message.text();
                // Phone numbers are written `080X417X806`.
                let has_words = text.chars().any(|c| c.is_alphabetic() && c != 'X');
                if has_words && !message.glyphs().any(charset::is_japanese) {
                    units.add(None, vec![], text, StringId { script, index });
                }
            }
        }
        Ok(units.list)
    }
}

/// Units under construction. A text that comes back with the same context is kept once.
#[derive(Default)]
struct Units {
    list: Vec<Unit>,
    known: HashMap<(Option<String>, String), usize>,
}

impl Units {
    fn add(&mut self, context: Option<&str>, notes: Vec<String>, source: String, string: StringId) {
        if source.is_empty() {
            return;
        }
        let key = (context.map(str::to_owned), source);
        if let Some(&known) = self.known.get(&key) {
            if let Target::Strings(strings) = &mut self.list[known].target {
                strings.push(string);
            }
            return;
        }
        self.known.insert(key.clone(), self.list.len());
        self.list.push(Unit { context: key.0, notes, source: key.1, target: Target::Strings(vec![string]) });
    }

    fn shared(&mut self, context: &str, notes: Vec<String>, source: String, string: StringId) {
        self.add(Some(context), notes, source, string);
    }

    /// A text with its own number. The same text under another number joins the first one.
    fn numbered(&mut self, context: String, notes: Vec<String>, source: String, string: StringId) {
        let key = (Some("text".to_owned()), source.clone());
        if let Some(&known) = self.known.get(&key) {
            if let Target::Strings(strings) = &mut self.list[known].target {
                strings.push(string);
            }
        } else if !source.is_empty() {
            self.known.insert(key, self.list.len());
            self.single(context, notes, source, string);
        }
    }

    fn single(&mut self, context: String, notes: Vec<String>, source: String, string: StringId) {
        if !source.is_empty() {
            self.list.push(Unit { context: Some(context), notes, source, target: Target::Strings(vec![string]) });
        }
    }
}

/// Reads a string of a script.
fn message(script: &Script, index: usize) -> Result<Message<'_>> {
    let tokens = tokens(script.string(index))
        .map_err(|reason| Error::game_file(&script.name, format!("string {index}: {reason}")))?;
    let phone = script.name.starts_with(MAILS) || script.name.starts_with(BOARDS);
    Ok(Message::parse(&tokens, if phone { Style::Fixed } else { Style::Proportional }))
}

/// Words drawn in some pictures. Those that come back in the same place are together.
fn words(pictures: impl Iterator<Item = usize>) -> Vec<Unit> {
    let mut units = Vec::<Unit>::new();
    for number in pictures {
        let picture = &captions::TABLE.pictures[number];
        for (words, content) in picture.words.iter().enumerate() {
            let id = (number, words);
            let known = units.iter_mut().find(|unit| unit.key() == (Some(&picture.screen), &content.text));
            if let Some(Unit { notes, target: Target::Words(places), .. }) = known {
                places.push(id);
                if !notes.contains(&picture.name) {
                    notes.push(picture.name.clone());
                }
                continue;
            }
            units.push(Unit {
                context: Some(picture.screen.clone()),
                notes: vec![picture.name.clone()],
                source: content.text.clone(),
                target: Target::Words(vec![id]),
            });
        }
    }
    units
}

/// Speaker names, the most frequent first.
fn speakers(names: BTreeMap<Vec<u16>, usize>) -> Vec<Unit> {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    let unit = |(name, _): (Vec<u16>, usize)| Unit {
        context: None,
        notes: vec![],
        source: speaker_text(&name),
        target: Target::Speaker(name),
    };
    names.into_iter().map(unit).collect()
}

fn speaker_text(name: &[u16]) -> String {
    let style = charset::style_of(name.iter().copied()).unwrap_or(Style::Proportional);
    name.iter().filter_map(|&glyph| charset::character(glyph, style)).collect()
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
