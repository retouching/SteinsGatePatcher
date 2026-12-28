//! Draws texts with the letters of the game, where the game shows them.
//!
//! The place of the texts in the dialogue box, and their colors, are in `Game.exe`: here they are
//! approximations.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use crate::charset::{FULL_WIDTH, Style};
use crate::drawing::{CELL, Cell, Sheet};
use crate::glyphs::Glyphs;
use crate::image::{Area, Image};
use crate::markup::{Message, Piece};
use crate::menus::Look;
use crate::retouch::Align;
use crate::sc3::{Token, Tokens, code};
use crate::screen::{HEIGHT, Layer, PIXELS, Shown, WIDTH};
use crate::texts::{BOX_LINES, BOX_WIDTH, wrap};

/// The picture that has the dialogue box: the place of the box in it, then of the two ends of the plate around a name.
pub const BOX_PICTURE: &str = "system/DATA01";
const BOX: Area = Area::sized(1150, 1206, WIDTH as i32, 330);
const PLATE: [Area; 2] = [Area::sized(1158, 1180, 288, 20), Area::sized(1450, 1180, 288, 20)];

/// Height of a line, in units of the screen.
const LINE: f32 = 38.0;
/// Left of the texts, in the box and on the whole screen.
const LEFT: f32 = (1280.0 - BOX_WIDTH as f32) / 2.0;
/// Top of the texts that choose their place.
const PAGE_TOP: f32 = 75.0;
/// Top of the box, then of the plate around a name and of the room for the name, in pixels.
const BOX_TOP: i32 = HEIGHT as i32 - (BOX.3 - BOX.1);
const PLATE_TOP: i32 = BOX_TOP - 14;
const NAME_TOP: i32 = BOX_TOP - 60;
/// Height of the capitals in the cell of a letter, in pixels.
const CAPITALS: (f32, f32) = (4.5, 42.5);
const SHADOW: i32 = 2;
/// Size of the letters above the characters whose reading is given, compared with these characters.
const READING: f32 = 0.4;

/// Something to show above a scene, or alone. Its place is in pixels of a 1920 × 1080 screen.
#[derive(Debug, Clone)]
pub struct Overlay {
    pub layers: Vec<Layer>,
    pub area: Area,
}

/// Letters to write.
#[derive(Debug, Clone)]
pub struct Text {
    letters: Vec<Placed>,
    /// The room that they take, in pixels.
    pub area: Area,
    pub font: Arc<Font>,
}

/// The letters of the game and those of a translation.
#[derive(Clone)]
pub struct Font {
    sheet: Arc<Sheet>,
    /// The letters that the font of the game lacks.
    new: HashMap<u16, Cell>,
    /// The sheet that the translation puts in the place of the one of the game.
    pub own: Option<PathBuf>,
}

impl Font {
    /// Another one each time that the sheet is read.
    pub fn number(&self) -> usize {
        self.sheet.number
    }
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Font({} new letters)", self.new.len())
    }
}

/// Puts texts where the game shows them, in its font with the letters of the translation.
pub struct Letters {
    glyphs: Glyphs,
    font: Arc<Font>,
}

/// A letter, where it goes on the screen, in units.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placed {
    glyph: u16,
    x: f32,
    y: f32,
    size: f32,
    color: [u8; 3],
}

impl Letters {
    /// `own` is the sheet of the translation, if it has one.
    pub fn new(sheet: Sheet, own: Option<PathBuf>, glyphs: Glyphs) -> Self {
        let new = glyphs.cells().collect();
        Self { glyphs, font: Arc::new(Font { sheet: Arc::new(sheet), new, own }) }
    }

    pub fn glyphs(&self) -> &Glyphs {
        &self.glyphs
    }

    pub fn sheet(&self) -> &Sheet {
        &self.font.sheet
    }

    /// Changes the letters added to the font.
    pub fn learn(&mut self, glyphs: Glyphs) {
        let new = glyphs.cells().collect();
        self.font = Arc::new(Font { new, ..Font::clone(&self.font) });
        self.glyphs = glyphs;
    }

    /// A text of a scene: in the dialogue box, or where its codes place it. `picture` is the one that has the box.
    pub fn scene(&self, message: &Message, name: Option<&[Piece]>, text: &[Piece], picture: &Shown) -> Overlay {
        let top = message.start().iter().find_map(|token| match token {
            Token::Code(code::TOP, arguments) => Some(PAGE_TOP + number(arguments)),
            _ => None,
        });
        if let Some(top) = top {
            return self.alone(self.place(message, text, top)).into();
        }
        let box_top = BOX_TOP as f32 / PIXELS;
        let margin = (BOX.height() as f32 / PIXELS - BOX_LINES as f32 * LINE) / 2.0;
        let piece = |from: Area, to| Layer::Piece { shown: picture.clone(), from, to };
        let mut layers = vec![piece(BOX, (0, BOX_TOP))];
        let mut letters = self.place(message, text, box_top + margin);
        if let Some(name) = name {
            let end =
                self.write(name, message.alphabet.style, (LEFT, box_top - 31.0), &mut Pen::default(), &mut letters);
            let (before, after) = ((LEFT * PIXELS) as i32 - 6, (end * PIXELS) as i32 + 6);
            layers.push(piece(PLATE[0], (before - PLATE[0].width() as i32, PLATE_TOP)));
            layers.push(piece(PLATE[1], (after, PLATE_TOP)));
        }
        layers.push(Layer::Text(self.alone(letters)));
        Overlay { layers, area: Area(0, NAME_TOP, WIDTH as i32, HEIGHT as i32) }
    }

    /// A text on its own, broken into lines of a given width.
    pub fn page(&self, text: &[Piece], style: Style, width: u32) -> Text {
        let mut letters = Vec::new();
        let mut state = Pen::default();
        for (number, line) in self.wrap(text, style, width).into_iter().enumerate() {
            self.write(&text[line], style, (0.0, number as f32 * LINE), &mut state, &mut letters);
        }
        self.alone(letters)
    }

    /// Number of lines of a text in some room.
    pub fn lines(&self, text: &[Piece], style: Style, room: u32) -> usize {
        self.wrap(text, style, room).len()
    }

    /// Some texts of a menu, one after the other, and where each one is. `at` is where they start, end or have
    /// their middle, then the middle of the capitals of the first line, in pixels. `room` is the width of the lines.
    pub fn label(
        &self,
        texts: &[(Vec<Piece>, Style)],
        look: &Look,
        at: (i32, i32),
        room: u32,
    ) -> (Text, Vec<Option<Area>>) {
        let size = look.size;
        let middle = (CAPITALS.0 + CAPITALS.1) / 2.0 * size;
        let mut top = (at.1 as f32 - middle) / PIXELS;
        let mut letters: Vec<Placed> = Vec::new();
        let mut pen = Pen { size, full: size, tint: Some(look.color), ..Pen::default() };
        let (mut end, mut line_start) = (0.0, 0);
        // The letters go where the look says once their line is whole.
        let align = |letters: &mut [Placed], end: f32| {
            let shift = match look.align {
                Align::Left => 0.0,
                Align::Center => -end / 2.0,
                Align::Right => -end,
            };
            letters.iter_mut().for_each(|letter| letter.x += at.0 as f32 / PIXELS + shift);
        };
        let mut ends = Vec::new();
        for (text, style) in texts {
            for (number, line) in self.wrap(text, *style, room).into_iter().enumerate() {
                if number > 0 {
                    align(&mut letters[line_start..], end);
                    (end, line_start) = (0.0, letters.len());
                    top += look.line as f32 / PIXELS;
                }
                pen.left = 0.0;
                end = self.write(&text[line], *style, (end, top), &mut pen, &mut letters);
            }
            ends.push(letters.len());
        }
        align(&mut letters[line_start..], end);
        let mut start = 0;
        let areas = ends.into_iter().map(|end| self.area(&letters[std::mem::replace(&mut start, end)..end])).collect();
        (self.alone(letters), areas)
    }

    fn wrap(&self, text: &[Piece], style: Style, width: u32) -> Vec<std::ops::Range<usize>> {
        wrap(text, width, |piece| crate::texts::width(piece, &self.glyphs, style))
    }

    /// Places the lines of a text of a scene.
    fn place(&self, message: &Message, text: &[Piece], top: f32) -> Vec<Placed> {
        let mut letters = Vec::new();
        let mut pen = Pen::default();
        for (number, line) in self.wrap(text, message.alphabet.style, BOX_WIDTH).into_iter().enumerate() {
            let line = &text[line];
            // The codes hidden from the translator come back at the start of the lines.
            let moves = |piece: Option<&Piece>| matches!(piece, Some(Piece::Code(bytes)) if matches!(bytes[0], code::LEFT | code::CENTER));
            let hidden = match number {
                0 => message.start(),
                _ if moves(line.first()) => Tokens::default(),
                _ => message.line_start(),
            };
            (pen.left, pen.is_centred) = (0.0, false);
            for token in hidden.iter() {
                if let Token::Code(code, arguments) = token {
                    pen.apply(code, arguments);
                }
            }
            if number == 0 {
                pen.base = pen.color;
            }
            let at = (LEFT, top + number as f32 * LINE);
            let start = letters.len();
            let end = self.write(line, message.alphabet.style, at, &mut pen, &mut letters);
            if pen.is_centred {
                let shift = (LEFT + BOX_WIDTH as f32 - end) / 2.0;
                letters[start..].iter_mut().for_each(|letter: &mut Placed| letter.x += shift);
            }
        }
        letters
    }

    /// Places the letters of a line, and says where it ends.
    fn write(
        &self,
        line: &[Piece],
        style: Style,
        (left, top): (f32, f32),
        pen: &mut Pen,
        out: &mut Vec<Placed>,
    ) -> f32 {
        let mut x = left + pen.left;
        let mut readings = Vec::new();
        let mut put = |glyph: u16, pen: &Pen, x: &mut f32| {
            out.push(Placed { glyph, x: *x, y: top, size: pen.size, color: pen.tone() });
            *x += self.glyphs.width(glyph) as f32 * pen.size;
        };
        for piece in line {
            match piece {
                Piece::Char(c) => put(self.glyphs.of(*c, style), pen, &mut x),
                Piece::Glyph(glyph) => put(*glyph, pen, &mut x),
                Piece::Ruby(base, reading) => {
                    let start = x;
                    base.chars().for_each(|c| put(self.glyphs.of(c, style), pen, &mut x));
                    self.write_above(reading, style, (start, x), top, pen, &mut readings);
                }
                Piece::NewLine => {}
                Piece::ColorEnd => pen.color = pen.base,
                Piece::Code(bytes) => {
                    pen.apply(bytes[0], &bytes[1..]);
                    if bytes[0] == code::LEFT {
                        x = left + pen.left;
                    }
                }
            }
        }
        out.append(&mut readings);
        x
    }

    /// Places how some characters are read, in small letters in their middle.
    fn write_above(
        &self,
        reading: &str,
        style: Style,
        (left, right): (f32, f32),
        top: f32,
        pen: &Pen,
        out: &mut Vec<Placed>,
    ) {
        let size = pen.size * READING;
        let glyphs: Vec<_> = reading.chars().map(|c| self.glyphs.of(c, style)).collect();
        let width = glyphs.iter().map(|&glyph| self.glyphs.width(glyph)).sum::<u32>() as f32 * size;
        let mut x = (left + right - width) / 2.0;
        for glyph in glyphs {
            out.push(Placed { glyph, x, y: top - FULL_WIDTH as f32 * size, size, color: pen.tone() });
            x += self.glyphs.width(glyph) as f32 * size;
        }
    }

    /// Where the capitals of some letters are, in pixels.
    fn area(&self, letters: &[Placed]) -> Option<Area> {
        let place = |letter: &Placed| {
            let (left, top) = (letter.x * PIXELS, letter.y * PIXELS);
            let right = left + self.glyphs.width(letter.glyph) as f32 * letter.size * PIXELS;
            let capitals = [CAPITALS.0, CAPITALS.1].map(|side| (top + side * letter.size).round() as i32);
            Area(left.round() as i32, capitals[0], right.round() as i32, capitals[1])
        };
        letters.iter().map(place).reduce(Area::with)
    }

    fn alone(&self, letters: Vec<Placed>) -> Text {
        let area = letters.iter().map(Placed::area).reduce(Area::with).unwrap_or(Area(0, 0, 1, 1));
        // A code can place a text far outside of the screen.
        let far = 2 * WIDTH as i32;
        let area = Area(area.0, area.1, area.2.min(area.0.saturating_add(far)), area.3.min(area.1.saturating_add(far)));
        Text { letters, area, font: self.font.clone() }
    }
}

impl From<Text> for Overlay {
    fn from(text: Text) -> Self {
        Self { area: text.area, layers: vec![Layer::Text(text)] }
    }
}

impl Placed {
    /// The pixels that it takes with its shadow.
    fn area(&self) -> Area {
        let [left, top] = [self.x, self.y].map(|place| (place * PIXELS) as i32 - SHADOW);
        let side = (CELL as f32 * self.size) as i32 + 4 * SHADOW;
        Area::sized(left, top, side, side)
    }
}

impl Text {
    /// Its glyphs that are not in memory.
    pub fn others(&self) -> Vec<u16> {
        let is_known = |glyph: u16| self.font.new.contains_key(&glyph) || self.font.sheet.has(glyph);
        let mut others: Vec<_> = self.letters.iter().map(|letter| letter.glyph).filter(|&n| !is_known(n)).collect();
        others.sort_unstable();
        others.dedup();
        others
    }

    /// Writes the letters that are at least partly on an image, whose top left corner is at a given place of the
    /// screen. `others` has the glyphs that are not in memory.
    pub fn write(&self, image: &mut Image, (left, top): (i32, i32), others: &HashMap<u16, Cell>) {
        let shown = image.area().moved(left, top);
        let letters = || self.letters.iter().filter(|letter| !letter.area().shared(shown).is_empty());
        let mut cell = Image::filled(CELL, CELL, [0; 4]);
        for shift in [SHADOW, 0] {
            // Dark letters are on a light page, where they have no shadow.
            for letter in letters().filter(|letter| shift == 0 || !is_dark(letter.color)) {
                let [r, g, b] = if shift > 0 { [0; 3] } else { letter.color };
                let mut draw = |rows: &mut dyn Iterator<Item = &[u8]>| {
                    let pixels = cell.pixels.as_chunks_mut().0.iter_mut();
                    pixels.zip(rows.flatten()).for_each(|(pixel, &alpha)| *pixel = [r, g, b, alpha]);
                };
                match self.font.new.get(&letter.glyph).or_else(|| others.get(&letter.glyph)) {
                    Some(cell) => draw(&mut cell.rows().map(<[u8; CELL]>::as_slice)),
                    None if self.font.sheet.has(letter.glyph) => draw(&mut self.font.sheet.rows(letter.glyph)),
                    None => continue,
                }
                let (x, y) = (letter.x * PIXELS - (left - shift) as f32, letter.y * PIXELS - (top - shift) as f32);
                if letter.size == 1.0 {
                    image.lay(&cell, x.round() as i32, y.round() as i32);
                } else {
                    let side = CELL as f32 * letter.size;
                    image.lay_stretched(&cell, [x, y, side, side]);
                }
            }
        }
    }
}

/// How the next letters look.
struct Pen {
    color: u16,
    /// Color that comes back after a colored passage.
    base: u16,
    size: f32,
    /// What the codes of the size are a part of.
    full: f32,
    left: f32,
    is_centred: bool,
    /// In the place of the first color.
    tint: Option<[u8; 3]>,
}

impl Default for Pen {
    fn default() -> Self {
        Self { color: 0, base: 0, size: 1.0, full: 1.0, left: 0.0, is_centred: false, tint: None }
    }
}

impl Pen {
    fn tone(&self) -> [u8; 3] {
        // Dark letters are on a light page.
        let is_on_paper = self.tint.is_some_and(is_dark);
        self.tint.filter(|_| self.color == self.base).unwrap_or_else(|| color(self.color, is_on_paper))
    }

    fn apply(&mut self, code: u8, arguments: &[u8]) {
        match code {
            code::COLOR => {
                if let Some((color, _)) = crate::sc3::operand(arguments) {
                    self.color = color as u16;
                }
            }
            code::SIZE => self.size = self.full * (number(arguments) / 1000.0).clamp(0.1, 8.0),
            code::LEFT => self.left = number(arguments),
            code::CENTER => self.is_centred = true,
            code::LINK => self.color = LINK,
            code::LINK_END => self.color = self.base,
            _ => {}
        }
    }
}

/// Argument of a code, in units.
fn number(arguments: &[u8]) -> f32 {
    arguments.iter().fold(0, |value: u32, &byte| value << 8 | u32::from(byte)) as f32
}

/// Color of the links. The game has no number for it.
const LINK: u16 = u16::MAX;

/// The color of a number, over the scenes or on the light pages of the phone.
fn color(number: u16, is_on_paper: bool) -> [u8; 3] {
    let (light, dark) = match number {
        2 => ([255, 184, 92], [160, 84, 0]),
        10 => ([170, 220, 255], [0, 88, 150]),
        12 | 14 => ([150, 226, 160], [0, 112, 48]),
        20 => ([255, 128, 112], [180, 32, 24]),
        LINK => ([120, 190, 255], [16, 72, 196]),
        _ => ([255, 255, 255], [24, 24, 28]),
    };
    if is_on_paper { dark } else { light }
}

fn is_dark(color: [u8; 3]) -> bool {
    color.iter().all(|&part| part < 200) && color.iter().map(|&part| u32::from(part)).sum::<u32>() < 384
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup;
    use crate::testing::{self, P};

    fn letters() -> Letters {
        Letters::new(Sheet::blank(), None, Glyphs::default())
    }

    /// Places a text of the game: its codes, then its letters.
    fn placed(letters: &Letters, codes: &[u8], text: &str) -> Vec<Placed> {
        let string = [codes, &testing::letters("A", P), &[code::END]].concat();
        let message = Message::new(Tokens::read(&string).unwrap(), P);
        letters.place(&message, &markup::parse(text, P).unwrap(), 100.0)
    }

    #[test]
    fn follows_the_codes_of_the_text() {
        let letters = letters();
        let plain = placed(&letters, &[], "ab\nc");
        assert_eq!(plain.iter().map(|letter| letter.y).collect::<Vec<_>>(), [100.0, 100.0, 100.0 + LINE]);
        assert_eq!((plain[0].x, plain[2].x), (LEFT, LEFT));
        assert_eq!(plain[1].x - plain[0].x, P.edition.width(plain[0].glyph) as f32);

        let moved = placed(&letters, &[code::LEFT, 0, 50, code::SIZE, 0x03, 0xE8 / 2], "a");
        assert_eq!((moved[0].x, moved[0].size), (LEFT + 50.0, 0.884));

        let centred = placed(&letters, &[code::CENTER], "abc");
        let end = centred[2].x + P.edition.width(centred[2].glyph) as f32;
        let (before, after) = (centred[0].x - LEFT, LEFT + BOX_WIDTH as f32 - end);
        assert!((before - after).abs() < 0.01 && before > 100.0);
    }

    #[test]
    fn colors_go_back_to_the_first_one() {
        let letters = letters();
        let colors = |codes: &[u8], text: &str| -> Vec<_> {
            placed(&letters, codes, text).iter().map(|letter| letter.color).collect()
        };
        let color = |number| color(number, false);
        assert_eq!(colors(&[], "a{tip}b{/tip}c"), [color(0), color(2), color(0)]);
        assert_eq!(colors(&[code::COLOR, 0x80 | 10, 0, 0], "a{tip}b{/tip}c"), [color(10), color(2), color(10)]);
    }

    #[test]
    fn an_empty_text_can_be_drawn() {
        let letters = letters();
        let empty = letters.page(&[], Style::Proportional, 900);
        assert_eq!((empty.area.width(), empty.area.height()), (1, 1));
        let page = letters.page(&markup::parse("a\nb", P).unwrap(), Style::Proportional, 900);
        assert!(page.area.height() > (LINE * PIXELS) as usize);
        assert_eq!(page.others(), []);
    }
}
