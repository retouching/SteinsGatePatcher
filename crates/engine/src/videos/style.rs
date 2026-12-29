//! Changes how the words of a line look, for someone who does not write the tags.

use std::ops::Range;

use super::line::{Color, Line, hundredth};
use super::words::{Edge, Passage, Style, Tag, Token, Words, tokens};

/// Something that a part of the words can have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    Size(f64),
    Color(Color),
    Bold(bool),
    Italic(bool),
}

impl Look {
    fn name(self) -> &'static str {
        match self {
            Self::Size(_) => Passage::Size(0.0).name(),
            Self::Color(_) => Passage::Color(Color::WHITE).name(),
            Self::Bold(_) => Passage::Bold.name(),
            Self::Italic(_) => Passage::Italic.name(),
        }
    }

    /// The tag that starts it. The usual look has none.
    fn tag(self) -> Option<String> {
        let usual = Style::default();
        match self {
            Self::Size(size) => (hundredth(size) != usual.size).then(|| format!("{{size {}}}", hundredth(size))),
            Self::Color(color) => (color != usual.color).then(|| format!("{{color {color}}}")),
            Self::Bold(is_bold) => is_bold.then(|| "{b}".to_owned()),
            Self::Italic(is_italic) => is_italic.then(|| "{i}".to_owned()),
        }
    }
}

impl Line {
    /// The words as they are read, without the tags.
    pub fn words(&self) -> String {
        Words::read(&self.text).0.letters.into_iter().map(|(c, _)| c).collect()
    }

    /// How each letter of a part of the text looks. Without any letter there, all of the text is looked at.
    pub fn styles(&self, part: Range<usize>) -> Vec<Style> {
        let part = self.letters(part);
        let mut style = Style::default();
        let mut found = Vec::new();
        for (at, token) in tokens(&self.text) {
            match token {
                Token::Tag(tag) => style.change(tag),
                _ if part.contains(&at.start) => found.push(style),
                _ => {}
            }
        }
        // Someone who has not written yet sees how the words will look.
        if found.is_empty() { vec![style] } else { found }
    }

    /// Changes how a part of the text looks, or all of it when this part has no letter. Gives where this part is now.
    pub fn set_look(&mut self, part: Range<usize>, look: Look) -> Range<usize> {
        let text = std::mem::take(&mut self.text);
        let tokens: Vec<_> = tokens(&text).collect();
        self.text = text.clone();
        let part = self.letters(part);
        let is_a_tag = |number: &usize| matches!(tokens[*number].1, Token::Tag(_));
        let is_it = |tag: Tag| match tag {
            Tag::Start(passage) => passage.name() == look.name(),
            Tag::End(name) => name == look.name(),
            _ => false,
        };
        // The tags that touch this part are changed too: what they start or end is there.
        let first = tokens.iter().position(|(at, _)| at.start >= part.start).unwrap_or(tokens.len());
        let last = tokens.iter().rposition(|(at, _)| at.end <= part.end).map_or(first, |last| (last + 1).max(first));
        let start = first - (0..first).rev().take_while(is_a_tag).count();
        let end = last + (last..tokens.len()).take_while(is_a_tag).count();

        // The tag that is open somewhere.
        let open = |number: usize| {
            let mut open = None;
            for (at, token) in &tokens[..number] {
                match token {
                    Token::Tag(tag @ Tag::Start(_)) if is_it(*tag) => open = Some(text[at.clone()].to_owned()),
                    Token::Tag(tag) if is_it(*tag) => open = None,
                    _ => {}
                }
            }
            open
        };
        let (before, wanted, after) = (open(start), look.tag(), open(end));
        let change = |from: &Option<String>, to: &Option<String>| match to {
            _ if from == to => String::new(),
            Some(tag) => tag.clone(),
            None => format!("{{/{}}}", look.name()),
        };
        let kept = |range: Range<usize>| -> String {
            let is_kept = |token: Token| !matches!(token, Token::Tag(tag) if is_it(tag));
            tokens[range].iter().filter(|(_, token)| is_kept(*token)).map(|(at, _)| &text[at.clone()]).collect()
        };
        let place = |number: usize| tokens.get(number).map_or(text.len(), |(at, _)| at.start);
        let mut changed = text[..place(start)].to_owned() + &kept(start..first) + &change(&before, &wanted);
        let from = changed.len();
        changed += &kept(first..last);
        let to = changed.len();
        // What is open at the end of the text needs no end.
        if tokens[end..].iter().any(|(_, token)| !matches!(token, Token::Tag(_))) {
            changed += &change(&wanted, &after);
        }
        self.text = changed + &kept(last..end) + &text[place(end)..];
        from..to
    }

    /// From the first to the last letter of a part of the text, or of all of it.
    fn letters(&self, part: Range<usize>) -> Range<usize> {
        let find = |part: Range<usize>| {
            let mut letters = tokens(&self.text)
                .filter(|(at, token)| !matches!(token, Token::Tag(_)) && at.start >= part.start && at.end <= part.end)
                .map(|(at, _)| at);
            let first = letters.next()?;
            Some(first.start..letters.last().map_or(first.end, |last| last.end))
        };
        find(part).or_else(|| find(0..self.text.len())).unwrap_or(self.text.len()..self.text.len())
    }

    /// The color of the box around the words.
    pub fn back(&self) -> Option<Color> {
        Words::read(&self.text).0.back
    }

    /// Changes `{box}`, or takes it away.
    pub fn set_back(&mut self, color: Option<Color>) {
        self.text = Words::with_tag(&self.text, "box", color.map(|color| format!("{{box {color}}}")));
    }

    pub fn edge(&self) -> Edge {
        Words::read(&self.text).0.edge
    }

    /// Changes `{edge}`, or takes it away.
    pub fn set_edge(&mut self, edge: Edge) {
        let tag = match edge {
            Edge::Usual => None,
            Edge::None => Some("{edge none}".to_owned()),
            Edge::Of(color) => Some(format!("{{edge {color}}}")),
        };
        self.text = Words::with_tag(&self.text, "edge", tag);
    }

    /// Where the tags are in the text, and whether each one means something.
    pub fn tags(text: &str) -> Vec<(Range<usize>, bool)> {
        let is_a_letter = |token: &Token| matches!(token, Token::Char(_));
        tokens(text)
            .filter(|(at, token)| !is_a_letter(token) || at.len() == 2 && text[at.clone()].starts_with("{{"))
            .map(|(at, token)| (at, matches!(token, Token::Tag(_) | Token::Char(_))))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line {
        Line { text: text.into(), ..Line::default() }
    }

    /// The text with a look on its words that are between two `|`, or on all of it. The same place is marked after.
    fn with(text: &str, look: Look) -> String {
        let mut parts = text.split('|');
        let (before, part) = (parts.next().unwrap(), parts.next());
        let mut line = line(&text.replace('|', ""));
        let range = part.map_or(0..0, |part| before.len()..before.len() + part.len());
        let after = line.set_look(range, look);
        assert!(Words::read(&line.text).1.is_empty(), "{}", line.text);
        if part.is_some() {
            line.text.insert(after.end, '|');
            line.text.insert(after.start, '|');
        }
        line.text
    }

    #[test]
    fn a_part_of_the_words_changes() {
        let bold = |text| with(text, Look::Bold(true));
        let light = |text| with(text, Look::Bold(false));
        assert_eq!(bold("one |two| three"), "one {b}|two|{/b} three");
        assert_eq!(light("one {b}|two|{/b} three"), "one |two| three");
        assert_eq!(bold("one |two|"), "one {b}|two|", "what goes on to the end is not closed");
        assert_eq!(light("{b}one |two| three{/b}"), "{b}one {/b}|two|{b} three{/b}");
        assert_eq!(bold("{b}one{/b} |two|"), "{b}one{/b} {b}|two|");
        assert_eq!(bold("|a{b}b{/b}c| d"), "{b}|abc|{/b} d");
        assert_eq!(bold("{{|a| b"), "{{{b}|a|{/b} b");
        let red = Look::Color(Color([255, 0, 0, 255]));
        assert_eq!(
            with("{color #00ff00}one |two| three", red),
            "{color #00ff00}one {color #ff0000}|two|{color #00ff00} three"
        );
        assert_eq!(with("{i}|two|{/i} a", red), "{i}{color #ff0000}|two|{/color}{/i} a");
    }

    #[test]
    fn without_a_part_all_the_words_change() {
        assert_eq!(with("{pos 1 2}{i}one", Look::Size(72.0)), "{pos 1 2}{i}{size 72}one");
        assert_eq!(with("{size 72}one {size 30}two{/size} é", Look::Size(40.5)), "{size 40.5}one two é");
        assert_eq!(with("{size 72}one", Look::Size(54.0)), "one", "the usual size needs no tag");
        assert_eq!(with("{color #ffffff80}one", Look::Color(Color::WHITE)), "one");
        assert_eq!(with("", Look::Italic(true)), "{i}");
        assert_eq!(with("{i}", Look::Italic(false)), "");
        assert_eq!(with("{pos 1 2}", Look::Bold(true)), "{pos 1 2}{b}");
    }

    #[test]
    fn says_how_the_words_look() {
        let line = line("{pos 1 2}a{b}b{/b}{size 72}c");
        let find = |part: Range<usize>| -> Vec<_> {
            line.styles(part).into_iter().map(|style| (style.size, style.is_bold)).collect()
        };
        assert_eq!(find(0..0), [(54.0, false), (54.0, true), (72.0, false)]);
        let b = line.text.find("b{/b}").unwrap();
        assert_eq!(find(b..b + 1), [(54.0, true)]);
        assert_eq!(super::tests::line("{i}").styles(0..0).first().map(|style| style.is_italic), Some(true));
        assert_eq!(line.words(), "abc");
    }

    #[test]
    fn the_box_and_the_edge() {
        let mut line = line("{pos 1 2}a");
        line.set_back(Some(Color::BLACK));
        line.set_edge(Edge::None);
        assert_eq!(line.text, "{edge none}{box #000000}{pos 1 2}a");
        assert_eq!((line.back(), line.edge()), (Some(Color::BLACK), Edge::None));
        line.set_back(None);
        line.set_edge(Edge::Of(Color::WHITE));
        assert_eq!(line.text, "{edge #ffffff}{pos 1 2}a");
        line.set_edge(Edge::Usual);
        assert_eq!(line.text, "{pos 1 2}a");
    }

    #[test]
    fn tags_are_found_in_a_text() {
        let text = "{b}é{{{pso 1}{color #zz}{";
        let found: Vec<_> = Line::tags(text).into_iter().map(|(at, is_right)| (&text[at], is_right)).collect();
        assert_eq!(found, [("{b}", true), ("{{", true), ("{pso 1}", false), ("{color #zz}", false), ("{", false)]);
    }
}
