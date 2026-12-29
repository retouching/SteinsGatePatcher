//! Puts the texts of a translation in the scripts of the game.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

use crate::captions::{self, Seal};
use crate::catalog::{Catalog, Finder, Join, Lines, Section, StringId, Target, TextFile, Unit, alphabet_of_name};
use crate::charset::{self, Alphabet, FULL_WIDTH, Style, WIDE_COMMA, WIDE_ELLIPSIS};
use crate::drawing::{self, Fonts, Sheet};
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::glyphs::{Glyphs, Needs, Side};
use crate::launcher;
use crate::markup::{self, MarkupError, Message, Piece, Pieces};
use crate::po;
use crate::project::{Menus, Place};
use crate::report::{Coverage, Problem, ProblemKind, Report};
use crate::sc3::{Tokens, code};
use crate::translation::{Files, Location};

/// Room of the dialogue box: the narrowest one that holds every official dialogue.
pub const BOX_WIDTH: u32 = 1097;
pub const BOX_LINES: usize = 4;
/// Width of the longest page of the official glossary, all its lines put together.
const PAGE_WIDTH: u32 = 8586;
/// Below this number of texts, a mismatch says nothing about the version of the game.
const ENOUGH_TEXTS: usize = 100;

/// The texts of a translation that go in the scripts, the letters they need, and the words to write in the pictures.
#[derive(Default)]
pub struct Texts {
    /// The texts with their tags, one after the other: a complete translation has 33 000.
    content: String,
    list: Vec<Text>,
    /// Paths of the files that they come from.
    files: Vec<String>,
    /// The text of each string, then of each speaker name.
    bodies: BTreeMap<StringId, usize>,
    names: HashMap<Box<[u8]>, usize>,
    /// The paragraphs of the message boards.
    boards: Vec<(Lines, usize)>,
    pub glyphs: Glyphs,
    pub words: Words,
    /// Those of the launcher, by their names.
    pub launcher: BTreeMap<String, String>,
    /// All of them, for the fingerprint of the translation.
    pub seal: Seal,
}

/// Translated words of each picture of the table of the captions.
pub type Words = BTreeMap<usize, BTreeMap<usize, String>>;

/// A text that goes in the game: where it is in the content, and the line of the file that it comes from.
struct Text {
    start: u32,
    end: u32,
    file: u32,
    line: u32,
    room: Room,
}

/// Space a text has on the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    Dialogue,
    Page,
    /// Unknown, or checked elsewhere.
    Any,
}

impl Room {
    fn of(file: &TextFile, unit: &Unit) -> Self {
        match file.section {
            Section::Story if matches!(unit.target, Target::Strings(..)) => Self::Dialogue,
            Section::Tips if unit.context.is_some_and(|context| context.contains(" text")) => Self::Page,
            _ => Self::Any,
        }
    }
}

/// Reads a translated text, or says why it cannot go in the game.
pub fn read(unit: &Unit, translation: &str, alphabet: Alphabet) -> Result<Vec<Piece>, ProblemKind> {
    let translation = tidy(translation);
    let pieces = markup::parse(&translation, alphabet)?;
    check_links(unit.source, &translation, pieces.iter().filter(|piece| markup::is_link(piece)).count())?;
    Ok(pieces)
}

/// Whether the tags of a translated text are right. The style of the letters does not matter.
pub fn check_tags(source: &str, translation: &str, edition: Edition) -> Result<(), ProblemKind> {
    let mut pieces = Pieces::of(translation, edition.alphabet(Style::Proportional));
    let links =
        pieces.try_fold(0, |links, piece| Ok::<_, MarkupError>(links + usize::from(markup::is_link(&piece?))))?;
    check_links(source, translation, links)
}

fn check_links(source: &str, translation: &str, links: usize) -> Result<(), ProblemKind> {
    let official = source.matches("{link}").count();
    let has_links = official > 0 || translation.contains("{link}");
    if has_links && links != official { Err(ProblemKind::Links(official)) } else { Ok(()) }
}

/// A translated text as it goes in the game. Some keyboards and editors write an accent as a character of its own.
fn tidy(translation: &str) -> Cow<'_, str> {
    if is_nfc_quick(translation.chars()) == IsNormalized::Yes {
        return bound(translation);
    }
    bound(&translation.nfc().collect::<String>()).into_owned().into()
}

/// A translated text as the launcher shows it: on one line. Its fonts do not have the narrow space.
pub fn for_the_launcher(translation: &str) -> String {
    let line = translation.split([' ', '\n']).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    tidy(&line).replace('\u{202F}', "\u{A0}")
}

/// Keeps the signs that have a space next to them, as in French, on the line of their word. Few
/// keyboards have the space for it.
fn bound(text: &str) -> Cow<'_, str> {
    let is_bound =
        |&at: &usize| text[..at].ends_with('«') || text[at + 1..].starts_with(['?', '!', ':', ';', '%', '»']);
    let mut spaces = text.match_indices(' ').map(|(at, _)| at).filter(is_bound).peekable();
    if spaces.peek().is_none() {
        return text.into();
    }
    let (mut out, mut done) = (String::with_capacity(text.len() + 8), 0);
    for at in spaces {
        out.push_str(&text[done..at]);
        out.push('\u{A0}');
        done = at + 1;
    }
    out.push_str(&text[done..]);
    out.into()
}

/// The text files of a translation that cannot be read, and why. The game is not needed to know it.
pub fn unreadable_texts(translation: &Location) -> Result<Vec<Problem>> {
    let files = Files::open(translation)?;
    let mut report = Report::default();
    for path in files.list("text", &["po"]) {
        match String::from_utf8(files.read(path)?).as_deref().map(po::parse) {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => report.add(path, error.line, ProblemKind::Syntax(error.mistake)),
            Err(_) => report.add(path, 0, ProblemKind::NotUtf8),
        }
    }
    Ok(report.problems)
}

impl Texts {
    /// Reads the text files of a translation. What is wrong with them goes to the report.
    pub fn build(
        catalog: &Catalog,
        files: &Files,
        sheet: &Sheet,
        fonts: &Fonts,
        replaced: &BTreeSet<usize>,
        report: &mut Report,
    ) -> Result<Self> {
        let mut texts = Self::default();
        texts.read(catalog, files, fonts, replaced, report)?;
        catalog.joins.iter().for_each(|join| texts.join(join));
        texts.glyphs = Glyphs::plan(&texts.survey(catalog)?, sheet, fonts);
        texts.look_for_long_ones(catalog, report)?;
        texts.look_for_missing(catalog.edition, report);
        Ok(texts)
    }

    /// Reads the text files and matches their entries with the texts of the game.
    fn read(
        &mut self,
        catalog: &Catalog,
        files: &Files,
        fonts: &Fonts,
        replaced: &BTreeSet<usize>,
        report: &mut Report,
    ) -> Result<()> {
        let mut translated: Vec<_> = catalog.files.iter().map(|file| vec![false; file.len()]).collect();
        let (mut matching, mut total) = (0, 0);
        let chosen = catalog.choose(files.list("text", &["po"]));
        for path in files.list("text", &["po"]) {
            let other = catalog.file_of(path).and_then(|file| chosen[file]).filter(|&other| other != path);
            if let Some(other) = other {
                report.add(path, 0, ProblemKind::SameTexts(other.to_owned()));
                continue;
            }
            let Ok(text) = String::from_utf8(files.read(path)?) else {
                report.add(path, 0, ProblemKind::NotUtf8);
                continue;
            };
            let entries = match po::parse(&text) {
                Ok(entries) => entries,
                Err(error) => {
                    report.add(path, error.line, ProblemKind::Syntax(error.mistake));
                    continue;
                }
            };
            let Some(number) = catalog.file_of(path) else {
                report.add(path, 0, ProblemKind::UnknownFile);
                continue;
            };
            let file = &catalog.files[number];
            let mut known = Finder::new(file);
            self.files.push(path.to_owned());
            for entry in &entries {
                let found = known.find(entry.key());
                let Some(translation) = entry.done() else {
                    report.to_review += usize::from(found.is_some() && !entry.translation.is_empty());
                    continue;
                };
                total += 1;
                let Some(found) = found else {
                    report.add(path, entry.line, ProblemKind::UnknownText);
                    continue;
                };
                matching += 1;
                let unit = Unit { source: entry.key().1, ..file.unit(found) };
                let added = match unit.target {
                    Target::Words(places) => self.add_words(catalog, places, translation, replaced)?,
                    Target::Launcher(key) => self.add_to_the_launcher(key, translation),
                    _ => self.add(catalog, file, &unit, &catalog.with_symbols(translation), entry.line)?,
                };
                match added {
                    Ok(()) => {
                        translated[number][found] = true;
                        self.seal.add([&file.path, unit.context.unwrap_or_default(), unit.source, translation]);
                        if let Target::Words(places) = unit.target
                            && !is_replaced(&unit, replaced)
                            && let Some(problem) = words_problem(places, translation, fonts)
                        {
                            report.add(path, entry.line, problem);
                        }
                    }
                    // A picture that changed has many words: once is enough.
                    Err(ProblemKind::PictureChanged(name))
                        if report.problems.iter().any(
                            |known| matches!(&known.kind, ProblemKind::PictureChanged(other) if *other == name),
                        ) => {}
                    Err(problem) => report.add(path, entry.line, problem),
                }
            }
        }
        if total >= ENOUGH_TEXTS && matching * 2 < total {
            return Err(Error::WrongGameVersion { matching, total });
        }
        report.sections = coverage(catalog, &translated, replaced);
        Ok(())
    }

    /// Takes a translated text of the last file, or says why the official one stays.
    fn add(
        &mut self,
        catalog: &Catalog,
        file: &TextFile,
        unit: &Unit,
        translation: &str,
        line: usize,
    ) -> Result<Result<(), ProblemKind>> {
        let translation = tidy(translation);
        if let Err(problem) = check_tags(unit.source, &translation, catalog.edition) {
            return Ok(Err(problem));
        }
        let text = self.push(&translation, line, Room::of(file, unit));
        self.bodies.extend(unit.target.strings().map(|id| (id, text)));
        match unit.target {
            Target::Speaker(first, others) => {
                for &id in [first].into_iter().chain(others) {
                    let name = catalog.message(id)?.speaker.unwrap_or_default();
                    self.names.insert(name.bytes().into(), text);
                }
            }
            Target::Lines(lines) => self.boards.push((Lines::clone(lines), text)),
            Target::Title { sort_key, .. } => {
                let key = sort_key_of(&translation, catalog.edition);
                if !key.is_empty() {
                    let text = self.push(&key.replace('{', "{{"), line, Room::Any);
                    self.bodies.insert(*sort_key, text);
                }
            }
            Target::Strings(..) | Target::Words(_) | Target::Launcher(_) | Target::Nowhere => {}
        }
        Ok(Ok(()))
    }

    /// The same for the launcher, which is another program.
    fn add_to_the_launcher(&mut self, key: &str, translation: &str) -> Result<(), ProblemKind> {
        launcher::check(key, translation)?;
        self.launcher.insert(key.to_owned(), for_the_launcher(translation));
        Ok(())
    }

    fn push(&mut self, content: &str, line: usize, room: Room) -> usize {
        let start = self.content.len() as u32;
        self.content.push_str(content);
        let (end, file) = (self.content.len() as u32, self.files.len().saturating_sub(1) as u32);
        self.list.push(Text { start, end, file, line: line as u32, room });
        self.list.len() - 1
    }

    /// Writes a message of another version of the game on the lines that it has here.
    fn join(&mut self, join: &Join) {
        /// The usual colour. The official lines may start with another one.
        const PLAIN: &str = "{code 04800000}";
        let Join { parts, lines } = join;
        let texts: Vec<_> = parts.iter().map(|part| part.map(|id| self.bodies.remove(&id))).collect();
        let Some(&first) = texts.iter().flatten().flatten().next() else { return };
        if texts.contains(&Some(None)) {
            return;
        }
        let same_lines = parts.len() == lines.len();
        let texts = texts.into_iter().map(Option::flatten);
        let texts: Vec<_> = texts.filter(|text| same_lines || text.is_some()).collect();
        for (number, &id) in lines.iter().enumerate() {
            // What is left goes on the last line.
            let end = if number + 1 == lines.len() { texts.len() } else { (number + 1).min(texts.len()) };
            let content: Vec<_> =
                texts[number.min(end)..end].iter().flatten().map(|&text| self.content_of(text)).collect();
            let start = if same_lines || content.is_empty() { "" } else { PLAIN };
            let content = format!("{start}{}", content.join(" "));
            let Text { file, line, .. } = self.list[first];
            let text = self.push(&content, line as usize, Room::Any);
            self.list[text].file = file;
            self.bodies.insert(id, text);
        }
    }

    /// The same for the words of some pictures.
    fn add_words(
        &mut self,
        catalog: &Catalog,
        places: &[captions::Id],
        translation: &str,
        replaced: &BTreeSet<usize>,
    ) -> Result<Result<(), ProblemKind>> {
        let words = captions::tidy(translation);
        let is_new =
            |&&(picture, number): &&captions::Id| captions::TABLE.pictures[picture].words[number].text != words;
        for &(picture, number) in places.iter().filter(is_new) {
            // The words of a picture that the translation replaces do not matter any more.
            if !replaced.contains(&picture) && catalog.pictures.is_known(picture)? {
                self.words.entry(picture).or_default().insert(number, words.clone());
            }
        }
        Ok(changed_picture(catalog, places, replaced)?.map_or(Ok(()), Err))
    }

    fn content_of(&self, text: usize) -> &str {
        let Text { start, end, .. } = self.list[text];
        &self.content[start as usize..end as usize]
    }

    fn pieces(&self, text: usize, alphabet: Alphabet) -> impl Iterator<Item = Piece> {
        // `add` left out the texts with mistakes.
        Pieces::of(self.content_of(text), alphabet).flatten()
    }

    /// Where a text comes from.
    fn origin(&self, text: usize) -> (&str, usize) {
        let Text { file, line, .. } = self.list[text];
        (&self.files[file as usize], line as usize)
    }

    /// Lists what the strings of the game, once translated, need in the font.
    fn survey(&self, catalog: &Catalog) -> Result<Needs> {
        let mut needs = Needs::new(catalog.edition);
        let count = |needs: &mut Needs, pieces: &mut dyn Iterator<Item = Piece>, style| {
            for piece in pieces {
                match piece {
                    Piece::Glyph(glyph) => needs.show(glyph),
                    Piece::Char(c) => needs.add(c, style),
                    Piece::Ruby(base, reading) => base.chars().chain(reading.chars()).for_each(|c| needs.add(c, style)),
                    Piece::Code(_) | Piece::NewLine | Piece::ColorEnd => {}
                }
            }
        };
        let line_rules = catalog.line_rules();
        for (script, content) in catalog.scripts.iter().enumerate() {
            for id in (0..content.len()).map(|index| StringId::new(script, index)) {
                if line_rules.contains(&Some(id)) {
                    continue;
                }
                let message = catalog.message(id)?;
                if let Some(name) = message.speaker {
                    match self.name(name, catalog.edition) {
                        Some(mut pieces) => count(&mut needs, &mut pieces, message.alphabet.style),
                        None => markup::glyphs(name).for_each(|glyph| needs.show(glyph)),
                    }
                }
                match self.bodies.get(&id) {
                    Some(&text) => {
                        count(&mut needs, &mut self.pieces(text, message.alphabet), message.alphabet.style);
                    }
                    None if catalog.is_never_shown(id, &message) => {}
                    None => message.glyphs().for_each(|glyph| needs.show(glyph)),
                }
            }
        }
        for (lines, text) in &self.boards {
            let alphabet = catalog.message(lines.first)?.alphabet;
            count(&mut needs, &mut self.pieces(*text, alphabet), alphabet.style);
        }
        Ok(needs)
    }

    /// The translated name of a speaker. It only has characters.
    fn name(&self, name: Tokens, edition: Edition) -> Option<impl Iterator<Item = Piece>> {
        let pieces = self.pieces(*self.names.get(name.bytes())?, alphabet_of_name(name, edition));
        Some(pieces.filter(|piece| matches!(piece, Piece::Char(_) | Piece::Glyph(_))))
    }

    /// Reports the texts that do not fit in their place. The official paragraphs stay where a new one is too long. If
    /// there is none, the new one loses its end.
    fn look_for_long_ones(&mut self, catalog: &Catalog, report: &mut Report) -> Result<()> {
        for (board, text) in std::mem::take(&mut self.boards) {
            let alphabet = catalog.message(board.first)?.alphabet;
            let pieces: Vec<_> = self.pieces(text, alphabet).collect();
            match board_lines(&pieces, &board, &self.glyphs, alphabet.style) {
                Ok(_) => self.boards.push((board, text)),
                Err(problem) => {
                    report.add(self.origin(text).0, self.origin(text).1, problem);
                    self.boards.extend(board.is_new.then_some((board, text)));
                }
            }
        }
        for (&id, &text) in self.bodies.iter().filter(|&(_, &text)| !self.is_short(text)) {
            let message = catalog.message(id)?;
            let pieces: Vec<_> = self.pieces(text, message.alphabet).collect();
            if let Some(problem) = too_long(&pieces, self.list[text].room, &message, &self.glyphs) {
                report.add(self.origin(text).0, self.origin(text).1, problem);
            }
        }
        Ok(())
    }

    /// Whether a text is sure to fit, before anyone reads it: even the widest letters would.
    fn is_short(&self, text: usize) -> bool {
        let content = self.content_of(text);
        let widest = content.len() as u32 * FULL_WIDTH;
        match self.list[text].room {
            // Two lines that follow each other are wider than the box, or the second one would still be on the first.
            Room::Dialogue => widest <= BOX_LINES as u32 / 2 * BOX_WIDTH && !content.contains('\n'),
            Room::Page => widest <= PAGE_WIDTH,
            Room::Any => true,
        }
    }

    /// Reports each character that cannot be shown, where it appears first.
    fn look_for_missing(&self, edition: Edition, report: &mut Report) {
        for &missing in &self.glyphs.missing {
            let boards = self.boards.iter().map(|(_, text)| text);
            let has_it = |&&text: &&usize| {
                self.content_of(text).contains(missing)
                    && self
                        .pieces(text, edition.alphabet(Style::Proportional))
                        .any(|piece| characters(&piece).any(|c| c == missing))
            };
            let texts = self.bodies.values().chain(self.names.values()).chain(boards).filter(has_it);
            if let Some((file, line)) = texts.map(|&text| self.origin(text)).min() {
                report.add(file, line, ProblemKind::MissingCharacter(missing));
            }
        }
    }

    /// Whether some strings of the scripts change.
    pub fn has_strings(&self) -> bool {
        !self.bodies.is_empty() || !self.names.is_empty() || !self.boards.is_empty() || !self.glyphs.is_empty()
    }

    /// The strings of a script that change.
    pub fn strings_of(&self, catalog: &Catalog, script: usize) -> Result<BTreeMap<usize, Vec<u8>>> {
        let mut lines = BTreeMap::new();
        for (board, text) in self.boards.iter().filter(|(board, _)| board.first.script() == script) {
            self.fill_board(catalog, board, *text, &mut lines)?;
        }
        let mut strings = BTreeMap::new();
        for index in 0..catalog.scripts[script].len() {
            let id = StringId::new(script, index);
            let message = catalog.message(id)?;
            let name = message.speaker.and_then(|name| self.name(name, catalog.edition));
            let body = self.bodies.get(&id).map(|&text| self.pieces(text, message.alphabet).collect());
            let body: Option<Vec<_>> = body.or_else(|| lines.remove(&index));
            if name.is_none() && body.is_none() {
                continue;
            }
            let glyph_of = |c| self.glyphs.of(c, message.alphabet.style);
            let name: Option<Vec<u16>> = name.map(|name| {
                let glyph = |piece| match piece {
                    Piece::Char(c) => glyph_of(c),
                    Piece::Glyph(glyph) => glyph,
                    _ => unreachable!("names only have characters"),
                };
                name.map(glyph).collect()
            });
            strings.insert(index, message.write(name.as_deref(), body.as_deref(), glyph_of));
        }
        if !self.glyphs.is_empty() {
            for (id, side) in catalog.line_rules().into_iter().zip([Side::Start, Side::End]) {
                let Some(id) = id.filter(|id| id.script() == script) else { continue };
                let official: Vec<_> = catalog.message(id)?.glyphs().collect();
                let mut string = Vec::new();
                for glyph in self.glyphs.update_line_rules(&official, side) {
                    string.extend((glyph | 0x8000).to_be_bytes());
                }
                string.push(code::END);
                strings.insert(id.index(), string);
            }
        }
        Ok(strings)
    }

    /// Breaks a paragraph of the message boards into lines. The game does not do it there.
    fn fill_board(
        &self,
        catalog: &Catalog,
        board: &Lines,
        text: usize,
        strings: &mut BTreeMap<usize, Vec<Piece>>,
    ) -> Result<()> {
        let alphabet = catalog.message(board.first)?.alphabet;
        let text: Vec<_> = self.pieces(text, alphabet).collect();
        let mut lines = wrap(&text, board.width, |piece| width(piece, &self.glyphs, alphabet.style));
        lines.truncate(board.available);
        // Codes of the coloured passage that goes on from one line to the next.
        let mut color = None;
        for number in 0..board.used.max(lines.len()) {
            let mut pieces = Vec::new();
            if let Some(line) = lines.get(number).filter(|line| !line.is_empty()) {
                pieces.extend(board.indent.chars().map(Piece::Char));
                pieces.extend(color.clone());
                for piece in &text[line.clone()] {
                    match piece {
                        Piece::Code(bytes) if bytes[0] == code::COLOR => color = Some(piece.clone()),
                        Piece::ColorEnd => color = None,
                        _ => {}
                    }
                    pieces.push(piece.clone());
                }
                pieces.extend(color.is_some().then_some(Piece::ColorEnd));
            }
            strings.insert(board.first.index() + number, pieces);
        }
        Ok(())
    }
}

/// Translated part of each section of the game.
fn coverage(catalog: &Catalog, translated: &[Vec<bool>], replaced: &BTreeSet<usize>) -> Vec<(Section, Coverage)> {
    let menus = Menus::new(catalog);
    let mut sections = BTreeMap::<Section, Coverage>::new();
    for (file, texts) in catalog.files.iter().enumerate() {
        for (line, unit) in texts.units().enumerate() {
            // The words of a picture and the texts of the interface are where the game shows them.
            let section = menus.section_of(Place { file, line }).unwrap_or(texts.section);
            let coverage = sections.entry(section).or_default();
            let is_translated = translated[file][line] || is_replaced(&unit, replaced);
            coverage.add(unit.letters, is_translated);
        }
    }
    sections.into_iter().collect()
}

impl From<MarkupError> for ProblemKind {
    fn from(error: MarkupError) -> Self {
        match error {
            MarkupError::OpenBrace => Self::OpenBrace,
            MarkupError::UnknownTag(tag) => Self::UnknownTag(tag),
            MarkupError::Unclosed(tag) => Self::UnclosedTag(tag),
            MarkupError::Unopened(tag) => Self::UnopenedTag(tag),
            MarkupError::Nested(outer, inner) => Self::NestedTag(outer, inner),
        }
    }
}

/// The characters that a piece shows.
fn characters(piece: &Piece) -> impl Iterator<Item = char> {
    let (one, [base, reading]) = match piece {
        Piece::Char(c) => (Some(*c), [""; 2]),
        Piece::Ruby(base, reading) => (None, [&**base, &**reading]),
        Piece::Glyph(_) | Piece::Code(_) | Piece::NewLine | Piece::ColorEnd => (None, [""; 2]),
    };
    one.into_iter().chain(base.chars()).chain(reading.chars())
}

/// Width of a piece on the screen.
pub fn width(piece: &Piece, glyphs: &Glyphs, style: Style) -> u32 {
    let width = |c| glyphs.width(glyphs.of(c, style));
    match piece {
        Piece::Char(c) => width(*c),
        Piece::Glyph(glyph) => glyphs.width(*glyph),
        // How it is read is above it.
        Piece::Ruby(base, _) => base.chars().map(width).sum(),
        Piece::Code(_) | Piece::NewLine | Piece::ColorEnd => 0,
    }
}

/// Says how much too long a text is for its place on the screen.
fn too_long(text: &[Piece], room: Room, message: &Message, glyphs: &Glyphs) -> Option<ProblemKind> {
    let width = |piece: &Piece| width(piece, glyphs, message.alphabet.style);
    match room {
        Room::Dialogue if !message.is_placed() => {
            let lines = wrap(text, BOX_WIDTH, width).len();
            (lines > BOX_LINES).then_some(ProblemKind::DialogueTooLong { lines, room: BOX_LINES })
        }
        Room::Page => {
            let total: u32 = text.iter().map(width).sum();
            (total > PAGE_WIDTH).then(|| ProblemKind::PageTooLong((total * 100).div_ceil(PAGE_WIDTH) - 100))
        }
        Room::Dialogue | Room::Any => None,
    }
}

fn board_lines(text: &[Piece], board: &Lines, glyphs: &Glyphs, style: Style) -> Result<Vec<Range<usize>>, ProblemKind> {
    let lines = wrap(text, board.width, |piece| width(piece, glyphs, style));
    if lines.len() > board.available {
        return Err(ProblemKind::BoardTooLong { lines: lines.len(), room: board.available });
    }
    Ok(lines)
}

/// Whether the translation replaces every picture that has these words.
pub fn is_replaced(unit: &Unit, replaced: &BTreeSet<usize>) -> bool {
    matches!(unit.target, Target::Words(places) if places.iter().all(|(picture, _)| replaced.contains(picture)))
}

/// The first picture whose words cannot be translated: the game has another one than the table.
fn changed_picture(
    catalog: &Catalog,
    places: &[captions::Id],
    replaced: &BTreeSet<usize>,
) -> Result<Option<ProblemKind>> {
    for &(picture, _) in places.iter().filter(|(picture, _)| !replaced.contains(picture)) {
        if !catalog.pictures.is_known(picture)? {
            return Ok(Some(ProblemKind::PictureChanged(captions::TABLE.pictures[picture].name.clone())));
        }
    }
    Ok(None)
}

fn words_problem(places: &[captions::Id], translation: &str, fonts: &Fonts) -> Option<ProblemKind> {
    let words = captions::tidy(translation);
    places.iter().find_map(|&id| captions::check(id, &words, fonts))
}

/// What a translated text is checked with.
pub struct Checks<'a> {
    pub catalog: &'a Catalog,
    pub glyphs: &'a Glyphs,
    pub fonts: &'a Fonts,
    pub replaced: &'a BTreeSet<usize>,
}

/// Says what is wrong with a translated text, as the report of an installation does.
pub fn check(checks: &Checks, file: &TextFile, unit: &Unit, translation: &str) -> Result<Option<ProblemKind>> {
    let &Checks { catalog, glyphs, fonts, replaced } = checks;
    let look = |alphabet: Alphabet, too_long: &dyn Fn(&[Piece]) -> Option<ProblemKind>| match read(
        unit,
        translation,
        alphabet,
    ) {
        Err(problem) => Some(problem),
        Ok(text) => too_long(&text).or_else(|| {
            let missing = text.iter().flat_map(characters).find(|&c| !glyphs.has(c, alphabet.style));
            missing.map(ProblemKind::MissingCharacter)
        }),
    };
    match unit.target {
        Target::Speaker(id, _) => {
            let alphabet = |name| alphabet_of_name(name, catalog.edition);
            let usual = catalog.edition.alphabet(Style::Proportional);
            Ok(look(catalog.message(*id)?.speaker.map_or(usual, alphabet), &|_| None))
        }
        Target::Lines(board) => {
            let alphabet = catalog.message(board.first)?.alphabet;
            Ok(look(alphabet, &|text| board_lines(text, board, glyphs, alphabet.style).err()))
        }
        Target::Nowhere => Ok(None),
        Target::Launcher(key) => Ok(launcher::check(key, translation).err()),
        Target::Words(_) if is_replaced(unit, replaced) => Ok(None),
        Target::Words(places) => {
            Ok(changed_picture(catalog, places, replaced)?.or_else(|| words_problem(places, translation, fonts)))
        }
        Target::Strings(..) | Target::Title { .. } => {
            for id in unit.target.strings() {
                let message = catalog.message(id)?;
                let room = Room::of(file, unit);
                let problem = look(message.alphabet, &|text| too_long(text, room, &message, glyphs));
                if problem.is_some() {
                    return Ok(problem);
                }
            }
            Ok(None)
        }
    }
}

/// Chooses the letters to add to the font for some texts: a file, a text and its translation.
pub fn plan<'t>(
    catalog: &Catalog,
    texts: impl Iterator<Item = (usize, usize, &'t str)>,
    sheet: &Sheet,
    fonts: &Fonts,
) -> Result<Glyphs> {
    let mut planned = Texts::default();
    for (file, unit, translation) in texts {
        let file = &catalog.files[file];
        // The pictures and the launcher have other fonts. A text with a mistake does not go in the game.
        if !matches!(file.unit(unit).target, Target::Words(_) | Target::Launcher(_)) {
            let _ = planned.add(catalog, file, &file.unit(unit), translation, 0)?;
        }
    }
    Ok(Glyphs::plan(&planned.survey(catalog)?, sheet, fonts))
}

/// Breaks a text into lines, at the spaces and next to the Chinese and Japanese characters.
pub fn wrap(pieces: &[Piece], room: u32, width_of: impl Fn(&Piece) -> u32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let (mut start, mut used) = (0, 0);
    // Last place to break the line: end of the line, start of the next one, width before it.
    let mut place: Option<(usize, usize, u32)> = None;
    let mut in_link = false;
    for (index, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::NewLine => {
                lines.push(start..index);
                (start, used, place) = (index + 1, 0, None);
                continue;
            }
            Piece::Code(bytes) => in_link = bytes[0] == code::LINK || in_link && bytes[0] != code::LINK_END,
            _ => {}
        }
        let is_space = *piece == Piece::Char(' ');
        let is_wide = match piece {
            Piece::Char(c) => drawing::is_wide(*c),
            Piece::Glyph(glyph) => [WIDE_COMMA, WIDE_ELLIPSIS].contains(glyph),
            Piece::Ruby(..) => true,
            _ => false,
        };
        used += width_of(piece);
        if used > room && !is_space {
            let (end, next, before) = place.take().unwrap_or((index, index, used - width_of(piece)));
            if next > start {
                lines.push(start..end);
                (start, used) = (next, used - before);
            }
        }
        if in_link {
            // A link cut in two would count as two links.
        } else if is_space {
            place = Some((index, index + 1, used));
        } else if is_wide {
            place = Some((index + 1, index + 1, used));
        }
    }
    lines.push(start..pieces.len());
    lines
}

/// Key that sorts a title of the glossary: the game only knows unaccented letters.
fn sort_key_of(title: &str, edition: Edition) -> String {
    let alphabet = edition.alphabet(Style::Proportional);
    let mut key = String::new();
    for c in title.nfkd().flat_map(char::to_lowercase) {
        match c {
            'œ' => key.push_str("oe"),
            'æ' => key.push_str("ae"),
            'ß' => key.push_str("ss"),
            'þ' => key.push_str("th"),
            'ø' => key.push('o'),
            'ł' => key.push('l'),
            'đ' | 'ð' => key.push('d'),
            'ı' => key.push('i'),
            _ if alphabet.glyph(c).is_some_and(|glyph| !charset::is_japanese(glyph)) => {
                key.push(c);
            }
            _ => {}
        }
    }
    let key = key.trim().to_owned();
    if key.contains(|c: char| c.is_ascii_alphanumeric()) { key } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Sheet;
    use crate::sc3::Script;
    use crate::testing::{F, Folder, P, dialogue, letters, plain, script, strings, system_script};
    use crate::translation;

    /// A game with every kind of text.
    fn catalog() -> Catalog {
        let long = "Mayuri ".repeat(40);
        let scene = [
            dialogue("Rintaro", "“Who is it?”"),
            dialogue("", "I open the door."),
            dialogue("Mayuri", "“Me.”"),
            dialogue("Mayuri", "“Tutturu”"),
            [&[0x11, 0, 38][..], &dialogue("", long.trim())].concat(),
        ];
        let tips = [
            plain("Science", P),
            plain("Time machine", P),
            plain("time machine", P),
            plain("It travels in time.", P),
            plain("El Psy Kongroo", P),
            plain("L. Psy", P),
            plain("el psy kongroo", P),
            plain("Unknown.", P),
        ];
        let entries = vec![1, 0, 1, 1, 2, 3, 1, 0, 4, 5, 6, 7, 255];
        let link = |text: &str| [&[9][..], &letters(text, F), &[0x0B]].concat();
        let mails = [
            plain("Hello", F),
            plain("Mayuri", F),
            [&letters("Come to the ", F)[..], &link("lab"), &letters("!", F), &[0xFF]].concat(),
        ];
        let mail = [vec![0; 12], vec![0, 1, 2]].concat();
        let mut boards = vec![plain("  I am from the", F), plain("  future.", F)];
        boards.extend([vec![0xFF], vec![0xFF], plain("  Prove it.", F)]);
        let mut pages: Vec<_> = (2..=28).map(|label| (label, vec![0xFFFF])).collect();
        pages[0].1 = vec![0, 1, 2, 3, 4, 0xFFFF];
        let scripts = [
            ("SG00_01.SCX", script(&[], &scene)),
            ("_SYSTEM.SCX", system_script()),
            ("_TIPS.SCX", script(&[(3, entries)], &tips)),
            ("_MAIL.SCX", script(&[(90, mail)], &mails)),
            ("_ATCH.SCX", script(&pages, &boards)),
        ];
        Catalog::new(scripts.into_iter().map(|(name, data)| Script::parse(name, data).unwrap()).collect()).unwrap()
    }

    /// Strings of the scripts once translated, as text. The new letters are found with the plan.
    struct Outcome {
        catalog: Catalog,
        texts: Texts,
        report: Report,
    }

    impl Outcome {
        fn string(&self, script: usize, index: usize) -> String {
            let data = self.catalog.scripts[script].with_strings(&self.strings(script));
            let string = strings(&data)[index];
            let message = Message::new(Tokens::read(string).unwrap(), if script > 2 { F } else { P });
            let read =
                |glyph| self.texts.glyphs.character(glyph).or_else(|| message.alphabet.character(glyph)).unwrap();
            let name = message.speaker.map(|name| markup::glyphs(name).map(read).collect::<String>() + ": ");
            name.unwrap_or_default() + &message.glyphs().map(read).collect::<String>()
        }

        fn strings(&self, script: usize) -> BTreeMap<usize, Vec<u8>> {
            self.texts.strings_of(&self.catalog, script).unwrap()
        }
    }

    fn build(files: &[(&str, &str)]) -> Outcome {
        let folder = Folder::temporary();
        folder.write("patch.toml", "format = 1\nname = \"Test\"\nlanguage = \"fr\"\nversion = \"1\"");
        files.iter().for_each(|(path, text)| folder.write(path, text));
        let location = translation::find(&folder.path).unwrap().remove(0).0;
        let (catalog, mut report) = (catalog(), Report::default());
        let files = Files::open(&location).unwrap();
        let texts =
            Texts::build(&catalog, &files, &Sheet::blank(), &Fonts::default(), &BTreeSet::new(), &mut report).unwrap();
        Outcome { catalog, texts, report }
    }

    fn entry(context: &str, source: &str, translation: &str) -> String {
        let context = if context.is_empty() { String::new() } else { format!("msgctxt \"{context}\"\n") };
        format!("{context}msgid \"{source}\"\nmsgstr \"{translation}\"\n\n")
    }

    fn problems(outcome: &Outcome) -> Vec<(usize, ProblemKind)> {
        outcome.report.problems.iter().map(|problem| (problem.line, problem.kind.clone())).collect()
    }

    #[test]
    fn places_dialogues_and_names() {
        let scene = entry("0", "“Who is it?”", "« Qui est là ? »") + &entry("1", "I open the door.", "");
        let outcome =
            build(&[("text/any/folder/sg00_01.po", &scene), ("text/names.po", &entry("", "Mayuri", "Mayūri"))]);
        assert_eq!(problems(&outcome), []);
        assert_eq!(outcome.string(0, 0), "Rintaro: «\u{A0}Qui est là\u{A0}?\u{A0}»");
        assert_eq!(outcome.string(0, 1), "I open the door.");
        assert_eq!(outcome.string(0, 2), "Mayūri: “Me.”");
        let story = outcome.report.sections[0].1;
        assert_eq!((outcome.report.sections[0].0, story.translated), (Section::Story, 7 + 6));
        assert!(story.total > 200);

        // The new letters hold the lines together, except on the open side of the quotes.
        let rules = [outcome.string(1, 0), outcome.string(1, 1)];
        assert!(rules.iter().all(|rule| rule.contains('à') && rule.contains('ū') && rule.contains('’')), "{rules:?}");
        assert!(rules[0].contains('»') && !rules[0].contains('«'));
        assert!(rules[1].contains('«') && !rules[1].contains('»'));
    }

    #[test]
    fn plain_english_leaves_the_font_alone() {
        let outcome = build(&[("text/SG00_01.po", &entry("2", "“Me.”", "“It's me.”"))]);
        assert!(outcome.texts.glyphs.is_empty());
        assert_eq!((0..5).map(|script| outcome.strings(script).len()).collect::<Vec<_>>(), [1, 0, 0, 0, 0]);
        assert_eq!(outcome.string(0, 2), "Mayuri: “It’s me.”");
    }

    #[test]
    fn sorts_the_glossary_without_accents() {
        let tips = entry("1 title", "Time machine", "Éléphant temporel")
            + &entry("2 title", "El Psy Kongroo", "漢")
            + &entry("1 text", "It travels in time.", "Il voyage.");
        let outcome = build(&[("text/tips.po", &tips)]);
        assert_eq!(outcome.string(2, 1), "Éléphant temporel");
        assert_eq!(outcome.string(2, 2), "elephant temporel");
        assert_eq!(outcome.string(2, 3), "Il voyage.");
        assert_eq!(outcome.string(2, 6), "el psy kongroo");
        assert_eq!(problems(&outcome), [(6, ProblemKind::MissingCharacter('漢'))]);
    }

    #[test]
    fn breaks_the_lines_of_the_boards() {
        let source = "I am from the\\nfuture.";
        let text = "Je suis un voyageur du temps {em}qui arrive tout droit d'une année lointaine{/em}, si si.";
        let outcome = build(&[("text/boards.po", &entry("page 1 line 1", source, text))]);
        assert_eq!(problems(&outcome), []);
        let lines: Vec<_> = (0..5).map(|index| outcome.string(4, index)).collect();
        assert_eq!(
            lines[..4],
            ["  Je suis un voyageur du temps qui arrive tout droit", "  d'une année lointaine，si si.", "", "",]
        );
        assert_eq!(lines[4], "  Prove it.");
        // Each line opens and closes its own colour.
        let data = outcome.strings(4);
        assert_eq!([0, 1].map(|line| data[&line].iter().filter(|&&byte| byte == code::COLOR).count()), [2, 2]);

        let long = build(&[("text/boards.po", &entry("page 1 line 1", source, &"mot ".repeat(60)))]);
        assert_eq!(problems(&long), [(2, ProblemKind::BoardTooLong { lines: 5, room: 3 })]);
        assert_eq!(long.string(4, 0), "  I am from the");
    }

    #[test]
    fn reports_the_mistakes_and_keeps_the_official_text() {
        let long = "Une phrase beaucoup trop longue pour tenir. ".repeat(6);
        let placed = "Mayuri ".repeat(40);
        let scene = [
            entry("0", "“Who is it?”", "{tip}Qui"),
            entry("1", "I open the door!", "J'ouvre la porte."),
            entry("1", "I open the door.", long.trim()),
            entry("2", "“Me.”", "{bold}Moi"),
            entry("3", "“Tutturu”", "{tip"),
            entry("4", placed.trim(), &long),
        ]
        .concat();
        let files = [
            ("text/SG00_01.po", scene.as_str()),
            ("text/SG99_99.po", ""),
            ("text/mails.po", &entry("1 text", "Come to the {link}lab{/link}!", "Viens au labo !")),
            ("text/names.po", "msgid \"Mayuri\"\nmsgstr \"Mayuri\nmsgid"),
        ];
        let mut outcome = build(&files);
        outcome.report.problems.sort_by_key(|problem| (problem.file.clone(), problem.line));
        assert_eq!(
            problems(&outcome),
            [
                (2, ProblemKind::UnclosedTag("tip".into())),
                (6, ProblemKind::UnknownText),
                (10, ProblemKind::DialogueTooLong { lines: 5, room: 4 }),
                (14, ProblemKind::UnknownTag("bold".into())),
                (18, ProblemKind::OpenBrace),
                (0, ProblemKind::UnknownFile),
                (2, ProblemKind::Links(1)),
                (2, ProblemKind::Syntax(po::Mistake::Quotes)),
            ]
        );
        assert_eq!(outcome.string(0, 0), "Rintaro: “Who is it?”");
        assert_eq!(outcome.string(3, 2), "Come to the lab!");
    }

    #[test]
    fn finds_the_unreadable_files_without_the_game() {
        let folder = Folder::temporary();
        folder.write("patch.toml", "format = 1\nname = \"Test\"\nlanguage = \"fr\"\nversion = \"1\"");
        folder.write("text/SG00_01.po", entry("0", "Not in the game", "{tip}Absent du jeu"));
        let location = Location::new(folder.path.clone());
        assert_eq!(unreadable_texts(&location).unwrap(), []);
        folder.write("text/names.po", "msgid \"Mayuri\"\nmsgstr \"Mayuri\nmsgid");
        folder.write("text/tips.po", b"msgid \"Tip\"\nmsgstr \"\xe9\"");
        let mut found = unreadable_texts(&location).unwrap();
        found.sort_by_key(|problem| problem.file.clone());
        let found: Vec<_> = found.into_iter().map(|problem| (problem.file, problem.line, problem.kind)).collect();
        assert_eq!(
            found,
            [
                ("text/names.po".into(), 2, ProblemKind::Syntax(po::Mistake::Quotes)),
                ("text/tips.po".into(), 0, ProblemKind::NotUtf8),
            ]
        );
    }

    #[test]
    fn recognises_another_version_of_the_game() {
        let scene: String = (0..200).map(|number| entry(&number.to_string(), "Other text", "Autre texte")).collect();
        let folder = Folder::temporary();
        folder.write("patch.toml", "format = 1\nname = \"Test\"\nlanguage = \"fr\"\nversion = \"1\"");
        folder.write("text/SG00_01.po", scene);
        let location = translation::find(&folder.path).unwrap().remove(0).0;
        let files = Files::open(&location).unwrap();
        let result = Texts::build(
            &catalog(),
            &files,
            &Sheet::blank(),
            &Fonts::default(),
            &BTreeSet::new(),
            &mut Report::default(),
        );
        assert!(matches!(result, Err(Error::WrongGameVersion { matching: 0, total: 200 })));
    }

    /// Translators start from the example of the documentation.
    #[test]
    fn the_example_is_well_written() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/example");
        let (location, info) = translation::find(&folder).unwrap().remove(0);
        info.unwrap();
        let files = Files::open(&location).unwrap();
        let mut done = 0;
        for path in files.list("text", &["po"]) {
            for entry in po::parse(str::from_utf8(&files.read(path).unwrap()).unwrap()).unwrap() {
                let links = |text: &str| markup::parse(text, P).unwrap().iter().filter(|p| markup::is_link(p)).count();
                if let Some(translation) = entry.done() {
                    assert_eq!(links(&entry.source), links(translation), "{path}:{}", entry.line);
                    done += 1;
                }
            }
        }
        assert!(done > 10);
    }

    #[test]
    fn signs_stay_with_their_word() {
        assert_eq!(bound("« Quoi ? » dit-il : 50 %"), "«\u{A0}Quoi\u{A0}?\u{A0}» dit-il\u{A0}: 50\u{A0}%");
        assert_eq!(bound("What? {left 12}No."), "What? {left 12}No.");
    }

    /// A text that is not read before the installation takes no more lines than the box has.
    #[test]
    fn the_widest_short_text_fits() {
        let widest = |edition: Edition| (0..=u16::MAX).map(|glyph| edition.width(glyph)).max().unwrap();
        assert!(Edition::ALL.into_iter().all(|edition| widest(edition) == FULL_WIDTH));
        let most = (BOX_LINES as u32 / 2 * BOX_WIDTH / FULL_WIDTH) as usize;
        let lines = |length: usize, words: usize, first: usize| {
            let letter = |at: usize| Piece::Char(if (at + first) % words == words - 1 { ' ' } else { 'W' });
            wrap(&(0..length).map(letter).collect::<Vec<_>>(), BOX_WIDTH, |_| FULL_WIDTH).len()
        };
        let all = |length| (1..=length).flat_map(move |words| (0..words).map(move |first| lines(length, words, first)));
        assert!((1..=most).all(|length| all(length).all(|lines| lines <= BOX_LINES)));
        assert!(all(2 * most).any(|lines| lines > BOX_LINES));
    }

    #[test]
    fn wraps_at_the_spaces() {
        let wrap = |text: &str, room: u32| -> Vec<String> {
            let pieces = markup::parse(text, F).unwrap();
            let lines = wrap(&pieces, room * 17, |piece| width(piece, &Glyphs::default(), F.style));
            let show = |piece: &Piece| match piece {
                Piece::Char(c) => c.to_string(),
                Piece::Glyph(_) => ",".into(),
                _ => String::new(),
            };
            lines.into_iter().map(|line| pieces[line].iter().map(show).collect()).collect()
        };
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("one two three", 13), ["one two three"]);
        assert_eq!(wrap("one\n\ntwo", 9), ["one", "", "two"]);
        assert_eq!(wrap("a abcdefgh b", 4), ["a", "abcd", "efgh", "b"]);
        assert_eq!(wrap("yes, sir", 5), ["yes,", "sir"]);
        assert_eq!(wrap("a {link}b c{/link} d", 3), ["a", "b c", "d"]);
        assert_eq!(wrap("", 3), [""]);
    }
}
