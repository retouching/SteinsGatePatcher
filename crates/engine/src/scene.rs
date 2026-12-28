//! What the game shows behind each text of a scene.
//!
//! The code of a scene is not run. The instructions that change the picture are read one after the
//! other, as if no answer of the player ever skipped any.

use std::collections::BTreeMap;

use crate::sc3::{Script, operand};

/// The picture behind a text, from back to front.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shot {
    pub layers: Vec<Layer>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Layer {
    /// A picture of `bg.mpk`.
    Background { entry: usize, view: View },
    /// A drawing of `chara.mpk`.
    Character(Character),
}

/// The part of a picture that fills the screen, in units of 1.5 pixels: the screen has 1280 × 720.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Character {
    pub entry: usize,
    pub expression: u32,
    /// Where the origin of the drawing is on the screen, in units of 1.5 pixels.
    pub x: i32,
    pub y: i32,
    /// In thousandths.
    pub scale: i32,
}

pub const SCREEN: (f32, f32) = (1280.0, 720.0);

/// Pictures that the game can show at once: backgrounds, characters, and characters getting ready.
const BACKGROUNDS: usize = 8;
const CHARACTERS: usize = 4;
/// The variables that describe them start here in the memory of the game, forty for each.
const MEMORY: i32 = 0x1194;
const FIELDS: i32 = 40;
/// Place of the characters in that list.
const SHOWN: i32 = 15;
const READY: i32 = 19;
/// The flags that show the backgrounds, then the characters.
const BACKGROUND_FLAGS: i32 = 0x960;
const CHARACTER_FLAGS: i32 = 0x96A;

/// Reads a scene: the picture behind each of its texts, by number.
pub fn read(script: &Script) -> BTreeMap<usize, Shot> {
    let mut stage = Stage::default();
    let mut shots = BTreeMap::new();
    let mut code = script.code();
    while !code.is_empty() {
        let Some((instruction, length)) = Instruction::read(code) else {
            code = &code[1..];
            continue;
        };
        match instruction {
            Instruction::Say(text) => _ = shots.insert(text.into(), stage.shot()),
            other => stage.apply(other),
        }
        code = &code[length..];
    }
    shots
}

/// The instructions that matter here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Instruction {
    /// Shows a string of the scene.
    Say(u16),
    LoadBackground(usize, Value),
    /// Loads the first background from the second one.
    CopyBackground(usize, usize),
    /// Loads a character that is getting ready.
    LoadCharacter(usize, Value),
    Flag(i32, bool),
    Set(i32, Value),
    Macro(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Number(i32),
    /// The content of a variable.
    Variable(i32),
    Unknown,
}

impl Instruction {
    /// The instruction at the start of the code and its length, if it is one of those that matter.
    fn read(code: &[u8]) -> Option<(Self, usize)> {
        // Backgrounds and characters are chosen by a bit.
        let bit = |value: Value| match value {
            Value::Number(bits) if bits > 0 && bits.count_ones() == 1 => Some(bits.trailing_zeros() as usize),
            _ => None,
        };
        let pair = |start: usize| {
            let (first, length) = expression(code.get(start..)?)?;
            let (second, more) = expression(code.get(start + length..)?)?;
            Some((first, second, start + length + more))
        };
        match *code {
            [0x01, 0x0B, 0x01, 0x0C, kind, ..] => {
                let mut at = 5;
                for _ in 0..if kind == 3 { 3 } else { 1 } {
                    at += expression(code.get(at..)?)?.1;
                }
                let number = code.get(at..at + 2)?;
                Some((Self::Say(u16::from_le_bytes([number[0], number[1]])), at + 2))
            }
            [0x10, 0x01, ..] => {
                let (which, file, length) = pair(2)?;
                Some((Self::LoadBackground(bit(which).filter(|&n| n < BACKGROUNDS)?, file), length))
            }
            [0x10, 0x02, ..] => {
                let (to, from, length) = pair(2)?;
                let [to, from] = [bit(to)?, bit(from)?];
                (to.max(from) < BACKGROUNDS).then_some((Self::CopyBackground(to, from), length))
            }
            [0x10, 0x05, 0x00, ..] => {
                let (which, file, length) = pair(3)?;
                let which = bit(which)?.checked_sub(CHARACTERS).filter(|&n| n < CHARACTERS)?;
                Some((Self::LoadCharacter(which, file), length))
            }
            [0x00, on @ (0x12 | 0x13), ..] => {
                let (Value::Number(flag), length) = expression(&code[2..])? else { return None };
                let known = (BACKGROUND_FLAGS..BACKGROUND_FLAGS + BACKGROUNDS as i32).contains(&flag)
                    || (CHARACTER_FLAGS..CHARACTER_FLAGS + CHARACTERS as i32).contains(&flag);
                known.then_some((Self::Flag(flag, on == 0x12), 2 + length))
            }
            [0x00, 0x0D, 0x86, 0x00, 0x00, low, high, _, _, ..] => {
                Some((Self::Macro(u16::from_le_bytes([low, high])), 9))
            }
            [0xFE, 0x28, 0x0A, ..] => {
                let (address, length) = operand(&code[3..])?;
                let known = (MEMORY..MEMORY + (READY + CHARACTERS as i32) * FIELDS).contains(&address);
                let rest = code.get(3 + length..)?.strip_prefix(&[0x14, 0x14, 0x00])?;
                let (value, more) = expression(rest).filter(|_| known)?;
                Some((Self::Set(address, value), 3 + length + 3 + more))
            }
            _ => None,
        }
    }
}

/// The number of the text that the code shows at its start, and the length of the instruction.
pub fn text_shown(code: &[u8]) -> Option<(usize, usize)> {
    match Instruction::read(code)? {
        (Instruction::Say(text), length) => Some((text.into(), length)),
        _ => None,
    }
}

/// Reads an expression, as far as its value can be known, and its length.
fn expression(code: &[u8]) -> Option<(Value, usize)> {
    let mut at = 0;
    let (mut numbers, mut operators) = (Vec::new(), Vec::new());
    loop {
        let first = *code.get(at)?;
        // Each part is followed by its priority.
        if first == 0 {
            break;
        } else if first & 0x80 != 0 {
            let (number, length) = operand(&code[at..])?;
            numbers.push(number);
            at += length + 1;
        } else {
            operators.push(first);
            at += 2;
        }
    }
    let value = match (&numbers[..], &operators[..]) {
        (&[number], []) => Value::Number(number),
        (&[address], [0x28]) => Value::Variable(address),
        _ => Value::Unknown,
    };
    Some((value, at + 1))
}

/// Fields of a background.
mod background {
    pub const X: usize = 0;
    pub const Y: usize = 1;
    pub const LEFT: usize = 2;
    pub const TOP: usize = 3;
    pub const SCALE: usize = 4;
    pub const WIDTH: usize = 5;
    pub const HEIGHT: usize = 6;
    pub const FILE: usize = 7;
    pub const PRIORITY: usize = 8;
    pub const MODE: usize = 9;
    pub const COUNT: usize = 10;
}

/// Fields of a character.
mod character {
    pub const X: usize = 0;
    pub const Y: usize = 1;
    pub const SCALE: usize = 5;
    pub const EXPRESSION: usize = 12;
    pub const COUNT: usize = 13;
}

/// Pictures that are not files: a plain color, or nothing.
const NO_FILE: i32 = -1;

#[derive(Clone, Copy)]
struct Surface {
    fields: [i32; background::COUNT],
    is_shown: bool,
}

#[derive(Clone, Copy)]
struct Figure {
    file: i32,
    fields: [i32; character::COUNT],
}

struct Stage {
    surfaces: [Surface; BACKGROUNDS],
    shown: [Option<Figure>; CHARACTERS],
    ready: [Figure; CHARACTERS],
}

impl Default for Stage {
    fn default() -> Self {
        let empty = Surface { fields: [0; background::COUNT], is_shown: false };
        let mut stage =
            Self { surfaces: [empty; BACKGROUNDS], shown: [None; CHARACTERS], ready: [Figure::new(); CHARACTERS] };
        for number in 0..BACKGROUNDS {
            stage.surfaces[number].fields[background::FILE] = NO_FILE;
            stage.reset(number);
        }
        stage
    }
}

impl Figure {
    fn new() -> Self {
        let mut fields = [0; character::COUNT];
        fields[character::X] = SCREEN.0 as i32 / 2;
        fields[character::Y] = SCREEN.1 as i32 / 2;
        fields[character::SCALE] = 1000;
        fields[character::EXPRESSION] = 1;
        Self { file: NO_FILE, fields }
    }
}

impl Stage {
    /// Hides a background and forgets its place.
    fn reset(&mut self, number: usize) {
        let surface = &mut self.surfaces[number];
        let file = surface.fields[background::FILE];
        surface.fields = [0; background::COUNT];
        surface.fields[background::FILE] = file;
        surface.fields[background::PRIORITY] = if number == 0 { 0 } else { 14 };
        surface.is_shown = false;
    }

    /// Puts a background in the place of another.
    fn replace(&mut self, to: usize, from: usize, priority: i32) {
        self.surfaces[to].fields = self.surfaces[from].fields;
        self.surfaces[to].fields[background::PRIORITY] = priority;
        self.surfaces[to].is_shown = true;
        self.reset(from);
    }

    fn apply(&mut self, instruction: Instruction) {
        match instruction {
            Instruction::Say(_) => {}
            Instruction::LoadBackground(number, file) => {
                self.surfaces[number].fields[background::FILE] = self.value(file).unwrap_or(NO_FILE);
            }
            Instruction::CopyBackground(to, from) => {
                self.surfaces[to].fields[background::FILE] = self.surfaces[from].fields[background::FILE];
            }
            Instruction::LoadCharacter(number, file) => {
                self.ready[number].file = self.value(file).unwrap_or(NO_FILE);
            }
            Instruction::Flag(flag, is_on) if flag < CHARACTER_FLAGS => {
                self.surfaces[(flag - BACKGROUND_FLAGS) as usize].is_shown = is_on;
            }
            Instruction::Flag(flag, false) => self.shown[(flag - CHARACTER_FLAGS) as usize] = None,
            Instruction::Flag(..) => {}
            Instruction::Set(address, value) => {
                if let (Some(value), Some(field)) = (self.value(value), self.field(address)) {
                    *field = value;
                }
            }
            Instruction::Macro(number) => self.call(number),
        }
    }

    fn value(&mut self, value: Value) -> Option<i32> {
        match value {
            Value::Number(number) => Some(number),
            Value::Variable(address) => self.field(address).copied(),
            Value::Unknown => None,
        }
    }

    /// A variable of the game, if it is one of those kept here.
    fn field(&mut self, address: i32) -> Option<&mut i32> {
        let offset = address.checked_sub(MEMORY).filter(|&offset| offset >= 0)?;
        let (owner, field) = (offset / FIELDS, (offset % FIELDS) as usize);
        let fields = match owner {
            0..SHOWN => &mut self.surfaces.get_mut(owner as usize)?.fields[..],
            SHOWN..READY => &mut self.shown[(owner - SHOWN) as usize].as_mut()?.fields,
            _ => &mut self.ready.get_mut((owner - READY) as usize)?.fields,
        };
        fields.get_mut(field)
    }

    /// What the macros of `MACROSYS.SCX` do to the picture, once their effects are over.
    fn call(&mut self, number: u16) {
        let from = |first: u16| usize::from(number - first);
        match number {
            6..=13 => self.reset(from(6)),
            29 => {
                (0..BACKGROUNDS).for_each(|number| self.reset(number));
                self.shown = [None; CHARACTERS];
            }
            63..=66 => self.shown[from(63)] = None,
            67..=70 => self.ready[from(67)] = Figure::new(),
            415..=440 => {
                self.replace(0, 1, 0);
                if number >= 425 {
                    self.shown = [None; CHARACTERS];
                }
            }
            441..=449 => self.replace(1, 2, 20),
            503..=510 => self.surfaces[from(503)].is_shown = true,
            525..=532 => self.surfaces[from(525)].is_shown = false,
            606..=609 => self.shown[from(606)] = None,
            _ => {
                let (removed, brought) = character_change(number);
                for place in 0..CHARACTERS {
                    if removed & 1 << place != 0 {
                        self.shown[place] = None;
                    }
                    if brought & 1 << place != 0 {
                        self.shown[place] = Some(self.ready[place]).filter(|figure| figure.file >= 0);
                    }
                }
            }
        }
    }

    fn shot(&self) -> Shot {
        /// The first character is in front of the others, and all of them are between the backgrounds.
        const PRIORITIES: [i32; CHARACTERS] = [9, 7, 5, 3];
        let backgrounds = self.surfaces.iter().filter(|surface| surface.is_shown).filter_map(|surface| {
            let entry = usize::try_from(surface.fields[background::FILE]).ok()?;
            Some((surface.fields[background::PRIORITY], Layer::Background { entry, view: surface.view() }))
        });
        let characters = self.shown.iter().zip(PRIORITIES).filter_map(|(figure, priority)| {
            let Figure { file, fields } = (*figure)?;
            let character = Character {
                entry: usize::try_from(file).ok()?,
                expression: fields[character::EXPRESSION].try_into().unwrap_or(1),
                x: fields[character::X],
                y: fields[character::Y],
                scale: fields[character::SCALE],
            };
            Some((priority, Layer::Character(character)))
        });
        let mut layers: Vec<_> = backgrounds.chain(characters).collect();
        layers.sort_by_key(|&(priority, _)| priority);
        Shot { layers: layers.into_iter().map(|(_, layer)| layer).collect() }
    }
}

impl Surface {
    fn view(&self) -> View {
        let field = |number: usize| self.fields[number] as f32;
        let (width, height) = SCREEN;
        match self.fields[background::MODE] {
            1 if field(background::WIDTH) > 0.0 && field(background::HEIGHT) > 0.0 => View {
                left: field(background::LEFT),
                top: field(background::TOP),
                width: field(background::WIDTH),
                height: field(background::HEIGHT),
            },
            2 if field(background::SCALE) > 0.0 => {
                let zoom = field(background::SCALE) / 1000.0;
                let (width, height) = (width / zoom, height / zoom);
                View {
                    left: field(background::X) - width / 2.0,
                    top: field(background::Y) - height / 2.0,
                    width,
                    height,
                }
            }
            _ => View { left: field(background::X), top: field(background::Y), width, height },
        }
    }
}

/// Characters that a macro removes, then those it brings: one bit each.
fn character_change(number: u16) -> (u8, u8) {
    match number {
        159..=164 => (0, 0b0001),
        165..=170 => (0, 0b0010),
        171..=176 => (0, 0b0100),
        177..=181 => (0, 0b1000),
        182..=186 => (0, 0b0011),
        187..=191 => (0, 0b0101),
        192..=196 => (0, 0b1001),
        197..=201 => (0, 0b0110),
        202..=206 => (0, 0b1010),
        207..=211 => (0, 0b1100),
        212..=216 => (0, 0b0111),
        217..=221 => (0, 0b1101),
        222..=226 => (0, 0b1011),
        227..=231 => (0, 0b1110),
        232..=236 => (0, 0b1111),
        248..=253 => (0b0001, 0),
        254..=259 => (0b0010, 0),
        260..=265 => (0b0100, 0),
        266..=271 => (0b1000, 0),
        272..=277 => (0b0011, 0),
        278..=283 => (0b0101, 0),
        284..=289 => (0b1001, 0),
        290..=297 => (0b0110, 0),
        298..=301 => (0b1010, 0),
        302..=307 => (0b1100, 0),
        308..=313 => (0b0111, 0),
        314..=319 => (0b1011, 0),
        320..=325 => (0b1101, 0),
        326..=331 => (0b1110, 0),
        332..=337 => (0b1111, 0),
        _ => (0, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number between -4096 and 4095, as an expression.
    fn number(value: i32) -> Vec<u8> {
        vec![0xA0 | (value >> 8 & 0x1F) as u8, value as u8, 0, 0]
    }

    fn say(text: u8) -> Vec<u8> {
        [&[0x01, 0x0B, 0x01, 0x0C, 0][..], &number(0), &[text, 0]].concat()
    }

    fn load(background: i32, file: i32) -> Vec<u8> {
        [&[0x10, 0x01][..], &number(1 << background), &number(file)].concat()
    }

    fn load_character(place: i32, file: i32) -> Vec<u8> {
        [&[0x10, 0x05, 0x00][..], &number(16 << place), &number(file)].concat()
    }

    fn show(background: i32) -> Vec<u8> {
        [&[0x00, 0x12][..], &number(BACKGROUND_FLAGS + background)].concat()
    }

    fn call(number: u16) -> Vec<u8> {
        [&[0x00, 0x0D, 0x86, 0, 0][..], &number.to_le_bytes(), &[0, 0]].concat()
    }

    fn set(owner: i32, field: usize, value: i32) -> Vec<u8> {
        let address = MEMORY + owner * FIELDS + field as i32;
        let address = [0xC0 | (address >> 16) as u8, address as u8, (address >> 8) as u8, 0];
        [&[0xFE, 0x28, 0x0A][..], &address[..3], &[0x14, 0x14, 0x00], &number(value)].concat()
    }

    /// What is behind each text of a scene.
    fn shots(code: &[Vec<u8>]) -> Vec<Vec<Layer>> {
        let code = code.concat();
        let mut script = b"SC3\0".to_vec();
        for value in [0x10 + code.len(), 0x10 + code.len(), 0x10] {
            script.extend((value as u32).to_le_bytes());
        }
        script.extend(code);
        let shots = read(&Script::parse("SG00_01.SCX", script).unwrap());
        shots.into_values().map(|shot| shot.layers).collect()
    }

    const WHOLE: View = View { left: 0.0, top: 0.0, width: SCREEN.0, height: SCREEN.1 };

    fn background(entry: usize) -> Layer {
        Layer::Background { entry, view: WHOLE }
    }

    fn character(entry: usize) -> Character {
        Character { entry, expression: 1, x: 640, y: 360, scale: 1000 }
    }

    #[test]
    fn backgrounds_follow_the_instructions() {
        let shots = shots(&[
            load(0, 5),
            say(0),
            show(0),
            say(1),
            load(1, 7),
            // Unknown code is skipped.
            vec![0x42, 0x00, 0x99],
            say(2),
            // The second background takes the place of the first one.
            call(415),
            say(3),
            call(29),
            say(4),
        ]);
        assert_eq!(shots, [vec![], vec![background(5)], vec![background(5)], vec![background(7)], vec![]]);
    }

    #[test]
    fn a_background_shows_the_part_it_is_asked_for() {
        use self::background::{HEIGHT, LEFT, MODE, SCALE, TOP, WIDTH, X, Y};
        let settings = |fields: &[(usize, i32)]| {
            let mut code = vec![load(0, 5), show(0)];
            code.extend(fields.iter().map(|&(field, value)| set(0, field, value)));
            code.push(say(0));
            let Layer::Background { view, .. } = shots(&code)[0][0] else { panic!("no background") };
            [view.left, view.top, view.width, view.height]
        };
        assert_eq!(settings(&[(X, 100), (Y, -20)]), [100.0, -20.0, 1280.0, 720.0]);
        let part = [(MODE, 1), (LEFT, 10), (TOP, 20), (WIDTH, 640), (HEIGHT, 360)];
        assert_eq!(settings(&part), [10.0, 20.0, 640.0, 360.0]);
        assert_eq!(settings(&[(MODE, 2), (X, 640), (Y, 360), (SCALE, 2000)]), [320.0, 180.0, 640.0, 360.0]);
        // A part without a size cannot fill the screen.
        assert_eq!(settings(&[(MODE, 1), (X, 3)]), [3.0, 0.0, 1280.0, 720.0]);
    }

    #[test]
    fn characters_get_ready_before_they_are_shown() {
        let shots = shots(&[
            load(0, 5),
            show(0),
            load_character(0, 8),
            load_character(1, 12),
            set(READY, character::EXPRESSION, 3),
            say(0),
            call(159),
            say(1),
            call(165),
            set(SHOWN + 1, character::X, 200),
            say(2),
            call(248),
            say(3),
        ]);
        let first = Layer::Character(Character { expression: 3, ..character(8) });
        let second = Layer::Character(Character { x: 200, ..character(12) });
        let stage = background(5);
        // The first character is in front.
        assert_eq!(shots, [vec![stage], vec![stage, first], vec![stage, second, first], vec![stage, second]]);
    }

    #[test]
    fn code_cut_short_does_not_stop_the_reading() {
        for code in [&[0x01, 0x0B, 0x01, 0x0C][..], &[0x10, 0x01, 0xE0], &[0x00, 0x0D, 0x86], &[0xFE, 0x28, 0x0A]] {
            assert!(shots(&[code.to_vec()]).is_empty());
        }
    }
}
