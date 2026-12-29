//! Draws what the game shows for a text of a translation, or for one of its pictures.
//!
//! Everything is drawn at the size that it is shown. The pictures of the game are read a few rows at a time, and what
//! is made of them is small enough to stay in memory for the next drawing.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;

use crate::canvas::{Canvas, Fit, Stamp};
use crate::captions;
use crate::drawing::{self, Cell, Fonts};
use crate::error::{At, Error, Result};
use crate::format::{Source, encode_with};
use crate::game::Game;
use crate::image::{Area, Image, Pixel};
use crate::install::official;
use crate::launcher::{LAUNCHER_SIZE, LAUNCHER_ZOOM, LauncherPage, LauncherPainter};
use crate::letters::{Overlay, Text};
use crate::mpk::{Archive, u32_at};
use crate::patch::{FONTS, PICTURES, SYSTEM};
use crate::project::{Place, Spot};
use crate::scene::{self, Character, SCREEN, Shot, View};
use crate::snapshot::modified;

/// Size of the screen, in pixels: that of the pictures of the game.
pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;
const WHOLE: Area = Area::sized(0, 0, WIDTH as i32, HEIGHT as i32);
/// Pixels per unit of the scripts.
pub const PIXELS: f32 = WIDTH as f32 / SCREEN.0;

/// Bytes of pictures that stay in memory, besides those of the last drawing. Consecutive texts use the same ones.
const KEPT: usize = 4 << 20;
/// Rows of a text that are drawn at once.
const BAND: i32 = 64;
/// Side of the blocks that a character is made of.
const BLOCK: usize = 30;
const BACKGROUNDS: &str = "bg";
const CHARACTERS: &str = "chara";
/// The squares behind the transparent pictures: both black and white words can be read on them.
const GROUND: [Pixel; 2] = [[118, 111, 105, 255], [128, 120, 114, 255]];
/// Squares along the longest side of a picture.
const SQUARES: usize = 64;
/// Behind the texts whose place on the screen is not known, and room around them.
const PAGE: Pixel = [9, 7, 6, 255];
const MARGIN: i32 = 24;
/// Around the words to look at.
const FRAME: Pixel = [255, 160, 60, 255];
/// Part of a picture shown around some words.
const CLOSE: (i32, i32) = (1280, 720);

/// What the game shows for a text or a picture. A `Screen` draws it, on another thread if needed.
#[derive(Debug, Clone)]
pub struct Preview {
    content: Content,
    spots: Vec<Spot>,
}

#[derive(Debug, Clone)]
enum Content {
    Picture(Shown),
    Sheet(Sheet),
}

/// What is laid on a screen, from the back to the front.
#[derive(Debug, Clone)]
struct Sheet {
    size: (usize, usize),
    /// What the screen has in its top left corner.
    corner: (i32, i32),
    layers: Vec<Layer>,
    /// The place of the text on the screen of the game is not known.
    is_page: bool,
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
    Fill(Pixel, Area),
    Text(Text),
    /// The whole window of the launcher.
    Launcher(Arc<dyn LauncherPainter>, LauncherPage),
    /// Around something to look at.
    Frame(Area),
}

impl Preview {
    /// A picture, and where its words are for those who can point at them.
    pub(crate) fn of_picture(shown: Shown, spots: Vec<Spot>) -> Self {
        Self { content: Content::Picture(shown), spots }
    }

    /// A text over what its scene shows.
    pub(crate) fn of_scene(shot: Shot, text: Overlay) -> Self {
        let layers = [Layer::Scene(shot)].into_iter().chain(text.layers).collect();
        Self::of_screen((WIDTH, HEIGHT), layers, Vec::new())
    }

    /// A text whose place on the screen is not known.
    pub(crate) fn of_page(text: Overlay) -> Self {
        let page = text.area.grown(MARGIN);
        let layers = [Layer::Fill(PAGE, page)].into_iter().chain(text.layers).collect();
        let sheet = Sheet { size: (page.width(), page.height()), corner: (page.0, page.1), layers, is_page: true };
        Self { content: Content::Sheet(sheet), spots: Vec::new() }
    }

    /// A screen, and where its texts are.
    pub(crate) fn of_screen(size: (usize, usize), layers: Vec<Layer>, spots: Vec<Spot>) -> Self {
        Self { content: Content::Sheet(Sheet { size, corner: (0, 0), layers, is_page: false }), spots }
    }

    /// The window of the launcher, and where its texts are.
    pub(crate) fn of_launcher(painter: Arc<dyn LauncherPainter>, page: LauncherPage, spots: Vec<Spot>) -> Self {
        let (width, height) = LAUNCHER_SIZE;
        let size = (width * LAUNCHER_ZOOM, height * LAUNCHER_ZOOM);
        Self::of_screen(size, vec![Layer::Launcher(painter, page)], spots)
    }

    /// Where the texts of a menu are, or the words of a picture.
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

    /// Real size of what the game shows, in pixels. That of a picture without words is only known once it is read.
    pub fn size(&self) -> Option<(usize, usize)> {
        match &self.content {
            Content::Sheet(sheet) => Some(sheet.size),
            Content::Picture(Shown { focus: Some(_), .. }) => None,
            Content::Picture(Shown { name, table, .. }) => table.numbered(name).map(|(_, picture)| picture.size),
        }
    }

    /// Whether it is a text alone, whose place on the screen is not known.
    pub fn is_page(&self) -> bool {
        matches!(&self.content, Content::Sheet(sheet) if sheet.is_page)
    }
}

/// A picture, with the translated words or with the one that takes its place.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shown {
    /// The pictures whose words are known.
    pub table: Arc<captions::Pictures>,
    /// Its archive and its name: `system/CONFIG`.
    pub name: String,
    /// The picture of the translation.
    pub own: Option<PathBuf>,
    pub words: Arc<BTreeMap<usize, String>>,
    pub fonts: Fonts,
    /// The words to look at. Without them, or if this version of the game has another picture, it is shown whole.
    pub focus: Option<Area>,
}

impl Shown {
    /// Its words. The picture of a translation has its own, and so does that of another version of the game.
    fn known(&self) -> Result<Option<&'static captions::Picture>> {
        let known = self.table.numbered(&self.name).filter(|_| self.own.is_none());
        let is_known = known.map_or(Ok(false), |(number, _)| self.table.is_known(number))?;
        Ok(known.filter(|_| is_known).map(|(_, picture)| picture))
    }

    /// The same, if some of them are translated.
    fn translated(&self) -> Result<Option<&'static captions::Picture>> {
        if self.words.is_empty() { Ok(None) } else { self.known() }
    }

    fn missing(&self) -> Error {
        Error::game_file(&self.name, "missing")
    }
}

/// Reads the pictures of the game and draws on them.
pub struct Screen {
    game: Game,
    archives: HashMap<&'static str, Archive>,
    /// What the last drawings were made of.
    known: Vec<Known>,
    /// Number of the drawing.
    number: u64,
    /// Letters that are far in a font, and the number of this one.
    rare: (usize, HashMap<u16, Cell>),
    /// What drew the last page of the launcher.
    painter: Option<Arc<dyn LauncherPainter>>,
}

struct Known {
    key: Key,
    stamp: Arc<Stamp>,
    /// The last drawing that used it.
    used: u64,
}

/// What tells a stamp from the others. `Fit` says where it goes, or the whole screen that it is a part of.
#[derive(Debug, Clone, PartialEq)]
enum Key {
    Background(usize, View, Fit),
    Character(Character, Fit),
    /// A picture of the translation has its date: another program can change it.
    Piece(String, Option<(PathBuf, u64)>, Fit),
    /// Translated words of a picture, and the number of the font of the translation.
    Words(String, Vec<(usize, String)>, Option<usize>, Fit),
}

/// Where a picture is read.
trait Input: Read + Seek {}

impl<T: Read + Seek> Input for T {}

impl Screen {
    pub fn new(game: &Game) -> Self {
        let (archives, known) = (HashMap::new(), Vec::new());
        Self { game: game.clone(), archives, known, number: 0, rare: Default::default(), painter: None }
    }

    /// Draws a preview as large as it can be in some room, without going beyond its real size.
    pub fn draw(&mut self, preview: &Preview, room: (usize, usize)) -> Result<Image> {
        self.number += 1;
        let drawing = match &preview.content {
            Content::Picture(shown) => self.picture(shown, room),
            Content::Sheet(sheet) => self.sheet(sheet, room),
        };
        // The archives do not stay open: a translation may have to take their place.
        self.archives.clear();
        self.known.sort_by_key(|known| std::cmp::Reverse(known.used));
        let mut weight = 0;
        self.known.retain(|known| {
            weight += known.stamp.weight();
            known.used == self.number || weight <= KEPT
        });
        drawing
    }

    /// Forgets what it kept for the next drawing.
    pub fn rest(&mut self) {
        (self.known, self.rare) = Default::default();
        if let Some(painter) = self.painter.take() {
            painter.rest();
        }
    }

    /// The picture as it goes in the game, in a PNG file.
    pub(crate) fn export(&mut self, shown: &Shown) -> Result<Vec<u8>> {
        let table = shown.translated()?;
        let png = self.read(shown, |source| {
            let edits = table.map(|table| (table, table.edits(source.area(), &shown.words)));
            let parts = edits.map(|(table, edits)| table.make(source, &edits, &shown.fonts)).transpose()?;
            encode_with(source, &parts.unwrap_or_default())
        });
        self.archives.clear();
        png?.ok_or_else(|| shown.missing())
    }

    fn sheet(&mut self, sheet: &Sheet, room: (usize, usize)) -> Result<Image> {
        let mut canvas = Canvas::new(sheet.size, room);
        let (left, top) = sheet.corner;
        for layer in &sheet.layers {
            match layer {
                Layer::Scene(shot) => self.scene(&mut canvas, shot)?,
                Layer::Piece { shown, from, to } => {
                    self.piece(&mut canvas, shown, *from, (to.0 - left, to.1 - top))?;
                }
                Layer::Fill(color, area) => canvas.fill(*color, area.moved(-left, -top)),
                Layer::Text(text) => self.text(&mut canvas, text, sheet.corner)?,
                Layer::Launcher(painter, page) => {
                    self.painter = Some(painter.clone());
                    // A card does not need the largest picture.
                    let is_large = room.0 > LAUNCHER_SIZE.0 && room.1 > LAUNCHER_SIZE.1;
                    let picture = painter.draw(page, if is_large { LAUNCHER_ZOOM } else { 1 });
                    let place = [0.0, 0.0, sheet.size.0 as f32, sheet.size.1 as f32];
                    let Some((mut reducer, part)) = canvas.fit(picture.area(), place).reducer() else { continue };
                    let columns = part.0 as usize..part.2 as usize;
                    (part.1..part.3).for_each(|y| reducer.push(&picture.row(y as usize)[columns.clone()]));
                    canvas.lay(&reducer.finish());
                }
                Layer::Frame(area) => frame(&mut canvas, area.moved(-left, -top)),
            }
        }
        Ok(canvas.finish())
    }

    /// A picture alone.
    fn picture(&mut self, shown: &Shown, room: (usize, usize)) -> Result<Image> {
        let whole = self.read(shown, |source| Ok(source.area()))?.ok_or_else(|| shown.missing())?;
        let focus = if shown.focus.is_some() && shown.known()?.is_some() { shown.focus } else { None };
        // Only what is around the words is needed.
        let part = focus.map_or(whole, |focus| {
            let (width, height) = (CLOSE.0.min(whole.2), CLOSE.1.min(whole.3));
            let left = ((focus.0 + focus.2 - width) / 2).clamp(0, whole.2 - width);
            let top = ((focus.1 + focus.3 - height) / 2).clamp(0, whole.3 - height);
            Area::sized(left, top, width, height)
        });
        let mut canvas = Canvas::new((part.width(), part.height()), room);
        canvas.checker(GROUND, (part.width().max(part.height()) / SQUARES).max(4));
        self.piece(&mut canvas, shown, part, (0, 0))?;
        if let Some(focus) = focus {
            frame(&mut canvas, focus.moved(-part.0, -part.1));
        }
        Ok(canvas.finish())
    }

    /// Lays a part of a picture, with the translated words that are in it. Another version of the game may not have
    /// this picture.
    fn piece(&mut self, canvas: &mut Canvas, shown: &Shown, part: Area, to: (i32, i32)) -> Result<()> {
        let fit = canvas.fit_at(part, to);
        let date = |path: &PathBuf| Ok((path.clone(), modified(&fs::metadata(path).at(path)?)));
        let own = shown.own.as_ref().map(date).transpose()?;
        let piece = self.stamp(Key::Piece(shown.name.clone(), own, fit), |screen| {
            let stamp = screen.read(shown, |source| {
                let part = part.shared(source.area());
                reduced(source, fit.of(part))
            });
            Ok(stamp?.flatten())
        })?;
        let Some(mut piece) = piece else { return Ok(()) };
        for words in self.words(shown, part, fit)? {
            Arc::make_mut(&mut piece).replace(&words);
        }
        canvas.lay(&piece);
        Ok(())
    }

    /// The translated words of a part of a picture.
    fn words(&mut self, shown: &Shown, part: Area, fit: Fit) -> Result<Vec<Arc<Stamp>>> {
        let Some(table) = shown.translated()? else { return Ok(Vec::new()) };
        let (mut stamps, mut keys, mut new) = (Vec::new(), Vec::new(), Vec::new());
        for edit in table.edits(part, &shown.words) {
            let words = edit.words.iter().map(|&(number, text)| (number, text.to_owned())).collect();
            let key = Key::Words(shown.name.clone(), words, shown.fonts.number(), fit.of(edit.area.shared(part)));
            match self.find(&key) {
                Some(stamp) => stamps.push(stamp),
                None => {
                    keys.push(key);
                    new.push(edit);
                }
            }
        }
        if new.is_empty() {
            return Ok(stamps);
        }
        // They are read together: someone who opens a menu needs them all.
        let made = self.read(shown, |source| table.make(source, &new, &shown.fonts))?;
        for (key, (area, image)) in keys.into_iter().zip(made.unwrap_or_default()) {
            let Some((mut reducer, needed)) = fit.of(area.shared(part)).reducer() else { continue };
            let columns = (needed.0 - area.0) as usize..(needed.2 - area.0) as usize;
            (needed.1..needed.3).for_each(|y| reducer.push(&image.row((y - area.1) as usize)[columns.clone()]));
            stamps.extend(self.stamp(key, |_| Ok(Some(reducer.finish())))?);
        }
        Ok(stamps)
    }

    /// Lays a text, a few rows at a time.
    fn text(&mut self, canvas: &mut Canvas, text: &Text, corner: (i32, i32)) -> Result<()> {
        let to = (text.area.0 - corner.0, text.area.1 - corner.1);
        let Some((mut reducer, part)) = canvas.fit_at(text.area, to).reducer() else { return Ok(()) };
        let others = self.others(text)?;
        let mut band = Image::filled(part.width(), BAND as usize, [0; 4]);
        for top in (part.1..part.3).step_by(BAND as usize) {
            band.pixels.fill(0);
            text.write(&mut band, (part.0, top), others);
            (0..(part.3 - top).min(BAND)).for_each(|y| reducer.push(band.row(y as usize)));
        }
        canvas.lay(&reducer.finish());
        Ok(())
    }

    /// The letters of a text that the project does not have in memory, among others.
    fn others(&mut self, text: &Text) -> Result<&HashMap<u16, Cell>> {
        let number = text.font.number();
        if self.rare.0 != number {
            self.rare = (number, HashMap::new());
        }
        let missing: Vec<_> = text.others().into_iter().filter(|glyph| !self.rare.1.contains_key(glyph)).collect();
        if !missing.is_empty() {
            let cells = if let Some(path) = &text.font.own {
                drawing::cells(FONTS[0], File::open(path).at(path)?, &missing)
            } else {
                let archive = self.archive(SYSTEM)?;
                let entry = archive.find_named(FONTS[0])?;
                drawing::cells(FONTS[0], archive.entry(entry), &missing)
            };
            self.rare.1.extend(cells?);
        }
        Ok(&self.rare.1)
    }

    /// Lays what a scene shows behind its texts.
    fn scene(&mut self, canvas: &mut Canvas, shot: &Shot) -> Result<()> {
        canvas.fill([0, 0, 0, 255], WHOLE);
        let screen = canvas.fit_at(WHOLE, (0, 0));
        for layer in &shot.layers {
            let stamp = match *layer {
                scene::Layer::Background { entry, view } => {
                    self.stamp(Key::Background(entry, view, screen), |this| this.background(canvas, entry, view))
                }
                scene::Layer::Character(character) => {
                    self.stamp(Key::Character(character, screen), |this| this.character(canvas, character))
                }
            };
            stamp?.iter().for_each(|stamp| canvas.lay(stamp));
        }
        Ok(())
    }

    fn background(&mut self, canvas: &Canvas, entry: usize, view: View) -> Result<Option<Stamp>> {
        let archive = self.archive(BACKGROUNDS)?;
        // The scripts also ask for plain colors, which have no file.
        let Some(name) = archive.entries().get(entry).map(|entry| entry.name.clone()) else { return Ok(None) };
        let source = Source::new(archive.entry(entry));
        let stamp = source.and_then(|mut source| {
            let place = place((source.width as f32, source.height as f32), view);
            let fit = canvas.fit(source.area(), place);
            reduced(&mut source, fit)
        });
        stamp.map_err(|reason| Error::game_file(&name, reason))
    }

    fn character(&mut self, canvas: &Canvas, character: Character) -> Result<Option<Stamp>> {
        let archive = self.archive(CHARACTERS)?;
        let Some(name) = archive.entries().get(character.entry + 1).map(|entry| entry.name.clone()) else {
            return Ok(None);
        };
        let layout = archive.read(character.entry + 1)?;
        let drawing = Drawing::read(&layout, character.expression);
        let stamp = drawing.ok_or_else(|| OUTSIDE.into()).and_then(|drawing| {
            let place = drawing.place(character);
            drawing.stamp(&mut Source::new(archive.entry(character.entry))?, canvas.fit(drawing.area, place))
        });
        stamp.map_err(|reason| Error::game_file(&name, reason))
    }

    /// The stamp that has a key. It is made if it is not known, unless it is outside of the drawing.
    fn stamp(&mut self, key: Key, make: impl FnOnce(&mut Self) -> Result<Option<Stamp>>) -> Result<Option<Arc<Stamp>>> {
        if let Some(stamp) = self.find(&key) {
            return Ok(Some(stamp));
        }
        let Some(stamp) = make(self)?.map(Arc::new) else { return Ok(None) };
        self.known.push(Known { key, stamp: stamp.clone(), used: self.number });
        Ok(Some(stamp))
    }

    fn find(&mut self, key: &Key) -> Option<Arc<Stamp>> {
        let known = self.known.iter_mut().find(|known| known.key == *key)?;
        known.used = self.number;
        Some(known.stamp.clone())
    }

    /// Reads the picture of the game, or the one that the translation puts in its place. Nothing if the game does not
    /// have it.
    fn read<T>(
        &mut self,
        shown: &Shown,
        read: impl FnOnce(&mut Source<Box<dyn Input + '_>>) -> Result<T, String>,
    ) -> Result<Option<T>> {
        if let Some(path) = &shown.own {
            let file: Box<dyn Input> = Box::new(File::open(path).at(path)?);
            let found = Source::new(file).and_then(|mut source| read(&mut source));
            return found.map(Some).map_err(|reason| Error::translation(&path.display().to_string(), reason));
        }
        let (folder, stem) = shown.name.split_once('/').unwrap_or_default();
        let Some(name) = PICTURES.into_iter().find(|&name| name == folder) else { return Ok(None) };
        let archive = self.archive(name)?;
        let Some(entry) = captions::find(archive, stem) else { return Ok(None) };
        let input: Box<dyn Input + '_> = Box::new(archive.entry(entry));
        let found = Source::new(input).and_then(|mut source| read(&mut source));
        found.map(Some).map_err(|reason| Error::game_file(&shown.name, reason))
    }

    fn archive(&mut self, name: &'static str) -> Result<&mut Archive> {
        if !self.archives.contains_key(name) {
            self.archives.insert(name, Archive::open(&official(&self.game, name)?)?);
        }
        Ok(self.archives.get_mut(name).expect("the archive was just opened"))
    }
}

/// Reduces a picture, or a part of it, to its place in a drawing.
fn reduced<R: Read + Seek>(source: &mut Source<R>, fit: Fit) -> Result<Option<Stamp>, String> {
    let Some((mut reducer, part)) = fit.reducer() else { return Ok(None) };
    source.rows(part, |row| reducer.push(row))?;
    Ok(Some(reducer.finish()))
}

/// Where a picture goes for a part of it to fill the screen.
fn place((width, height): (f32, f32), view: View) -> [f32; 4] {
    let (left, top) = (view.left * PIXELS, view.top * PIXELS);
    if (view.width, view.height) == SCREEN {
        return [-left.round(), -top.round(), width, height];
    }
    let (across, down) = (SCREEN.0 / view.width, SCREEN.1 / view.height);
    [-left * across, -top * down, width * across, height * down]
}

/// What is wrong with the file of a character that cannot be put together.
const OUTSIDE: &str = "parts outside of the file";

/// How a character is put together, for one of its expressions.
struct Drawing {
    /// Place of each block on the screen, then in the picture, in the order of the rows of the picture.
    blocks: Vec<[i32; 4]>,
    /// The place of all of them, around the origin of the character.
    area: Area,
}

impl Drawing {
    /// A `.lay` file lists parts, then the blocks they are made of: a place on the screen and a
    /// place in the picture.
    fn read(layout: &[u8], expression: u32) -> Option<Self> {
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
        let mut blocks = Vec::new();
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
                blocks.push([place(0)?, place(1)?, place(2)?, place(3)?]);
            }
        }
        blocks.sort_unstable_by_key(|block| block[3]);
        let area = blocks.iter().map(|block| square(block[0], block[1])).reduce(Area::with)?;
        // No character is larger than two screens.
        let is_known = blocks[0][3] >= 0 && area.width().max(area.height()) <= 2 * WIDTH;
        is_known.then_some(Self { blocks, area })
    }

    /// Where it goes on the screen.
    fn place(&self, character: Character) -> [f32; 4] {
        let scale = character.scale as f32 / 1000.0;
        let left = character.x as f32 * PIXELS + self.area.0 as f32 * scale;
        let top = character.y as f32 * PIXELS + self.area.1 as f32 * scale;
        let (left, top) = if character.scale == 1000 { (left.round(), top.round()) } else { (left, top) };
        [left, top, self.area.width() as f32 * scale, self.area.height() as f32 * scale]
    }

    /// Reduces the character block by block, while its picture is read. The blocks are never one over the other.
    fn stamp<R: Read + Seek>(&self, source: &mut Source<R>, fit: Fit) -> Result<Option<Stamp>, String> {
        if !self.blocks.iter().all(|&[_, _, x, y]| source.area().holds(square(x, y))) {
            return Err(OUTSIDE.into());
        }
        let Some(mut whole) = fit.blank() else { return Ok(None) };
        let last = self.blocks.last().map_or(0, |block| block[3] + BLOCK as i32);
        let (width, mut blocks, mut read) = (source.width, self.blocks.iter().peekable(), 0);
        // As many rows as a block has: the last ones.
        let mut rows = vec![[0; 4]; width * BLOCK];
        source.rows(Area(0, 0, width as i32, last), |row| {
            rows[read % BLOCK * width..][..width].copy_from_slice(row);
            read += 1;
            while let Some(&[left, top, x, y]) = blocks.next_if(|block| block[3] as usize + BLOCK == read) {
                let Some((mut reducer, part)) = fit.of(square(left, top)).reducer() else { continue };
                for down in part.1 - top..part.3 - top {
                    let at = (y + down) as usize % BLOCK * width + (x + part.0 - left) as usize;
                    reducer.push(&rows[at..][..part.width()]);
                }
                whole.add(&reducer.finish());
            }
        })?;
        Ok(Some(whole))
    }
}

/// The place of a block.
fn square(left: i32, top: i32) -> Area {
    Area::sized(left, top, BLOCK as i32, BLOCK as i32)
}

/// Draws a frame around an area.
fn frame(canvas: &mut Canvas, area: Area) {
    const ROOM: i32 = 7;
    const THICK: i32 = 2;
    let Area(left, top, right, bottom) = area.grown(ROOM);
    canvas.fill(FRAME, Area(left, top, right, top + THICK));
    canvas.fill(FRAME, Area(left, bottom - THICK, right, bottom));
    canvas.fill(FRAME, Area(left, top, left + THICK, bottom));
    canvas.fill(FRAME, Area(right - THICK, top, right, bottom));
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::edition::Edition;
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

    /// The character that a layout makes of these blocks, and its place.
    fn assemble(layout: &[u8], expression: u32, reduction: usize) -> Option<(Image, (i32, i32))> {
        let drawing = Drawing::read(layout, expression)?;
        let size = (drawing.area.width(), drawing.area.height());
        let mut canvas = Canvas::new(size, (size.0 / reduction, size.1 / reduction));
        let mut source = Source::new(Cursor::new(blocks().to_png())).unwrap();
        canvas.lay(&drawing.stamp(&mut source, canvas.fit_at(drawing.area, (0, 0))).ok()??);
        Some((canvas.finish(), (drawing.area.0, drawing.area.1)))
    }

    #[test]
    fn puts_a_character_together() {
        let parts = [(1, 0, 1), (0x2000_0002, 1, 1), (0x2000_0003, 0, 2)];
        let layout = layout(&parts, &[[-30.0, -60.0, 0.0, 0.0], [0.0, -30.0, 30.0, 0.0]]);
        for reduction in [1, 2, 3] {
            let (drawing, corner) = assemble(&layout, 2, reduction).unwrap();
            assert_eq!(corner, (-30, -60));
            assert_eq!((drawing.width, drawing.height), (60 / reduction, 60 / reduction));
            let last = 60 / reduction - 1;
            assert_eq!([drawing.row(0)[0], drawing.row(last)[last]], [[200, 0, 0, 255], [0, 0, 200, 255]]);
            assert_eq!(drawing.row(0)[last], [0; 4]);
        }
        // Without this expression, the body is alone.
        assert_eq!(assemble(&layout, 9, 1).unwrap().0.width, 30);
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
            assert!(assemble(&layout(parts, blocks_of_it), 1, 1).is_none());
        }
        let cut = layout(&[(1, 0, 1)], &[[0.0; 4]]);
        assert!((0..cut.len()).all(|length| assemble(&cut[..length], 1, 1).is_none()));
        assert!(assemble(&layout(&[(1, 0, 2)], &[[0.0; 4], [far, 0.0, 0.0, 0.0]]), 1, 1).is_none());
    }

    #[test]
    fn shows_the_part_that_the_scene_asks_for() {
        // A picture larger than the screen, with a blue lower right quarter.
        let mut picture = Image::filled(2 * WIDTH, 2 * HEIGHT, [200, 0, 0, 255]);
        picture.lay(&Image::filled(WIDTH, HEIGHT, [0, 0, 200, 255]), WIDTH as i32, HEIGHT as i32);
        let png = picture.to_png();
        let shown = |left: f32, top: f32, width: f32, height: f32| {
            let mut canvas = Canvas::new((WIDTH, HEIGHT), (WIDTH / 4, HEIGHT / 4));
            canvas.fill([0, 0, 0, 255], WHOLE);
            let mut source = Source::new(Cursor::new(&png)).unwrap();
            let size = (source.width as f32, source.height as f32);
            let fit = canvas.fit(source.area(), place(size, View { left, top, width, height }));
            canvas.lay(&reduced(&mut source, fit).unwrap().unwrap());
            let screen = canvas.finish();
            let corners = [screen.row(1)[1], screen.row(screen.height - 2)[screen.width - 2]];
            corners.map(|[red, _, blue, _]| (red, blue))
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
        let mut center = |layers: Vec<scene::Layer>| {
            let nothing = Overlay { layers: Vec::new(), area: WHOLE };
            let drawing = screen.draw(&Preview::of_scene(Shot { layers }, nothing), (480, 270)).unwrap();
            drawing.row(135)[240]
        };
        assert_eq!(center(vec![background(0), scene::Layer::Character(character)]), [70, 90, 60, 255]);
        assert_eq!(center(vec![background(4095)]), [0, 0, 0, 255]);
    }
    #[test]
    fn keeps_what_the_next_drawing_needs() {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        let (mut screen, table) = (Screen::new(&game), Arc::new(captions::Pictures::of(&game, Edition::English)));
        let sign = |words: &str| {
            let (table, words) = (table.clone(), Arc::new([(0, words.to_owned())].into()));
            Preview::of_picture(Shown { table, name: "system/SIGN".into(), words, ..Shown::default() }, Vec::new())
        };
        let mut names = |preview: &Preview, room| {
            let drawing = screen.draw(preview, room).unwrap();
            let fresh = Screen::new(&screen.game).draw(preview, room).unwrap();
            assert_eq!(drawing, fresh, "what is kept changes nothing");
            screen.known.iter().map(|known| (known.used == screen.number, known.stamp.weight())).collect::<Vec<_>>()
        };
        let whole = 160 * 80 * 4;
        assert_eq!(names(&sign("OUVERT"), (160, 80))[0], (true, whole));
        // Only the words are drawn again.
        let next = names(&sign("OUVERTE"), (160, 80));
        assert_eq!(next.iter().map(|&(is_used, _)| is_used).collect::<Vec<_>>(), [true, true, false]);
        assert_eq!(next.iter().filter(|&&(_, weight)| weight == whole).count(), 1);
        screen.rest();
        assert!(screen.known.is_empty());
    }
}
