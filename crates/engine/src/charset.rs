//! Characters of the game font. A string is a list of glyph numbers, and each font sheet holds
//! 64 glyphs per row in that order.

use std::collections::BTreeMap;
use std::num::NonZeroU16;
use std::sync::LazyLock;

/// Glyphs of a font sheet.
pub const GLYPHS: u16 = 64 * 46;

/// The font has two alphabets. A string uses one of them from start to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Style {
    /// Dialogues, glossary and menus.
    Proportional,
    /// Mails and message boards: every letter has the same width.
    Fixed,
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

/// Advance width of a glyph, in 1/32 of the font size.
pub fn width(glyph: u16) -> u32 {
    match glyph {
        0 => FULL_WIDTH,
        1..PROPORTIONAL => FIXED_WIDTH,
        _ => WIDTHS.get(usize::from(glyph - PROPORTIONAL)).map_or(FULL_WIDTH, |&width| width.into()),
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

/// Letters that the font only has as symbols, as wide as a Japanese character. A word needs others.
pub fn is_a_symbol(c: char) -> bool {
    matches!(c, 'Å' | 'Α'..='ω' | 'Д')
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

/// The characters of the glyphs, for each style.
static CHARACTERS: LazyLock<[Vec<Option<char>>; 2]> = LazyLock::new(|| {
    let mut fixed = Vec::new();
    let mut put = |glyph: u16, c| {
        fixed.resize(fixed.len().max(usize::from(glyph) + 1), None);
        fixed[usize::from(glyph)] = Some(c);
    };
    runs().for_each(|(glyph, c)| put(glyph, c));
    (0..ALPHANUMERICS).for_each(|n| put(PROPORTIONAL + n, alphanumeric(n as u8)));
    let mut proportional = fixed.clone();
    PROPORTIONAL_PUNCTUATION.iter().for_each(|&(c, glyph)| proportional[usize::from(glyph)] = Some(c));
    [proportional, fixed]
});

/// The glyphs of the characters, for each style.
static GLYPH_NUMBERS: LazyLock<[Table; 2]> = LazyLock::new(|| {
    /// Characters that the font does not have, and those that it has for them.
    const SAME: [(char, char); 7] =
        [('—', '―'), ('•', '・'), ('−', '－'), ('¥', '￥'), ('£', '￡'), ('¢', '￠'), ('¬', '￢')];
    let mut fixed = Table::default();
    for (glyph, c) in runs() {
        if fixed.get(c).is_none() {
            fixed.insert(c, glyph);
        }
    }
    let put_same = |table: &mut Table, c, known| {
        let glyph = table.get(known).expect("the font has it");
        table.insert(c, glyph);
    };
    SAME.into_iter().for_each(|(c, known)| put_same(&mut fixed, c, known));
    let mut proportional = fixed.clone();
    put_same(&mut proportional, '\'', '’');
    (0..ALPHANUMERICS).for_each(|n| proportional.insert(alphanumeric(n as u8), PROPORTIONAL + n));
    PROPORTIONAL_PUNCTUATION.iter().for_each(|&(c, glyph)| proportional.insert(c, glyph));
    [proportional, fixed]
});

fn runs() -> impl Iterator<Item = (u16, char)> {
    RUNS.iter().flat_map(|&(first, run)| (first..).zip(run.chars())).filter(|&(_, c)| c != NONE)
}

fn alphanumeric(n: u8) -> char {
    char::from(match n {
        0..10 => b'0' + n,
        10..36 => b'A' + n - 10,
        _ => b'a' + n - 36,
    })
}

/// The character a translator sees for a glyph.
pub fn character(glyph: u16, style: Style) -> Option<char> {
    *CHARACTERS[style as usize].get(usize::from(glyph))?
}

/// The glyph of the official font for a character.
pub fn glyph(c: char, style: Style) -> Option<u16> {
    GLYPH_NUMBERS[style as usize].get(c)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(character(glyph, Style::Fixed), Some(c), "glyph {glyph}");
        }
    }

    #[test]
    fn each_alphabet_uses_its_own_glyphs() {
        assert_eq!(glyph('A', Style::Fixed), Some(11));
        assert_eq!(glyph('A', Style::Proportional), Some(138));
        assert_eq!(glyph('.', Style::Fixed), Some(71));
        assert_eq!(glyph('.', Style::Proportional), Some(193));
        assert_eq!(glyph('-', Style::Proportional), Some(66));
        assert_eq!(glyph('\'', Style::Proportional), Some(201));
        assert_eq!(character(201, Style::Proportional), Some('’'));
        assert_eq!(glyph('é', Style::Proportional), None);
    }

    #[test]
    fn widths_follow_the_game_table() {
        let widths =
            |text: &str| -> Vec<_> { text.chars().map(|c| width(glyph(c, Style::Proportional).unwrap())).collect() };
        assert_eq!(widths("Wil."), [32, 8, 8, 20]);
        assert_eq!([width(0), width(50), width(273), width(274), width(700)], [32, 17, 17, 32, 32]);
    }
}
