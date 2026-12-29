//! The launcher that goes in the folder of the game with a translation.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use sgp_engine::{Error, Game, Installed, Progress, Project};
use sgp_launcher::Preview;
use sha2::{Digest, Sha256};

/// The Windows program of `crates/launcher`. A build made without `SGP_LAUNCHER` leaves the one of the game.
pub const LAUNCHER: Option<&[u8]> = include!(concat!(env!("OUT_DIR"), "/launcher.rs"));

/// Whether the one in the game would be replaced if the translation was installed again.
pub fn is_out_of_date(installed: &Installed) -> bool {
    static HASH: LazyLock<Option<String>> = LazyLock::new(|| {
        LAUNCHER.map(|launcher| Sha256::digest(launcher).iter().map(|byte| format!("{byte:02x}")).collect())
    });
    installed.launcher.as_ref().zip(HASH.as_ref()).is_some_and(|(there, ours)| there != ours)
}

/// Opens a translation, with what draws the pages of the launcher.
pub fn open(game: &Game, folder: &Path, progress: &Progress) -> Result<Project, Error> {
    let mut project = Project::open(game, folder, progress)?;
    project.draw_the_launcher_with(Arc::new(Preview::new(game)));
    Ok(project)
}
