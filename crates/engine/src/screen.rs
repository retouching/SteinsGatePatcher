//! Draws what the game shows for a text of a translation, or for one of its pictures.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::captions::{self, TABLE};
use crate::drawing::FontFile;
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::image::{self, Image};
use crate::install::{modified, official};
use crate::letters::Overlay;
use crate::mpk::{Archive, u32_at};
use crate::project::{Place, Spot};
use crate::retouch::Area;
use crate::scene::{self, Character, SCREEN, Shot, View};

/// Size of the screen, in pixels: that of the pictures of the game.
pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;
/// Pixels per unit of the scripts.
pub const PIXELS: f32 = WIDTH as f32 / SCREEN.0;

/// Pictures kept in memory. Consecutive texts use the same ones.
const RECENT: usize = 6;
/// Side of the blocks that a character is made of.
const BLOCK: usize = 30;
const BACKGROUNDS: &str = "bg";
const CHARACTERS: &str = "chara";
/// The squares behind the transparent pictures: both black and white words can be read on them.
const GROUND: [[u8; 4]; 2] = [[74, 65, 59, 255], [87, 76, 69, 255]];
/// Squares along the longest side of a picture.
const SQUARES: usize = 64;
/// Behind the texts whose place on the screen is not known, and room around them.
const PAGE: [u8; 4] = [9, 7, 6, 255];
const MARGIN: usize = 24;
/// Around the words to look at.
const FRAME: [u8; 4] = [255, 160, 60, 255];
/// Part of a picture shown around some words.
const CLOSE: (i32, i32) = (1280, 720);

/// What the game shows for a text or a picture. A `Screen` draws it, on another thread if needed.
#[derive(Debug, Clone)]
pub struct Preview {
    content: Content,
    spots: Vec<Spot>,
}

#[derive(Debug, Clone)]
pub(crate) enum Content {
    /// A text over what its scene shows.
    Scene(Shot, Overlay),
    /// A text whose place on the screen is not known.
    Page(Overlay),
    Picture(Shown),
    /// A screen of the menus.
    Sheet(Sheet),
}

/// What is laid on a screen, from the back to the front.
#[derive(Debug, Clone)]
pub(crate) struct Sheet {
    pub size: (usize, usize),
    pub layers: Vec<Layer>,
}

#[derive(Debug, Clone)]
pub(crate) enum Layer {
    Scene(Shot),
    /// A part of a picture, and where its top left corner goes.
    Piece {
        shown: Shown,
        from: Area,
        to: (i32, i32),
    },
    Fill([u8; 4], Area),
    Text(Overlay),
    /// Around something to look at.
    Frame(Area),
}

impl Preview {
    pub(crate) fn new(content: Content) -> Self {
        Self::with(content, Vec::new())
    }

    pub(crate) fn with(content: Content, spots: Vec<Spot>) -> Self {
        Self { content, spots }
    }

    /// Where the texts of a menu are.
    pub fn spots(&self) -> &[Spot] {
        &self.spots
    }

    /// The same menu with a frame around a text, everywhere that it is.
    pub fn pointing_at(mut self, text: Place) -> Self {
        let areas = self.spots.iter().filter(|spot| spot.place == text).map(|spot| spot.area);
        if let Content::Sheet(sheet) = &mut self.content {
            sheet.layers.extend(areas.map(|[left, top, right, bottom]| Layer::Frame(Area(left, top, right, bottom))));
        }
        self
    }

    /// Size of a menu, in pixels.
    pub fn size(&self) -> Option<(usize, usize)> {
        if let Content::Sheet(sheet) = &self.content { Some(sheet.size) } else { None }
    }

    /// Real size of a text whose place on the screen is not known.
    pub fn page(&self) -> Option<(usize, usize)> {
        let Content::Page(text) = &self.content else { return None };
        Some((text.image.width + 2 * MARGIN, text.image.height + 2 * MARGIN))
    }
}

/// A picture, with the translated words or with the one that takes its place.
#[derive(Debug, Clone)]
pub(crate) struct Shown {
    /// Its archive and its name: `system/CONFIG`.
    pub name: String,
    /// The picture of the translation.
    pub own: Option<PathBuf>,
    pub words: BTreeMap<usize, String>,
    pub font: Option<FontFile>,
    /// The words to look at. Without them, the whole picture is shown.
    pub focus: Option<Area>,
}

/// Reads the pictures of the game and draws on them.
pub struct Screen {
    game: Game,
    archives: HashMap<&'static str, Archive>,
    /// The last pictures read, the latest at the end.
    recent: Vec<(Key, Arc<Image>)>,
}

/// What tells a picture that was read from the others.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Entry(&'static str, usize),
    /// A picture of the translation, with its date: another program can change it.
    File(PathBuf, u64),
}

impl Screen {
    pub fn new(game: &Game) -> Self {
        Self { game: game.clone(), archives: HashMap::new(), recent: Vec::new() }
    }

    /// Draws a preview as large as it can be in some room, without going beyond its real size.
    pub fn draw(&mut self, preview: &Preview, room: (usize, usize)) -> Result<Image> {
        let picture = self.whole(preview);
        // The archives do not stay open: a translation may have to take their place.
        self.archives.clear();
        Ok(picture?.shrunk(room))
    }

    fn whole(&mut self, preview: &Preview) -> Result<Image> {
        Ok(match &preview.content {
            Content::Scene(shot, text) => {
                let mut screen = self.scene(shot)?;
                screen.lay(&text.image, text.left, text.top);
                screen
            }
            Content::Page(text) => page(&text.image),
            Content::Picture(shown) => {
                let picture = self.shown(shown)?;
                let mut screen = ground(picture.width, picture.height);
                screen.lay(&picture, 0, 0);
                screen
            }
            Content::Sheet(sheet) => self.sheet(sheet)?,
        })
    }

    fn sheet(&mut self, sheet: &Sheet) -> Result<Image> {
        let mut screen = Image::filled(sheet.size.0, sheet.size.1, [0; 4]);
        for layer in &sheet.layers {
            match layer {
                Layer::Scene(shot) => screen.lay(&self.scene(shot)?, 0, 0),
                Layer::Piece { shown, from, to } => {
                    // Another version of the game may not have this picture.
                    if let Some(piece) = self.piece(shown, *from)? {
                        screen.lay(&piece, to.0, to.1);
                    }
                }
                Layer::Fill(color, area) => {
                    screen.lay(&Image::filled(area.width(), area.height(), *color), area.0, area.1);
                }
                Layer::Text(text) => screen.lay(&text.image, text.left, text.top),
                Layer::Frame(area) => outline(&mut screen, *area),
            }
        }
        Ok(screen)
    }

    /// The picture as it goes in the game, transparent where it is.
    pub fn picture(&mut self, preview: &Preview) -> Result<Image> {
        match &preview.content {
            Content::Picture(shown) => self.shown(shown),
            _ => self.draw(preview, (WIDTH, HEIGHT)),
        }
    }

    fn shown(&mut self, shown: &Shown) -> Result<Image> {
        let whole = self.official(shown)?.ok_or_else(|| Error::game_file(&shown.name, "missing"))?;
        if shown.own.is_some() {
            return Ok(whole.as_ref().clone());
        }
        let Some(focus) = shown.focus else {
            return Ok(written(shown, &whole, Area(0, 0, whole.width as i32, whole.height as i32)));
        };
        // Only what is around the words is needed.
        let (width, height) = (CLOSE.0.min(whole.width as i32), CLOSE.1.min(whole.height as i32));
        let left = ((focus.0 + focus.2 - width) / 2).clamp(0, whole.width as i32 - width);
        let top = ((focus.1 + focus.3 - height) / 2).clamp(0, whole.height as i32 - height);
        let mut part = written(shown, &whole, Area(left, top, left + width, top + height));
        outline(&mut part, focus.moved(-left, -top));
        Ok(part)
    }

    /// A part of a picture, with the translated words that are in it. Nothing if the game does not have it.
    fn piece(&mut self, shown: &Shown, part: Area) -> Result<Option<Image>> {
        let Some(whole) = self.official(shown)? else { return Ok(None) };
        let part = part.shared(Area(0, 0, whole.width as i32, whole.height as i32));
        Ok(Some(written(shown, &whole, part)))
    }

    /// The picture of the game, or the one that the translation puts in its place.
    fn official(&mut self, shown: &Shown) -> Result<Option<Arc<Image>>> {
        if let Some(path) = &shown.own {
            return self.file(path).map(Some);
        }
        let (folder, stem) = shown.name.split_once('/').unwrap_or_default();
        let Some(name) = crate::patch::PICTURES.into_iter().find(|&name| name == folder) else { return Ok(None) };
        let Some(entry) = captions::find(self.archive(name)?, stem) else { return Ok(None) };
        self.entry(name, entry).map(Some)
    }

    fn archive(&mut self, name: &'static str) -> Result<&mut Archive> {
        if !self.archives.contains_key(name) {
            self.archives.insert(name, Archive::open(&official(&self.game, name)?)?);
        }
        Ok(self.archives.get_mut(name).expect("the archive was just opened"))
    }

    fn entry(&mut self, name: &'static str, entry: usize) -> Result<Arc<Image>> {
        self.remember(Key::Entry(name, entry), |screen| {
            let archive = screen.archive(name)?;
            let data = archive.read(entry)?;
            image::decode(&data).map_err(|reason| Error::game_file(&archive.entries()[entry].name, reason))
        })
    }

    fn file(&mut self, path: &Path) -> Result<Arc<Image>> {
        let date = modified(&fs::metadata(path).at(path)?);
        self.remember(Key::File(path.to_owned(), date), |_| {
            let data = fs::read(path).at(path)?;
            image::decode_png(&data).map_err(|reason| Error::translation(&path.display().to_string(), reason))
        })
    }

    fn remember(&mut self, key: Key, read: impl FnOnce(&mut Self) -> Result<Image>) -> Result<Arc<Image>> {
        let found = if let Some(at) = self.recent.iter().position(|(known, _)| *known == key) {
            self.recent.remove(at)
        } else {
            let picture = Arc::new(read(self)?);
            if self.recent.len() == RECENT {
                self.recent.remove(0);
            }
            (key, picture)
        };
        let picture = found.1.clone();
        self.recent.push(found);
        Ok(picture)
    }

    /// The whole screen, without any text.
    pub fn scene(&mut self, shot: &Shot) -> Result<Image> {
        let mut screen = Image::filled(WIDTH, HEIGHT, [0, 0, 0, 255]);
        for layer in &shot.layers {
            match *layer {
                scene::Layer::Background { entry, view } => {
                    // The scripts also ask for plain colors, which have no file.
                    if entry < self.archive(BACKGROUNDS)?.entries().len() {
                        let picture = self.entry(BACKGROUNDS, entry)?;
                        show_part(&mut screen, &picture, view);
                    }
                }
                scene::Layer::Character(character) => {
                    if character.entry + 1 < self.archive(CHARACTERS)?.entries().len() {
                        self.draw_character(&mut screen, character)?;
                    }
                }
            }
        }
        Ok(screen)
    }

    fn draw_character(&mut self, screen: &mut Image, character: Character) -> Result<()> {
        let blocks = self.entry(CHARACTERS, character.entry)?;
        let characters = self.archive(CHARACTERS)?;
        let layout = characters.read(character.entry + 1)?;
        let name = &characters.entries()[character.entry + 1].name;
        let drawing = Drawing::assemble(&blocks, &layout, character.expression)
            .ok_or_else(|| Error::game_file(name, "parts outside of the file"))?;
        let scale = character.scale as f32 / 1000.0;
        let left = character.x as f32 * PIXELS + drawing.left as f32 * scale;
        let top = character.y as f32 * PIXELS + drawing.top as f32 * scale;
        if character.scale == 1000 {
            screen.lay(&drawing.image, left.round() as i32, top.round() as i32);
        } else if scale > 0.0 {
            let (width, height) = (drawing.image.width as f32 * scale, drawing.image.height as f32 * scale);
            screen.lay_stretched(&drawing.image, [left, top, width, height]);
        }
        Ok(())
    }
}

/// A character put together, and its place around its origin, in pixels.
struct Drawing {
    image: Image,
    left: i32,
    top: i32,
}

impl Drawing {
    /// A `.lay` file lists parts, then the blocks they are made of: a place on the screen and a
    /// place in the picture.
    fn assemble(blocks: &Image, layout: &[u8], expression: u32) -> Option<Self> {
        const BODY: u32 = 1;
        const EXPRESSION: u32 = 0x2000_0000;
        /// The mouth, closed.
        const MOUTH: u32 = 0x4000_0000;
        /// No block is that far, on the screen or in its picture.
        const FARTHEST: i32 = 10_000;

        let word = |at: usize| Some(u32_at(layout.get(at..at + 4)?, 0));
        let (parts, count) = (word(0)? as usize, word(4)? as usize);
        let first_block = 8 + 12 * parts;
        if layout.len() < first_block + 16 * count {
            return None;
        }
        let mut copies = Vec::new();
        for wanted in [BODY, EXPRESSION | expression, MOUTH | expression << 8] {
            let Some(part) = (0..parts).map(|part| 8 + 12 * part).find(|&at| word(at) == Some(wanted)) else {
                continue;
            };
            let (first, length) = (word(part + 4)? as usize, word(part + 8)? as usize);
            for block in first..first.checked_add(length).filter(|&end| end <= count)? {
                let place = |field: usize| {
                    let place = f32::from_bits(word(first_block + 16 * block + 4 * field)?) as i32;
                    (-FARTHEST..=FARTHEST).contains(&place).then_some(place)
                };
                copies.push([place(0)?, place(1)?, place(2)?, place(3)?]);
            }
        }
        let side = BLOCK as i32;
        let left = copies.iter().map(|copy| copy[0]).min()?;
        let top = copies.iter().map(|copy| copy[1]).min()?;
        let right = copies.iter().map(|copy| copy[0] + side).max()?;
        let bottom = copies.iter().map(|copy| copy[1] + side).max()?;
        // No character is larger than two screens.
        if right - left > 2 * WIDTH as i32 || bottom - top > 2 * WIDTH as i32 {
            return None;
        }
        let mut image = Image::filled((right - left) as usize, (bottom - top) as usize, [0; 4]);
        for [x, y, from_x, from_y] in copies {
            let from = (usize::try_from(from_x).ok()?, usize::try_from(from_y).ok()?);
            if from.0 + BLOCK > blocks.width || from.1 + BLOCK > blocks.height {
                return None;
            }
            for row in 0..BLOCK {
                let source = ((from.1 + row) * blocks.width + from.0) * 4;
                let target = (((y - top) as usize + row) * image.width + (x - left) as usize) * 4;
                image.pixels[target..][..BLOCK * 4].copy_from_slice(&blocks.pixels[source..][..BLOCK * 4]);
            }
        }
        Some(Self { image, left, top })
    }
}

/// A part of a picture, with its words translated. The picture of a translation has its own words.
fn written(shown: &Shown, whole: &Image, area: Area) -> Image {
    let mut part = whole.part(area.0 as usize, area.1 as usize, area.width(), area.height());
    let table = TABLE.pictures.iter().find(|picture| picture.name == shown.name);
    if let Some(table) = table.filter(|_| shown.own.is_none()) {
        table.write_part(&mut part, area, &shown.words, shown.font.as_ref());
    }
    part
}

/// Fills the screen with a part of a picture.
fn show_part(screen: &mut Image, picture: &Image, view: View) {
    let (left, top) = (view.left * PIXELS, view.top * PIXELS);
    if (view.width, view.height) == SCREEN {
        screen.lay(picture, -left.round() as i32, -top.round() as i32);
    } else {
        let (across, down) = (SCREEN.0 / view.width, SCREEN.1 / view.height);
        let size = (picture.width as f32 * across, picture.height as f32 * down);
        screen.lay_stretched(picture, [-left * across, -top * down, size.0, size.1]);
    }
}

/// A text alone.
fn page(text: &Image) -> Image {
    let mut page = Image::filled(text.width + 2 * MARGIN, text.height + 2 * MARGIN, PAGE);
    page.lay(text, MARGIN as i32, MARGIN as i32);
    page
}

/// What shows through a transparent picture.
fn ground(width: usize, height: usize) -> Image {
    let side = (width.max(height) / SQUARES).max(4);
    let rows = [0, 1].map(|first| (0..width).flat_map(|x| GROUND[(x / side + first) % 2]).collect::<Vec<u8>>());
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        pixels.extend_from_slice(&rows[y / side % 2]);
    }
    Image { width, height, pixels }
}

/// Draws a frame around an area.
fn outline(picture: &mut Image, area: Area) {
    const ROOM: i32 = 7;
    const THICK: i32 = 2;
    let Area(left, top, right, bottom) = area.grown(ROOM);
    let side = |from: i32, to: i32| (to - from).max(0) as usize;
    let across = Image::filled(side(left, right), THICK as usize, FRAME);
    let down = Image::filled(THICK as usize, side(top, bottom), FRAME);
    picture.lay(&across, left, top);
    picture.lay(&across, left, bottom - THICK);
    picture.lay(&down, left, top);
    picture.lay(&down, right - THICK, top);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, Folder};

    /// The layout of a character: its parts, then its blocks.
    fn layout(parts: &[(u32, u32, u32)], blocks: &[[f32; 4]]) -> Vec<u8> {
        let mut data = [parts.len() as u32, blocks.len() as u32].map(u32::to_le_bytes).concat();
        data.extend(parts.iter().flat_map(|&(id, first, count)| [id, first, count]).flat_map(u32::to_le_bytes));
        data.extend(blocks.iter().flatten().flat_map(|value| value.to_le_bytes()));
        data
    }

    /// Two blocks of different colors, side by side.
    fn blocks() -> Image {
        let mut blocks = Image::filled(2 * BLOCK, BLOCK, [200, 0, 0, 255]);
        blocks.lay(&Image::filled(BLOCK, BLOCK, [0, 0, 200, 255]), BLOCK as i32, 0);
        blocks
    }

    fn pixel(image: &Image, x: usize, y: usize) -> [u8; 4] {
        image.pixels.as_chunks().0[y * image.width + x]
    }

    #[test]
    fn puts_a_character_together() {
        let parts = [(1, 0, 1), (0x2000_0002, 1, 1), (0x2000_0003, 0, 2)];
        let layout = layout(&parts, &[[-30.0, -60.0, 0.0, 0.0], [0.0, -30.0, 30.0, 0.0]]);
        let drawing = Drawing::assemble(&blocks(), &layout, 2).unwrap();
        assert_eq!((drawing.left, drawing.top), (-30, -60));
        assert_eq!((drawing.image.width, drawing.image.height), (60, 60));
        assert_eq!(pixel(&drawing.image, 0, 0), [200, 0, 0, 255]);
        assert_eq!(pixel(&drawing.image, 59, 59), [0, 0, 200, 255]);
        assert_eq!(pixel(&drawing.image, 59, 0), [0; 4]);
        // Without this expression, the body is alone.
        assert_eq!(Drawing::assemble(&blocks(), &layout, 9).unwrap().image.width, 30);
    }

    #[test]
    fn a_damaged_character_is_refused() {
        let far = f32::MAX;
        for (parts, blocks_of_it) in [
            (&[(1, 0, 2)][..], &[[0.0, 0.0, 0.0, 0.0]][..]),
            (&[(1, u32::MAX, u32::MAX)], &[[0.0; 4]]),
            (&[(1, 0, 1)], &[[0.0, 0.0, 45.0, 0.0]]),
            (&[(1, 0, 1)], &[[0.0, 0.0, -1.0, 0.0]]),
            (&[(1, 0, 2)], &[[0.0; 4], [9000.0, 0.0, 0.0, 0.0]]),
            (&[(5, 0, 1)], &[[0.0; 4]]),
        ] {
            assert!(Drawing::assemble(&blocks(), &layout(parts, blocks_of_it), 1).is_none());
        }
        let cut = layout(&[(1, 0, 1)], &[[0.0; 4]]);
        assert!((0..cut.len()).all(|length| Drawing::assemble(&blocks(), &cut[..length], 1).is_none()));
        assert!(Drawing::assemble(&blocks(), &layout(&[(1, 0, 2)], &[[0.0; 4], [far, 0.0, 0.0, 0.0]]), 1).is_none());
    }

    #[test]
    fn shows_the_part_that_the_scene_asks_for() {
        // A picture larger than the screen, with a blue lower right quarter.
        let mut picture = Image::filled(2 * WIDTH, 2 * HEIGHT, [200, 0, 0, 255]);
        picture.lay(&Image::filled(WIDTH, HEIGHT, [0, 0, 200, 255]), WIDTH as i32, HEIGHT as i32);
        let shown = |left: f32, top: f32, width: f32, height: f32| {
            let mut screen = Image::filled(WIDTH, HEIGHT, [0, 0, 0, 255]);
            show_part(&mut screen, &picture, View { left, top, width, height });
            [pixel(&screen, 5, 5), pixel(&screen, WIDTH - 5, HEIGHT - 5)].map(|[red, _, blue, _]| (red, blue))
        };
        let (red, blue, black) = ((200, 0), (0, 200), (0, 0));
        assert_eq!(shown(0.0, 0.0, SCREEN.0, SCREEN.1), [red, red]);
        assert_eq!(shown(SCREEN.0, SCREEN.1, SCREEN.0, SCREEN.1), [blue, blue]);
        assert_eq!(shown(0.0, 0.0, 2.0 * SCREEN.0, 2.0 * SCREEN.1), [red, blue]);
        assert_eq!(shown(-100.0, -100.0, SCREEN.0, SCREEN.1), [black, red]);
    }

    #[test]
    fn what_a_scene_asks_for_may_not_exist() {
        let folder = Folder::temporary();
        let mut screen = Screen::new(&testing::game(&folder));
        let whole = View { left: 0.0, top: 0.0, width: SCREEN.0, height: SCREEN.1 };
        let character = Character { entry: 40, expression: 1, x: 0, y: 0, scale: 1000 };
        let background = |entry| scene::Layer::Background { entry, view: whole };
        let mut center = |layers: Vec<scene::Layer>| pixel(&screen.scene(&Shot { layers }).unwrap(), 960, 540);
        assert_eq!(center(vec![background(0), scene::Layer::Character(character)]), [70, 90, 60, 255]);
        assert_eq!(center(vec![background(4095)]), [0, 0, 0, 255]);
    }
}
