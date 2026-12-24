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

pub use error::{Error, Result};
pub use progress::Progress;

#[cfg(test)]
mod game_tests;
