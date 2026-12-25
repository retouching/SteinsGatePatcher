//! The glossary, that the game calls TIPS.

use super::*;
use crate::catalog::Word;

const GLOSSARY: &str = "system/TIPSCHIPS";
/// Words shown above the chosen one, and under it.
const AROUND: i32 = 5;
const NEWS: Look = Look::new(0.42, BLUE).right();

/// What a page says about its word.
struct Entry {
    category: Vec<Run>,
    title: Run,
    reading: Option<Run>,
    text: Run,
    count: Vec<Run>,
}

fn words(index: usize) -> Run {
    string(TIPS, index)
}

/// What surrounds the words.
pub fn groups() -> Vec<Group> {
    let entry = Entry {
        category: vec![words(8), plain("001")],
        title: words(7),
        reading: None,
        text: words(6),
        count: vec![plain("0"), words(9), plain("189")],
    };
    let mut list = glossary(entry, |_| Some(words(7)));
    let place = |number: i32| (520, line(number));
    // The marks of the new words, and of those to come.
    list.push(piece(GLOSSARY, Area(1944, 64, 2020, 90), (440, line(-2) - 13)));
    list.extend([(-1, 18), (1, 19), (3, 29)].map(|(number, index)| text([words(index)], NEWS, place(number))));
    let example = Run::Example { script: TIPS, index: 35 };
    let found = vec![
        Item::Fill([0, 0, 0, 150], WHOLE),
        text([words(1), example, words(2)], MESSAGE, (WHOLE.2 / 2, WHOLE.3 / 2)),
    ];
    let screens = vec![Layout::new(list), message(TIPS, &[0], &[], 150), Layout::new(found).over(LAB)];
    vec![Group { kind: MenuKind::Glossary, section: Section::Tips, screens }]
}

/// A page about a word.
pub fn word(list: &[Word], chosen: usize, page: usize) -> Layout {
    let word = &list[chosen];
    let entry = Entry {
        category: vec![words(word.category)],
        title: words(word.title),
        reading: word.reading.map(words),
        text: words(word.pages[page]),
        count: vec![plain((chosen + 1).to_string()), words(9), plain(list.len().to_string())],
    };
    let title = |number: i32| Some(words(list.get(chosen.checked_add_signed(number as isize)?)?.title));
    Layout::new(glossary(entry, title))
}

/// Middle of a line of the list. The chosen word is at 0.
fn line(number: i32) -> i32 {
    517 + 68 * number
}

fn glossary(entry: Entry, title: impl Fn(i32) -> Option<Run>) -> Vec<Item> {
    const WORD: Look = Look::new(0.56, WHITE);
    const CHOSEN: Look = Look::new(0.56, ORANGE);
    const CATEGORY: Look = Look::new(0.5, BLUE);
    const TITLE: Look = Look::new(0.9, WHITE);
    const READING: Look = Look::new(0.5, [190, 190, 196]);
    const TEXT: Look = Look::new(0.9, WHITE).lines(51);
    let mut show = vec![background(GLOSSARY), piece(GLOSSARY, Area(1920, 186, 2350, 220), (90, 500))];
    show.extend((-AROUND..=AROUND).filter_map(|number| {
        Some(text([title(number)?], if number == 0 { CHOSEN } else { WORD }, (112, line(number))))
    }));
    show.push(text(entry.category, CATEGORY, (600, 146)));
    show.push(text([entry.title], TITLE, (600, 214)));
    show.extend(entry.reading.map(|reading| text([reading], READING, (606, 264))));
    show.push(paragraph(entry.text, TEXT, (610, 336), 1170));
    show.push(text(entry.count, CATEGORY.right(), (1800, 146)));
    show.push(piece(CHIPS, Area(1564, 1664, 2304, 1704), (1150, 1030)));
    show
}
