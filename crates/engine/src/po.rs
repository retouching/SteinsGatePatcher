//! Gettext PO files: the text format of the translations.

use std::fmt::Write;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// Notes shown to the translator (`#.`).
    pub notes: Vec<String>,
    /// Tells apart the entries of a file that have the same text.
    pub context: Option<String>,
    pub source: String,
    pub translation: String,
    /// Marked `fuzzy`: a draft, not used yet.
    pub draft: bool,
    /// Line of the entry in the file, from 1.
    pub line: usize,
}

impl Entry {
    /// The translation, unless it is missing or still a draft.
    pub fn done(&self) -> Option<&str> {
        (!self.draft && !self.translation.is_empty()).then_some(self.translation.as_str())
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
pub fn parse(text: &str) -> Result<Vec<Entry>, SyntaxError> {
    #[derive(Clone, Copy, PartialEq)]
    enum Field {
        None,
        Context,
        Source,
        Translation,
        /// Plural forms: not used by the game texts.
        Ignored,
    }

    let mut entries = Vec::new();
    let mut entry = Entry::default();
    let mut field = Field::None;
    for (number, line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let error = |mistake| SyntaxError { line: number + 1, mistake };
        let line = line.trim();
        let starts_entry = line.starts_with('#') || line.starts_with("msgctxt") || line.starts_with("msgid ");
        if starts_entry && matches!(field, Field::Translation | Field::Ignored) {
            entries.push(std::mem::take(&mut entry));
            field = Field::None;
        }
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            if let Some(note) = comment.strip_prefix('.') {
                entry.notes.push(note.trim().to_owned());
            } else if let Some(flags) = comment.strip_prefix(',') {
                entry.draft |= flags.split(',').any(|flag| flag.trim() == "fuzzy");
            }
            continue;
        }

        let (keyword, quoted) = line.split_at(line.find('"').ok_or_else(|| error(Mistake::Quotes))?);
        match keyword.trim() {
            "" if field == Field::None => return Err(error(Mistake::Orphan)),
            "" => {}
            "msgctxt" => {
                field = Field::Context;
                entry.context = Some(String::new());
            }
            "msgid" => {
                field = Field::Source;
                entry.line = number + 1;
            }
            "msgstr" => field = Field::Translation,
            keyword if keyword.starts_with("msgstr[") || keyword == "msgid_plural" => field = Field::Ignored,
            _ => return Err(error(Mistake::Keyword)),
        }
        let text = unquote(quoted).ok_or_else(|| error(Mistake::Quotes))?;
        match field {
            Field::Context => entry.context.get_or_insert_default().push_str(&text),
            Field::Source => entry.source.push_str(&text),
            Field::Translation => entry.translation.push_str(&text),
            Field::None | Field::Ignored => {}
        }
    }
    if field == Field::Translation {
        entries.push(entry);
    }
    entries.retain(|entry| !(entry.source.is_empty() && entry.context.is_none()));
    Ok(entries)
}

/// The text between the quotes, with its escapes replaced.
fn unquote(quoted: &str) -> Option<String> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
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
    Some(out)
}

/// Writes a PO file.
pub fn write(language: &str, entries: &[Entry]) -> String {
    let mut out = format!(
        "msgid \"\"\nmsgstr \"\"\n\"Project-Id-Version: STEINS;GATE\\n\"\n\"Language: {language}\\n\"\n\
         \"MIME-Version: 1.0\\n\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\
         \"Content-Transfer-Encoding: 8bit\\n\"\n"
    );
    for entry in entries {
        out.push('\n');
        for note in &entry.notes {
            let _ = writeln!(out, "#. {note}");
        }
        if entry.draft {
            out.push_str("#, fuzzy\n");
        }
        if let Some(context) = &entry.context {
            push_field(&mut out, "msgctxt", context);
        }
        push_field(&mut out, "msgid", &entry.source);
        push_field(&mut out, "msgstr", &entry.translation);
    }
    out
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

    fn entry(context: Option<&str>, source: &str, translation: &str) -> Entry {
        Entry {
            context: context.map(str::to_owned),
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
        entries[0].notes = vec!["Rintaro".into()];
        entries[1].draft = true;
        let mut read = parse(&write("fr", &entries)).unwrap();
        read.iter_mut().for_each(|entry| entry.line = 0);
        assert_eq!(read, entries);
    }

    #[test]
    fn reads_files_from_other_editors() {
        let text = "\u{FEFF}# Translator\r\nmsgid \"\"\r\nmsgstr \"Language: fr\\n\"\r\n\r\n#: SG01:4\r\n#, fuzzy, c-format\r\n\
                    #| msgid \"old\"\r\nmsgctxt \"4\"\r\nmsgid \"\"\r\n\"one \"\r\n\"two\"\r\nmsgstr \"\"\r\n\"un \"\r\n\"deux\"\r\n\
                    msgid \"next\"\r\nmsgstr \"suite\"\r\n\r\n#~ msgid \"gone\"\r\n#~ msgstr \"parti\"\r\n";
        let entries = parse(text).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].source.as_str(), entries[0].translation.as_str()), ("one two", "un deux"));
        assert_eq!((entries[0].line, entries[0].done()), (9, None));
        assert_eq!((entries[1].source.as_str(), entries[1].done()), ("next", Some("suite")));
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
