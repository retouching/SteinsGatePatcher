//! Draws texts with the letters of the game, where the game shows them.
//!
//! The place of the texts in the dialogue box, and their colors, are in `Game.exe`: here they are
//! approximations.

use std::collections::HashMap;

use crate::charset::{self, Style};
use crate::drawing::{CELL, Cell, Sheet};
use crate::error::{Error, Result};
use crate::glyphs::Glyphs;
use crate::image::{Image, Texture};
use crate::markup::{Message, Piece};
use crate::menus::Look;
use crate::mpk::Archive;
use crate::retouch::{Align, Area};
use crate::sc3::{Token, code};
use crate::screen::{HEIGHT, PIXELS, WIDTH};
use crate::texts::{BOX_LINES, BOX_WIDTH, wrap};

/// Texture that holds the dialogue box.
const BOX_FILE: &str = "DATA01.DDS";
/// Place of the box in its texture, then of the two ends of the plate around a name:
/// left, top, width, height.
const BOX: [usize; 4] = [1150, 1206, 1920, 330];
const PLATE: [[usize; 4]; 2] = [[1158, 1180, 288, 20], [1450, 1180, 288, 20]];

/// Height of a line, in units of the screen.
const LINE: f32 = 38.0;
/// Left of the texts, in the box and on the whole screen.
const LEFT: f32 = (1280.0 - BOX_WIDTH as f32) / 2.0;
/// Top of the texts that choose their place.
const PAGE_TOP: f32 = 75.0;
/// Room above the box for the name, in pixels.
const NAME_ROOM: usize = 60;
/// Height of the capitals in the cell of a letter, in pixels.
const CAPITALS: (f32, f32) = (4.5, 42.5);
const SHADOW: i32 = 2;

/// Something to show above a scene, or alone. Its place is in pixels of a 1920 × 1080 screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlay {
    pub image: Image,
    pub left: i32,
    pub top: i32,
}

/// The font of the game with the letters of the translation, and the dialogue box.
pub struct Letters {
    sheet: Sheet,
    glyphs: Glyphs,
    /// The letters that the font of the game lacks.
    new: HashMap<u16, Cell>,
    empty_box: Image,
    plate: [Image; 2],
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
    pub fn new(system: &mut Archive, sheet: Sheet, glyphs: Glyphs) -> Result<Self> {
        let bad = |reason: String| Error::game_file(BOX_FILE, reason);
        let data = system.read_named(BOX_FILE)?;
        let texture = Texture::parse(&data).map_err(bad)?;
        if texture.width < 3072 || texture.height < 1540 {
            return Err(bad("unexpected size".into()));
        }
        let texture = texture.decode();
        let part = |[left, top, width, height]: [usize; 4]| texture.part(left, top, width, height);
        let mut empty_box = Image::filled(WIDTH, NAME_ROOM + BOX[3], [0; 4]);
        empty_box.lay(&part(BOX), 0, NAME_ROOM as i32);
        let mut letters =
            Self { sheet, glyphs: Glyphs::default(), new: HashMap::new(), empty_box, plate: PLATE.map(part) };
        letters.learn(glyphs);
        Ok(letters)
    }

    pub fn glyphs(&self) -> &Glyphs {
        &self.glyphs
    }

    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Changes the letters added to the font.
    pub fn learn(&mut self, glyphs: Glyphs) {
        self.new = glyphs.cells().collect();
        self.glyphs = glyphs;
    }

    /// A text of a scene: in the dialogue box, or where its codes place it.
    pub fn scene(&self, message: &Message, name: Option<&[Piece]>, text: &[Piece]) -> Overlay {
        let top = message.start().iter().find_map(|token| match token {
            Token::Code(code::TOP, arguments) => Some(PAGE_TOP + number(arguments)),
            _ => None,
        });
        if let Some(top) = top {
            return self.alone(&self.place(message, text, top));
        }
        let box_top = (HEIGHT - BOX[3]) as f32 / PIXELS;
        let margin = (BOX[3] as f32 / PIXELS - BOX_LINES as f32 * LINE) / 2.0;
        let mut image = self.empty_box.clone();
        let above = HEIGHT - image.height;
        let mut letters = self.place(message, text, box_top + margin);
        if let Some(name) = name {
            let at = (LEFT, box_top - 31.0);
            let end = self.write(name, message.style, at, &mut Pen::default(), &mut letters);
            let line = (NAME_ROOM - self.plate[0].height + 6) as i32;
            let (before, after) = ((LEFT * PIXELS) as i32 - 6, (end * PIXELS) as i32 + 6);
            image.lay(&self.plate[0], before - self.plate[0].width as i32, line);
            image.lay(&self.plate[1], after, line);
        }
        self.draw(&letters, &mut image, (0, above as i32));
        Overlay { image, left: 0, top: above as i32 }
    }

    /// A text on its own, broken into lines of a given width.
    pub fn page(&self, text: &[Piece], style: Style, width: u32) -> Overlay {
        let mut letters = Vec::new();
        let mut state = Pen::default();
        for (number, line) in self.wrap(text, style, width).into_iter().enumerate() {
            self.write(&text[line], style, (0.0, number as f32 * LINE), &mut state, &mut letters);
        }
        self.alone(&letters)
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
    ) -> (Overlay, Vec<Option<Area>>) {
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
        let areas = ends.into_iter().map(|end| area(&letters[std::mem::replace(&mut start, end)..end])).collect();
        (self.alone(&letters), areas)
    }

    fn wrap(&self, text: &[Piece], style: Style, width: u32) -> Vec<std::ops::Range<usize>> {
        wrap(text, width, |piece| crate::texts::width(piece, &self.glyphs, style))
    }

    /// Places the lines of a text of a scene.
    fn place(&self, message: &Message, text: &[Piece], top: f32) -> Vec<Placed> {
        let mut letters = Vec::new();
        let mut pen = Pen::default();
        for (number, line) in self.wrap(text, message.style, BOX_WIDTH).into_iter().enumerate() {
            let line = &text[line];
            // The codes hidden from the translator come back at the start of the lines.
            let moves = |piece: Option<&Piece>| matches!(piece, Some(Piece::Code(bytes)) if matches!(bytes[0], code::LEFT | code::CENTER));
            let hidden = match number {
                0 => message.start(),
                _ if moves(line.first()) => &[],
                _ => message.line_start(),
            };
            (pen.left, pen.is_centred) = (0.0, false);
            for token in hidden {
                if let Token::Code(code, arguments) = token {
                    pen.apply(*code, arguments);
                }
            }
            if number == 0 {
                pen.base = pen.color;
            }
            let at = (LEFT, top + number as f32 * LINE);
            let start = letters.len();
            let end = self.write(line, message.style, at, &mut pen, &mut letters);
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
        let mut put = |glyph: u16, pen: &Pen, x: &mut f32| {
            out.push(Placed { glyph, x: *x, y: top, size: pen.size, color: pen.tone() });
            *x += charset::width(glyph) as f32 * pen.size;
        };
        for piece in line {
            match piece {
                Piece::Char(c) => put(self.glyphs.of(*c, style), pen, &mut x),
                Piece::Glyph(glyph) => put(*glyph, pen, &mut x),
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
        x
    }

    /// An image just large enough for some letters.
    fn alone(&self, letters: &[Placed]) -> Overlay {
        let edge = |value: f32| (value * PIXELS) as i32;
        let left = letters.iter().map(|letter| edge(letter.x)).min().unwrap_or(0) - SHADOW;
        let top = letters.iter().map(|letter| edge(letter.y)).min().unwrap_or(0) - SHADOW;
        let side = |letter: &Placed| (CELL as f32 * letter.size) as i32 + 2 * SHADOW;
        let right = letters.iter().map(|letter| edge(letter.x) + side(letter)).max().unwrap_or(left + 1);
        let bottom = letters.iter().map(|letter| edge(letter.y) + side(letter)).max().unwrap_or(top + 1);
        // A code can place a text far outside of the screen.
        let size = |from: i32, to: i32| (to - from).clamp(1, 2 * WIDTH as i32) as usize;
        let mut image = Image::filled(size(left, right), size(top, bottom), [0; 4]);
        self.draw(letters, &mut image, (left, top));
        Overlay { image, left, top }
    }

    /// Draws letters on an image whose top left corner is at a given place of the screen.
    fn draw(&self, letters: &[Placed], image: &mut Image, (left, top): (i32, i32)) {
        for shift in [SHADOW, 0] {
            // Dark letters are on a light page, where they have no shadow.
            for letter in letters.iter().filter(|letter| shift == 0 || !is_dark(letter.color)) {
                let cell = self.new.get(&letter.glyph).cloned().unwrap_or_else(|| self.sheet.cell(letter.glyph));
                let [r, g, b] = if shift > 0 { [0; 3] } else { letter.color };
                let pixels = cell.alpha().iter().flat_map(|&alpha| [r, g, b, alpha]).collect();
                let cell = Image { width: CELL, height: CELL, pixels };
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

/// Where the capitals of some letters are, in pixels.
fn area(letters: &[Placed]) -> Option<Area> {
    let place = |letter: &Placed| {
        let (left, top) = (letter.x * PIXELS, letter.y * PIXELS);
        let right = left + charset::width(letter.glyph) as f32 * letter.size * PIXELS;
        let capitals = [CAPITALS.0, CAPITALS.1].map(|side| (top + side * letter.size).round() as i32);
        Area(left.round() as i32, capitals[0], right.round() as i32, capitals[1])
    };
    letters.iter().map(place).reduce(Area::with)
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
    use crate::sc3::tokens;
    use crate::testing::{self, Folder};

    fn letters() -> Letters {
        let folder = Folder::temporary();
        testing::game(&folder);
        let mut system = Archive::open(&folder.path.join("STEINS;GATE/USRDIR/system.mpk")).unwrap();
        let sheet = Sheet::decode("FONT.PNG", &system.read_named("FONT.PNG").unwrap()).unwrap();
        Letters::new(&mut system, sheet, Glyphs::default()).unwrap()
    }

    /// Places a text of the game: its codes, then its letters.
    fn placed(letters: &Letters, codes: &[u8], text: &str) -> Vec<Placed> {
        let string = [codes, &testing::letters("A", Style::Proportional), &[code::END]].concat();
        let tokens = tokens(&string).unwrap();
        let message = Message::parse(&tokens, Style::Proportional);
        letters.place(&message, &markup::parse(text, Style::Proportional).unwrap(), 100.0)
    }

    #[test]
    fn follows_the_codes_of_the_text() {
        let letters = letters();
        let plain = placed(&letters, &[], "ab\nc");
        assert_eq!(plain.iter().map(|letter| letter.y).collect::<Vec<_>>(), [100.0, 100.0, 100.0 + LINE]);
        assert_eq!((plain[0].x, plain[2].x), (LEFT, LEFT));
        assert_eq!(plain[1].x - plain[0].x, charset::width(plain[0].glyph) as f32);

        let moved = placed(&letters, &[code::LEFT, 0, 50, code::SIZE, 0x03, 0xE8 / 2], "a");
        assert_eq!((moved[0].x, moved[0].size), (LEFT + 50.0, 0.884));

        let centred = placed(&letters, &[code::CENTER], "abc");
        let end = centred[2].x + charset::width(centred[2].glyph) as f32;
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
        assert_eq!((empty.image.width, empty.image.height), (1, 1));
        let page = letters.page(&markup::parse("a\nb", Style::Proportional).unwrap(), Style::Proportional, 900);
        assert!(page.image.height > (LINE * PIXELS) as usize);
    }
}
