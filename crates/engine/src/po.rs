//! Gettext PO files: the text format of the translations.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::ops::Range;

/// Flag of the entries that are not finished.
const FUZZY: &str = "fuzzy";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry<'a> {
    /// What helps the translator (`#.`), on a line each. It goes in the new entries, and nobody reads it back.
    pub notes: &'a str,
    /// Tells apart the entries of a file that have the same text.
    pub context: Option<Cow<'a, str>>,
    pub source: Cow<'a, str>,
    pub translation: Cow<'a, str>,
    /// Marked `fuzzy`: a draft, not used yet.
    pub draft: bool,
    /// The text that was translated, when `source` is newer (`#| msgid`).
    pub former: Option<Cow<'a, str>>,
    /// Line of the entry in the file, from 1.
    pub line: usize,
}

impl Entry<'_> {
    /// The translation, unless it is missing or still a draft.
    pub fn done(&self) -> Option<&str> {
        (!self.draft && !self.translation.is_empty()).then_some(&*self.translation)
    }

    /// What tells an entry from the others of its file.
    pub fn key(&self) -> (Option<&str>, &str) {
        (self.context.as_deref(), &self.source)
    }

    fn is_header(&self) -> bool {
        self.source.is_empty() && self.context.is_none()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub line: usize,
    pub mistake: Mistake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mistake {
    /// A line that starts with something else than `msgid`, `msgstr`, `msgctxt`, `#` or a quote.
    Keyword,
    /// A quote is missing, or a `"` or `\` inside the text has no `\` before it.
    Quotes,
    /// A quoted line that does not belong to any entry.
    Orphan,
}

/// Reads the entries of a PO file. The header and the obsolete entries are left out.
pub fn parse(text: &str) -> Result<Vec<Entry<'_>>, SyntaxError> {
    Ok(blocks(text)?.into_iter().map(|block| block.entry).filter(|entry| !entry.is_header()).collect())
}

/// An entry, and the lines of the file it is made of, from 0.
#[derive(Default)]
struct Block<'a> {
    entry: Entry<'a>,
    /// Flags (`#,`).
    flags: Option<usize>,
    /// Everything about the former text (`#|`).
    former: Vec<usize>,
    /// First line that is not a comment.
    start: usize,
    source: Range<usize>,
    translation: Range<usize>,
}

fn blocks(text: &str) -> Result<Vec<Block<'_>>, SyntaxError> {
    #[derive(Clone, Copy, PartialEq)]
    enum Field {
        None,
        Context,
        Source,
        Translation,
        /// Plural forms: not used by the game texts.
        Ignored,
    }

    let mut blocks = Vec::new();
    let mut block = Block::default();
    let mut field = Field::None;
    for (number, line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let error = |mistake| SyntaxError { line: number + 1, mistake };
        let line = line.trim();
        let starts_entry = line.starts_with('#') || line.starts_with("msgctxt") || line.starts_with("msgid ");
        if starts_entry && matches!(field, Field::Translation | Field::Ignored) {
            blocks.push(std::mem::take(&mut block));
            field = Field::None;
        }
        if line.is_empty() {
            continue;
        }
        let entry = &mut block.entry;
        if let Some(comment) = line.strip_prefix('#') {
            if let Some(flags) = comment.strip_prefix(',') {
                entry.draft |= flags.split(',').any(|flag| flag.trim() == FUZZY);
                block.flags = Some(number);
            } else if let Some(former) = comment.strip_prefix('|') {
                block.former.push(number);
                let former = former.trim();
                if let Some(text) = former.strip_prefix("msgid ").and_then(|text| unquote(text.trim())) {
                    entry.former = Some(text);
                } else if let (Some(before), Some(text)) = (&mut entry.former, unquote(former)) {
                    *before += text;
                }
            }
            continue;
        }

        let (keyword, quoted) = line.split_at(line.find('"').ok_or_else(|| error(Mistake::Quotes))?);
        if field == Field::None {
            block.start = number;
        }
        match keyword.trim() {
            "" if field == Field::None => return Err(error(Mistake::Orphan)),
            "" => {}
            "msgctxt" => {
                field = Field::Context;
                entry.context = Some(Cow::default());
            }
            "msgid" => {
                field = Field::Source;
                entry.line = number + 1;
                block.source = number..number;
            }
            "msgstr" => {
                field = Field::Translation;
                block.translation = number..number;
            }
            keyword if keyword.starts_with("msgstr[") || keyword == "msgid_plural" => field = Field::Ignored,
            _ => return Err(error(Mistake::Keyword)),
        }
        let text = unquote(quoted).ok_or_else(|| error(Mistake::Quotes))?;
        match field {
            Field::Context => *entry.context.get_or_insert_default() += text,
            Field::Source => {
                entry.source += text;
                block.source.end = number + 1;
            }
            Field::Translation => {
                entry.translation += text;
                block.translation.end = number + 1;
            }
            Field::None | Field::Ignored => {}
        }
    }
    if field == Field::Translation {
        blocks.push(block);
    }
    Ok(blocks)
}

/// Writes the translation of some entries in a PO file, and leaves the rest as it is.
///
/// `entries` has the texts of the file in the order of the game, and `is_changed` tells those to
/// write. A text that the file lacks takes the place of its former version, or goes after the one
/// that comes before it in the game.
pub fn update(text: &str, entries: &[Entry], is_changed: impl Fn(usize) -> bool) -> Result<String, SyntaxError> {
    let mark = if text.starts_with('\u{FEFF}') { "\u{FEFF}" } else { "" };
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<_> = text.trim_start_matches('\u{FEFF}').lines().collect();
    let blocks = blocks(text)?;
    let known: HashMap<_, _> = blocks.iter().map(|block| (block.entry.key(), block)).collect();

    // What takes the place of some lines. Several texts can be added at the same place.
    let mut changes = BTreeMap::<usize, (usize, String)>::new();
    let mut replace = |lines: Range<usize>, by: &str| {
        let (until, text) = changes.entry(lines.start).or_default();
        *until = lines.end.max(*until);
        text.push_str(by);
    };
    let mut last = blocks.iter().find(|block| block.entry.is_header()).map_or(0, |header| header.translation.end);
    for (number, entry) in entries.iter().enumerate() {
        let former = entry.former.as_deref().map(|former| (entry.context.as_deref(), former));
        let block = known.get(&entry.key()).or_else(|| known.get(&former?)).copied();
        if let Some(block) = block.filter(|_| is_changed(number)) {
            let field = |keyword, text| {
                let mut field = String::new();
                push_field(&mut field, keyword, text);
                field
            };
            if entry.source != block.entry.source {
                replace(block.source.clone(), &field("msgid", &entry.source));
            }
            replace(block.translation.clone(), &field("msgstr", &entry.translation));
            if entry.draft != block.entry.draft {
                let flags = block.flags.map_or("", |line| lines[line].trim().trim_start_matches("#,"));
                let kept = flags.split(',').map(str::trim).filter(|flag| !flag.is_empty() && *flag != FUZZY);
                let flags: Vec<_> = kept.chain(entry.draft.then_some(FUZZY)).collect();
                let flags = if flags.is_empty() { String::new() } else { format!("#, {}\n", flags.join(", ")) };
                let place = block.flags.map_or(block.start..block.start, |line| line..line + 1);
                replace(place, &flags);
            }
            if !entry.draft {
                block.former.iter().for_each(|&line| replace(line..line + 1, ""));
            } else if block.former.is_empty() {
                let mut former = String::new();
                push_former(&mut former, entry);
                replace(block.start..block.start, &former);
            }
        } else if block.is_none() && is_changed(number) {
            let mut added = String::from("\n");
            push_entry(&mut added, entry);
            replace(last..last, &added);
        }
        if let Some(block) = block {
            last = block.translation.end;
        }
    }

    let mut out = String::with_capacity(text.len() + 1024);
    out.push_str(mark);
    let mut at = 0;
    for (start, (until, by)) in changes {
        lines[at..start].iter().for_each(|line| _ = write!(out, "{line}{end}"));
        by.lines().for_each(|line| _ = write!(out, "{line}{end}"));
        at = until.max(start);
    }
    lines[at..].iter().for_each(|line| _ = write!(out, "{line}{end}"));
    Ok(out)
}

/// The text between the quotes, with its escapes replaced.
fn unquote(quoted: &str) -> Option<Cow<'_, str>> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.contains(['"', '\\']) {
        return Some(inner.into());
    }
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return None,
            '\\' => out.push(match chars.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                c @ ('"' | '\\') => c,
                _ => return None,
            }),
            _ => out.push(c),
        }
    }
    Some(out.into())
}

/// Writes a PO file.
pub fn write<'a>(language: &str, entries: impl IntoIterator<Item = Entry<'a>>) -> String {
    let mut out = format!(
        "msgid \"\"\nmsgstr \"\"\n\"Project-Id-Version: STEINS;GATE\\n\"\n\"Language: {language}\\n\"\n\
         \"MIME-Version: 1.0\\n\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\
         \"Content-Transfer-Encoding: 8bit\\n\"\n"
    );
    for entry in entries {
        out.push('\n');
        push_entry(&mut out, &entry);
    }
    out
}

fn push_entry(out: &mut String, entry: &Entry) {
    for note in entry.notes.lines() {
        let _ = writeln!(out, "#. {note}");
    }
    if entry.draft {
        let _ = writeln!(out, "#, {FUZZY}");
        push_former(out, entry);
    }
    if let Some(context) = &entry.context {
        push_field(out, "msgctxt", context);
    }
    push_field(out, "msgid", &entry.source);
    push_field(out, "msgstr", &entry.translation);
}

fn push_former(out: &mut String, entry: &Entry) {
    if let Some(former) = &entry.former {
        let mut field = String::new();
        push_field(&mut field, "msgid", former);
        field.lines().for_each(|line| _ = writeln!(out, "#| {line}"));
    }
}

/// One quoted line per line of text.
fn push_field(out: &mut String, keyword: &str, text: &str) {
    out.push_str(keyword);
    out.push(' ');
    if text.trim_end_matches('\n').contains('\n') {
        out.push_str("\"\"\n");
    }
    if text.is_empty() {
        out.push_str("\"\"\n");
    }
    for line in text.split_inclusive('\n') {
        out.push('"');
        for c in line.chars() {
            match c {
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                _ => out.push(c),
            }
        }
        out.push_str("\"\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'a>(context: Option<&'a str>, source: &'a str, translation: &'a str) -> Entry<'a> {
        Entry {
            context: context.map(Into::into),
            source: source.into(),
            translation: translation.into(),
            ..Entry::default()
        }
    }

    #[test]
    fn reads_what_it_writes() {
        let mut entries = vec![
            entry(Some("12"), "“Hey \"you\"\\”", "« Hé »"),
            entry(None, "a\nb\n\nc", ""),
            entry(Some("13"), "ends\n", "finit\n"),
        ];
        entries[1].draft = true;
        entries[1].former = Some("a\nc".into());
        let text = write("fr", entries.clone());
        let mut read = parse(&text).unwrap();
        read.iter_mut().for_each(|entry| entry.line = 0);
        assert_eq!(read, entries);

        entries[0].notes = "Rintaro\nSoftly";
        assert_eq!(write("fr", entries), text.replace("msgctxt \"12\"", "#. Rintaro\n#. Softly\nmsgctxt \"12\""));
    }

    #[test]
    fn reads_files_from_other_editors() {
        let text = "\u{FEFF}# Translator\r\nmsgid \"\"\r\nmsgstr \"Language: fr\\n\"\r\n\r\n#: SG01:4\r\n#, fuzzy, c-format\r\n\
                    #| msgid \"old\"\r\nmsgctxt \"4\"\r\nmsgid \"\"\r\n\"one \"\r\n\"two\"\r\nmsgstr \"\"\r\n\"un \"\r\n\"deux\"\r\n\
                    msgid \"next\"\r\nmsgstr \"suite\"\r\n\r\n#~ msgid \"gone\"\r\n#~ msgstr \"parti\"\r\n";
        let entries = parse(text).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!((&*entries[0].source, &*entries[0].translation), ("one two", "un deux"));
        assert_eq!((entries[0].line, entries[0].done()), (9, None));
        assert_eq!(entries[0].former.as_deref(), Some("old"));
        assert_eq!((&*entries[1].source, entries[1].done()), ("next", Some("suite")));
    }

    /// A file made with another editor, with everything a PO file can hold.
    const FILE: &str = "\
# Translator
msgid \"\"
msgstr \"\"
\"Language: fr\\n\"
\"X-Generator: Poedit 3\\n\"

# A question for Ana.
#. Rintaro
#: SG01:4
#, c-format, fuzzy
#| msgid \"old one\"
msgctxt \"1\"
msgid \"\"
\"one \"
\"two\"
msgstr \"\"
\"un \"
\"deux\"

msgctxt \"3\"
msgid \"three\"
msgstr \"\"

#~ msgid \"gone\"
#~ msgstr \"parti\"
";

    fn updated(text: &str, changes: &[(usize, &str, bool)]) -> String {
        let source = [("0", "zero"), ("1", "one two"), ("2", "two"), ("3", "three"), ("4", "four")];
        let mut entries: Vec<_> = source.map(|(context, source)| entry(Some(context), source, "")).into();
        for &(number, translation, draft) in changes {
            entries[number].translation = translation.into();
            entries[number].draft = draft;
        }
        update(text, &entries, |number| changes.iter().any(|&(changed, ..)| changed == number)).unwrap()
    }

    #[test]
    fn changes_only_what_is_asked() {
        assert_eq!(updated(FILE, &[]), FILE);
        assert_eq!(
            updated(FILE, &[(1, "Un\n« deux »", false)]),
            FILE.replace("#, c-format, fuzzy\n#| msgid \"old one\"", "#, c-format")
                .replace("\"un \"\n\"deux\"", "\"Un\\n\"\n\"« deux »\"")
        );
        assert_eq!(updated(FILE, &[(1, "un", true)]), FILE.replace("msgstr \"\"\n\"un \"\n\"deux\"", "msgstr \"un\""));
        assert_eq!(
            updated(FILE, &[(3, "trois", true)]),
            FILE.replace(
                "msgctxt \"3\"\nmsgid \"three\"\nmsgstr \"\"",
                "#, fuzzy\nmsgctxt \"3\"\nmsgid \"three\"\nmsgstr \"trois\""
            )
        );
        let windows = FILE.replace('\n', "\r\n");
        let marked = format!("\u{FEFF}{windows}");
        assert_eq!(
            updated(&marked, &[(3, "trois", false)]),
            marked.replace("three\"\r\nmsgstr \"\"", "three\"\r\nmsgstr \"trois\"")
        );
    }

    #[test]
    fn follows_the_texts_that_the_game_changed() {
        let mut new = [entry(Some("3"), "THREE", "trois ?")];
        new[0].former = Some("three".into());
        new[0].draft = true;
        let draft = update(FILE, &new, |_| true).unwrap();
        assert!(
            draft.contains("#, fuzzy\n#| msgid \"three\"\nmsgctxt \"3\"\nmsgid \"THREE\"\nmsgstr \"trois ?\"\n\n#~")
        );
        assert_eq!(parse(&draft).unwrap()[1].former.as_deref(), Some("three"));
        new[0].draft = false;
        let done = FILE.replace("msgid \"three\"\nmsgstr \"\"", "msgid \"THREE\"\nmsgstr \"trois ?\"");
        assert_eq!(update(FILE, &new, |_| true).unwrap(), done);
        assert_eq!(update(&draft, &new, |_| true).unwrap(), done);
    }

    #[test]
    fn adds_the_missing_texts_in_their_place() {
        let added = updated(FILE, &[(0, "zéro", false), (2, "deux", false), (4, "quatre", true)]);
        let order: Vec<_> = parse(&added).unwrap().into_iter().map(|entry| entry.context.unwrap()).collect();
        assert_eq!(order, ["0", "1", "2", "3", "4"]);
        assert!(added.contains("Poedit 3\\n\"\n\nmsgctxt \"0\"\nmsgid \"zero\"\nmsgstr \"zéro\"\n\n# A question"));
        assert!(added.contains("msgstr \"quatre\"\n\n#~ msgid \"gone\""));
        // Twice at the same place, in a file without anything else.
        let empty = updated("", &[(0, "zéro", false), (1, "un", false)]);
        assert_eq!(parse(&empty).unwrap().len(), 2);
        assert_eq!(updated(&added, &[]), added);
    }

    #[test]
    fn says_where_the_mistake_is() {
        let error = |text| parse(text).map_err(|error| (error.line, error.mistake)).unwrap_err();
        assert_eq!(error("msgid \"a\"\nmsgstr \"b"), (2, Mistake::Quotes));
        assert_eq!(error("msgid \"a\"\nmsgstr \"b \" c\""), (2, Mistake::Quotes));
        assert_eq!(error("msgid \"a\"\n\nmsgtext \"b\""), (3, Mistake::Keyword));
        assert_eq!(error("msgid \"a\"\nmsgstr b"), (2, Mistake::Quotes));
        assert_eq!(error("\"a\""), (1, Mistake::Orphan));
        assert_eq!(error("msgid \"a\\x\""), (1, Mistake::Quotes));
    }
}
