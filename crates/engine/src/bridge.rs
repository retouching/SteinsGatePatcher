//! Puts a translation made from a version of the game in another one.
//!
//! The versions have the same scenes, the same mails and the same menus, but each one has its own numbers for its
//! texts, and cuts some dialogues, pages and messages in another way. `bridge/` has a file for each version, that says
//! which texts are the same: positions, numbers and hashes, without any text of the game.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use crate::captions::{TABLE, numbered};
use crate::catalog::{
    BOARDS, BOARDS_LABELS, Catalog, Join, Lines, MAILS, PAGE_END, SCENES, StringId, TIPS, TIPS_END, TIPS_LABEL, Target,
    TextFile, glossary, hash, indent_width, key_of, letters, page_width, words,
};
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::flow::{self, Edit, Show};
use crate::launcher;
use crate::po;
use crate::sc3::{Script, Tokens, code};
use crate::texts::check_tags;
use crate::translation::Files;

/// The file of the speaker names.
const NAMES: &str = "names";

/// The symbols that the English and the Japanese versions have at the end of their font, which is the same. In the fonts
/// in Chinese, other characters are there.
const SYMBOLS: &[(&str, &str)] = &[
    ("{glyph 227}", "…"),
    ("{glyph 272}", "キタ"),
    ("{glyph 1181}", "牧"),
    ("{glyph 1182}", "瀬"),
    ("{glyph 1183}", "紅"),
    ("{glyph 1184}", "莉"),
    ("{glyph 1185}", "栖"),
    ("{glyph 2837}", "凵"),
    ("{glyph 2882}", "Д"),
    ("{glyph 2883}", "ムリ"),
    ("{glyph 2884}", "カエ"),
    ("{glyph 2885}", "レ"),
    ("{glyph 2886}", "ハハ"),
    ("{glyph 2887}", "アッ"),
    ("{glyph 2888}", "ー"),
    ("{glyph 2889}", "マダ"),
    ("{glyph 2890}", "ー"),
    ("{glyph 2891}", "チン"),
    ("{glyph 2892}", "オワ"),
    ("{glyph 2893}", "タ"),
    ("{glyph 2894}", "＾"),
];

/// The way from the version of a translation to the one of the game.
pub struct Bridge {
    from: Table<'static>,
    to: Table<'static>,
    wanted: Edition,
}

/// What a version has. Its names, its categories, its lines and its pages are at the same places in the lists of every
/// version, and the texts of its scenes have the numbers that they would have if it had those of all the others.
#[derive(Default)]
struct Table<'t> {
    /// A hash of the code of its scripts.
    build: u32,
    /// The texts of each scene that this version does not have.
    scenes: HashMap<&'t str, Vec<Missing>>,
    /// The keys of its texts. Nothing for those that only others have.
    names: Vec<Option<u32>>,
    categories: Vec<Option<u32>>,
    words: Vec<Word>,
    /// The lines of some scripts that go together.
    lines: HashMap<&'t str, Vec<Vec<u16>>>,
    /// Each text with its key, and the strings that have it.
    mails: Vec<(u32, Vec<u16>)>,
    interface: Vec<(u32, Vec<(&'t str, u16)>)>,
    pages: Vec<Page>,
    /// The pictures that are not the same in every version.
    pictures: HashMap<&'t str, Picture<'t>>,
}

/// A text of a scene that a version does not have, and where it would be.
struct Missing {
    text: usize,
    at: usize,
    is_first: bool,
    /// Its place in the names.
    name: Option<usize>,
    voice: Vec<u8>,
}

/// A word of the glossary.
struct Word {
    /// Its number in the glossary of all the versions, or 0 if no other version has it.
    number: usize,
    has_reading: bool,
    pages: usize,
}

/// A page of the message boards.
struct Page {
    lines: usize,
    paragraphs: Vec<Paragraph>,
}

struct Paragraph {
    /// Number of its first line, from 0.
    line: usize,
    used: usize,
    indent: String,
    /// Whether it starts a message.
    is_first: bool,
}

#[derive(Clone, Copy)]
struct Picture<'t> {
    /// The start of its fingerprint.
    start: &'t str,
    /// Whether the game takes pieces of it, which are not at the same places in every version.
    has_pieces: bool,
}

/// What a file of the translation says of each text: its letters, and whether it is translated.
#[derive(Default)]
struct Translated(HashMap<u32, (u32, bool)>);

/// A game that takes the texts of another version.
struct Crossing<'b> {
    bridge: &'b Bridge,
    catalog: Catalog,
    /// The first string that has each speaker name.
    speakers: HashMap<u32, StringId>,
}

/// A file under construction, and what the translation says of its texts.
struct Crossed {
    file: TextFile,
    translated: Translated,
}

impl Bridge {
    /// Nothing for a translation of the same version. An update of the game may move everything: only the versions
    /// that the tables were made from have a way.
    pub fn between(from: Edition, catalog: &Catalog) -> Result<Option<Self>> {
        if from == catalog.edition {
            return Ok(None);
        }
        let [theirs, ours] = [from, catalog.edition].map(Table::of);
        if build(&catalog.scripts) != ours.build {
            return Err(Error::WrongEdition { wanted: from, found: catalog.edition });
        }
        Ok(Some(Self { from: theirs, to: ours, wanted: from }))
    }

    /// The game, with the texts of the version that the translation was made from.
    pub fn cross(&self, mut catalog: Catalog, files: &Files) -> Result<Catalog> {
        let chosen = catalog.choose(files.list("text", &["po"])).into_iter();
        let translated = chosen
            .map(|path| path.map_or(Ok(Translated::default()), |path| Translated::read(files, path, self.wanted)));
        let translated = translated.collect::<Result<Vec<_>>>()?;
        let official = std::mem::take(&mut catalog.files);
        let names = official.iter().filter(|file| file.stem() == NAMES).flat_map(TextFile::units);
        let speakers = names.filter_map(|unit| match unit.target {
            Target::Speaker(id, _) => Some((key_of(unit.context, unit.source), *id)),
            _ => None,
        });
        let speakers = speakers.collect();
        let is_chinese = |edition| matches!(edition, Edition::SimplifiedChinese | Edition::TraditionalChinese);
        if is_chinese(catalog.edition) && !is_chinese(self.wanted) {
            catalog.symbols = SYMBOLS;
        }
        let mut crossing = Crossing { bridge: self, catalog, speakers };
        for (official, translated) in official.iter().zip(translated) {
            let file = TextFile::new(official.path.as_str(), official.section);
            let mut crossed = Crossed { file, translated };
            match official.stem() {
                stem if stem.starts_with(SCENES) => crossing.scene(stem, &mut crossed)?,
                NAMES => crossing.names(&mut crossed)?,
                "tips" => crossing.tips(official, &mut crossed)?,
                "mails" => crossing.mails(&mut crossed)?,
                "boards" => crossing.boards(&mut crossed)?,
                "interface" => crossing.interface(&mut crossed)?,
                "launcher" => crossed.file = launcher::text_file(crossing.catalog.edition),
                _ => crossed.file = crossing.pictures(),
            }
            crossing.catalog.files.push(crossed.file);
        }
        Ok(crossing.catalog)
    }

    /// Whether a picture of the translation cannot take the place of the one of the game: `made_from` is the
    /// fingerprint of the picture that it was made from, if it is known. Nothing for a picture that every version has.
    pub fn is_other(&self, picture: &str, made_from: Option<&str>) -> Option<bool> {
        let (theirs, ours) = (self.from.pictures.get(picture)?, self.to.pictures.get(picture)?);
        let is_it = |picture: &Picture| made_from.is_none_or(|made_from| made_from.starts_with(picture.start));
        let is_same = theirs.start == ours.start || !theirs.has_pieces;
        Some(!(is_same && is_it(theirs) || made_from.is_some() && is_it(ours)))
    }
}

/// A hash of the code of some scripts.
fn build(scripts: &[Script]) -> u32 {
    let mut scripts: Vec<_> = scripts.iter().collect();
    scripts.sort_by(|a, b| a.name.cmp(&b.name));
    hash(scripts.into_iter().flat_map(Script::code).copied())
}

/// What each text of a version is called in another one. A text of the other version that several of them could be is
/// the one that it is the most often, which comes first.
fn pairs(theirs: &[Option<u32>], ours: &[Option<u32>]) -> Vec<(u32, Vec<u32>)> {
    let (mut pairs, mut taken) = (Vec::<(u32, Vec<u32>)>::new(), HashSet::new());
    for (their, our) in theirs.iter().zip(ours) {
        let &Some(their) = their else { continue };
        let at = pairs.iter().position(|(key, _)| *key == their).unwrap_or_else(|| {
            pairs.push((their, Vec::new()));
            pairs.len() - 1
        });
        pairs[at].1.extend(our.filter(|&our| taken.insert(our)));
    }
    pairs
}

fn strings(ids: &[StringId]) -> Target {
    match ids.split_first() {
        Some((&first, others)) => Target::Strings(first, others.into()),
        None => Target::Nowhere,
    }
}

impl Translated {
    fn read(files: &Files, path: &str, edition: Edition) -> Result<Self> {
        let text = files.read(path)?;
        // The report says what is wrong with the file.
        let entries = str::from_utf8(&text).ok().and_then(|text| po::parse(text).ok()).unwrap_or_default();
        let mut translated = Self::default();
        for entry in &entries {
            let (context, source) = entry.key();
            let letters = letters(source);
            // The official text stays where the tags are wrong.
            let is_done = entry.done().is_some_and(|text| check_tags(source, text, edition).is_ok());
            for source in [source, ""] {
                translated.0.insert(key_of(context, source), (letters, is_done));
            }
        }
        Ok(translated)
    }
}

impl Crossed {
    /// The letters of a text of the translation.
    fn letters_of(&self, key: u32) -> u32 {
        self.translated.0.get(&key).map_or(0, |&(letters, _)| letters)
    }

    /// Whether a text that its context tells is translated.
    fn has(&self, context: &str) -> bool {
        self.translated.0.get(&key_of(Some(context), "")).is_some_and(|&(_, is_done)| is_done)
    }
}

/// A text of a scene in the two versions.
struct Row<'t> {
    /// Its number in the version of the translation.
    their: Option<usize>,
    our: Our<'t>,
}

#[derive(Clone, Copy)]
enum Our<'t> {
    Text(usize),
    Missing(&'t Missing),
}

impl Row<'_> {
    fn is_apart(&self) -> bool {
        self.their.is_none() || matches!(self.our, Our::Missing(_))
    }
}

/// The texts of a scene, in the order of both versions.
fn rows<'t>(texts: usize, theirs: &'t [Missing], ours: &'t [Missing]) -> Vec<Row<'t>> {
    let (mut theirs, mut missing) = (theirs.iter().peekable(), ours.iter().peekable());
    let (mut their, mut our) = (0.., 0..);
    let rows = (0..texts + ours.len()).filter_map(|text| {
        let is_theirs = theirs.next_if(|missing| missing.text == text).is_none();
        let their = is_theirs.then(|| their.next()).flatten();
        let our = match missing.next_if(|missing| missing.text == text) {
            Some(missing) => Our::Missing(missing),
            None => Our::Text(our.next()?),
        };
        // Neither of them may have it.
        (their.is_some() || matches!(our, Our::Text(_))).then_some(Row { their, our })
    });
    rows.collect()
}

/// The texts that the two versions do not cut at the same places: those that only one has, with the one before and the
/// one after, which may have a part of them.
fn groups(rows: &[Row]) -> Vec<Range<usize>> {
    let (mut groups, mut done) = (Vec::new(), 0);
    while let Some(first) = (done..rows.len()).find(|&row| rows[row].is_apart()) {
        let mut last = first;
        while let Some(next) = (last + 1..rows.len().min(last + 3)).rev().find(|&row| rows[row].is_apart()) {
            last = next;
        }
        groups.push(first.saturating_sub(1)..rows.len().min(last + 2));
        done = last + 1;
    }
    groups
}

impl Crossing<'_> {
    /// Gives a scene the dialogues of the other version, where they are all translated. Elsewhere the official ones
    /// stay: a text cannot go in without those that say the rest.
    fn scene(&mut self, stem: &str, crossed: &mut Crossed) -> Result<()> {
        let Some(script) = self.catalog.script(stem) else { return Ok(()) };
        let [theirs, ours] =
            [&self.bridge.from, &self.bridge.to].map(|table| table.scenes.get(stem).map_or(&[][..], Vec::as_slice));
        let rows = rows(self.catalog.scripts[script].len(), theirs, ours);
        let mut places: Vec<_> = rows
            .iter()
            .map(|row| match row.our {
                Our::Text(text) => Some(text),
                Our::Missing(_) => None,
            })
            .collect();
        let (mut edits, mut added) = (Vec::new(), Vec::new());
        for group in groups(&rows) {
            if !rows[group.clone()].iter().filter_map(|row| row.their).all(|text| crossed.has(&text.to_string())) {
                places[group].fill(None);
                continue;
            }
            for (number, row) in group.clone().zip(&rows[group]) {
                match row.our {
                    Our::Missing(missing) => {
                        let &Missing { at, is_first, name, ref voice, .. } = missing;
                        let name = name.map(|name| self.name(name)).transpose()?.flatten();
                        edits.push(Edit::Show(Show { at, is_first, name, voice }));
                        added.push(number);
                    }
                    Our::Text(text) if row.their.is_none() => edits.push(Edit::Hide(text)),
                    Our::Text(_) => {}
                }
            }
        }
        if !edits.is_empty() {
            let (changed, numbers) = flow::change(&self.catalog.scripts[script], &edits)?;
            self.catalog.scripts[script] = changed;
            added.into_iter().zip(numbers).for_each(|(row, number)| places[row] = Some(number));
        }
        for (row, place) in rows.iter().zip(places) {
            let Some(text) = row.their else { continue };
            let target = strings(place.map(|place| StringId::new(script, place)).as_slice());
            self.push(crossed, &text.to_string(), target)?;
        }
        Ok(())
    }

    /// Adds a text that its context tells.
    fn push(&self, crossed: &mut Crossed, context: &str, target: Target) -> Result<()> {
        self.push_key(crossed, key_of(Some(context), ""), context, target)
    }

    fn push_key(&self, crossed: &mut Crossed, key: u32, context: &str, target: Target) -> Result<()> {
        let letters = match (crossed.translated.0.get(&key), target.strings().next()) {
            (Some(&(letters, _)), _) => letters,
            // The translation does not have it: the official text says how long it is.
            (None, Some(id)) => letters(&self.catalog.message(id)?.text()),
            (None, None) => 0,
        };
        crossed.file.push_key(key, context, letters, target);
        Ok(())
    }

    /// A speaker name of the game, from its place in the names, as it is in the strings.
    fn name(&self, name: usize) -> Result<Option<&[u8]>> {
        let key = self.bridge.to.names.get(name).copied().flatten();
        let Some(&id) = key.and_then(|key| self.speakers.get(&key)) else { return Ok(None) };
        Ok(self.catalog.message(id)?.speaker.map(Tokens::bytes))
    }

    fn names(&self, crossed: &mut Crossed) -> Result<()> {
        for (key, names) in pairs(&self.bridge.from.names, &self.bridge.to.names) {
            let ids: Vec<_> = names.iter().filter_map(|name| self.speakers.get(name)).copied().collect();
            let target = match ids.split_first() {
                Some((&first, others)) => Target::Speaker(first, others.into()),
                None => Target::Nowhere,
            };
            self.push_key(crossed, key, "", target)?;
        }
        Ok(())
    }

    /// The words that the other version does not have keep their official texts.
    fn tips(&mut self, official: &TextFile, crossed: &mut Crossed) -> Result<()> {
        let Some(script) = self.catalog.script(TIPS) else { return Ok(()) };
        let id = |index: u16| StringId::new(script, index.into());
        let categories: HashMap<_, _> =
            official.units().map(|unit| (key_of(unit.context, unit.source), unit.target)).collect();
        for (key, names) in pairs(&self.bridge.from.categories, &self.bridge.to.categories) {
            let targets = names.iter().filter_map(|name| categories.get(name));
            let ids: Vec<_> = targets.flat_map(|target| target.strings()).collect();
            self.push_key(crossed, key, "category", strings(&ids))?;
        }

        let mut entries = glossary(&self.catalog.scripts[script])?;
        let mut parts = self.catalog.scripts[script].parts()?;
        let (mut units, mut is_cut) = (Vec::new(), false);
        let ours = self.bridge.to.words.iter().map(|word| word.number);
        let ours: HashMap<_, _> = ours.zip(0..entries.len()).filter(|&(number, _)| number > 0).collect();
        for (number, word) in (1..).zip(&self.bridge.from.words) {
            let entry = ours.get(&word.number).map(|&at| &mut entries[at]);
            let page = |page: usize| if page == 0 { String::new() } else { format!(" {}", page + 1) };
            let texts: Vec<_> = (0..word.pages).map(|at| format!("{number} text{}", page(at))).collect();
            let (mut title, mut reading, mut pages) = (Target::Nowhere, Target::Nowhere, Vec::new());
            if let Some(entry) = entry {
                let same = (!word.has_reading).then(|| id(entry.reading));
                title = Target::Title { title: id(entry.title), reading: same, sort_key: id(entry.sort_key) };
                reading = strings(&[id(entry.reading)]);
                let first = entry.pages.first().and_then(|&page| parts.strings.get(usize::from(page)));
                if entry.pages.len() != word.pages
                    && texts.iter().all(|text| crossed.has(text))
                    && let Some(first) = first.cloned()
                {
                    // The new pages are written like the first one.
                    while entry.pages.len() < word.pages {
                        entry.pages.push(parts.strings.len() as u16);
                        parts.strings.push(first.clone());
                    }
                    entry.pages.truncate(word.pages);
                    is_cut = true;
                }
                if entry.pages.len() == word.pages {
                    pages.extend(entry.pages.iter().map(|&page| id(page)));
                }
            }
            units.push((format!("{number} title"), title));
            units.extend(word.has_reading.then(|| (format!("{number} reading"), reading)));
            let mut pages = pages.into_iter();
            units.extend(texts.into_iter().map(|text| (text, strings(pages.next().as_slice()))));
        }
        if is_cut {
            let words = entries.iter().flat_map(|entry| {
                let pages = entry.pages.len() as u16;
                let start = [pages, entry.category, entry.title, entry.reading, entry.sort_key];
                start.into_iter().chain(entry.pages.iter().copied())
            });
            parts.replace(TIPS_LABEL, &words.chain([TIPS_END]).collect::<Vec<_>>());
            self.catalog.scripts[script] = Script::from_parts(&self.catalog.scripts[script].name, &parts)?;
        }
        units.into_iter().try_for_each(|(context, target)| self.push(crossed, &context, target))
    }

    fn mails(&self, crossed: &mut Crossed) -> Result<()> {
        let Some(script) = self.catalog.script(MAILS) else { return Ok(()) };
        for (key, lines) in &self.bridge.from.mails {
            let ids = lines.iter().map(|&line| StringId::new(script, line.into()));
            let target = strings(&self.shown(ids)?);
            self.push_key(crossed, *key, "", target)?;
        }
        Ok(())
    }

    /// The strings that are not blank in the game.
    fn shown(&self, ids: impl Iterator<Item = StringId>) -> Result<Vec<StringId>> {
        let mut shown = Vec::new();
        for id in ids.filter(|id| id.index() < self.catalog.scripts[id.script()].len()) {
            if self.catalog.message(id)?.glyphs().next().is_some() {
                shown.push(id);
            }
        }
        Ok(shown)
    }

    fn interface(&mut self, crossed: &mut Crossed) -> Result<()> {
        /// The numbers that stand for the lines of the other version start here: no script has as many strings.
        const APART: usize = 0x8000;
        let Bridge { from, to, .. } = self.bridge;
        let mut joins = BTreeMap::<(usize, usize), Join>::new();
        for (key, lines) in &from.interface {
            let mut ids = Vec::new();
            for &(stem, line) in lines {
                let Some(script) = self.catalog.script(stem) else { continue };
                let id = |line: u16| StringId::new(script, line.into());
                let rows = from.lines.get(stem).into_iter().flatten().zip(to.lines.get(stem).into_iter().flatten());
                let row = rows.enumerate().find(|(_, (theirs, _))| theirs.contains(&line));
                match row {
                    None => ids.extend(self.shown([id(line)].into_iter())?),
                    Some((_, (_, ours))) if ours.is_empty() => {}
                    Some((_, (theirs, ours))) if theirs.len() == 1 && ours.len() == 1 => ids.push(id(ours[0])),
                    Some((row, (theirs, ours))) => {
                        let part = StringId::new(script, APART + usize::from(line));
                        let lines = || ours.iter().map(|&line| id(line)).collect();
                        let join = joins.entry((script, row));
                        let join = join.or_insert_with(|| Join { parts: vec![None; theirs.len()], lines: lines() });
                        let at = theirs.iter().position(|&their| their == line).unwrap_or_default();
                        join.parts[at] = Some(part);
                        ids.push(part);
                    }
                }
            }
            crossed.file.push_key(*key, "", crossed.letters_of(*key), strings(&ids));
        }
        self.catalog.joins = joins.into_values().collect();
        Ok(())
    }

    /// Lays out the messages of the boards as in the other version, where all their paragraphs are translated. The
    /// others stay as they are in the game.
    fn boards(&mut self, crossed: &mut Crossed) -> Result<()> {
        let Some(script) = self.catalog.script(BOARDS) else { return Ok(()) };
        let mut parts = self.catalog.scripts[script].parts()?;
        let mut units = Vec::new();
        let pages = self.bridge.from.pages.iter().zip(&self.bridge.to.pages);
        for (page, (theirs, ours)) in pages.enumerate() {
            let label = BOARDS_LABELS.start() + page;
            let words = self.catalog.scripts[script].label_words(label)?;
            let end = words.iter().position(|&word| word == PAGE_END).unwrap_or(words.len());
            let (mut lines, mut is_new) = (Vec::new(), false);
            for (their, our) in theirs.messages().into_iter().zip(ours.messages()) {
                let context = |paragraph: &Paragraph| format!("page {} line {}", page + 1, paragraph.line + 1);
                let is_done = their.paragraphs.iter().all(|&(paragraph, _)| crossed.has(&context(paragraph)));
                if !is_done {
                    lines.extend_from_slice(words[..end].get(our.lines).unwrap_or_default());
                    units.extend(their.paragraphs.iter().map(|(paragraph, _)| (context(paragraph), Target::Nowhere)));
                    continue;
                }
                is_new = true;
                let first = parts.strings.len();
                lines.extend((first..first + their.lines.len()).map(|line| line as u16));
                parts.strings.resize(first + their.lines.len(), vec![code::END]);
                for (paragraph, available) in their.paragraphs {
                    let lines = Lines {
                        first: StringId::new(script, first + paragraph.line - their.lines.start),
                        used: paragraph.used,
                        available,
                        indent: paragraph.indent.clone(),
                        width: page_width(page) - paragraph.indent.chars().map(indent_width).sum::<u32>(),
                        is_new: true,
                    };
                    units.push((context(paragraph), Target::Lines(Box::new(lines))));
                }
            }
            if is_new {
                lines.extend_from_slice(&words[end..]);
                parts.replace(label, &lines);
            }
        }
        self.catalog.scripts[script] = Script::from_parts(&self.catalog.scripts[script].name, &parts)?;
        units.into_iter().try_for_each(|(context, target)| self.push(crossed, &context, target))
    }

    /// The words of the pictures, which are at the same places in the table of the captions.
    fn pictures(&self) -> TextFile {
        let edition = |number: usize, edition: Edition| {
            numbered(&TABLE.pictures[number].name, edition).map_or(number, |(number, _)| number)
        };
        let theirs = self.catalog.pictures.numbers().map(|picture| edition(picture, self.bridge.wanted));
        words(theirs, |(picture, words)| {
            let ours = edition(picture, self.catalog.edition);
            (words < TABLE.pictures[ours].words.len()).then_some((ours, words))
        })
    }
}

/// A message of a page.
struct Message<'t> {
    /// Its lines, with the blank ones after it.
    lines: Range<usize>,
    /// Its paragraphs, with the number of lines that each may take.
    paragraphs: Vec<(&'t Paragraph, usize)>,
}

impl Page {
    fn messages(&self) -> Vec<Message<'_>> {
        let ends = self.paragraphs.iter().skip(1).map(|next| next.line).chain([self.lines]);
        let mut messages = Vec::<Message>::new();
        for (paragraph, end) in self.paragraphs.iter().zip(ends) {
            if paragraph.is_first || messages.is_empty() {
                let start = messages.last().map_or(0, |message| message.lines.end);
                messages.push(Message { lines: start..end, paragraphs: Vec::new() });
            }
            if let Some(message) = messages.last_mut() {
                message.lines.end = end;
                // A text can take a line more than in the other version, where the commas may be narrower: it has the
                // blank ones that follow.
                message.paragraphs.push((paragraph, end - paragraph.line));
            }
        }
        messages
    }
}

impl Table<'static> {
    fn of(edition: Edition) -> Self {
        Table::read(match edition {
            Edition::English => include_str!("bridge/english.txt"),
            Edition::Japanese => include_str!("bridge/japanese.txt"),
            Edition::SimplifiedChinese => include_str!("bridge/simplified-chinese.txt"),
            Edition::TraditionalChinese => include_str!("bridge/traditional-chinese.txt"),
        })
        .expect("the tables are valid")
    }
}

impl<'t> Table<'t> {
    /// Each line starts with what it lists.
    fn read(text: &'t str) -> Option<Self> {
        let mut table = Self::default();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let (kind, rest) = line.split_once(' ')?;
            let mut list = rest.split(' ');
            match kind {
                "build" => table.build = key(rest)?,
                "scene" => _ = table.scenes.insert(list.next()?, list.map(Missing::read).collect::<Option<_>>()?),
                "names" => table.names = keys(list)?,
                "categories" => table.categories = keys(list)?,
                "words" => table.words = list.map(Word::read).collect::<Option<_>>()?,
                "lines" => _ = table.lines.insert(list.next()?, list.map(numbers).collect::<Option<_>>()?),
                "mails" => table.mails = list.map(|text| with_key(text, numbers)).collect::<Option<_>>()?,
                "interface" => table.interface = list.map(|text| with_key(text, places)).collect::<Option<_>>()?,
                "page" => {
                    let lines = list.next()?.parse().ok()?;
                    table.pages.push(Page { lines, paragraphs: list.map(Paragraph::read).collect::<Option<_>>()? });
                }
                "pictures" => table.pictures = list.map(Picture::read).collect::<Option<_>>()?,
                _ => return None,
            }
        }
        Some(table)
    }
}

fn key(text: &str) -> Option<u32> {
    u32::from_str_radix(text, 16).ok()
}

/// `-` for the texts that the version does not have.
fn keys<'t>(list: impl Iterator<Item = &'t str>) -> Option<Vec<Option<u32>>> {
    list.map(|text| if text == "-" { Some(None) } else { key(text).map(Some) }).collect()
}

/// `4+5`, or `-` for none.
fn numbers(text: &str) -> Option<Vec<u16>> {
    if text == "-" {
        return Some(Vec::new());
    }
    text.split('+').map(|number| number.parse().ok()).collect()
}

/// `_SYSTEM:4+5;_TIPS:6`.
fn places(text: &str) -> Option<Vec<(&str, u16)>> {
    let mut places = Vec::new();
    for part in text.split(';') {
        let (script, lines) = part.split_once(':')?;
        places.extend(numbers(lines)?.into_iter().map(|line| (script, line)));
    }
    Some(places)
}

/// `1a2b3c4d=` and what a text with this key has.
fn with_key<'t, T>(text: &'t str, read: impl Fn(&'t str) -> Option<T>) -> Option<(u32, T)> {
    let (start, rest) = text.split_once('=')?;
    Some((key(start)?, read(rest)?))
}

impl Missing {
    /// `12@1a4`, then `!` if what jumps there shows it, `*3` for a name and `=80000000` for a voice.
    fn read(text: &str) -> Option<Self> {
        let (text, voice) = text.split_once('=').unwrap_or((text, ""));
        let (text, name) = text.split_once('*').map_or((text, None), |(text, name)| (text, Some(name)));
        let (at, is_first) = text.strip_suffix('!').map_or((text, false), |text| (text, true));
        let (text, at) = at.split_once('@')?;
        let byte = |at: usize| u8::from_str_radix(voice.get(at..at + 2)?, 16).ok();
        Some(Self {
            text: text.parse().ok()?,
            at: usize::from_str_radix(at, 16).ok()?,
            is_first,
            name: name.map(|name| name.parse().ok()).map_or(Some(None), |name| name.map(Some))?,
            voice: (0..voice.len()).step_by(2).map(byte).collect::<Option<_>>()?,
        })
    }
}

impl Word {
    /// `12`, then `r` if it says how it is read and `:2` if it has two pages.
    fn read(text: &str) -> Option<Self> {
        let (text, pages) = text.split_once(':').unwrap_or((text, "1"));
        let number = text.trim_end_matches('r');
        Some(Self { number: number.parse().ok()?, has_reading: number != text, pages: pages.parse().ok()? })
    }
}

impl Paragraph {
    /// `4:2` for two lines from the fourth one, with a `/` before it if it starts a message, then `:w` for a wide space
    /// before each line or `:5` for as many narrow ones.
    fn read(text: &str) -> Option<Self> {
        let place = text.trim_start_matches('/');
        let mut parts = place.split(':');
        let line = parts.next()?.parse::<usize>().ok()?.checked_sub(1)?;
        let used = parts.next()?.parse().ok()?;
        let indent = match parts.next() {
            None => String::new(),
            Some("w") => "\u{3000}".into(),
            Some(spaces) => " ".repeat(spaces.parse().ok()?),
        };
        Some(Self { line, used, indent, is_first: place != text })
    }
}

impl<'t> Picture<'t> {
    /// `bg/IBG008=91846c7b`, with a `!` after it if the game takes pieces of it.
    fn read(text: &'t str) -> Option<(&'t str, Self)> {
        let (name, start) = text.split_once('=')?;
        let place = start.trim_end_matches('!');
        Some((name, Self { start: place, has_pieces: place != start }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{Fonts, Sheet};
    use crate::markup;
    use crate::report::{ProblemKind, Report};
    use crate::testing::{F, Folder, P, dialogue, plain, script, system_script, whole_scene};
    use crate::texts::Texts;
    use crate::translation;

    /// Length of the instructions of a text without a voice.
    const BLOCK: usize = 24;

    /// The versions, two by two.
    fn ways() -> impl Iterator<Item = (Edition, Edition)> {
        Edition::ALL.into_iter().flat_map(|from| Edition::ALL.map(|to| (from, to))).filter(|(from, to)| from != to)
    }

    #[test]
    fn the_tables_go_together() {
        for (from, to) in ways() {
            let (theirs, ours) = (Table::of(from), Table::of(to));
            assert_ne!(theirs.build, ours.build);
            assert_eq!(theirs.names.len(), ours.names.len());
            assert_eq!(theirs.categories.len(), ours.categories.len());
            assert_eq!([&theirs, &ours].map(|table| table.pages.len()), [BOARDS_LABELS.count(); 2]);
            for (their, our) in theirs.pages.iter().zip(&ours.pages) {
                assert_eq!(their.messages().len(), our.messages().len());
            }
            for (script, rows) in &theirs.lines {
                assert_eq!(rows.len(), ours.lines[script].len(), "{script}");
            }
            assert_eq!(theirs.pictures.len(), ours.pictures.len());
            for (name, picture) in &theirs.pictures {
                assert_eq!(picture.has_pieces, ours.pictures[name].has_pieces, "{name}");
            }
        }
    }

    #[test]
    fn the_tables_are_in_order() {
        for edition in Edition::ALL {
            let table = Table::of(edition);
            for (scene, missing) in &table.scenes {
                assert!(missing.is_sorted_by(|a, b| a.text < b.text && a.at <= b.at), "{scene}");
                let names = missing.iter().filter_map(|missing| missing.name);
                names.for_each(|name| assert!(table.names[name].is_some(), "{scene}: {name}"));
            }
            let numbers: Vec<_> = table.words.iter().map(|word| word.number).filter(|&number| number > 0).collect();
            assert_eq!(numbers.iter().collect::<HashSet<_>>().len(), numbers.len());
            for page in &table.pages {
                assert!(page.paragraphs.is_sorted_by(|a, b| a.line + a.used < b.line));
                assert!(
                    page.messages().iter().flat_map(|message| &message.paragraphs).all(|(it, room)| it.used <= *room)
                );
                assert_eq!(page.messages().last().map_or(0, |message| message.lines.end), page.lines);
            }
        }
        // How many texts the versions cut in another way.
        let missing = |edition| Table::of(edition).scenes.values().map(Vec::len).sum::<usize>();
        assert_eq!(Edition::ALL.map(missing), [1679, 104, 104, 104]);
    }

    #[test]
    fn refuses_a_damaged_table() {
        for line in
            ["build xyz", "scene SG00_01 1", "scene SG00_01 1@2=8", "words r", "mails 12", "page 2 0:1", "other 1"]
        {
            assert!(Table::read(line).is_none(), "{line}");
        }
    }

    fn missing(texts: &[usize]) -> Vec<Missing> {
        let missing = |&text| Missing { text, at: 0, is_first: false, name: None, voice: Vec::new() };
        texts.iter().map(missing).collect()
    }

    #[test]
    fn numbers_the_texts_of_both_versions() {
        // The texts of all the versions are 0 to 5: the first one lacks 1 and 5, the second one lacks 3 and 5.
        let (theirs, ours) = (missing(&[1, 5]), missing(&[3, 5]));
        let rows = rows(4, &theirs, &ours);
        let numbers = rows.iter().map(|row| match row.our {
            Our::Text(text) => (row.their, Some(text)),
            Our::Missing(_) => (row.their, None),
        });
        let same = [(Some(0), Some(0)), (None, Some(1)), (Some(1), Some(2)), (Some(2), None), (Some(3), Some(3))];
        assert_eq!(numbers.collect::<Vec<_>>(), same);
    }

    #[test]
    fn groups_the_texts_that_say_the_same() {
        let of = |texts, ours: &[usize]| -> Vec<_> {
            groups(&rows(texts, &[], &missing(ours))).into_iter().map(|group| (group.start, group.end)).collect()
        };
        assert_eq!(of(4, &[]), []);
        assert_eq!(of(6, &[3]), [(2, 5)]);
        assert_eq!(of(1, &[0]), [(0, 2)]);
        assert_eq!(of(1, &[1]), [(0, 2)]);
        assert_eq!(of(6, &[2, 3]), [(1, 5)]);
        // The text between two others may have a part of both.
        assert_eq!(of(6, &[2, 4]), [(1, 6)]);
        assert_eq!(of(8, &[2, 5]), [(1, 4), (4, 7)]);
    }

    #[test]
    fn a_name_can_have_several_ones_in_another_version() {
        let theirs = [Some(1), Some(1), Some(2), None, Some(3), Some(4)];
        let ours = [Some(10), Some(11), Some(10), Some(12), Some(13), None];
        assert_eq!(pairs(&theirs, &ours), [(1, vec![10, 11]), (2, vec![]), (3, vec![13]), (4, vec![])]);
    }

    #[test]
    fn tells_the_pictures_of_another_version() {
        let table = |text: &'static str| Table::read(text).unwrap();
        let bridge = Bridge {
            from: table("pictures bg/A=11 system/B=22! chara/C=33"),
            to: table("pictures bg/A=11 system/B=44! chara/C=55"),
            wanted: Edition::Japanese,
        };
        let is_other = |name, made_from| bridge.is_other(name, made_from);
        assert_eq!(is_other("bg/D", None), None, "every version has it");
        assert_eq!(
            [None, Some("1100"), Some("9900")].map(|from| is_other("bg/A", from)),
            [false, false, true].map(Some)
        );
        // The game takes pieces of it: one that comes from the other version does not suit it.
        assert_eq!(
            [None, Some("2200"), Some("4400")].map(|from| is_other("system/B", from)),
            [true, true, false].map(Some)
        );
        assert_eq!([None, Some("3300"), Some("5500")].map(|from| is_other("chara/C", from)), [false; 3].map(Some));
    }

    /// A game in English, for a translation made from a version that does not cut the texts at the same places.
    fn catalog() -> Catalog {
        let scene = [
            dialogue("Rintaro", "“Who is it?”"),
            dialogue("", "I open the door."),
            dialogue("Mayuri", "“Me.”"),
            dialogue("Mayuri", "“Tutturu”"),
            dialogue("Daru", "“Hi.”"),
        ];
        let tips = [
            "Science",
            "Time machine",
            "Time machine",
            "time machine",
            "It travels.",
            "SERN",
            "SERN",
            "sern",
            "A lab.",
            "Far away.",
        ];
        let entries = vec![1, 0, 1, 2, 3, 4, 2, 0, 5, 6, 7, 8, 9, 255];
        let mails = ["Hello", "Mayuri", "Come!", "Daru", "Hello", ""];
        let mail = [vec![0; 12], vec![0, 1, 2], vec![0; 12], vec![4, 3, 2]].concat();
        let boards = ["  I am from", "  the future.", "", "", "  Prove it.", "", "  Never."];
        let mut pages: Vec<_> = (2..=28).map(|label| (label, vec![0xFFFF])).collect();
        pages[0].1 = (0..7).chain([0xFFFF]).collect();
        let all = |texts: &[&str], alphabet| texts.iter().map(|text| plain(text, alphabet)).collect::<Vec<_>>();
        let scripts = [
            ("_SYSTEM.SCX", system_script()),
            ("_TIPS.SCX", script(&[(3, entries)], &all(&tips, P))),
            ("_MAIL.SCX", script(&[(90, mail)], &all(&mails, F))),
            ("_ATCH.SCX", script(&pages, &all(&boards, F))),
        ];
        let scripts = scripts.into_iter().map(|(name, data)| Script::parse(name, data).unwrap());
        Catalog::new([whole_scene("SG00_01.SCX", &scene)].into_iter().chain(scripts).collect()).unwrap()
    }

    fn key_for(context: &str, source: &str) -> String {
        let context = (!context.is_empty()).then_some(context);
        format!("{:08x}", key_of(context, source))
    }

    /// The way to this game. The other version has one more text after the first one, a single one for the third and the
    /// fourth, and no name for Daru.
    fn bridge() -> Bridge {
        let k = key_for;
        let (rintaro, mayuri, daru) = (k("", "Rintaro"), k("", "Mayuri"), k("", "Daru"));
        let theirs = format!(
            "scene SG00_01 4@0\nnames {} {} -\ncategories {}\nwords 2 1r:2 3\nlines _SYSTEM 2+3 5\n\
             mails {}=1 {}=2+5 {}=0+4\ninterface {}=_SYSTEM:2 {}=_SYSTEM:3 {}=_SYSTEM:5\n\
             page 6 /1:3:w /5:1 6:1:1",
            k("", "倫太郎"),
            k("", "まゆり"),
            k("category", "科学"),
            k("contact", "まゆり"),
            k("1 text", "来て！"),
            k("subject", "やあ"),
            k("", "ロード"),
            k("", "セーブ"),
            k("", "データなし"),
        );
        let ours = format!(
            "scene SG00_01 1@{BLOCK:x}*1\nnames {rintaro} {mayuri} {daru}\ncategories {}\nwords 1 2:2\nlines _SYSTEM 2 5\n\
             page 7 /1:2:2 /5:1:2 7:1:2",
            k("category", "Science"),
        );
        let [from, to] = [theirs, ours].map(|text| Table::read(text.leak()).unwrap());
        Bridge { from, to, wanted: Edition::Japanese }
    }

    struct Outcome {
        catalog: Catalog,
        texts: Texts,
        report: Report,
    }

    impl Outcome {
        fn of(files: &[(&str, &str)]) -> Self {
            let folder = Folder::temporary();
            folder.write("patch.toml", "format = 1\nname = \"Test\"\nlanguage = \"en\"\nversion = \"1\"");
            files.iter().for_each(|(path, text)| folder.write(path, text));
            let files = Files::open(&translation::find(&folder.path).unwrap().remove(0).0).unwrap();
            let (catalog, mut report) = (bridge().cross(catalog(), &files).unwrap(), Report::default());
            let (sheet, fonts) = (Sheet::blank(), Fonts::default());
            let texts = Texts::build(&catalog, &files, &sheet, &fonts, &Default::default(), &mut report).unwrap();
            Self { catalog, texts, report }
        }

        fn problems(&self) -> Vec<&ProblemKind> {
            self.report.problems.iter().map(|problem| &problem.kind).collect()
        }

        /// What a string shows in the game, with the name of who speaks.
        fn string(&self, script: &str, index: usize) -> String {
            let script = self.catalog.script(script).unwrap();
            let id = StringId::new(script, index);
            let strings = self.texts.strings_of(&self.catalog, script).unwrap();
            let string = strings.get(&index).map_or_else(|| self.catalog.scripts[script].string(index), Vec::as_slice);
            let alphabet = self.catalog.message(id).unwrap().alphabet;
            let message = markup::Message::new(Tokens::read(string).unwrap(), alphabet);
            let read = |glyph| alphabet.character(glyph).unwrap();
            let name = message.speaker.map(|name| markup::glyphs(name).map(read).collect::<String>() + ": ");
            name.unwrap_or_default() + &message.glyphs().map(read).collect::<String>()
        }

        /// The texts that the scene shows, in the order of its instructions.
        fn scene(&self) -> Vec<String> {
            let code = self.catalog.scripts[self.catalog.script("SG00_01").unwrap()].code();
            let blocks = code.as_chunks::<BLOCK>().0.iter();
            blocks.map(|block| self.string("SG00_01", usize::from(block[19]))).collect()
        }

        /// The lines of the first page of the message boards.
        fn page(&self) -> Vec<String> {
            let script = &self.catalog.scripts[self.catalog.script(BOARDS).unwrap()];
            let lines = script.label_words(*BOARDS_LABELS.start()).unwrap().into_iter();
            lines.take_while(|&line| line != PAGE_END).map(|line| self.string(BOARDS, line.into())).collect()
        }
    }

    fn entry(context: &str, source: &str, translation: &str) -> String {
        let context = if context.is_empty() { String::new() } else { format!("msgctxt \"{context}\"\n") };
        format!("{context}msgid \"{source}\"\nmsgstr \"{translation}\"\n\n")
    }

    #[test]
    fn a_scene_takes_the_dialogues_of_the_other_version() {
        let texts = ["One", "Two", "Three", "Four", "Five"];
        let scene: String = (0..).zip(texts).map(|(number, text)| entry(&number.to_string(), "文", text)).collect();
        let names = entry("", "倫太郎", "Okarin") + &entry("", "まゆり", "Mayushii");
        let outcome = Outcome::of(&[("text/SG00_01.po", &scene), ("text/names.po", &names)]);
        assert_eq!(outcome.problems(), Vec::<&ProblemKind>::new());
        // The new text has the name of who says it, and the one that the other version does not have is gone.
        assert_eq!(outcome.scene(), ["Okarin: One", "Mayushii: Two", "Three", "Mayushii: Four", "Daru: Five"]);
        let story = outcome.report.sections[0].1;
        assert_eq!((story.translated, story.total), (5 + 3 + 3, 5 + 3 + 3));
    }

    #[test]
    fn the_official_dialogues_stay_until_all_their_parts_are_translated() {
        let official =
            ["Rintaro: “Who is it?”", "I open the door.", "Mayuri: “Me.”", "Mayuri: “Tutturu”", "Daru: “Hi.”"];
        assert_eq!(Outcome::of(&[]).scene(), official);
        // The new text is between 0 and 2, the hidden one between 3 and 4.
        let first = entry("0", "文", "One") + &entry("1", "文", "Two") + &entry("2", "文", "");
        assert_eq!(Outcome::of(&[("text/SG00_01.po", &first)]).scene(), official);
        let wrong = first.clone() + &entry("3", "文", "{tip}Four") + &entry("4", "文", "Five");
        let outcome = Outcome::of(&[("text/SG00_01.po", &wrong)]);
        assert_eq!(outcome.scene(), official, "a text with a mistake does not go in the game");
        assert_eq!(outcome.problems(), [&ProblemKind::UnclosedTag("tip".into())]);
    }

    #[test]
    fn a_part_of_the_glossary_can_have_other_pages() {
        let tips = [
            entry("category", "科学", "Sciences"),
            entry("1 title", "セルン", "CERN"),
            entry("1 text", "文", "In Geneva."),
            entry("2 title", "機械", "A machine"),
            entry("2 reading", "きかい", "machine"),
            entry("2 text", "文", "First page."),
            entry("2 text 2", "文", "Second page."),
            entry("3 title", "無", "Nothing"),
        ];
        let outcome = Outcome::of(&[("text/tips.po", &tips.concat())]);
        assert_eq!(outcome.problems(), Vec::<&ProblemKind>::new());
        let words = glossary(&outcome.catalog.scripts[outcome.catalog.script(TIPS).unwrap()]).unwrap();
        let words: Vec<Vec<_>> = words
            .iter()
            .map(|word| {
                let texts = [word.category, word.title, word.reading].into_iter().chain(word.pages.iter().copied());
                texts.map(|text| outcome.string(TIPS, text.into())).collect()
            })
            .collect();
        assert_eq!(
            words,
            [
                vec!["Sciences", "A machine", "machine", "First page.", "Second page."],
                vec!["Sciences", "CERN", "CERN", "In Geneva."],
            ]
        );

        // Without its second page, the first one stays with the official text.
        let outcome = Outcome::of(&[("text/tips.po", &tips[5])]);
        assert_eq!([4, 8, 9].map(|page| outcome.string(TIPS, page)), ["It travels.", "A lab.", "Far away."]);
    }

    #[test]
    fn mails_and_menus_have_their_texts() {
        let mails = entry("contact", "まゆり", "Mayushii")
            + &entry("1 text", "来て！", "Come here!")
            + &entry("subject", "やあ", "Hey");
        // Two lines there, and a single one here.
        let menus = entry("", "ロード", "Open") + &entry("", "セーブ", "a save") + &entry("", "データなし", "Empty");
        let outcome = Outcome::of(&[("text/mails.po", &mails), ("text/interface.po", &menus)]);
        assert_eq!(outcome.problems(), Vec::<&ProblemKind>::new());
        let mails = [0, 1, 2, 3, 4, 5].map(|line| outcome.string(MAILS, line));
        assert_eq!(mails, ["Hey", "Mayushii", "Come here!", "Daru", "Hey", ""]);
        assert_eq!([2, 3, 5].map(|line| outcome.string("_SYSTEM", line)), ["Open a save", "Save", "Empty"]);

        let outcome = Outcome::of(&[("text/interface.po", &entry("", "ロード", "Open"))]);
        assert_eq!(outcome.string("_SYSTEM", 2), "Load", "half of the message is missing");
    }

    #[test]
    fn a_page_of_the_boards_takes_the_messages_that_are_translated() {
        let first = entry("page 1 line 1", "文\\n文\\n文", "It is me");
        let outcome = Outcome::of(&[("text/boards.po", &first)]);
        assert_eq!(outcome.problems(), Vec::<&ProblemKind>::new());
        // The lines of the first message are those of the other version. The second one stays.
        assert_eq!(outcome.page(), ["\u{3000}It is me", "", "", "", "  Prove it.", "", "  Never."]);

        let half = entry("page 1 line 5", "文", "Show me");
        assert_eq!(Outcome::of(&[("text/boards.po", &half)]).page(), Outcome::of(&[]).page());
        let whole = half + &entry("page 1 line 6", "文", "No");
        let outcome = Outcome::of(&[("text/boards.po", &whole)]);
        assert_eq!(outcome.page(), ["  I am from", "  the future.", "", "", "Show me", " No"]);

        // There is no official text for its place: it loses its end.
        let outcome = Outcome::of(&[("text/boards.po", &entry("page 1 line 1", "文", &"word ".repeat(80)))]);
        assert!(matches!(outcome.problems()[..], [ProblemKind::BoardTooLong { room: 4, .. }]));
        assert!(outcome.page()[..4].iter().all(|line| line.starts_with("\u{3000}word word")));
        assert_eq!(outcome.page()[4], "  Prove it.");
    }

    #[test]
    fn only_the_known_versions_have_a_way() {
        let catalog = catalog();
        assert!(Bridge::between(Edition::English, &catalog).unwrap().is_none());
        let other = Bridge::between(Edition::Japanese, &catalog).err();
        let is_wrong =
            |error| matches!(error, Error::WrongEdition { wanted: Edition::Japanese, found: Edition::English });
        assert!(other.is_some_and(is_wrong));
    }
}
