//! What the window asks from the desktop: file choosers, file manager, drag and drop, less motion.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{Context, Id, Vec2, ViewportCommand};
use sgp_engine::EXTENSION;

use crate::theme;
use crate::update;

/// What the player is choosing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Game,
    /// The file of a translation.
    Translation,
    /// The folder where one is written.
    Folder,
    /// The file to write for the players.
    Export,
    /// A PNG file for a picture of the game.
    Picture,
}

/// An open file chooser. The window stays alive meanwhile.
pub struct Chooser {
    pub choice: Choice,
    answer: Receiver<Answer>,
}

/// What came out of a file chooser.
#[derive(Debug)]
pub enum Answer {
    Path(PathBuf),
    /// The player gave up.
    Nothing,
    /// This desktop has no file chooser.
    NoChooser,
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
            let answer = match path {
                Some(path) => Answer::Path(path.path().to_owned()),
                None if has_a_chooser() => Answer::Nothing,
                None => Answer::NoChooser,
            };
            let _ = sender.send(answer);
            ctx.request_repaint();
        };
        let path: Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> = match choice {
            Choice::Translation => Box::pin(dialog.add_filter(EXTENSION, &[EXTENSION]).pick_file()),
            Choice::Picture => Box::pin(dialog.add_filter("png", &["png"]).pick_file()),
            Choice::Export => Box::pin(dialog.add_filter(EXTENSION, &[EXTENSION]).set_file_name(name).save_file()),
            Choice::Game | Choice::Folder => Box::pin(dialog.pick_folder()),
        };
        std::thread::spawn(move || answered(pollster::block_on(path)));
        Self { choice, answer }
    }

    /// The answer, once there is one.
    pub fn answer(&self) -> Option<Answer> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Answer::Nothing),
        }
    }
}

/// The library asks the portal of the desktop, then zenity. Without them, it answers as if the player gave up.
#[cfg(target_os = "linux")]
fn has_a_chooser() -> bool {
    let has_portal = || {
        let bus = zbus::blocking::Connection::session().ok()?;
        let (portal, path) = ("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop");
        let version = ("org.freedesktop.portal.FileChooser", "version");
        bus.call_method(Some(portal), path, Some("org.freedesktop.DBus.Properties"), "Get", &version).ok()
    };
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders).any(|folder| folder.join("zenity").is_file()) || has_portal().is_some()
}

#[cfg(not(target_os = "linux"))]
fn has_a_chooser() -> bool {
    true
}

/// Shows a folder in the file manager.
pub fn open_folder(path: &Path) {
    let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    // With the separators of the system: the explorer of Windows does not know the others.
    let folder: PathBuf = folder.components().collect();
    // The tests click on everything, and nobody wants their folders on the screen.
    if cfg!(test) {
        return;
    }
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

/// Says something without the window of the program. A Linux desktop without zenity does not show it.
pub fn tell(words: &str, is_error: bool) {
    let level = if is_error { rfd::MessageLevel::Error } else { rfd::MessageLevel::Info };
    rfd::MessageDialog::new().set_level(level).set_title(update::NAME).set_description(words).show();
}

fn room() -> Id {
    Id::unique("room that the window needs")
}

/// Tells what the screen must have for the window that opens, in points of the system.
pub fn need_room(ctx: &Context, needed: Vec2) {
    ctx.data_mut(|data| data.insert_temp(room(), needed));
}

/// The window takes all of a small screen when it opens: its bottom would go under the bar of the desktop.
pub fn fit_a_small_screen(ctx: &Context) {
    // The first picture still has the size of the screen without the zoom that was kept.
    if ctx.cumulative_pass_nr() == 0 {
        return ctx.request_repaint();
    }
    // The size of the screen comes with the first pictures.
    let Some(screen) = ctx.input(|input| input.viewport().monitor_size) else { return };
    let Some(needed) = ctx.data_mut(|data| data.remove_temp::<Vec2>(room())) else { return };
    let screen = screen * ctx.zoom_factor();
    if screen.x < needed.x || screen.y < needed.y {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
    }
}

/// Windows gives its place to a window before it knows its size: the bottom of a tall one would be under the taskbar.
#[cfg(windows)]
pub fn keep_on_the_screen(window: &winit::window::Window) {
    /// Height of the taskbar, in points.
    const TASKBAR: f64 = 48.0;
    let (Some(screen), Ok(place)) = (window.current_monitor(), window.outer_position()) else { return };
    if window.is_maximized() {
        return;
    }
    let (start, room, size) = (screen.position(), screen.size(), window.outer_size());
    let taskbar = (TASKBAR * screen.scale_factor()).round() as i32;
    let x = inside(place.x, size.width as i32, start.x, room.width as i32);
    let y = inside(place.y, size.height as i32, start.y, room.height as i32 - taskbar);
    if (x, y) != (place.x, place.y) {
        window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
    }
}

/// The nearest place where something ends inside a room. It starts there in any case.
#[cfg(any(windows, test))]
fn inside(place: i32, size: i32, start: i32, room: i32) -> i32 {
    place.min(start + room - size).max(start)
}

/// Stops the motion if the player asked the system for it. The answer can take a while.
pub fn respect_the_wish_for_calm(ctx: &Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        if let Some(is_wanted) = is_motion_unwanted() {
            theme::calm(&ctx, is_wanted);
            ctx.request_repaint();
        }
    });
}

#[cfg(windows)]
fn is_motion_unwanted() -> Option<bool> {
    let settings = windows::UI::ViewManagement::UISettings::new().ok()?;
    Some(!settings.AnimationsEnabled().ok()?)
}

/// The desktops have a common setting, and GNOME an older one of its own.
#[cfg(target_os = "linux")]
fn is_motion_unwanted() -> Option<bool> {
    let bus = zbus::blocking::Connection::session().ok()?;
    let read = |group: &str, name: &str| {
        let (portal, path) = ("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop");
        let answer =
            bus.call_method(Some(portal), path, Some("org.freedesktop.portal.Settings"), "ReadOne", &(group, name));
        answer.ok()?.body().deserialize::<zbus::zvariant::OwnedValue>().ok()
    };
    let wish = read("org.freedesktop.appearance", "reduced-motion").and_then(|wish| u32::try_from(wish).ok());
    let has_animations = || bool::try_from(read("org.gnome.desktop.interface", "enable-animations")?).ok();
    match wish {
        Some(1) => Some(true),
        // Outside of GNOME, only the common setting tells that the motion is wanted again.
        _ => has_animations().map(|has| !has).or(wish.map(|_| false)),
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn is_motion_unwanted() -> Option<bool> {
    None
}

/// Whether files can be dropped on the window. The window library does not support it on Wayland.
pub fn can_drop_files() -> bool {
    let wayland = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    !cfg!(target_os = "linux") || !(wayland("WAYLAND_DISPLAY") || wayland("WAYLAND_SOCKET"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_ends_on_its_screen() {
        // The second screen of a desktop, 1080 high with a taskbar of 48.
        assert_eq!(inside(130, 1032, 0, 1080 - 48), 0);
        assert_eq!(inside(130, 782, 0, 1080 - 48), 130);
        assert_eq!(inside(2020, 1900, 1920, 1920), 1940);
        assert_eq!(inside(-200, 4000, -1920, 1920), -1920, "one that is too large starts there");
    }
}
