//! Characters of the game font. A string is a list of glyph numbers, and each font sheet holds
//! 64 glyphs per row in that order.
//!
//! The versions of the game have the same first glyphs, then the Chinese characters that their texts need. Those of
//! the English version are never shown: they have no character here.

use std::collections::BTreeMap;
use std::num::NonZeroU16;
use std::sync::LazyLock;

use crate::edition::Edition;

/// Glyphs on a row of a font sheet.
pub const COLUMNS: u16 = 64;

/// The font has two alphabets. A string uses one of them from start to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Style {
    /// Dialogues, glossary and menus.
    Proportional,
    /// Mails and message boards: every letter has the same width.
    Fixed,
}

/// One of the alphabets of the font of a version of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alphabet {
    pub edition: Edition,
    pub style: Style,
}

/// Marks a glyph without a character of its own.
const NONE: char = '\u{FFFD}';

/// Runs of characters in font order, with the number of their first glyph.
const RUNS: [(u16, &str); 5] = [
    (
        0,
        "\u{3000}0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz /:-;!?'.@#%~*&`()°^>+<ノ·=\"$′,[\\]_{|}",
    ),
    (127, "…"),
    (
        190,
        "、。，．：；？！゛゜‘’“”（）〔〕［］｛｝〈〉《》「」『』【】＜＞〖〗・\u{FFFD}～ー♪―ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬ⁿ",
    ),
    (269, "²\u{FFFD}\u{FFFD}\u{FFFD}–％─━＿／●"),
    (
        351,
        concat!(
            "βγζημξρστυφχψωÅ√◯´｀\u{FFFD}｜￣Д∥αδεθικλνοπヽヾゝゞ〃仝々〆〇＼＋－±×÷＝≠＜＞≦≧∞∴♂♀℃￥＄￠￡％＃＆＊＠§☆★○●◎◇◆□■△▲▽▼※〒→←↑↓〓",
            "∈∋⊆⊇⊂⊃∪∩∧∨￢⇒⇔∀∃∠⊥⌒∂∇≡≒≪≫∽∝∵∫∬‰♯♭♪†‡¶",
            "あいうえおかがきぎくぐけげこごさざしじすずせぜそぞただちぢつづてでとどなにぬねのはばぱひびぴふぶぷへべぺほぼぽまみむめもやゆよらりるれろわゐゑをん",
            "アイウエオカガキギクグケゲコゴサザシジスズセゼソゾタダチヂツヅテデトドナニヌネノハバパヒビピフブプヘベペホボポマミムメモヤユヨラリルレロヮワヰヱヲンヴ",
            "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ∮∑∟⊿",
        ),
    ),
];

/// The glyphs that only the other versions of the game show, on as many lines as they have rows in the font sheet.
const JAPANESE: &str = include_str!("charset/japanese.txt");
const SIMPLIFIED_CHINESE: &str = include_str!("charset/simplified-chinese.txt");
const TRADITIONAL_CHINESE: &str = include_str!("charset/traditional-chinese.txt");
/// The first glyph of these lines. Those before 663 are in the runs too.
const LINES: u16 = 10 * COLUMNS;

/// The comma of the mails of the English version: it stands for a comma and the space after it.
pub const WIDE_COMMA: u16 = 192;
/// The ellipsis that goes with Chinese characters. The other one is as low as a full stop. Two English texts have it:
/// it is `{glyph 227}` there, as in the translations made from them.
pub const WIDE_ELLIPSIS: u16 = 227;

/// The syllable of the Japanese words that have it.
const WIDE_NO: u16 = 589;

/// Letters and digits of the proportional alphabet start here, in the order of the fixed one.
const PROPORTIONAL: u16 = 128;
const ALPHANUMERICS: u16 = 62;

/// Glyphs the official texts use for the punctuation of proportional strings.
const PROPORTIONAL_PUNCTUATION: [(char, u16); 24] = [
    (',', 192),
    ('.', 193),
    (':', 194),
    (';', 195),
    ('?', 196),
    ('!', 197),
    ('(', 204),
    (')', 205),
    ('[', 208),
    (']', 209),
    ('{', 210),
    ('}', 211),
    ('<', 222),
    ('>', 223),
    ('%', 274),
    ('\\', 394),
    ('+', 395),
    ('−', 396),
    ('=', 400),
    ('$', 412),
    ('#', 416),
    ('&', 417),
    ('*', 418),
    ('@', 419),
];

/// Advance widths from glyph 128 on, in 1/32 of the font size. The next glyphs are all 32 wide.
const WIDTHS: [u8; 146] = [
    22, 14, 20, 20, 21, 20, 20, 20, 21, 20, 25, 21, 23, 23, 20, 18, 23, 22, 8, 17, 21, 19, 28, 22, 25, 20, 27, 21, 20,
    22, 23, 24, 32, 24, 25, 21, 18, 19, 19, 19, 20, 15, 19, 18, 8, 11, 18, 8, 30, 18, 20, 20, 19, 13, 18, 15, 18, 20,
    31, 21, 21, 17, 20, 20, 20, 20, 9, 9, 20, 9, 9, 10, 8, 8, 12, 12, 13, 13, 12, 12, 12, 13, 12, 12, 15, 15, 16, 16,
    13, 13, 14, 14, 12, 12, 26, 26, 12, 12, 16, 32, 32, 32, 32, 32, 24, 24, 20, 25, 25, 24, 27, 24, 24, 26, 25, 23, 23,
    25, 25, 25, 26, 26, 21, 22, 23, 26, 32, 32, 32, 32, 32, 32, 32, 32, 32, 32, 32, 32, 32, 14, 17, 11, 24, 25, 32, 17,
];

/// Width of a full-width character: the font size.
pub const FULL_WIDTH: u32 = 32;
/// Width of every letter of the fixed alphabet.
pub const FIXED_WIDTH: u32 = 17;

impl Edition {
    /// Glyphs of a font sheet.
    pub fn glyphs(self) -> u16 {
        COLUMNS
            * match self {
                Self::English | Self::Japanese => 46,
                Self::SimplifiedChinese | Self::TraditionalChinese => 72,
            }
    }

    /// Advance width of a glyph, in 1/32 of the font size.
    pub fn width(self, glyph: u16) -> u32 {
        match glyph {
            0 => FULL_WIDTH,
            1..PROPORTIONAL => FIXED_WIDTH,
            // The comma and the full stop are in the middle of their square.
            190..=193 if self == Self::TraditionalChinese => FULL_WIDTH,
            _ => WIDTHS.get(usize::from(glyph - PROPORTIONAL)).map_or(FULL_WIDTH, |&width| width.into()),
        }
    }

    /// The lines of its own glyphs.
    fn lines(self) -> &'static str {
        match self {
            Self::English => "",
            Self::Japanese => JAPANESE,
            Self::SimplifiedChinese => SIMPLIFIED_CHINESE,
            Self::TraditionalChinese => TRADITIONAL_CHINESE,
        }
    }

    /// Its glyphs that have a character. Some characters are there twice.
    fn known(self) -> impl Iterator<Item = (u16, char)> {
        let runs = RUNS.iter().flat_map(|&(first, run)| (first..).zip(run.chars()));
        let lines = (LINES..).step_by(COLUMNS.into()).zip(self.lines().lines());
        let lines = lines.flat_map(|(first, line)| (first..).zip(line.chars()));
        let ellipsis = (!self.is_english()).then_some((WIDE_ELLIPSIS, '…'));
        runs.chain(lines).chain(ellipsis).filter(|&(_, c)| c != NONE)
    }
}

/// The alphabet of a string, or `None` when it has no letter or digit.
pub fn style_of(mut glyphs: impl Iterator<Item = u16>) -> Option<Style> {
    glyphs.find_map(|glyph| match glyph {
        1..=62 => Some(Style::Fixed),
        128..=189 => Some(Style::Proportional),
        _ => None,
    })
}

/// Whether a glyph is a Japanese syllable or character.
pub fn is_japanese(glyph: u16) -> bool {
    matches!(glyph, 477..=624 | 663..)
}

/// Letters that a font only has as symbols, as wide as a Japanese character. A word needs others.
pub fn is_a_symbol(c: char) -> bool {
    is_a_foreign_symbol(c) || matches!(c, 'Å' | 'à' | 'æ' | 'é' | 'ë' | 'í' | 'ö')
}

/// The same, for the letters that nothing can be drawn from.
pub fn is_a_foreign_symbol(c: char) -> bool {
    matches!(c, 'Α'..='ω' | 'Д' | 'Я')
}

/// The glyphs of some characters. The characters are in pages of 256: a text only uses a few of them.
#[derive(Debug, Clone, Default)]
pub struct Table(BTreeMap<u32, [Option<NonZeroU16>; 256]>);

impl Table {
    pub fn get(&self, c: char) -> Option<u16> {
        // One more than the glyph, since zero is one of them.
        self.0.get(&(c as u32 >> 8))?[c as usize & 0xFF].map(|number| number.get() - 1)
    }

    pub fn insert(&mut self, c: char, glyph: u16) {
        self.0.entry(c as u32 >> 8).or_insert([None; 256])[c as usize & 0xFF] = NonZeroU16::new(glyph + 1);
    }
}

/// What a font has.
struct Characters {
    /// The characters of the glyphs, for each style.
    of_glyphs: [Vec<Option<char>>; 2],
    /// The glyphs of the characters, for each style.
    glyphs: [Table; 2],
}

impl Characters {
    fn new(edition: Edition) -> Self {
        Self { of_glyphs: characters(edition), glyphs: glyphs(edition) }
    }

    fn of(edition: Edition) -> &'static Self {
        static ENGLISH: LazyLock<Characters> = LazyLock::new(|| Characters::new(Edition::English));
        static JAPANESE: LazyLock<Characters> = LazyLock::new(|| Characters::new(Edition::Japanese));
        static SIMPLIFIED: LazyLock<Characters> = LazyLock::new(|| Characters::new(Edition::SimplifiedChinese));
        static TRADITIONAL: LazyLock<Characters> = LazyLock::new(|| Characters::new(Edition::TraditionalChinese));
        match edition {
            Edition::English => &ENGLISH,
            Edition::Japanese => &JAPANESE,
            Edition::SimplifiedChinese => &SIMPLIFIED,
            Edition::TraditionalChinese => &TRADITIONAL,
        }
    }
}

fn characters(edition: Edition) -> [Vec<Option<char>>; 2] {
    let mut fixed = Vec::new();
    let mut put = |glyph: u16, c| {
        fixed.resize(fixed.len().max(usize::from(glyph) + 1), None);
        fixed[usize::from(glyph)] = Some(c);
    };
    edition.known().for_each(|(glyph, c)| put(glyph, c));
    (0..ALPHANUMERICS).for_each(|n| put(PROPORTIONAL + n, alphanumeric(n as u8)));
    let mut proportional = fixed.clone();
    // The other versions have the wide punctuation of their language: it is shown as it is.
    if edition.is_english() {
        PROPORTIONAL_PUNCTUATION.iter().for_each(|&(c, glyph)| proportional[usize::from(glyph)] = Some(c));
    }
    [proportional, fixed]
}

fn glyphs(edition: Edition) -> [Table; 2] {
    /// Characters that a font may not have, and those that it has for them.
    const SAME: [(char, char); 7] =
        [('—', '―'), ('•', '・'), ('−', '－'), ('¥', '￥'), ('£', '￡'), ('¢', '￠'), ('¬', '￢')];
    let mut fixed = Table::default();
    let put_new = |table: &mut Table, c, glyph| {
        if table.get(c).is_none() {
            table.insert(c, glyph);
        }
    };
    edition.known().for_each(|(glyph, c)| put_new(&mut fixed, c, glyph));
    // The first glyph for it is as narrow as a letter: it is only right in the drawings that English texts have.
    if !edition.is_english() {
        fixed.insert('ノ', WIDE_NO);
    }
    let of = |table: &Table, known| table.get(known).expect("the font has it");
    SAME.into_iter().for_each(|(c, known)| {
        let glyph = of(&fixed, known);
        put_new(&mut fixed, c, glyph);
    });
    let mut proportional = fixed.clone();
    proportional.insert('\'', of(&fixed, '’'));
    (0..ALPHANUMERICS).for_each(|n| proportional.insert(alphanumeric(n as u8), PROPORTIONAL + n));
    // A comma in the middle of a square is no comma for a Latin alphabet.
    let is_right = |glyph| edition.width(glyph) == Edition::English.width(glyph);
    let punctuation = PROPORTIONAL_PUNCTUATION.iter().filter(|&&(_, glyph)| is_right(glyph));
    punctuation.for_each(|&(c, glyph)| proportional.insert(c, glyph));
    [proportional, fixed]
}

fn alphanumeric(n: u8) -> char {
    char::from(match n {
        0..10 => b'0' + n,
        10..36 => b'A' + n - 10,
        _ => b'a' + n - 36,
    })
}

impl Alphabet {
    /// The character a translator sees for a glyph.
    pub fn character(self, glyph: u16) -> Option<char> {
        *Characters::of(self.edition).of_glyphs[self.style as usize].get(usize::from(glyph))?
    }

    /// The glyph of the official font for a character.
    pub fn glyph(self, c: char) -> Option<u16> {
        Characters::of(self.edition).glyphs[self.style as usize].get(c)
    }

    /// Whether its commas have the space after them: those of the mails of the English version.
    pub fn has_wide_commas(self) -> bool {
        self.edition.is_english() && self.style == Style::Fixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{F, P};

    #[test]
    fn runs_stay_aligned_with_the_font() {
        let expected = [
            (0, '\u{3000}'),
            (1, '0'),
            (11, 'A'),
            (62, 'z'),
            (63, ' '),
            (99, '}'),
            (127, '…'),
            (128, '0'),
            (164, 'a'),
            (189, 'z'),
            (201, '’'),
            (223, '＞'),
            (226, '・'),
            (230, '♪'),
            (231, '―'),
            (253, 'ヶ'),
            (266, '⑬'),
            (269, '²'),
            (274, '％'),
            (279, '●'),
            (365, 'Å'),
            (410, '℃'),
            (419, '＠'),
            (476, '¶'),
            (477, 'あ'),
            (549, 'ん'),
            (550, 'ア'),
            (624, 'ヴ'),
            (625, 'Α'),
            (648, 'Ω'),
            (662, '⊿'),
        ];
        for (glyph, c) in expected {
            assert_eq!(F.character(glyph), Some(c), "glyph {glyph}");
        }
    }

    #[test]
    fn each_alphabet_uses_its_own_glyphs() {
        assert_eq!(F.glyph('A'), Some(11));
        assert_eq!(P.glyph('A'), Some(138));
        assert_eq!(F.glyph('.'), Some(71));
        assert_eq!(P.glyph('.'), Some(193));
        assert_eq!(P.glyph('-'), Some(66));
        assert_eq!(P.glyph('\''), Some(201));
        assert_eq!(P.character(201), Some('’'));
        assert_eq!(P.glyph('é'), None);
    }

    #[test]
    fn widths_follow_the_game_table() {
        let widths =
            |text: &str| -> Vec<_> { text.chars().map(|c| Edition::English.width(P.glyph(c).unwrap())).collect() };
        assert_eq!(widths("Wil."), [32, 8, 8, 20]);
        assert_eq!([0, 50, 273, 274, 700].map(|glyph| Edition::English.width(glyph)), [32, 17, 17, 32, 32]);
    }

    /// Each line of a table is a row of the font sheet: a missing character would move all the next ones.
    #[test]
    fn the_other_fonts_stay_aligned() {
        for edition in Edition::ALL {
            let (lines, alphabet) = (edition.lines(), edition.alphabet(Style::Fixed));
            assert!(lines.lines().all(|line| line.chars().count() == usize::from(COLUMNS)), "{edition:?}");
            assert!(lines.lines().count() <= usize::from((edition.glyphs() - LINES) / COLUMNS), "{edition:?}");
            // The first line has the end of the glyphs that all the versions share.
            let is_same = |glyph| alphabet.character(glyph) == F.character(glyph) || glyph == WIDE_ELLIPSIS;
            assert!((0..663).all(is_same), "{edition:?}");
            let own: Vec<_> = (663..edition.glyphs()).filter_map(|glyph| alphabet.character(glyph)).collect();
            let unique: std::collections::HashSet<_> = own.iter().collect();
            assert_eq!(own.len(), unique.len(), "{edition:?}");
        }
        let japanese = Edition::Japanese.alphabet(Style::Proportional);
        assert_eq!([WIDE_NO, WIDE_ELLIPSIS].map(|glyph| japanese.character(glyph)), [Some('ノ'), Some('…')]);
        assert_eq!((japanese.glyph('ノ'), P.character(WIDE_ELLIPSIS)), (Some(WIDE_NO), None));
        let glyph = japanese.glyph('未').unwrap();
        assert_eq!((japanese.character(glyph), P.character(glyph), P.glyph('未')), (Some('未'), None, None));
    }

    /// The other versions show their wide punctuation as it is, and take that of a Latin alphabet too.
    #[test]
    fn the_punctuation_follows_the_version() {
        let [japanese, chinese] =
            [Edition::Japanese, Edition::TraditionalChinese].map(|edition| edition.alphabet(Style::Proportional));
        assert_eq!((P.character(196), japanese.character(196)), (Some('?'), Some('？')));
        assert_eq!(['?', '？'].map(|c| japanese.glyph(c)), [Some(196); 2]);
        assert_eq!([P, japanese].map(|alphabet| alphabet.glyph(',')), [Some(192); 2]);
        assert_eq!((chinese.glyph(','), chinese.glyph('，')), (F.glyph(','), Some(192)));
        assert!(P.glyph('—') == P.glyph('―') && chinese.glyph('—') != chinese.glyph('―'));
    }
}
