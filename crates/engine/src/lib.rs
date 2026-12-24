//! Reads the STEINS;GATE files, builds and installs translations.

mod catalog;
mod charset;
mod error;
mod markup;
mod mpk;
mod po;
mod progress;
mod sc3;

pub use error::{Error, Result};
pub use progress::Progress;

#[cfg(test)]
mod game_tests;
