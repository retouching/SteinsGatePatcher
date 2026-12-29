//! The window as a picture, for the studio. Nothing answers in it.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use eframe::egui;
use egui::epaint::ClippedPrimitive;
use egui::{Pos2, RawInput, Rect, Vec2, ViewportId, vec2};
use sgp_engine::{Edition, Game, Image, LAUNCHER_TEXTS, LauncherPage, LauncherPainter};

use crate::controller::Controller;
use crate::fonts;
use crate::pages::{self, Page, SIZE, Textures};
use crate::pictures::Pictures;
use crate::raster;
use crate::settings::USUAL;
use crate::stage::{PEACH, Stage, Written};
use crate::texts::{ACTION_NAMES, Texts, fill};

/// The names that a controller and an unset button have in the picture.
const SAMPLE: &str = "Xbox One";
const UNSET: [u8; 2] = [10, 11];

/// Draws the pages, on any thread. The studio asks for the places of the texts while it draws its own window: this one
/// does not wait for the pictures.
pub struct Preview {
    game: Game,
    places: Mutex<Option<Easel>>,
    pictures: Mutex<Option<Easel>>,
}

impl Preview {
    pub fn new(game: &Game) -> Self {
        Self { game: game.clone(), places: Mutex::default(), pictures: Mutex::default() }
    }
}

impl fmt::Debug for Preview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Preview").field("game", &self.game).finish_non_exhaustive()
    }
}

impl LauncherPainter for Preview {
    fn texts(&self, page: &LauncherPage) -> Vec<(&'static str, [f32; 4])> {
        let texts = Texts::new(page.edition, &page.words);
        let mut easel = lock(&self.places);
        let easel = easel.get_or_insert_with(|| Easel::new(None));
        easel.choose_fonts(page, &texts);
        let written = easel.lay_out(1, |stage, faces| draw(stage, &texts, faces, page.key)).1;
        let mut names: Vec<_> = LAUNCHER_TEXTS.iter().map(|&(key, _)| (key, shown(&texts, key), false)).collect();
        let mut found = Vec::new();
        for (Rect { min, max }, text) in written {
            // Two texts can say the same thing: each one has its place.
            let mut same: Vec<_> = names.iter_mut().filter(|(_, known, _)| known.as_ref() == Some(&text)).collect();
            let free = same.iter().position(|(.., is_placed)| !is_placed).unwrap_or(0);
            if let Some((key, _, is_placed)) = same.get_mut(free) {
                *is_placed = true;
                found.push((*key, [min.x, min.y, max.x, max.y]));
            }
        }
        found
    }

    fn draw(&self, page: &LauncherPage, zoom: usize) -> Image {
        let texts = Texts::new(page.edition, &page.words);
        let mut easel = lock(&self.pictures);
        let easel = easel.get_or_insert_with(|| Easel::new(Some(&self.game)));
        easel.choose_fonts(page, &texts);
        let mut picture = easel.ground(self::page(page.key) == Page::Home, zoom);
        let shapes = easel.lay_out(zoom, |stage, faces| draw(stage, &texts, faces, page.key)).0;
        raster::draw(&shapes, &easel.textures, &mut picture, zoom as f32);
        picture
    }

    fn rest(&self) {
        *lock(&self.pictures) = None;
    }
}

/// What a thread that crashed leaves can be used again.
fn lock(easel: &Mutex<Option<Easel>>) -> MutexGuard<'_, Option<Easel>> {
    easel.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a text of the window becomes once it is written.
fn shown(texts: &Texts, key: &str) -> Option<String> {
    match key {
        "translated_by" => texts.credit.clone(),
        "new_controller" => Some(fill(&texts.new_controller, key, SAMPLE)),
        "not_set" => pages::not_set(texts, &sample(true)),
        _ => texts.get(key).map(str::to_owned),
    }
}

/// A controller that nobody changed, or without some of its buttons.
fn sample(is_incomplete: bool) -> Controller {
    let mut controller = Controller::sample();
    UNSET.into_iter().filter(|_| is_incomplete).for_each(|button| controller.give(button, None));
    controller
}

/// What tells whether the fonts are still the right ones.
type Chosen = (Edition, bool, Option<(PathBuf, Option<SystemTime>)>);

/// An egui without a window.
struct Easel {
    ctx: egui::Context,
    faces: Textures,
    textures: raster::Textures,
    fonts: Option<Chosen>,
    /// What is behind the texts of the first page and of the settings, at each zoom.
    grounds: BTreeMap<(bool, usize), Image>,
}

impl Easel {
    /// Reads the pictures of the game, if there is one.
    fn new(game: Option<&Game>) -> Self {
        let (ctx, mut faces) = (egui::Context::default(), Textures::default());
        if let Some(game) = game {
            faces = Textures::new(&ctx);
            faces.receive(&ctx, &Pictures::read(game).0);
        }
        Self { ctx, faces, textures: raster::Textures::default(), fonts: None, grounds: BTreeMap::new() }
    }

    /// Follows the texts and the font of a translation.
    fn choose_fonts(&mut self, page: &LauncherPage, texts: &Texts) {
        let date = |path: &PathBuf| std::fs::metadata(path).and_then(|data| data.modified()).ok();
        let own = page.font.as_ref().map(|path| (path.clone(), date(path)));
        let chosen = Some((page.edition, fonts::is_all_western(texts), own));
        if self.fonts != chosen {
            let own = page.font.as_ref().and_then(|path| std::fs::read(path).ok());
            self.ctx.set_fonts(fonts::only(texts, own.filter(|font| fonts::is_readable(texts, font))));
            self.fonts = chosen;
        }
    }

    /// Most of the time goes there, and it is the same for all the texts of a page.
    fn ground(&mut self, is_home: bool, zoom: usize) -> Image {
        if let Some(known) = self.grounds.get(&(is_home, zoom)) {
            return known.clone();
        }
        let away = if is_home { 0.0 } else { 1.0 };
        let shapes = self.lay_out(zoom, |stage, faces| pages::scenery(stage, faces, away, 1.0, Vec2::ZERO)).0;
        let mut picture = Image::filled(SIZE.x as usize * zoom, SIZE.y as usize * zoom, [0; 4]);
        raster::draw(&shapes, &self.textures, &mut picture, zoom as f32);
        self.grounds.insert((is_home, zoom), picture.clone());
        picture
    }

    /// The shapes of a drawing, and where its texts are.
    fn lay_out(&mut self, zoom: usize, draw: impl Fn(&Stage, &Textures)) -> (Vec<ClippedPrimitive>, Written) {
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        let mut input = RawInput { screen_rect, ..RawInput::default() };
        input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(zoom as f32);
        let mut written = Written::new();
        let output = self.ctx.run_ui(input, |ui| {
            let stage = Stage::picture(ui);
            draw(&stage, &self.faces);
            written = stage.written();
        });
        self.textures.follow(output.textures_delta);
        (self.ctx.tessellate(output.shapes, output.pixels_per_point), written)
    }
}

/// What goes over the ground.
fn draw(stage: &Stage, texts: &Texts, faces: &Textures, key: &str) {
    let page = page(key);
    if page == Page::Home {
        if let Some(credit) = &texts.credit {
            pages::credit(stage, credit);
        }
        pages::home(stage, texts, true);
        match key {
            "not_started" => pages::problem(stage, &texts.not_started),
            "closed" => pages::problem(stage, &texts.closed),
            _ => {}
        }
        return;
    }
    // Without a controller, there is nothing to put back.
    let name = match key {
        "no_controller" => texts.no_controller.as_str(),
        "choose_controller" => &texts.choose_controller,
        "searching" => &texts.searching,
        _ => SAMPLE,
    };
    let has_usual = key != "no_settings" && (page == Page::Screen || name == SAMPLE);
    pages::bar(stage, texts, page, has_usual);
    if page == Page::Screen {
        if key == "no_settings" {
            pages::no_settings(stage, texts);
        } else {
            pages::screen(stage, texts, USUAL, vec2(1920.0, 1080.0), faces.title.as_ref());
        }
        if key == "not_saved" {
            pages::sentence(&stage.moved(vec2(0.0, -40.0)), &texts.not_saved, PEACH);
        }
        return;
    }
    let has_others = matches!(key, "change_controller" | "choose_controller");
    pages::controller_name(stage, texts, name, has_others, key == "searching");
    if name != SAMPLE {
        return;
    }
    let controller = sample(key == "not_set");
    let help = ACTION_NAMES.iter().position(|action| key.strip_suffix("_help") == Some(action));
    let notice = match key {
        "new_controller" => Some(fill(&texts.new_controller, key, SAMPLE)),
        "no_new_controller" => Some(texts.no_new_controller.clone()),
        "change_controller" => Some(texts.change_controller.clone()),
        "search" => Some(texts.search.clone()),
        _ => help.map(|action| texts.actions[action][1].clone()),
    };
    pages::controller(stage, texts, &controller, None, notice.as_deref());
}

/// The page where a text shows.
fn page(key: &str) -> Page {
    match key {
        "play" | "settings" | "quit" | "translated_by" | "not_started" | "closed" => Page::Home,
        "screen" | "back" | "default" | "no_settings" | "not_saved" | "display" | "full_screen" | "window" | "size"
        | "videos" | "high" | "standard" => Page::Screen,
        _ => Page::Controller,
    }
}
