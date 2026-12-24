//! Reads the STEINS;GATE files, builds and installs translations.

#![allow(dead_code)] // TEMPORARY

mod catalog;
mod charset;
mod drawing;
mod error;
mod glyphs;
mod image;
mod markup;
mod mpk;
mod po;
mod progress;
mod sc3;
mod translation;

pub use error::{Error, Result};
pub use progress::Progress;
pub use translation::{Info, Location, find as find_translations};

#[cfg(test)]
mod game_tests;
#[cfg(test)]
mod testing;
