//! Puts the texts of a translation in the scripts of the game.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use unicode_normalization::UnicodeNormalization;

use crate::catalog::{self, Catalog, Lines, Section, StringId, Target, TextFile, Unit};
use crate::charset::{self, Style};
use crate::drawing::{self, FontFile, Sheet};
use crate::error::{Error, Result};
use crate::glyphs::{Counts, Glyphs, Side};
use crate::markup::{self, MarkupError, Message, Piece};
use crate::po;
use crate::report::{Coverage, ProblemKind, Report};
use crate::sc3::code;
use crate::translation::Files;

/// Room of the dialogue box: the narrowest one that holds every official dialogue.
const BOX_WIDTH: u32 = 1097;
const BOX_LINES: usize = 4;
/// Width of the longest page of the official glossary, all its lines put together.
const PAGE_WIDTH: u32 = 8586;
/// Below this number of texts, a mismatch says nothing about the version of the game.
const ENOUGH_TEXTS: usize = 100;

/// New strings of each script, and the characters they need.
pub struct Texts {
    pub strings: BTreeMap<usize, BTreeMap<usize, Vec<u8>>>,
    pub glyphs: Glyphs,
}

impl Texts {
    /// Reads the text files of a translation. What is wrong with them goes to the report.
    pub fn build(
        catalog: &Catalog,
        files: &Files,
        sheet: &Sheet,
        font: Option<&FontFile>,
        report: &mut Report,
    ) -> Result<Self> {
        let mut builder = Builder::new(catalog, report);
        builder.read(files)?;
        let (counts, used) = builder.survey()?;
        let glyphs = Glyphs::plan(&counts, &used, sheet, font);
        builder.fill_boards(&glyphs)?;
        let strings = builder.write(&glyphs)?;
        builder.look_for_missing(&glyphs);
        Ok(Self { strings, glyphs })
    }
}

/// A translated text and the place it comes from.
#[derive(Clone)]
struct Text {
    pieces: Vec<Piece>,
    room: Room,
    file: Rc<str>,
    line: usize,
}

/// Space a text has on the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    Dialogue,
    Page,
    /// Unknown, or checked elsewhere.
    Any,
}

struct Builder<'a> {
    catalog: &'a Catalog,
    report: &'a mut Report,
    bodies: BTreeMap<StringId, Text>,
    boards: Vec<(&'a Lines, Text)>,
    names: HashMap<&'a [u16], Text>,
}

impl<'a> Builder<'a> {
    fn new(catalog: &'a Catalog, report: &'a mut Report) -> Self {
        Self { catalog, report, bodies: BTreeMap::new(), boards: Vec::new(), names: HashMap::new() }
    }

    fn message(&self, id: StringId) -> Result<Message<'a>> {
        catalog::message(&self.catalog.scripts[id.script], id.index)
    }

    /// Reads the text files and matches their entries with the texts of the game.
    fn read(&mut self, files: &Files) -> Result<()> {
        let mut translated = HashSet::new();
        let (mut matching, mut total) = (0, 0);
        for path in files.list("text", &["po"]) {
            let Ok(text) = String::from_utf8(files.read(path)?) else {
                self.report.add(path, 0, ProblemKind::NotUtf8);
                continue;
            };
            let entries = match po::parse(&text) {
                Ok(entries) => entries,
                Err(error) => {
                    self.report.add(path, error.line, ProblemKind::Syntax(error.mistake));
                    continue;
                }
            };
            let name = path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map_or(path, |(stem, _)| stem);
            let known = self.catalog.files.iter().position(|file| file.stem().eq_ignore_ascii_case(name));
            let Some(file) = known else {
                self.report.add(path, 0, ProblemKind::UnknownFile);
                continue;
            };
            let units = &self.catalog.files[file].units;
            let numbers: HashMap<_, _> = units
                .iter()
                .enumerate()
                .map(|(at, unit)| ((unit.context.as_deref(), unit.source.as_str()), at))
                .collect();
            let path: Rc<str> = path.into();
            for entry in &entries {
                let Some(translation) = entry.done() else { continue };
                total += 1;
                let Some(&unit) = numbers.get(&(entry.context.as_deref(), entry.source.as_str())) else {
                    self.report.add(&path, entry.line, ProblemKind::UnknownText);
                    continue;
                };
                matching += 1;
                match self.add(&self.catalog.files[file], &units[unit], translation, &path, entry.line)? {
                    Ok(()) => _ = translated.insert((file, unit)),
                    Err(problem) => self.report.add(&path, entry.line, problem),
                }
            }
        }
        if total >= ENOUGH_TEXTS && matching * 2 < total {
            return Err(Error::WrongGameVersion { matching, total });
        }
        self.report.sections = self.coverage(&translated);
        Ok(())
    }

    fn coverage(&self, translated: &HashSet<(usize, usize)>) -> Vec<(Section, Coverage)> {
        let mut sections = BTreeMap::<Section, Coverage>::new();
        for (file, content) in self.catalog.files.iter().enumerate() {
            let coverage = sections.entry(content.section).or_default();
            for (unit, content) in content.units.iter().enumerate() {
                let letters = content.source.chars().filter(|c| c.is_alphanumeric()).count() as u64;
                coverage.total += letters;
                coverage.translated += if translated.contains(&(file, unit)) { letters } else { 0 };
            }
        }
        sections.into_iter().collect()
    }

    /// Takes a translated text, or says why the official one stays.
    fn add(
        &mut self,
        file: &TextFile,
        unit: &'a Unit,
        translation: &str,
        path: &Rc<str>,
        line: usize,
    ) -> Result<Result<(), ProblemKind>> {
        // Some keyboards and editors write an accent as a character of its own.
        let translation: String = translation.nfc().collect();
        let read = |text: &str, style, room| -> Result<Text, ProblemKind> {
            let pieces = markup::parse(text, style)?;
            if text.contains("{link}") || unit.source.contains("{link}") {
                let official = unit.source.matches("{link}").count();
                if markup::links(&pieces) != official {
                    return Err(ProblemKind::Links(official));
                }
            }
            Ok(Text { pieces, room, file: path.clone(), line })
        };
        let (strings, sort_key) = match &unit.target {
            Target::Strings(strings) => (strings, None),
            Target::Title { strings, sort_key } => (strings, Some(*sort_key)),
            Target::Speaker(name) => {
                let style = charset::style_of(name.iter().copied()).unwrap_or(Style::Proportional);
                let mut text = match read(&translation, style, Room::Any) {
                    Ok(text) => text,
                    Err(problem) => return Ok(Err(problem)),
                };
                text.pieces.retain(|piece| matches!(piece, Piece::Char(_) | Piece::Glyph(_)));
                self.names.insert(name, text);
                return Ok(Ok(()));
            }
            Target::Lines(lines) => {
                let style = self.message(lines.first)?.style;
                return Ok(read(&translation, style, Room::Any).map(|text| self.boards.push((lines, text))));
            }
        };

        let room = match file.section {
            Section::Story => Room::Dialogue,
            Section::Tips if unit.context.as_deref().is_some_and(|context| context.contains(" text")) => Room::Page,
            _ => Room::Any,
        };
        for &id in strings {
            match read(&translation, self.message(id)?.style, room) {
                Ok(text) => _ = self.bodies.insert(id, text),
                Err(problem) => return Ok(Err(problem)),
            }
        }
        if let Some(id) = sort_key {
            let key = sort_key_of(&translation);
            if !key.is_empty() {
                let pieces = key.chars().map(Piece::Char).collect();
                self.bodies.insert(id, Text { pieces, room: Room::Any, file: path.clone(), line });
            }
        }
        Ok(Ok(()))
    }

    /// Counts the characters that the font lacks, and lists the glyphs that must stay as they are.
    fn survey(&self) -> Result<(Counts, HashSet<u16>)> {
        let mut counts = Counts::new();
        let mut used = HashSet::new();
        let mut count = |text: &Text, style: Style| {
            for piece in &text.pieces {
                match *piece {
                    Piece::Glyph(glyph) => _ = used.insert(glyph),
                    Piece::Char(c) => match charset::glyph(c, style) {
                        Some(glyph) => _ = used.insert(glyph),
                        None => *counts.entry((style, c)).or_default() += 1,
                    },
                    Piece::Code(_) | Piece::NewLine | Piece::ColorEnd => {}
                }
            }
        };
        let mut official = HashSet::new();
        let line_rules = self.catalog.line_rules();
        for (script, content) in self.catalog.scripts.iter().enumerate() {
            for index in 0..content.len() {
                let id = StringId { script, index };
                if line_rules.contains(&Some(id)) {
                    continue;
                }
                let message = self.message(id)?;
                if let Some(name) = &message.speaker {
                    match self.names.get(name.as_slice()) {
                        Some(text) => count(text, message.style),
                        None => official.extend(name),
                    }
                }
                match self.bodies.get(&id) {
                    Some(text) => count(text, message.style),
                    // The Japanese strings left in the game are never shown.
                    None if message.glyphs().any(charset::is_japanese)
                        && charset::style_of(message.glyphs()).is_none() => {}
                    None => official.extend(message.glyphs()),
                }
            }
        }
        for (lines, text) in &self.boards {
            count(text, self.message(lines.first)?.style);
        }
        used.extend(official);
        Ok((counts, used))
    }

    /// Breaks the paragraphs of the message boards into lines. The game does not do it there.
    fn fill_boards(&mut self, glyphs: &Glyphs) -> Result<()> {
        for (board, text) in std::mem::take(&mut self.boards) {
            let style = self.message(board.first)?.style;
            let lines = wrap(&text.pieces, board.width, |piece| width(piece, glyphs, style));
            if lines.len() > board.available {
                let problem = ProblemKind::BoardTooLong { lines: lines.len(), room: board.available };
                self.report.add(&text.file, text.line, problem);
                continue;
            }
            // Codes of the coloured passage that goes on from one line to the next.
            let mut color = None;
            for number in 0..board.used.max(lines.len()) {
                let mut pieces = Vec::new();
                if let Some(line) = lines.get(number).filter(|line| !line.is_empty()) {
                    pieces.extend(board.indent.chars().map(Piece::Char));
                    pieces.extend(color.clone());
                    for piece in &text.pieces[line.clone()] {
                        match piece {
                            Piece::Code(bytes) if bytes[0] == code::COLOR => color = Some(piece.clone()),
                            Piece::ColorEnd => color = None,
                            _ => {}
                        }
                        pieces.push(piece.clone());
                    }
                    pieces.extend(color.is_some().then_some(Piece::ColorEnd));
                }
                let id = StringId { index: board.first.index + number, ..board.first };
                self.bodies.insert(id, Text { pieces, room: Room::Any, file: text.file.clone(), line: text.line });
            }
        }
        Ok(())
    }

    /// Writes the strings that change.
    fn write(&mut self, glyphs: &Glyphs) -> Result<BTreeMap<usize, BTreeMap<usize, Vec<u8>>>> {
        let mut scripts = BTreeMap::<usize, BTreeMap<usize, Vec<u8>>>::new();
        for (script, content) in self.catalog.scripts.iter().enumerate() {
            for index in 0..content.len() {
                let id = StringId { script, index };
                let message = self.message(id)?;
                let name = message.speaker.as_deref().and_then(|name| self.names.get(name));
                let body = self.bodies.get(&id);
                if name.is_none() && body.is_none() {
                    continue;
                }
                let glyph_of = |c| glyphs.of(c, message.style);
                let name: Option<Vec<u16>> = name.map(|text| {
                    let glyph = |piece: &Piece| match piece {
                        Piece::Char(c) => glyph_of(*c),
                        Piece::Glyph(glyph) => *glyph,
                        _ => unreachable!("names only have characters"),
                    };
                    text.pieces.iter().map(glyph).collect()
                });
                if let Some(text) = body
                    && let Some(problem) = check_room(text, &message, glyphs)
                {
                    self.report.add(&text.file, text.line, problem);
                }
                let string = message.write(name.as_deref(), body.map(|text| text.pieces.as_slice()), glyph_of);
                scripts.entry(script).or_default().insert(index, string);
            }
        }
        if !glyphs.is_empty() {
            for (id, side) in self.catalog.line_rules().into_iter().zip([Side::Start, Side::End]) {
                let Some(id) = id else { continue };
                let official: Vec<_> = self.message(id)?.glyphs().collect();
                let mut string = Vec::new();
                for glyph in glyphs.update_line_rules(&official, side) {
                    string.extend((glyph | 0x8000).to_be_bytes());
                }
                string.push(code::END);
                scripts.entry(id.script).or_default().insert(id.index, string);
            }
        }
        Ok(scripts)
    }

    /// Reports each character that cannot be shown, where it appears first.
    fn look_for_missing(&mut self, glyphs: &Glyphs) {
        for &missing in &glyphs.missing {
            let texts = self.bodies.values().chain(self.names.values());
            let first = texts
                .filter(|text| text.pieces.contains(&Piece::Char(missing)))
                .min_by_key(|text| (text.file.clone(), text.line));
            if let Some(text) = first {
                self.report.add(&text.file, text.line, ProblemKind::MissingCharacter(missing));
            }
        }
    }
}

impl From<MarkupError> for ProblemKind {
    fn from(error: MarkupError) -> Self {
        match error {
            MarkupError::OpenBrace => Self::OpenBrace,
            MarkupError::UnknownTag(tag) => Self::UnknownTag(tag),
            MarkupError::UnpairedTag(tag) => Self::UnpairedTag(tag),
        }
    }
}

/// Width of a piece on the screen.
fn width(piece: &Piece, glyphs: &Glyphs, style: Style) -> u32 {
    match piece {
        Piece::Char(c) => charset::width(glyphs.of(*c, style)),
        Piece::Glyph(glyph) => charset::width(*glyph),
        Piece::Code(_) | Piece::NewLine | Piece::ColorEnd => 0,
    }
}

fn check_room(text: &Text, message: &Message, glyphs: &Glyphs) -> Option<ProblemKind> {
    let width = |piece: &Piece| width(piece, glyphs, message.style);
    match text.room {
        Room::Dialogue if !message.is_placed() => {
            let lines = wrap(&text.pieces, BOX_WIDTH, width).len();
            (lines > BOX_LINES).then_some(ProblemKind::DialogueTooLong { lines, room: BOX_LINES })
        }
        Room::Page => {
            let total: u32 = text.pieces.iter().map(width).sum();
            (total > PAGE_WIDTH).then(|| ProblemKind::PageTooLong((total * 100).div_ceil(PAGE_WIDTH) - 100))
        }
        Room::Dialogue | Room::Any => None,
    }
}

/// Breaks a text into lines, at the spaces and next to the Chinese and Japanese characters.
pub(crate) fn wrap(pieces: &[Piece], room: u32, width_of: impl Fn(&Piece) -> u32) -> Vec<Range<usize>> {
    const WIDE_COMMA: Piece = Piece::Glyph(192);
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
        } else if *piece == WIDE_COMMA || matches!(piece, Piece::Char(c) if drawing::is_wide(*c)) {
            place = Some((index + 1, index + 1, used));
        }
    }
    lines.push(start..pieces.len());
    lines
}

/// Key that sorts a title of the glossary: the game only knows unaccented letters.
fn sort_key_of(title: &str) -> String {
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
            _ if charset::glyph(c, Style::Proportional).is_some_and(|glyph| !charset::is_japanese(glyph)) => {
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
    use crate::sc3::{Script, tokens};
    use crate::testing::{Folder, dialogue, letters, plain, script, strings, system_script};
    use crate::translation;

    const P: Style = Style::Proportional;
    const F: Style = Style::Fixed;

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
            let data =
                self.catalog.scripts[script].with_strings(self.texts.strings.get(&script).unwrap_or(&BTreeMap::new()));
            let string = strings(&data)[index];
            let tokens = tokens(string).unwrap();
            let message = Message::parse(&tokens, if script > 2 { F } else { P });
            let new = |glyph| self.texts.glyphs.character(glyph).map(|c| c.to_string());
            let read = |glyphs: &[u16]| -> String {
                glyphs
                    .iter()
                    .map(|&glyph| {
                        new(glyph).or_else(|| charset::character(glyph, message.style).map(String::from)).unwrap()
                    })
                    .collect()
            };
            let body: Vec<_> = message.glyphs().collect();
            let name = message.speaker.as_ref().map(|name| format!("{}: ", read(name))).unwrap_or_default();
            name + &read(&body)
        }
    }

    fn build(files: &[(&str, &str)]) -> Outcome {
        let folder = Folder::temporary();
        folder.write("patch.toml", "format = 1\nname = \"Test\"\nlanguage = \"fr\"\nversion = \"1\"");
        files.iter().for_each(|(path, text)| folder.write(path, text));
        let location = translation::find(&folder.path).unwrap().remove(0).0;
        let (catalog, mut report) = (catalog(), Report::default());
        let files = Files::open(&location).unwrap();
        let texts = Texts::build(&catalog, &files, &Sheet::blank(), None, &mut report).unwrap();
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
        assert_eq!(outcome.string(0, 0), "Rintaro: « Qui est là ? »");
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
        assert_eq!(outcome.texts.strings.keys().collect::<Vec<_>>(), [&0]);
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
        let data = &outcome.texts.strings[&4];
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
                (2, ProblemKind::UnpairedTag("tip".into())),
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
    fn recognises_another_version_of_the_game() {
        let scene: String = (0..200).map(|number| entry(&number.to_string(), "Other text", "Autre texte")).collect();
        let folder = Folder::temporary();
        folder.write("patch.toml", "format = 1\nname = \"Test\"\nlanguage = \"fr\"\nversion = \"1\"");
        folder.write("text/SG00_01.po", scene);
        let location = translation::find(&folder.path).unwrap().remove(0).0;
        let files = Files::open(&location).unwrap();
        let result = Texts::build(&catalog(), &files, &Sheet::blank(), None, &mut Report::default());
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
                let links = |text: &str| markup::links(&markup::parse(text, P).unwrap());
                if let Some(translation) = entry.done() {
                    assert_eq!(links(&entry.source), links(translation), "{path}:{}", entry.line);
                    done += 1;
                }
            }
        }
        assert!(done > 10);
    }

    #[test]
    fn wraps_at_the_spaces() {
        let wrap = |text: &str, room: u32| -> Vec<String> {
            let pieces = markup::parse(text, F).unwrap();
            let lines = wrap(&pieces, room * 17, |piece| width(piece, &Glyphs::default(), F));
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
