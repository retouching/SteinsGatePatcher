//! The pages of the window of the launcher, for the studio.
//!
//! The engine has no window: the program that shows them gives what draws them.

use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;

use super::{LAUNCHER_TEXTS, LauncherWords};
use crate::edition::Edition;
use crate::image::Image;
use crate::menus::MenuKind;

/// Width and height of the window, in points.
pub const LAUNCHER_SIZE: (usize, usize) = (1040, 620);
/// How much larger its picture can be: the studio has more room than that on a large screen.
pub const LAUNCHER_ZOOM: usize = 2;

/// The window as it is when it shows a text.
#[derive(Debug, Clone)]
pub struct LauncherPage {
    /// Name of the text.
    pub key: &'static str,
    pub edition: Edition,
    pub words: Arc<LauncherWords>,
    /// The font of the translation, if the window needs it.
    pub font: Option<PathBuf>,
}

/// Draws the window of the launcher.
pub trait LauncherPainter: Debug + Send + Sync {
    /// Names of the texts that a page shows, and where: left, top, right and bottom, in points.
    fn texts(&self, page: &LauncherPage) -> Vec<(&'static str, [f32; 4])>;

    /// The page, with this number of pixels for each point.
    fn draw(&self, page: &LauncherPage, zoom: usize) -> Image;

    /// Forgets what it kept for the next page.
    fn rest(&self);
}

const HOME: [&str; 4] = ["play", "settings", "quit", "translated_by"];
const TABS: [&str; 3] = ["screen", "controller", "back"];
const SCREEN: [&str; 8] = ["default", "display", "full_screen", "window", "size", "videos", "high", "standard"];

/// The text that a page is there for, and all those that it shows.
type Page = (&'static str, Vec<&'static str>);

/// The pages of each menu. The first one is the usual one.
pub(crate) fn pages() -> [(MenuKind, Vec<Page>); 3] {
    // What a button does has a second text, which says what it is.
    let helps: Vec<_> = LAUNCHER_TEXTS.iter().map(|&(key, _)| key).filter(|key| key.ends_with("_help")).collect();
    let actions = helps.iter().filter_map(|key| key.strip_suffix("_help"));
    let buttons: Vec<_> = TABS.into_iter().chain(["default", "nothing"]).chain(actions).collect();
    let page = |texts: &[&'static str], key| {
        let others = [key].into_iter().filter(|key| !texts.contains(key));
        (key, texts.iter().copied().chain(others).collect::<Vec<_>>())
    };
    let screen = [&TABS[..], &SCREEN].concat();
    let with_a_controller = ["help"].into_iter().chain(helps).chain([
        "not_set",
        "search",
        "new_controller",
        "no_new_controller",
        "change_controller",
    ]);
    let without = ["choose_controller", "no_controller", "searching"];
    let mut controller: Vec<_> = with_a_controller.map(|key| page(&buttons, key)).collect();
    controller.extend(without.map(|key| page(&TABS, key)));
    [
        (
            MenuKind::LauncherHome,
            HOME[..1].iter().chain(&["not_started", "closed"]).map(|key| page(&HOME, key)).collect(),
        ),
        (
            MenuKind::LauncherScreen,
            vec![page(&screen, "display"), page(&screen, "not_saved"), page(&TABS, "no_settings")],
        ),
        (MenuKind::LauncherController, controller),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_text_is_on_a_page() {
        let shown: BTreeSet<_> =
            pages().into_iter().flat_map(|(_, pages)| pages).flat_map(|(_, texts)| texts).collect();
        assert_eq!(shown, LAUNCHER_TEXTS.iter().map(|&(key, _)| key).collect());
    }
}
