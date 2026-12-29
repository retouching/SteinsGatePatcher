//! The words of a line, with their tags.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;

use super::Mistake;
use super::line::{Color, SIZES, is_a_place, is_angle};
use crate::drawing::is_wide;
use crate::report::ProblemKind;

/// Size of the letters, unless a tag tells it.
pub const USUAL_SIZE: f64 = 54.0;

/// How some letters look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub size: f64,
    pub color: Color,
    pub is_bold: bool,
    pub is_italic: bool,
}

/// What is around the letters.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Edge {
    /// A dark one, or nothing in a box.
    #[default]
    Usual,
    None,
    Of(Color),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Words {
    /// The letters and the ends of the lines.
    pub letters: Vec<(char, Style)>,
    pub pos: Option<[f64; 2]>,
    /// The angle when the line starts, and when it ends.
    pub turn: Option<[f64; 2]>,
    /// Color of the box.
    pub back: Option<Color>,
    pub edge: Edge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Token<'t> {
    Char(char),
    Tag(Tag),
    /// What is between two braces and means nothing.
    Wrong(&'t str),
    BadColor(&'t str),
    /// `{` without `}`.
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tag {
    Pos([f64; 2]),
    Turn([f64; 2]),
    Box(Color),
    Edge(Edge),
    Start(Passage),
    End(&'static str),
}

/// What changes some letters, up to its end or to the one of the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Passage {
    Size(f64),
    Color(Color),
    Bold,
    Italic,
}

/// The names of the passages.
const PASSAGES: [&str; 4] = ["size", "color", "b", "i"];

impl Passage {
    pub fn name(self) -> &'static str {
        PASSAGES[match self {
            Self::Size(_) => 0,
            Self::Color(_) => 1,
            Self::Bold => 2,
            Self::Italic => 3,
        }]
    }
}

impl Tag {
    /// The name of a tag that is for all of the line.
    fn of_the_line(self) -> Option<&'static str> {
        match self {
            Self::Pos(_) => Some("pos"),
            Self::Turn(_) => Some("rot"),
            Self::Box(_) => Some("box"),
            Self::Edge(_) => Some("edge"),
            Self::Start(_) | Self::End(_) => None,
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Self { size: USUAL_SIZE, color: Color::WHITE, is_bold: false, is_italic: false }
    }
}

impl Style {
    /// What a tag changes for the letters after it.
    pub fn change(&mut self, tag: Tag) {
        let usual = Self::default();
        match tag {
            Tag::Start(Passage::Size(size)) => self.size = size,
            Tag::Start(Passage::Color(color)) => self.color = color,
            Tag::Start(Passage::Bold) => self.is_bold = true,
            Tag::Start(Passage::Italic) => self.is_italic = true,
            Tag::End("size") => self.size = usual.size,
            Tag::End("color") => self.color = usual.color,
            Tag::End("b") => self.is_bold = false,
            Tag::End("i") => self.is_italic = false,
            _ => {}
        }
    }
}

/// The parts of a text, and where they are in it.
pub fn tokens(text: &str) -> impl Iterator<Item = (Range<usize>, Token<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let rest = &text[at..];
        let c = rest.chars().next()?;
        let (length, token) = match rest.strip_prefix('{') {
            None => (c.len_utf8(), Token::Char(c)),
            Some(rest) if rest.starts_with('{') => (2, Token::Char('{')),
            // A tag does not go on after another one starts.
            Some(rest) => match rest.find(['{', '}']).filter(|&end| rest[end..].starts_with('}')) {
                Some(end) => (end + 2, tag(&rest[..end])),
                None => (1, Token::Open),
            },
        };
        at += length;
        Some((at - length..at, token))
    })
}

fn tag(tag: &str) -> Token<'_> {
    let mut words = tag.split_whitespace();
    let name = words.next().unwrap_or_default();
    let values: Vec<_> = words.collect();
    let number = |text: &&str| text.parse::<f64>().ok();
    let is_a_size = |size: &f64| SIZES.contains(size);
    let color = |then: fn(Color) -> Tag| match values[..] {
        [color] => Color::read(color).map_or(Token::BadColor(color), |color| Token::Tag(then(color))),
        _ => Token::Wrong(tag),
    };
    let read = match (name, &values[..]) {
        ("pos", [x, y]) => number(x).zip(number(y)).map(|(x, y)| [x, y]).filter(|&pos| is_a_place(pos)).map(Tag::Pos),
        ("rot", [first, rest @ ..]) if rest.len() < 2 => {
            let turn = number(first).zip(number(rest.first().unwrap_or(first))).map(|(first, last)| [first, last]);
            turn.filter(|turn| turn.iter().copied().all(is_angle)).map(Tag::Turn)
        }
        ("size", [size]) => number(size).filter(is_a_size).map(|size| Tag::Start(Passage::Size(size))),
        ("color", _) => return color(|color| Tag::Start(Passage::Color(color))),
        ("box", []) => Some(Tag::Box(Color::BLACK)),
        ("box", _) => return color(Tag::Box),
        ("edge", ["none"]) => Some(Tag::Edge(Edge::None)),
        ("edge", _) => return color(|color| Tag::Edge(Edge::Of(color))),
        ("b", []) => Some(Tag::Start(Passage::Bold)),
        ("i", []) => Some(Tag::Start(Passage::Italic)),
        (_, []) => {
            let end = name.strip_prefix('/').and_then(|name| PASSAGES.into_iter().find(|&known| known == name));
            end.map(Tag::End)
        }
        _ => None,
    };
    read.map_or(Token::Wrong(tag), Token::Tag)
}

impl Words {
    /// Reads a text, and says what is wrong in its tags. The words are there anyway, with the wrong tags as they are
    /// written: someone may be typing them.
    pub fn read(text: &str) -> (Self, Vec<ProblemKind>) {
        let (mut words, mut wrong) = (Self::default(), Vec::new());
        let mut style = Style::default();
        let mut open: Vec<&str> = Vec::new();
        let mut known: Vec<&str> = Vec::new();
        for (at, token) in tokens(text) {
            let tag = match token {
                Token::Char('\r') => continue,
                Token::Char(c) => {
                    words.letters.push((c, style));
                    continue;
                }
                Token::Tag(tag) => tag,
                Token::Wrong(_) | Token::BadColor(_) | Token::Open => {
                    wrong.push(match token {
                        Token::BadColor(color) => ProblemKind::Video(Mistake::BadColor(color.to_owned())),
                        Token::Wrong(tag) => ProblemKind::UnknownTag(tag.to_owned()),
                        _ => ProblemKind::OpenBrace,
                    });
                    words.letters.extend(text[at].chars().map(|c| (c, style)));
                    continue;
                }
            };
            if let Some(name) = tag.of_the_line() {
                if known.contains(&name) {
                    wrong.push(ProblemKind::Video(Mistake::TwoTags(name.to_owned())));
                    continue;
                }
                known.push(name);
            }
            match tag {
                Tag::Pos(pos) => words.pos = Some(pos),
                Tag::Turn(turn) => words.turn = Some(turn),
                Tag::Box(color) => words.back = Some(color),
                Tag::Edge(edge) => words.edge = edge,
                Tag::Start(passage) => open.push(passage.name()),
                Tag::End(name) => {
                    if !open.contains(&name) {
                        wrong.push(ProblemKind::UnopenedTag(name.to_owned()));
                    }
                    open.retain(|&other| other != name);
                }
            }
            style.change(tag);
        }
        // Accents that come after their letter are drawn with it.
        if words.letters.iter().any(|(c, _)| !c.is_ascii()) {
            words.compose();
        }
        // An end of line after the last word adds nothing.
        while words.letters.last().is_some_and(|(c, _)| *c == '\n') {
            words.letters.pop();
        }
        (words, wrong)
    }

    fn compose(&mut self) {
        let letters = std::mem::take(&mut self.letters);
        for passage in letters.chunk_by(|(_, style), (_, next)| style == next) {
            let style = passage[0].1;
            self.letters.extend(passage.iter().map(|&(c, _)| c).nfc().map(|c| (c, style)));
        }
    }

    /// Whether there is nothing to read.
    pub fn is_blank(&self) -> bool {
        self.letters.iter().all(|(c, _)| c.is_whitespace())
    }

    /// The text with another tag of the line in the place of the one that has this name, or without it.
    pub fn with_tag(text: &str, name: &str, tag: Option<String>) -> String {
        let is_it = |token: Token| matches!(token, Token::Tag(tag) if tag.of_the_line() == Some(name));
        let mut places = tokens(text).filter(|(_, token)| is_it(*token)).map(|(at, _)| at);
        let first = places.next().unwrap_or(0..0);
        let mut changed = [&text[..first.start], &tag.unwrap_or_default()].concat();
        let mut end = first.end;
        for other in places {
            changed.push_str(&text[end..other.start]);
            end = other.end;
        }
        changed + &text[end..]
    }

    /// Shares the words between two lines, the first of which has a part of them. It never cuts a word nor a tag. What
    /// is open where it cuts is closed, then opened again.
    pub fn cut(text: &str, share: f64) -> [String; 2] {
        let tokens: Vec<_> = tokens(text).collect();
        let is_a_letter = |token: &Token| matches!(token, Token::Char(c) if !c.is_whitespace());
        let letters = tokens.iter().filter(|(_, token)| is_a_letter(token)).count();
        // The places between two words, or between two characters that need no space, and the letters before them.
        let mut best: Option<(f64, usize)> = None;
        let (mut before, mut last) = (0, None);
        for (number, (_, token)) in tokens.iter().enumerate() {
            let Token::Char(c) = *token else { continue };
            let can_cut = c.is_whitespace() || is_wide(c) && last.is_some_and(is_wide);
            let distance = (before as f64 - letters as f64 * share).abs();
            if can_cut && (1..letters).contains(&before) && best.is_none_or(|(least, _)| distance < least) {
                best = Some((distance, number));
            }
            before += usize::from(!c.is_whitespace());
            last = Some(c);
        }
        let middle = best.map_or(tokens.len(), |(_, number)| number);
        let of_the_line = |tokens: &[(Range<usize>, Token)]| -> String {
            let is_one = |token: Token| matches!(token, Token::Tag(tag) if tag.of_the_line().is_some());
            tokens.iter().filter(|(_, token)| is_one(*token)).map(|(at, _)| &text[at.clone()]).collect()
        };
        let mut open: Vec<(&str, &str)> = Vec::new();
        for (at, token) in &tokens[..middle] {
            match token {
                Token::Tag(Tag::Start(passage)) => open.push((passage.name(), &text[at.clone()])),
                Token::Tag(Tag::End(name)) => open.retain(|(other, _)| other != name),
                _ => {}
            }
        }
        let end = tokens.get(middle).map_or(text.len(), |(at, _)| at.start);
        let mut first = of_the_line(&tokens[middle..]) + text[..end].trim_end();
        open.iter().rev().for_each(|(name, _)| first += &format!("{{/{name}}}"));

        // What ends right there is not opened again.
        let is_space = |token: &Token| matches!(token, Token::Char(c) if c.is_whitespace());
        let mut rest = &tokens[middle..];
        while let Some(((_, token), after)) = rest.split_first() {
            match token {
                Token::Tag(Tag::End(name)) => open.retain(|(other, _)| other != name),
                token if is_space(token) => {}
                _ => break,
            }
            rest = after;
        }
        let mut second = of_the_line(&tokens);
        second.extend(open.iter().map(|(_, tag)| *tag));
        let is_kept = |token: &Token| !matches!(token, Token::Tag(tag) if tag.of_the_line().is_some());
        second.extend(rest.iter().filter(|(_, token)| is_kept(token)).map(|(at, _)| &text[at.clone()]));
        [first, second]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(text: &str) -> Vec<ProblemKind> {
        Words::read(text).1
    }

    fn letters(text: &str) -> String {
        Words::read(text).0.letters.iter().map(|(c, _)| c).collect()
    }

    #[test]
    fn reads_the_tags() {
        let text =
            "{pos 960.25 -20}{rot -20 40}{box #000}{edge #ffffff80}a{size 40}{b}b{/size}{color #d01010}c{/b}{i}d{{";
        let (words, wrong) = Words::read(text);
        assert_eq!(wrong, []);
        assert_eq!((words.pos, words.turn), (Some([960.25, -20.0]), Some([-20.0, 40.0])));
        assert_eq!((words.back, words.edge), (Some(Color::BLACK), Edge::Of(Color([255, 255, 255, 128]))));
        let usual = Style::default();
        let red = Style { color: Color([0xd0, 0x10, 0x10, 255]), ..usual };
        let expected = [
            ('a', usual),
            ('b', Style { size: 40.0, is_bold: true, ..usual }),
            ('c', Style { is_bold: true, ..red }),
            ('d', Style { is_italic: true, ..red }),
            ('{', Style { is_italic: true, ..red }),
        ];
        assert_eq!(words.letters, expected);
        assert_eq!(Words::read("{box}{edge none}{rot 12}x").0.turn, Some([12.0, 12.0]));
        assert_eq!(letters("e\u{301}\r\nb\n\n"), "é\nb", "letters in one piece, and no line after the last one");
        assert!(Words::read("{b} \n{/b}").0.is_blank());
    }

    #[test]
    fn says_what_is_wrong_in_the_tags() {
        let unknown = |tag: &str| [ProblemKind::UnknownTag(tag.to_owned())];
        for tag in [
            "",
            "pso",
            "pos",
            "pos 1",
            "pos 1 2 3",
            "pos a b",
            "pos NaN 0",
            "pos 1e300 0",
            "size",
            "size x",
            "size 1e9",
            "size -4",
            "rot",
            "rot 1 2 3",
            "rot inf",
            "/pos",
            "/box",
            "/x",
            "b 1",
            "/b 1",
            "color",
            "color a b",
            "edge",
        ] {
            assert_eq!(wrong(&format!("a{{{tag}}}b")), unknown(tag), "{tag}");
            assert_eq!(letters(&format!("a{{{tag}}}b")), format!("a{{{tag}}}b"), "it shows as it is");
        }
        for tag in ["color red", "color #12", "box #gggggg", "edge #12345", "color #é1"] {
            let color = tag.split(' ').next_back().unwrap().to_owned();
            assert_eq!(wrong(&format!("{{{tag}}}b")), [ProblemKind::Video(Mistake::BadColor(color))]);
        }
        for text in ["a{", "{b", "{b {i}x", "{\n"] {
            assert_eq!(wrong(text), [ProblemKind::OpenBrace], "{text:?}");
        }
        assert_eq!(wrong("a{/b}"), [ProblemKind::UnopenedTag("b".into())]);
        assert_eq!(wrong("{b}{b}a{/b}{i}{/b}"), [ProblemKind::UnopenedTag("b".into())]);
        assert_eq!(wrong("{pos 1 2}{pos 3 4}"), [ProblemKind::Video(Mistake::TwoTags("pos".into()))]);
        assert_eq!(wrong("{{b} }"), []);
    }

    #[test]
    fn changes_one_tag() {
        let with = |text, tag: Option<&str>| Words::with_tag(text, "pos", tag.map(str::to_owned));
        assert_eq!(with("{b}{pos 1 2}é", Some("{pos 3 4}")), "{b}{pos 3 4}é");
        assert_eq!(with("{b}é", Some("{pos 3 4}")), "{pos 3 4}{b}é");
        assert_eq!(with("{b}{pos 1 2}é{pos 5 6}{{pos 1 2}", None), "{b}é{{pos 1 2}");
        assert_eq!(with("é", None), "é");
    }

    #[test]
    fn cuts_between_two_words() {
        let cut = |text, share| Words::cut(text, share);
        assert_eq!(cut("un deux trois quatre", 0.5), ["un deux", "trois quatre"]);
        assert_eq!(cut("un deux trois quatre", 0.01), ["un", "deux trois quatre"]);
        assert_eq!(cut("un deux trois quatre", 0.99), ["un deux trois", "quatre"]);
        assert_eq!(cut("un deux\ntrois quatre", 0.5), ["un deux", "trois quatre"]);
        assert_eq!(cut("mot", 0.5), ["mot", ""], "a word stays whole");
        assert_eq!(cut("", 0.5), ["", ""]);
        assert_eq!(cut("未来ガジェット", 0.5), ["未来ガ", "ジェット"]);
    }

    #[test]
    fn a_cut_closes_what_is_open() {
        let cut = |text| Words::cut(text, 0.5);
        assert_eq!(cut("{b}un deux{/b}"), ["{b}un{/b}", "{b}deux{/b}"]);
        assert_eq!(cut("{color #ff0000}{i}un deux"), ["{color #ff0000}{i}un{/i}{/color}", "{color #ff0000}{i}deux"]);
        assert_eq!(cut("{b}un{/b} deux"), ["{b}un{/b}", "deux"]);
        assert_eq!(cut("{b}un {/b}deux"), ["{b}un{/b}", "deux"], "nothing is opened for nothing");
        assert_eq!(cut("un {b}deux{/b}"), ["un", "{b}deux{/b}"]);
        assert_eq!(cut("{pos 1 2}{box #ffffff}un deux"), ["{pos 1 2}{box #ffffff}un", "{pos 1 2}{box #ffffff}deux"]);
        assert_eq!(cut("un deux{rot 12}"), ["{rot 12}un", "{rot 12}deux"]);
        assert_eq!(
            cut("{{un {size 30}de{color #000000}ux tr{/size}ois"),
            ["{{un {size 30}de{color #000000}ux{/color}{/size}", "{size 30}{color #000000}tr{/size}ois"]
        );
        for text in ["{b}un deux{/b}", "a {size 30}b {i}c d e", "{pos 1 2}{color #ff0000}un {b}deux{/b} trois"] {
            for share in 1..10 {
                let [first, second] = Words::cut(text, f64::from(share) / 10.0).map(|text| Words::read(&text));
                assert!(first.1.is_empty() && second.1.is_empty());
                let shown = |words: &Words| -> Vec<_> {
                    words.letters.iter().copied().filter(|(c, _)| !c.is_whitespace()).collect()
                };
                assert_eq!([shown(&first.0), shown(&second.0)].concat(), shown(&Words::read(text).0), "{text}");
                assert_eq!((first.0.pos, second.0.pos), (Words::read(text).0.pos, Words::read(text).0.pos));
            }
        }
    }
}
