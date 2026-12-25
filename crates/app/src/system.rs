//! What the window asks from the desktop: file choosers, file manager, drag and drop.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::Context;

/// What the player is choosing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Game,
    TranslationZip,
    TranslationFolder,
    /// The folder where a new translation goes.
    NewTranslation,
    /// The `.zip` file to write.
    Export,
    /// A PNG file for a picture of the game.
    Picture,
}

/// An open file chooser. The window stays alive meanwhile.
pub struct Chooser {
    pub choice: Choice,
    answer: Receiver<Option<PathBuf>>,
}

impl Chooser {
    /// `name` is that of the file to write, if there is one.
    pub fn open(choice: Choice, title: &str, name: &str, ctx: &Context, window: Option<&eframe::Frame>) -> Self {
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        if let Some(window) = window {
            dialog = dialog.set_parent(window);
        }
        let (sender, answer) = channel();
        let ctx = ctx.clone();
        // The chooser has to be created here, and may be waited for elsewhere.
        let answered = move |path: Option<rfd::FileHandle>| {
            let _ = sender.send(path.map(|path| path.path().to_owned()));
            ctx.request_repaint();
        };
        let path: Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> = match choice {
            Choice::TranslationZip => Box::pin(dialog.add_filter("zip", &["zip"]).pick_file()),
            Choice::Picture => Box::pin(dialog.add_filter("png", &["png"]).pick_file()),
            Choice::Export => Box::pin(dialog.add_filter("zip", &["zip"]).set_file_name(name).save_file()),
            Choice::Game | Choice::TranslationFolder | Choice::NewTranslation => Box::pin(dialog.pick_folder()),
        };
        std::thread::spawn(move || answered(pollster::block_on(path)));
        Self { choice, answer }
    }

    /// The answer, once there is one: a path, or nothing if the player gave up.
    pub fn answer(&self) -> Option<Option<PathBuf>> {
        match self.answer.try_recv() {
            Ok(path) => Some(path),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// Shows a folder in the file manager.
pub fn open_folder(path: &Path) {
    let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Ok(mut child) = Command::new(program).arg(folder).spawn() {
        // Wait for it, or it would stay as a zombie process.
        std::thread::spawn(move || child.wait());
    }
}

/// Whether files can be dropped on the window. The window library does not support it on Wayland.
pub fn can_drop_files() -> bool {
    let wayland = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    !cfg!(target_os = "linux") || !(wayland("WAYLAND_DISPLAY") || wayland("WAYLAND_SOCKET"))
}
