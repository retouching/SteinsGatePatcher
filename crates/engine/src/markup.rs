//! Game strings as translators read them: plain text, line breaks and a few `{tags}`.
//!
//! Codes that never change with the language (speaker, position on screen, end of page) stay out
//! of the text and are put back when the string is written.

use std::fmt::Write;

use crate::charset::{self, Style};
use crate::sc3::{Token, code};

/// Colours the official texts give a meaning to.
const NAMED_COLORS: [(&str, u16); 2] = [("tip", 2), ("em", 20)];

/// A string split into the part to translate and the codes around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message<'a> {
    pub speaker: Option<Vec<u16>>,
    /// Codes before the text.
    prefix: Vec<Token<'a>>,
    body: Vec<Token<'a>>,
    /// Codes after the text.
    suffix: Vec<Token<'a>>,
    /// Codes repeated at the start of every line, such as centring.
    line: Vec<Token<'a>>,
    /// Colour the text returns to after a coloured passage.
    base_color: u16,
    pub style: Style,
}

/// A piece of a translated text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Char(char),
    Glyph(u16),
    /// A complete control code.
    Code(Vec<u8>),
    NewLine,
    /// End of a coloured passage.
    ColorEnd,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkupError {
    /// `{` without `}`.
    OpenBrace,
    UnknownTag(String),
    /// `{tip}` without `{/tip}` after it.
    Unclosed(String),
    /// `{/tip}` without `{tip}` before it.
    Unopened(String),
    /// A tag, then another one that starts before the first one ends.
    Nested(String, String),
}

impl<'a> Message<'a> {
    /// `fallback` is the alphabet of the strings that have no letter.
    pub fn parse(tokens: &[Token<'a>], fallback: Style) -> Self {
        let mut rest = tokens;
        let mut speaker = None;
        if let [Token::Code(code::NAME, _), after @ ..] = rest
            && let Some(end) = after.iter().position(|token| matches!(token, Token::Code(code::NAME_END, _)))
        {
            speaker = Some(glyphs(&after[..end]).collect());
            rest = &after[end + 1..];
        }

        let leading = rest.iter().take_while(|token| is_setting(token)).count();
        let (mut prefix, mut body) = (rest[..leading].to_vec(), &rest[leading..]);
        // A colour that ends before the text does belongs to the text, not to the whole string.
        let mut base_color = 0;
        if let Some(at) = prefix.iter().rposition(|token| color(token).is_some()) {
            let value = color(&prefix[at]).unwrap_or_default();
            let last_glyph = body.iter().rposition(|token| matches!(token, Token::Glyph(_))).unwrap_or(0);
            let later: Vec<_> = body[..last_glyph].iter().filter_map(color).collect();
            if value != 0 && later.contains(&0) && !later.contains(&value) && at + 1 == prefix.len() {
                prefix.pop();
                body = &rest[leading - 1..];
            } else {
                base_color = value;
            }
        }

        let mut end = body
            .iter()
            .rposition(|token| {
                matches!(token, Token::Glyph(_) | Token::Code(code::NEW_LINE | code::LINK | code::LINK_END, _))
            })
            .map_or(0, |last| last + 1);
        let open =
            body[..end].iter().filter_map(color).next_back().is_some_and(|value| value != 0 && value != base_color);
        if open && body.get(end).and_then(color).is_some_and(|value| value == 0 || value == base_color) {
            end += 1;
        }

        let line_start = prefix.iter().rposition(|token| !is_line_setting(token)).map_or(0, |last| last + 1);
        let mut line = prefix[line_start..].to_vec();
        let second_line = body.iter().position(|token| matches!(token, Token::Code(code::NEW_LINE, _)));
        if second_line.is_some_and(|at| !body[at + 1..].starts_with(&line)) {
            line.clear();
        }
        let style = charset::style_of(glyphs(&body[..end]))
            .or_else(|| charset::style_of(speaker.iter().flatten().copied()))
            .unwrap_or(fallback);
        Self { speaker, line, prefix, body: body[..end].to_vec(), suffix: body[end..].to_vec(), base_color, style }
    }

    /// Codes before the text.
    pub fn start(&self) -> &[Token<'a>] {
        &self.prefix
    }

    /// Codes at the start of the other lines.
    pub fn line_start(&self) -> &[Token<'a>] {
        &self.line
    }

    /// Whether the text has a place of its own on the screen, instead of the dialogue box.
    pub fn is_placed(&self) -> bool {
        let places = |token: &Token| matches!(token, Token::Code(code::CENTER | code::TOP | code::LEFT, _));
        [&self.prefix, &self.body, &self.suffix].into_iter().flatten().any(places)
    }

    /// Glyphs of the text, without the speaker.
    pub fn glyphs(&self) -> impl Iterator<Item = u16> + '_ {
        glyphs(&self.body)
    }

    /// The text for the translator.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.body.len());
        let mut open: Option<u16> = None;
        let mut rest = self.body.as_slice();
        while let [token, after @ ..] = rest {
            rest = after;
            match *token {
                Token::Glyph(glyph) => push_glyph(&mut out, glyph, self.style, after),
                Token::Code(code::NEW_LINE, _) => {
                    out.push('\n');
                    if !self.line.is_empty() && rest.starts_with(&self.line) {
                        rest = &rest[self.line.len()..];
                    }
                }
                Token::Code(code::COLOR, _) => {
                    if let Some(color) = open.take() {
                        push_color(&mut out, color, true);
                    }
                    let value = color(token).unwrap_or_default();
                    if value != 0 && value != self.base_color {
                        push_color(&mut out, value, false);
                        open = Some(value);
                    }
                }
                Token::Code(code::LINK, _) => out.push_str("{link}"),
                Token::Code(code::LINK_END, _) => out.push_str("{/link}"),
                Token::Code(code::CENTER, _) => out.push_str("{center}"),
                Token::Code(code::TOP, arguments) => push_number(&mut out, "top", arguments),
                Token::Code(code::LEFT, arguments) => push_number(&mut out, "left", arguments),
                Token::Code(code::SIZE, arguments) => push_number(&mut out, "size", arguments),
                Token::Code(code, arguments) => {
                    let _ = write!(out, "{{code {code:02x}");
                    arguments.iter().for_each(|byte| _ = write!(out, "{byte:02x}"));
                    out.push('}');
                }
            }
        }
        if let Some(color) = open {
            push_color(&mut out, color, true);
        }
        out
    }

    /// The complete string with a new speaker and a new text. `None` keeps the official one.
    pub fn write(&self, speaker: Option<&[u16]>, text: Option<&[Piece]>, glyph_of: impl Fn(char) -> u16) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(name) = speaker.or(self.speaker.as_deref()) {
            out.push(code::NAME);
            name.iter().for_each(|&glyph| push_glyph_bytes(&mut out, glyph));
            out.push(code::NAME_END);
        }
        push_tokens(&mut out, &self.prefix);
        match text {
            None => push_tokens(&mut out, &self.body),
            Some(pieces) => self.push_pieces(&mut out, pieces, glyph_of),
        }
        push_tokens(&mut out, &self.suffix);
        out.push(code::END);
        out
    }

    fn push_pieces(&self, out: &mut Vec<u8>, pieces: &[Piece], glyph_of: impl Fn(char) -> u16) {
        for (index, piece) in pieces.iter().enumerate() {
            match piece {
                Piece::Char(c) => push_glyph_bytes(out, glyph_of(*c)),
                Piece::Glyph(glyph) => push_glyph_bytes(out, *glyph),
                Piece::Code(bytes) => out.extend_from_slice(bytes),
                Piece::ColorEnd => out.extend(color_code(self.base_color)),
                Piece::NewLine => {
                    out.push(code::NEW_LINE);
                    let placed = matches!(pieces.get(index + 1), Some(Piece::Code(next)) if matches!(next[0], code::LEFT | code::CENTER));
                    if !placed {
                        push_tokens(out, &self.line);
                    }
                }
            }
        }
    }
}

/// Codes that set how the text looks, as opposed to codes that are part of the text.
fn is_setting(token: &Token) -> bool {
    matches!(token, Token::Code(code::COLOR | code::SIZE | code::CENTER | code::TOP | code::LEFT | code::EVAL, _))
}

fn is_line_setting(token: &Token) -> bool {
    matches!(token, Token::Code(code::CENTER | code::LEFT, _))
}

pub fn glyphs<'t>(tokens: &'t [Token]) -> impl Iterator<Item = u16> + 't {
    tokens.iter().filter_map(|token| if let Token::Glyph(glyph) = token { Some(*glyph) } else { None })
}

/// Colour number of a colour code, when it is a plain number.
fn color(token: &Token) -> Option<u16> {
    match *token {
        Token::Code(code::COLOR, &[first @ 0x80..=0x9F, 0, 0]) => Some(u16::from(first & 0x1F)),
        Token::Code(code::COLOR, &[first @ 0xA0..=0xBF, low, 0, 0]) => {
            Some(u16::from(first & 0x1F) << 8 | u16::from(low))
        }
        _ => None,
    }
}

fn color_code(color: u16) -> Vec<u8> {
    match color {
        // One byte holds a signed number of five bits.
        0..16 => vec![code::COLOR, 0x80 | color as u8, 0, 0],
        _ => vec![code::COLOR, 0xA0 | (color >> 8) as u8 & 0x1F, color as u8, 0, 0],
    }
}

fn push_color(out: &mut String, color: u16, end: bool) {
    let name = NAMED_COLORS.iter().find(|&&(_, value)| value == color).map(|&(name, _)| name);
    let _ = match (name, end) {
        (Some(name), false) => write!(out, "{{{name}}}"),
        (Some(name), true) => write!(out, "{{/{name}}}"),
        (None, false) => write!(out, "{{color {color}}}"),
        (None, true) => write!(out, "{{/color}}"),
    };
}

fn push_number(out: &mut String, tag: &str, arguments: &[u8]) {
    let value = arguments.iter().fold(0, |value, &byte| value << 8 | u32::from(byte));
    let _ = write!(out, "{{{tag} {value}}}");
}

/// Full-width comma: in mails it stands for a comma and the space after it.
const WIDE_COMMA: u16 = 192;

fn push_glyph(out: &mut String, glyph: u16, style: Style, after: &[Token]) {
    if style == Style::Fixed && glyph == WIDE_COMMA {
        out.push(',');
        let next =
            after.iter().find(|token| !matches!(token, Token::Code(code::COLOR | code::LINK | code::LINK_END, _)));
        if matches!(next, Some(Token::Glyph(next)) if charset::character(*next, style) != Some(' ')) {
            out.push(' ');
        }
        return;
    }
    match charset::character(glyph, style) {
        Some('{') => out.push_str("{{"),
        Some(c) => out.push(c),
        None => _ = write!(out, "{{glyph {glyph}}}"),
    }
}

fn push_glyph_bytes(out: &mut Vec<u8>, glyph: u16) {
    out.extend((glyph | 0x8000).to_be_bytes());
}

fn push_tokens(out: &mut Vec<u8>, tokens: &[Token]) {
    for token in tokens {
        match *token {
            Token::Glyph(glyph) => push_glyph_bytes(out, glyph),
            Token::Code(code, arguments) => {
                out.push(code);
                out.extend_from_slice(arguments);
            }
        }
    }
}

/// Reads a translated text.
pub fn parse(text: &str, style: Style) -> Result<Vec<Piece>, MarkupError> {
    let mut pieces = Vec::with_capacity(text.len());
    // The game has no nested colours or links.
    let (mut color, mut link) = (None, None);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\n' => pieces.push(Piece::NewLine),
            '\r' => {}
            '{' if rest.starts_with('{') => {
                rest = &rest[1..];
                pieces.push(Piece::Char('{'));
            }
            '{' => {
                let (tag, after) = rest.split_once('}').ok_or(MarkupError::OpenBrace)?;
                let piece = parse_tag(tag.trim()).ok_or_else(|| MarkupError::UnknownTag(tag.to_owned()))?;
                let (name, _) = tag.trim().split_once(' ').unwrap_or((tag.trim(), ""));
                let open = if name.ends_with("link") { &mut link } else { &mut color };
                if let Some(name) = name.strip_prefix('/') {
                    if open.take() != Some(name) {
                        return Err(MarkupError::Unopened(name.to_owned()));
                    }
                } else if name != "code"
                    && matches!(&piece, Piece::Code(bytes) if matches!(bytes[0], code::LINK | code::COLOR))
                    && let Some(outer) = open.replace(name)
                {
                    return Err(MarkupError::Nested(outer.to_owned(), name.to_owned()));
                }
                pieces.push(piece);
                rest = after;
            }
            ',' if style == Style::Fixed && !rest.starts_with(|next: char| next.is_ascii_digit()) => {
                rest = rest.strip_prefix(' ').unwrap_or(rest);
                pieces.push(Piece::Glyph(WIDE_COMMA));
            }
            _ => pieces.push(Piece::Char(c)),
        }
    }
    match color.or(link) {
        Some(tag) => Err(MarkupError::Unclosed(tag.to_owned())),
        None => Ok(pieces),
    }
}

fn parse_tag(tag: &str) -> Option<Piece> {
    let named = |name: &str| NAMED_COLORS.iter().find(|&&(n, _)| n == name).map(|&(_, value)| value);
    if let Some(name) = tag.strip_prefix('/') {
        return match name {
            "link" => Some(Piece::Code(vec![code::LINK_END])),
            "color" => Some(Piece::ColorEnd),
            _ => named(name).map(|_| Piece::ColorEnd),
        };
    }
    if let Some(color) = named(tag) {
        return Some(Piece::Code(color_code(color)));
    }
    let (name, argument) = tag.split_once(' ').unwrap_or((tag, ""));
    let word =
        |code: u8| argument.parse::<u16>().ok().map(|value| Piece::Code([&[code][..], &value.to_be_bytes()].concat()));
    match name {
        "link" => Some(Piece::Code(vec![code::LINK])),
        "center" => Some(Piece::Code(vec![code::CENTER])),
        "color" => {
            argument.parse().ok().filter(|&color: &u16| color < 0x2000).map(|color| Piece::Code(color_code(color)))
        }
        "top" => word(code::TOP),
        "left" => word(code::LEFT),
        "size" => word(code::SIZE),
        "glyph" => argument.parse().ok().filter(|&glyph: &u16| glyph < charset::GLYPHS).map(Piece::Glyph),
        "code" => raw_code(argument).map(Piece::Code),
        _ => None,
    }
}

/// Bytes of a `{code …}` tag. They must form exactly one control code.
fn raw_code(hex: &str) -> Option<Vec<u8>> {
    if !hex.is_ascii() || hex.len() % 2 != 0 {
        return None;
    }
    let bytes: Vec<u8> = hex
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<_>>()?;
    let string = [&bytes[..], &[code::END]].concat();
    let tokens = crate::sc3::tokens(&string).ok()?;
    matches!(tokens[..], [Token::Code(_, arguments)] if arguments.len() + 1 == bytes.len()).then_some(bytes)
}

/// Number of links in a text. The game counts them to know which one the player chose.
pub fn links(pieces: &[Piece]) -> usize {
    pieces.iter().filter(|piece| matches!(piece, Piece::Code(bytes) if bytes[0] == code::LINK)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sc3::tokens;

    fn glyph_of(style: Style) -> impl Fn(char) -> u16 {
        move |c| charset::glyph(c, style).unwrap_or_else(|| panic!("no glyph for {c}"))
    }

    /// A string written the way the game stores it.
    fn string(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    fn letters(text: &str, style: Style) -> Vec<u8> {
        text.chars().flat_map(|c| (glyph_of(style)(c) | 0x8000).to_be_bytes()).collect()
    }

    fn round_trip(data: &[u8], text: &str) {
        let tokens = tokens(data).unwrap();
        let message = Message::parse(&tokens, Style::Proportional);
        assert_eq!(message.text(), text);
        let pieces = parse(text, message.style).unwrap();
        assert_eq!(message.write(None, Some(&pieces), glyph_of(message.style)), data);
        assert_eq!(message.write(None, None, |_| 0), data);
    }

    #[test]
    fn hides_speaker_and_end_of_page() {
        let p = Style::Proportional;
        let data = string(&[&[1], &letters("Rintaro", p), &[2], &letters("“Who?”", p), &[3, 0xFF]]);
        round_trip(&data, "“Who?”");
        let tokens = tokens(&data).unwrap();
        let message = Message::parse(&tokens, p);
        let name: Vec<u16> = "Okabe".chars().map(glyph_of(p)).collect();
        let expected = string(&[&[1], &letters("Okabe", p), &[2], &letters("“Who?”", p), &[3, 0xFF]]);
        assert_eq!(message.write(Some(&name), None, |_| 0), expected);
    }

    #[test]
    fn names_the_colors() {
        let p = Style::Proportional;
        let (tip, em, end) = ([4, 0x82, 0, 0], [4, 0xA0, 20, 0, 0], [4, 0x80, 0, 0]);
        round_trip(
            &string(&[&letters("It is ", p), &em, &letters("that", p), &end, &letters("!", p), &[3, 0xFF]]),
            "It is {em}that{/em}!",
        );
        round_trip(&string(&[&tip, &letters("Deja vu", p), &end, &letters(".", p), &[3, 0xFF]]), "{tip}Deja vu{/tip}.");
        round_trip(&string(&[&letters("No ", p), &tip, &letters("orz", p), &end, &[3, 0xFF]]), "No {tip}orz{/tip}");
    }

    #[test]
    fn keeps_the_color_of_a_whole_string_out_of_the_text() {
        let p = Style::Proportional;
        let (phone, tip) = ([4, 0x8A, 0, 0], [4, 0x82, 0, 0]);
        round_trip(&string(&[&phone, &letters("Hello.", p), &[3, 0xFF]]), "Hello.");
        round_trip(
            &string(&[&phone, &letters("a ", p), &tip, &letters("b", p), &phone, &letters("?", p), &[3, 0xFF]]),
            "a {tip}b{/tip}?",
        );
        round_trip(&string(&[&letters("『", p), &tip, &[0xFF]]), "『");
        let end = [4, 0x80, 0, 0];
        round_trip(&string(&[&tip, &letters("Go", p), &[0x0C, 3, 0xE8], &end, &[3, 0xFF]]), "Go");
    }

    #[test]
    fn repeats_line_settings() {
        let p = Style::Proportional;
        let centred = string(&[&[0x11, 0, 0x26, 0x0F], &letters("a", p), &[0, 0x0F], &letters("b", p), &[8, 0xFF]]);
        round_trip(&centred, "a\nb");
        let moved = string(&[&[0x12, 0, 9], &letters("a", p), &[0, 0x12, 1, 0], &letters("b", p), &[8, 0xFF]]);
        round_trip(&moved, "a\n{left 256}b");
        round_trip(&string(&[&[0x0F], &letters("a", p), &[0], &letters("b", p), &[8, 0xFF]]), "a\nb");
    }

    #[test]
    fn mails_use_the_wide_comma_as_comma_and_space() {
        let f = Style::Fixed;
        let comma = [0x80, 192];
        round_trip(&string(&[&letters("Yes", f), &comma, &letters("sir", f), &comma, &[0xFF]]), "Yes, sir,");
        round_trip(
            &string(&[&letters("So", f), &comma, &[9], &letters("what", f), &[0x0B], &letters("?", f), &[0xFF]]),
            "So, {link}what{/link}?",
        );
        assert_eq!(parse("1,5", f).unwrap()[1], Piece::Char(','));
    }

    #[test]
    fn reports_bad_tags() {
        let parse = |text| parse(text, Style::Proportional);
        assert_eq!(parse("a {tip"), Err(MarkupError::OpenBrace));
        for (text, tag) in [("a {tip}b", "tip"), ("{link}a", "link"), ("{color 3}a", "color")] {
            assert_eq!(parse(text), Err(MarkupError::Unclosed(tag.into())), "{text}");
        }
        for (text, tag) in [("a{/tip}", "tip"), ("{tip}a{/em}", "em"), ("{/link}a{link}", "link")] {
            assert_eq!(parse(text), Err(MarkupError::Unopened(tag.into())), "{text}");
        }
        assert_eq!(parse("{tip}a{em}b{/em}{/tip}"), Err(MarkupError::Nested("tip".into(), "em".into())));
        assert!(parse("{color 3}{link}a{/link}{/color}{tip}b{/tip}").is_ok());
        assert_eq!(parse("{bold}a"), Err(MarkupError::UnknownTag("bold".into())));
        assert_eq!(parse("{left x}"), Err(MarkupError::UnknownTag("left x".into())));
        assert_eq!(parse("{code 03ff}"), Err(MarkupError::UnknownTag("code 03ff".into())));
        assert_eq!(parse("{{a}"), Ok(vec![Piece::Char('{'), Piece::Char('a'), Piece::Char('}')]));
    }
}
