//! The launcher that the patcher puts in place of the one of STEINS;GATE. Steam starts it under the name of the first
//! one.
//!
//! It is a library too: the studio of the patcher shows the same window.

mod controller;
mod fonts;
mod game;
mod pages;
mod pictures;
mod preview;
mod raster;
mod settings;
mod stage;
mod texts;
mod window;

use std::path::Path;
use std::sync::{Arc, Mutex};

use eframe::egui;
use sgp_engine::{Edition, Game, Image, LauncherWords};

use game::Play;
use pages::SIZE;
pub use preview::Preview;
use texts::Texts;
use window::{Shared, Start, Window, of};

fn icon() -> Option<egui::IconData> {
    let icon = Image::decode(include_bytes!("../../app/assets/icon/icon.png")).ok()?;
    Some(egui::IconData { width: icon.width as u32, height: icon.height as u32, rgba: icon.pixels })
}

/// What the window shows for the game of a folder. What goes wrong only takes something away from it.
fn prepare(folder: &Path, play: &Shared) -> Start {
    let kept = |what: &str, error: sgp_engine::Error| of(play).note(&format!("{what} not read: {error}"));
    let game = Game::open(folder).map_err(|error| kept("game", error)).ok();
    let edition = game.as_ref().and_then(|game| game.edition().map_err(|error| kept("version", error)).ok());
    let edition = edition.unwrap_or(Edition::English);
    let words = LauncherWords::read(folder).map_err(|error| kept("texts", error)).unwrap_or_default();
    Start {
        texts: Texts::new(edition, &words),
        font: LauncherWords::font(folder),
        settings: settings::folder(edition),
        controllers: Arc::new(controller::connected),
        game,
    }
}

/// Opens the window for the game of a folder, and waits for the end of the game.
///
/// # Errors
/// When the window cannot open.
pub fn run(folder: &Path) -> eframe::Result {
    let play: Shared = Arc::new(Mutex::new(Play::new(folder.to_owned())));
    let start = prepare(folder, &play);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(&start.texts.title)
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_maximize_button(false);
    if let Some(icon) = icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let shared = play.clone();
    let window = eframe::run_native(
        "SteinsGatePatcher",
        options,
        Box::new(move |new| Ok(Box::new(Window::new(&new.egui_ctx, shared, start)))),
    );
    if let Err(error) = &window {
        of(&play).note(&format!("the window does not open: {error}"));
    }
    of(&play).wait();
    window
}

#[cfg(test)]
mod tests;
