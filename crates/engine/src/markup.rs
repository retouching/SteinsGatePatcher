//! Game strings as translators read them: plain text, line breaks and a few `{tags}`.
//!
//! Codes that never change with the language (speaker, position on screen, end of page) stay out
//! of the text and are put back when the string is written.

use std::fmt::Write;

use crate::charset::{self, Style};
use crate::sc3::{Token, Tokens, code};

/// Colours the official texts give a meaning to.
const NAMED_COLORS: [(&str, u16); 2] = [("tip", 2), ("em", 20)];

/// A string split into the part to translate and the codes around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message<'a> {
    /// The name of who speaks.
    pub speaker: Option<Tokens<'a>>,
    /// Codes before the text.
    prefix: Tokens<'a>,
    body: Tokens<'a>,
    /// Codes after the text.
    suffix: Tokens<'a>,
    /// Codes repeated at the start of every line, such as centring.
    line: Tokens<'a>,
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
    pub fn new(tokens: Tokens<'a>, fallback: Style) -> Self {
        let mut rest = tokens;
        let mut speaker = None;
        if let Some((Token::Code(code::NAME, _), after)) = rest.first()
            && let Some((end, _)) = after.places().find(|(_, token)| matches!(token, Token::Code(code::NAME_END, _)))
        {
            speaker = Some(after.split_at(end - 1).0);
            rest = after.split_at(end).1;
        }

        let leading = rest.places().take_while(|(_, token)| is_setting(token)).last().map_or(0, |(end, _)| end);
        let (mut prefix, mut body) = rest.split_at(leading);
        // A colour that ends before the text does belongs to the text, not to the whole string.
        let mut base_color = 0;
        let (mut start, mut last_color) = (0, None);
        for (end, token) in prefix.places() {
            last_color = color(&token).map(|value| (value, start..end)).or(last_color);
            start = end;
        }
        if let Some((value, at)) = last_color {
            let last_glyph = body.places().filter(|(_, token)| matches!(token, Token::Glyph(_))).last();
            let shown = body.split_at(last_glyph.map_or(0, |(end, _)| end)).0;
            let has = |wanted| shown.iter().any(|token| color(&token) == Some(wanted));
            if value != 0 && has(0) && !has(value) && at.end == leading {
                (prefix, body) = rest.split_at(at.start);
            } else {
                base_color = value;
            }
        }

        // The text ends with its last letter, line or link.
        let (mut end, mut open, mut color_so_far) = (0, 0, 0);
        for (at, token) in body.places() {
            match token {
                Token::Glyph(_) | Token::Code(code::NEW_LINE | code::LINK | code::LINK_END, _) => {
                    (end, open) = (at, color_so_far);
                }
                _ => color_so_far = color(&token).unwrap_or(color_so_far),
            }
        }
        let (mut text, mut suffix) = body.split_at(end);
        if open != 0
            && open != base_color
            && let Some((length, token)) = suffix.places().next()
            && color(&token).is_some_and(|value| value == 0 || value == base_color)
        {
            (text, suffix) = body.split_at(end + length);
        }

        let line_start = prefix.places().filter(|(_, token)| !is_line_setting(token)).last();
        let mut line = prefix.split_at(line_start.map_or(0, |(end, _)| end)).1;
        if !line.is_empty()
            && let Some((at, _)) = body.places().find(|(_, token)| matches!(token, Token::Code(code::NEW_LINE, _)))
            && !body.split_at(at).1.bytes().starts_with(line.bytes())
        {
            line = Tokens::default();
        }
        let style = charset::style_of(glyphs(text))
            .or_else(|| charset::style_of(speaker.into_iter().flat_map(glyphs)))
            .unwrap_or(fallback);
        Self { speaker, prefix, body: text, suffix, line, base_color, style }
    }

    /// Codes before the text.
    pub fn start(&self) -> Tokens<'a> {
        self.prefix
    }

    /// Codes at the start of the other lines.
    pub fn line_start(&self) -> Tokens<'a> {
        self.line
    }

    /// Whether the text has a place of its own on the screen, instead of the dialogue box.
    pub fn is_placed(&self) -> bool {
        let places = |token| matches!(token, Token::Code(code::CENTER | code::TOP | code::LEFT, _));
        [self.prefix, self.body, self.suffix].into_iter().any(|part| part.iter().any(places))
    }

    /// Glyphs of the text, without the speaker.
    pub fn glyphs(&self) -> impl Iterator<Item = u16> {
        glyphs(self.body)
    }

    /// The text for the translator.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.body.bytes().len());
        self.push_text(&mut out);
        out
    }

    /// Adds the text for the translator to another one.
    pub fn push_text(&self, out: &mut String) {
        let mut open: Option<u16> = None;
        let mut rest = self.body;
        while let Some((token, after)) = rest.first() {
            rest = after;
            match token {
                Token::Glyph(glyph) => push_glyph(out, glyph, self.style, after),
                Token::Code(code::NEW_LINE, _) => {
                    out.push('\n');
                    if after.bytes().starts_with(self.line.bytes()) {
                        rest = after.split_at(self.line.bytes().len()).1;
                    }
                }
                Token::Code(code::COLOR, _) => {
                    if let Some(color) = open.take() {
                        push_color(out, color, true);
                    }
                    let value = color(&token).unwrap_or_default();
                    if value != 0 && value != self.base_color {
                        push_color(out, value, false);
                        open = Some(value);
                    }
                }
                Token::Code(code::LINK, _) => out.push_str("{link}"),
                Token::Code(code::LINK_END, _) => out.push_str("{/link}"),
                Token::Code(code::CENTER, _) => out.push_str("{center}"),
                Token::Code(code::TOP, arguments) => push_number(out, "top", arguments),
                Token::Code(code::LEFT, arguments) => push_number(out, "left", arguments),
                Token::Code(code::SIZE, arguments) => push_number(out, "size", arguments),
                Token::Code(code, arguments) => {
                    let _ = write!(out, "{{code {code:02x}");
                    arguments.iter().for_each(|byte| _ = write!(out, "{byte:02x}"));
                    out.push('}');
                }
            }
        }
        if let Some(color) = open {
            push_color(out, color, true);
        }
    }

    /// The complete string with a new speaker and a new text. `None` keeps the official one.
    pub fn write(&self, speaker: Option<&[u16]>, text: Option<&[Piece]>, glyph_of: impl Fn(char) -> u16) -> Vec<u8> {
        let mut out = Vec::new();
        if speaker.is_some() || self.speaker.is_some() {
            out.push(code::NAME);
            match speaker {
                Some(name) => name.iter().for_each(|&glyph| push_glyph_bytes(&mut out, glyph)),
                None => out.extend_from_slice(self.speaker.unwrap_or_default().bytes()),
            }
            out.push(code::NAME_END);
        }
        out.extend_from_slice(self.prefix.bytes());
        match text {
            None => out.extend_from_slice(self.body.bytes()),
            Some(pieces) => self.push_pieces(&mut out, pieces, glyph_of),
        }
        out.extend_from_slice(self.suffix.bytes());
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
                        out.extend_from_slice(self.line.bytes());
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

pub fn glyphs(tokens: Tokens) -> impl Iterator<Item = u16> {
    tokens.iter().filter_map(|token| if let Token::Glyph(glyph) = token { Some(glyph) } else { None })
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

fn push_glyph(out: &mut String, glyph: u16, style: Style, after: Tokens) {
    if style == Style::Fixed && glyph == WIDE_COMMA {
        out.push(',');
        let next =
            after.iter().find(|token| !matches!(token, Token::Code(code::COLOR | code::LINK | code::LINK_END, _)));
        if matches!(next, Some(Token::Glyph(next)) if charset::character(next, style) != Some(' ')) {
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

/// Reads a translated text.
pub fn parse(text: &str, style: Style) -> Result<Vec<Piece>, MarkupError> {
    Pieces::of(text, style).collect()
}

/// The pieces of a translated text, up to its first mistake.
pub struct Pieces<'t> {
    rest: &'t str,
    style: Style,
    /// The passages that did not end yet. The game has none inside of another one.
    color: Option<&'t str>,
    link: Option<&'t str>,
}

impl Iterator for Pieces<'_> {
    type Item = Result<Piece, MarkupError>;

    fn next(&mut self) -> Option<Self::Item> {
        let piece = self.read().transpose();
        if matches!(piece, Some(Err(_))) {
            *self = Self::of("", self.style);
        }
        piece
    }
}

impl<'t> Pieces<'t> {
    pub fn of(text: &'t str, style: Style) -> Self {
        Self { rest: text, style, color: None, link: None }
    }

    fn read(&mut self) -> Result<Option<Piece>, MarkupError> {
        let mut c = self.take();
        while c == Some('\r') {
            c = self.take();
        }
        let Some(c) = c else {
            let open = self.color.or(self.link);
            return open.map_or(Ok(None), |tag| Err(MarkupError::Unclosed(tag.to_owned())));
        };
        Ok(Some(match c {
            '\n' => Piece::NewLine,
            '{' if self.rest.starts_with('{') => {
                self.take();
                Piece::Char('{')
            }
            '{' => {
                let (tag, after) = self.rest.split_once('}').ok_or(MarkupError::OpenBrace)?;
                self.rest = after;
                self.tag(tag)?
            }
            ',' if self.style == Style::Fixed && !self.rest.starts_with(|next: char| next.is_ascii_digit()) => {
                self.rest = self.rest.strip_prefix(' ').unwrap_or(self.rest);
                Piece::Glyph(WIDE_COMMA)
            }
            _ => Piece::Char(c),
        }))
    }

    fn take(&mut self) -> Option<char> {
        let mut rest = self.rest.chars();
        let c = rest.next();
        self.rest = rest.as_str();
        c
    }

    fn tag(&mut self, tag: &'t str) -> Result<Piece, MarkupError> {
        let piece = parse_tag(tag.trim()).ok_or_else(|| MarkupError::UnknownTag(tag.to_owned()))?;
        let (name, _) = tag.trim().split_once(' ').unwrap_or((tag.trim(), ""));
        let open = if name.ends_with("link") { &mut self.link } else { &mut self.color };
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
        Ok(piece)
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
    let tokens = Tokens::read(&string).ok()?;
    let is_code = matches!(tokens.first(), Some((Token::Code(..), rest)) if rest.is_empty());
    (is_code && tokens.bytes() == bytes).then_some(bytes)
}

/// Whether a link starts here. The game counts them to know which one the player chose.
pub fn is_link(piece: &Piece) -> bool {
    matches!(piece, Piece::Code(bytes) if bytes[0] == code::LINK)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(data: &[u8]) -> Message<'_> {
        Message::new(Tokens::read(data).unwrap(), Style::Proportional)
    }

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
        let message = message(data);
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
        let name: Vec<u16> = "Okabe".chars().map(glyph_of(p)).collect();
        let expected = string(&[&[1], &letters("Okabe", p), &[2], &letters("“Who?”", p), &[3, 0xFF]]);
        assert_eq!(message(&data).write(Some(&name), None, |_| 0), expected);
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
