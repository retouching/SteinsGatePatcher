//! The window as a picture, for the studio. Nothing answers in it.

use std::sync::mpsc::{Receiver, channel};

use eframe::egui;
use egui::emath::TSTransform;
use egui::{FontDefinitions, Pos2, Rect, Ui, Vec2, vec2};
use sgp_engine::{Edition, Game, LauncherWords};

use crate::controller::Controller;
use crate::fonts;
use crate::pages::{self, Page, SIZE, Textures};
use crate::pictures::Pictures;
use crate::settings::USUAL;
use crate::stage::{PEACH, Stage, Written};
use crate::texts::{ACTION_NAMES, Texts, fill};

/// The names that a controller and an unset button have in the picture.
const SAMPLE: &str = "Xbox One";
const UNSET: [u8; 2] = [10, 11];

pub struct Preview {
    texts: Texts,
    textures: Textures,
    pictures: Receiver<(Pictures, Vec<String>)>,
}

impl Preview {
    /// Its pictures come a moment later.
    pub fn new(ctx: &egui::Context, game: Game, edition: Edition, words: &LauncherWords) -> Self {
        let (sender, pictures) = channel();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(Pictures::read(&game));
            wake.request_repaint();
        });
        Self { texts: Texts::new(edition, words), textures: Textures::new(ctx), pictures }
    }

    /// Follows the texts. The fonts may have to change with them: see `add_fonts`.
    pub fn follow(&mut self, edition: Edition, words: &LauncherWords) {
        self.texts = Texts::new(edition, words);
    }

    /// Adds the fonts of the window to those of the studio.
    pub fn add_fonts(&self, fonts: &mut FontDefinitions, own: Option<Vec<u8>>) {
        fonts::add(fonts, &self.texts, own.filter(|font| fonts::is_readable(&self.texts, font)));
    }

    /// Whether the texts still have the same fonts as those. A letter of another alphabet changes all of them.
    pub fn is_western(&self) -> bool {
        fonts::is_all_western(&self.texts)
    }

    /// The height of the picture for a width.
    pub fn height(width: f32) -> f32 {
        width * SIZE.y / SIZE.x
    }

    /// Draws the page where a text shows, in `place`. Gives each text of the picture, with its place.
    pub fn show(&mut self, ui: &mut Ui, place: Rect, key: &str) -> Written {
        if let Ok((pictures, _)) = self.pictures.try_recv() {
            self.textures.receive(ui.ctx(), &pictures);
        }
        let zoom = place.width() / SIZE.x;
        let turn = TSTransform::new(place.min.to_vec2(), zoom);
        let seen = turn.inverse() * ui.clip_rect();
        let written = ui.with_visual_transform(turn, |ui| {
            ui.set_clip_rect(seen.intersect(Rect::from_min_size(Pos2::ZERO, SIZE)));
            let stage = Stage::picture(ui);
            self.draw(&stage, key);
            stage.written()
        });
        written.inner.into_iter().map(|(place, text)| (turn * place, text)).collect()
    }

    fn draw(&self, stage: &Stage, key: &str) {
        let page = page(key);
        let away = if page == Page::Home { 0.0 } else { 1.0 };
        pages::scenery(stage, &self.textures, away, 1.0, Vec2::ZERO);
        let texts = &self.texts;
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
                pages::screen(stage, texts, USUAL, vec2(1920.0, 1080.0), self.textures.title.as_ref());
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
        let mut controller = Controller::sample();
        if key == "not_set" {
            UNSET.into_iter().for_each(|button| controller.give(button, None));
        }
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
