#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

/// The folder of this program. It only runs outside of Windows to be tried, on a game that is somewhere else.
fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("SGP_LAUNCHER_GAME").filter(|_| cfg!(not(windows))) {
        return Some(folder.into());
    }
    Some(std::env::current_exe().ok()?.parent()?.to_owned())
}

fn main() -> eframe::Result {
    sgp_launcher::run(&folder().unwrap_or_default())
}
