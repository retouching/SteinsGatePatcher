//! Reads the STEINS;GATE files, builds and installs translations.

pub mod bink;
mod bridge;
mod canvas;
mod captions;
mod catalog;
mod charset;
mod drawing;
mod edition;
mod error;
mod flow;
mod format;
mod game;
mod glyphs;
mod image;
mod install;
mod launcher;
mod letters;
mod markup;
mod menus;
mod movies;
mod mpk;
mod patch;
mod pictures;
mod po;
mod progress;
mod project;
mod report;
mod retouch;
mod sc3;
mod scene;
mod screen;
mod snapshot;
mod steam;
mod template;
mod texts;
mod translation;
pub mod videos;

pub use catalog::Section;
pub use edition::Edition;
pub use error::{Error, Result, is_held};
pub use game::Game;
pub use image::{Area, Image};
pub use install::{Installed, State, check, check_whole, install, restore, state};
pub use launcher::{
    LAUNCHER_LOG, LAUNCHER_SIZE, LAUNCHER_TEXTS, LAUNCHER_ZOOM, LauncherPage, LauncherPainter, LauncherWords,
    launcher_word, official_texts,
};
pub use menus::MenuKind;
pub use movies::{Movie, Quality};
pub use po::Mistake;
pub use progress::Progress;
pub use project::{Document, Kept, Line, Menu, Original, Picture, Place, Project, Spot, find_words};
pub use report::{Coverage, Problem, ProblemKind, Report};
pub use screen::{Preview, Screen};
pub use snapshot::Snapshot;
pub use template::{create, unpack};
pub use texts::unreadable_texts;
pub use translation::{EXTENSION, Info, Location, find as find_translations, pack, web_address};
pub use videos::Way;

#[cfg(test)]
mod game_tests;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
