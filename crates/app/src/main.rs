//! SteinsGatePatcher installs the translation of your choice into STEINS;GATE, and helps to write it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod button;
#[expect(dead_code, reason = "for the page of the videos, which is not there yet")]
mod card;
mod cli;
mod config;
mod console;
mod dialogs;
mod discord;
mod language;
mod launcher;
mod mcp;
mod meter;
mod nixie;
#[cfg_attr(not(test), expect(dead_code, reason = "for the page of the videos, which is not there yet"))]
mod player;
mod studio;
mod system;
mod task;
#[cfg(test)]
mod tests;
mod theme;
mod update;
mod view;
mod widgets;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use eframe::egui::{Context, Event, Ui, ViewportBuilder};

use crate::app::App;
use crate::config::{Config, Lock};
use crate::language::Language;
use crate::update::{NAME, VERSION};

const ICON: &[u8] = include_bytes!("../assets/icon/icon.png");
/// The answer to `--help`.
const USAGE: &str = "\
Installs translations into STEINS;GATE, and has a studio to write them.

SteinsGatePatcher [translation]...      opens the window, with .sgpatch files or folders
SteinsGatePatcher pack <folder> [file]  puts the translation of a folder in a .sgpatch file, even without the game
SteinsGatePatcher install <path>        puts the translation of a folder or of a .sgpatch file in the game
SteinsGatePatcher mcp [draft]           lets an agent translate, over the Model Context Protocol
SteinsGatePatcher --version             says its version
SteinsGatePatcher --help                says this";

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1).peekable();
    match arguments.peek().and_then(|first| first.to_str()) {
        // A version that takes the place of another one is asked this first.
        Some("--version" | "-V") => {
            println!("{NAME} {VERSION}");
            return ExitCode::SUCCESS;
        }
        Some("--help" | "-h") => {
            answer(USAGE, false);
            return ExitCode::SUCCESS;
        }
        Some("mcp") => {
            mcp::serve(arguments.nth(1).map(PathBuf::from));
            return ExitCode::SUCCESS;
        }
        Some(name @ ("pack" | "install")) => {
            let name = name.to_owned();
            let paths: Vec<_> = arguments.skip(1).map(PathBuf::from).collect();
            let Some(end) = cli::run(&name, &paths) else {
                answer(&format!("This is not how {name} is written.\n\n{USAGE}"), true);
                return ExitCode::from(2);
            };
            let (words, is_error) = end.map_or_else(|reason| (reason, true), |words| (words, false));
            if !is_read(is_error) {
                system::tell(&words, is_error);
            }
            return if is_error { ExitCode::FAILURE } else { ExitCode::SUCCESS };
        }
        Some(first) if first.starts_with('-') && !Path::new(first).exists() => {
            answer(&format!("{NAME} does not know {first}.\n\n{USAGE}"), true);
            return ExitCode::from(2);
        }
        _ => {}
    }
    // What the file manager opens with the program.
    let given: Vec<_> = arguments.filter_map(|path| std::path::absolute(path).ok()).collect();
    let config = Config::load();
    let language = config.language.unwrap_or_else(Language::of_the_system);
    let (zoom, window, room) = (config.zoom() as f32 / 100.0, config.window(), config.room());
    let viewport = ViewportBuilder::default()
        .with_title(NAME)
        .with_app_id("steins-gate-patcher")
        .with_icon(eframe::icon_data::from_png_bytes(ICON).unwrap_or_default())
        .with_inner_size(window.size())
        .with_maximized(window.is_maximized)
        .with_min_inner_size(view::SMALLEST);
    let options = eframe::NativeOptions { viewport, system_font_fallback: false, ..Default::default() };
    let has_opened = Cell::new(false);
    let end = eframe::run_native(
        NAME,
        options,
        Box::new(|creation| {
            has_opened.set(true);
            theme::install(&creation.egui_ctx);
            creation.egui_ctx.set_zoom_factor(zoom);
            system::need_room(&creation.egui_ctx, room);
            system::respect_the_wish_for_calm(&creation.egui_ctx);
            #[cfg(windows)]
            if let Some(window) = creation.winit_window() {
                theme::paint_title_bar(window);
                system::keep_on_the_screen(window);
            }
            Ok(Box::new(Window::open(&creation.egui_ctx, config, given)))
        }),
    );
    let Err(error) = end else { return ExitCode::SUCCESS };
    if has_opened.get() {
        // The desktop stopped before the window.
        eprintln!("{error}");
    } else {
        // Without it, nothing at all happens after the double-click.
        let words = format!("{}\n\n{error}", language.no_window());
        eprintln!("{words}");
        system::tell(&words, true);
    }
    ExitCode::FAILURE
}

/// Whether what the program writes goes somewhere. On Windows, a program that has a window writes nowhere, unless
/// another one reads it.
#[cfg(windows)]
fn is_read(is_error: bool) -> bool {
    use std::os::windows::io::AsRawHandle;
    let place = if is_error { std::io::stderr().as_raw_handle() } else { std::io::stdout().as_raw_handle() };
    !place.is_null()
}

#[cfg(not(windows))]
fn is_read(_: bool) -> bool {
    true
}

/// Answers in the terminal, or in a small window.
fn answer(words: &str, is_error: bool) {
    match is_error {
        _ if !is_read(is_error) => system::tell(words, is_error),
        true => eprintln!("{words}"),
        false => println!("{words}"),
    }
}

enum Window {
    App(Box<App>, Lock),
    /// Another window of the program is open. It may have been given something to open.
    Second(Language, bool),
}

impl Window {
    fn open(ctx: &Context, mut config: Config, given: Vec<PathBuf>) -> Self {
        match Lock::take() {
            Some(lock) => {
                let mut app = App::new(config);
                app.receive(given);
                app.follow_the_updates(ctx);
                Self::App(Box::new(app), lock)
            }
            None => {
                let has_given = !given.is_empty();
                config.give(given);
                Self::Second(config.language.unwrap_or_else(Language::of_the_system), has_given)
            }
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        system::fit_a_small_screen(ctx);
        let is_back = ctx.input(|input| input.events.contains(&Event::WindowFocused(true)));
        if is_back {
            system::respect_the_wish_for_calm(ctx);
        }
        match self {
            Self::App(app, _) => app.update(ctx),
            Self::Second(_, has_given) if is_back => {
                let had_given = *has_given;
                *self = Self::open(ctx, Config::load(), Vec::new());
                if let Self::Second(_, has_given) = self {
                    *has_given = had_given;
                }
            }
            Self::Second(..) => {}
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        match self {
            Self::App(app, _) => {
                app.show(ui);
                app.open_chooser(ui.ctx(), Some(frame));
                app.start_next(ui.ctx());
            }
            Self::Second(language, has_given) => view::already_open(ui, *language, *has_given),
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Self::App(app, lock) = self
            && let Some(program) = app.next.take()
        {
            // The next version would find this window still open.
            lock.free();
            update::start(&program);
        }
    }
}
