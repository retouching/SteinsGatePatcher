//! SteinsGatePatcher installs the translation of your choice into STEINS;GATE, and helps to write it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod dialogs;
mod language;
mod mcp;
mod meter;
mod nixie;
mod studio;
mod system;
mod task;
#[cfg(test)]
mod tests;
mod theme;
mod view;
mod widgets;

use std::path::PathBuf;

use eframe::egui::{Context, Event, Ui, ViewportBuilder};

use crate::app::App;
use crate::config::{Config, Lock};
use crate::language::Language;

const ICON: &[u8] = include_bytes!("../assets/icon/icon.png");

fn main() -> eframe::Result {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_some_and(|first| first == "mcp") {
        mcp::serve(arguments.next().map(PathBuf::from));
        return Ok(());
    }
    let viewport = ViewportBuilder::default()
        .with_title("SteinsGatePatcher")
        .with_app_id("steins-gate-patcher")
        .with_icon(eframe::icon_data::from_png_bytes(ICON).unwrap_or_default())
        .with_inner_size([980.0, 720.0])
        .with_min_inner_size(view::SMALLEST);
    let options = eframe::NativeOptions { viewport, system_font_fallback: false, ..Default::default() };
    eframe::run_native(
        "SteinsGatePatcher",
        options,
        Box::new(|creation| {
            theme::install(&creation.egui_ctx);
            system::respect_the_wish_for_calm(&creation.egui_ctx);
            #[cfg(windows)]
            if let Some(window) = creation.winit_window() {
                theme::paint_title_bar(window);
            }
            Ok(Box::new(Window::open()))
        }),
    )
}

enum Window {
    App(Box<App>, #[expect(dead_code, reason = "held until the end")] Lock),
    /// Another window of the program is open.
    Second(Language),
}

impl Window {
    fn open() -> Self {
        let config = Config::load();
        match Lock::take() {
            Some(lock) => Self::App(Box::new(App::new(config)), lock),
            None => Self::Second(config.language.unwrap_or_else(Language::of_the_system)),
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        system::fit_a_small_screen(ctx);
        match self {
            Self::App(app, _) => app.update(ctx),
            Self::Second(_) if ctx.input(|input| input.events.contains(&Event::WindowFocused(true))) => {
                *self = Self::open();
            }
            Self::Second(_) => {}
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        match self {
            Self::App(app, _) => {
                app.show(ui);
                app.open_chooser(ui.ctx(), Some(frame));
                app.start_next(ui.ctx());
            }
            Self::Second(language) => view::already_open(ui, *language),
        }
    }
}
