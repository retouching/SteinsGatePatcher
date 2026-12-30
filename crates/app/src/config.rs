//! What the program remembers from one launch to the next, and what its windows and its agents share.

use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{Vec2, vec2};
use serde::{Deserialize, Serialize};
use sgp_engine::{Game, Info, Progress, Result, Way};

use crate::language::Language;
use crate::studio::Chosen;
use crate::view;

const FOLDER: &str = "SteinsGatePatcher";
/// Nothing is enlarged, in percent.
pub const USUAL_ZOOM: u32 = 100;
/// All of the sound, in percent.
const USUAL_VOLUME: u32 = 100;

/// In points of the system: they stay the same when someone enlarges what is in the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSize {
    width: u32,
    height: u32,
    /// It takes the whole screen. The size is the one that it goes back to.
    pub is_maximized: bool,
}

impl WindowSize {
    pub fn new(size: Vec2) -> Self {
        let [width, height] = [size.x, size.y].map(|side| side.round() as u32);
        Self { width, height, is_maximized: false }
    }

    /// Someone can have written anything in the settings.
    pub fn size(self) -> Vec2 {
        const LARGEST: Vec2 = Vec2::splat(20_000.0);
        vec2(self.width as f32, self.height as f32).clamp(view::SMALLEST, LARGEST)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Option<Language>,
    /// How large everything is in the window, in percent, once someone has changed it.
    pub zoom: Option<u32>,
    /// The window as it was left, once someone has changed it.
    window: Option<WindowSize>,
    /// Folder of the game, when the player chose it.
    pub game: Option<PathBuf>,
    /// Translations added by the player: files, and the folders where some are written.
    pub translations: Vec<PathBuf>,
    /// The program does not look for its next version when it opens.
    pub ignores_updates: bool,
    /// Discord does not show what is open in the studio.
    pub hides_from_discord: bool,
    /// How the lines get in the videos: the last answer of the player.
    pub way: Way,
    /// How loud the videos of the studio are, in percent, once someone has changed it.
    volume: Option<u32>,
    /// The output of their sound, once someone has chosen it.
    pub output: Option<Chosen>,
    /// What the program was asked to open while its window was already there. The window takes it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    given: Vec<PathBuf>,
    /// The last text opened in the studio, for each translation: its file and its number.
    last: BTreeMap<String, (String, usize)>,
    /// What the files of each draft had: the one that it was made from, those that were made from it, and those that
    /// it was opened for.
    sources: BTreeMap<String, Vec<String>>,
    /// Where the settings are saved.
    #[serde(skip)]
    file: Option<PathBuf>,
    /// Where the studio keeps its drafts. A translation is written there, and only goes in a file to be shared.
    #[serde(skip)]
    pub drafts: PathBuf,
    /// The last change could not be saved: the file is older than this.
    #[serde(skip)]
    is_ahead: bool,
}

impl Config {
    /// A missing or damaged file gives the default settings.
    pub fn load() -> Self {
        let file = folder().map(|folder| folder.join("config.toml"));
        let mut config = Self { file, drafts: drafts(), ..Self::default() };
        config.renew();
        config
    }

    /// Reads the settings again: an agent may have changed them. They stay as they are if the file cannot be read, or
    /// if it is older than them.
    pub fn renew(&mut self) {
        let Some(file) = self.file.as_ref().filter(|_| !self.is_ahead) else { return };
        let text = fs::read_to_string(file).unwrap_or_default();
        let Some(read) = toml::from_str::<Self>(&text).ok().filter(|_| !text.is_empty()) else { return };
        *self = Self { file: self.file.take(), drafts: std::mem::take(&mut self.drafts), ..read };
    }

    /// Changes the settings, as they are now on the disk.
    pub fn change(&mut self, change: impl FnOnce(&mut Self)) {
        let _turn = self.turns().settings();
        self.renew();
        change(self);
        self.save();
    }

    /// Losing the settings is no reason to disturb the player: they then last as long as the window.
    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        let draft = file.with_extension("tmp");
        let write = |text| fs::write(&draft, text).and_then(|()| fs::rename(&draft, file)).is_ok();
        self.is_ahead = !toml::to_string(self).is_ok_and(write);
    }

    /// How large everything is, within what the window accepts.
    pub fn zoom(&self) -> u32 {
        self.zoom.unwrap_or(USUAL_ZOOM).clamp(20, 500)
    }

    /// How loud the videos are, in percent.
    pub fn volume(&self) -> u32 {
        self.volume.unwrap_or(USUAL_VOLUME).min(100)
    }

    pub fn set_volume(&mut self, volume: u32) {
        self.volume = Some(volume).filter(|&volume| volume != USUAL_VOLUME);
    }

    fn usual_window(&self) -> WindowSize {
        WindowSize::new(view::USUAL * self.zoom() as f32 / 100.0)
    }

    /// The window opens as it was left.
    pub fn window(&self) -> WindowSize {
        self.window.unwrap_or_else(|| self.usual_window())
    }

    pub fn set_window(&mut self, window: WindowSize) {
        let window = Some(window).filter(|&window| window != self.usual_window());
        if window != self.window {
            self.change(|config| config.window = window);
        }
    }

    /// What the screen needs to have for the window, in points of the system.
    pub fn room(&self) -> Vec2 {
        /// The title of the window and the bar of the desktop. Whoever chose a size had room for them.
        const BARS: Vec2 = vec2(0.0, 100.0);
        self.window().size() + if self.window.is_none() { BARS } else { Vec2::ZERO }
    }

    /// The game that the player chose, or the one of the Steam libraries.
    pub fn find_game(&self) -> Option<Game> {
        let chosen = self.game.as_deref().and_then(|folder| Game::open(folder).ok());
        // The tests never touch the game of the computer that runs them.
        if cfg!(test) { chosen } else { chosen.or_else(Game::find) }
    }

    /// The folder of a new draft, which does not exist yet.
    pub fn new_draft(&self, info: &Info) -> PathBuf {
        let name = format!("steins-gate-{}", info.language.to_lowercase());
        let names = std::iter::once(name.clone()).chain((2..).map(|number| format!("{name}-{number}")));
        let mut folders = names.map(|name| self.drafts.join(name));
        folders.find(|folder| !folder.exists()).expect("there is always a free name")
    }

    /// Adds a translation to the list of the player.
    pub fn add(&mut self, path: &Path) {
        if !self.translations.iter().any(|known| known == path) {
            self.change(|config| config.translations.push(path.to_owned()));
        }
    }

    /// Leaves something to open to the window that is already there.
    pub fn give(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.change(|config| config.given.extend(paths));
        }
    }

    /// Takes what another launch of the program left.
    pub fn take_given(&mut self) -> Vec<PathBuf> {
        let mut given = Vec::new();
        if !self.given.is_empty() {
            self.change(|config| given = std::mem::take(&mut config.given));
        }
        given
    }

    /// The last text opened in the studio for a translation.
    pub fn last(&self, folder: &Path) -> Option<(&str, usize)> {
        self.last.get(&*folder.to_string_lossy()).map(|(file, line)| (file.as_str(), *line))
    }

    pub fn set_last(&mut self, folder: &Path, file: &str, line: usize) {
        if self.last(folder) != Some((file, line)) {
            let place = (file.to_owned(), line);
            self.change(|config| _ = config.last.insert(folder.to_string_lossy().into_owned(), place));
        }
    }

    /// Whether a draft is known to have other files than the one with this content.
    pub fn has_other_files(&self, draft: &Path, content: Option<&str>) -> bool {
        let known = self.sources.get(&*draft.to_string_lossy());
        known.zip(content).is_some_and(|(known, content)| known.iter().all(|other| other != content))
    }

    pub fn add_file(&mut self, draft: &Path, content: &str) {
        /// The last ones are enough.
        const MOST: usize = 20;
        let draft = draft.to_string_lossy();
        if !self.sources.get(&*draft).is_some_and(|known| known.iter().any(|other| other == content)) {
            self.change(|config| {
                let known = config.sources.entry(draft.into_owned()).or_default();
                known.drain(..known.len().saturating_sub(MOST - 1));
                known.push(content.to_owned());
            });
        }
    }

    /// A new draft can be where another one was.
    pub fn forget_files(&mut self, draft: &Path) {
        let draft = draft.to_string_lossy();
        if self.sources.contains_key(&*draft) {
            self.change(|config| _ = config.sources.remove(&*draft));
        }
    }

    pub fn turns(&self) -> Turns {
        Turns { folder: self.file.as_ref().and_then(|file| file.parent()).map(Path::to_owned) }
    }
}

/// Keeps the window and the agents from changing the same files together.
#[derive(Debug, Clone, Default)]
pub struct Turns {
    /// Nothing for the tests, which are alone.
    folder: Option<PathBuf>,
}

/// Held during some work. The other programs wait for its end.
#[must_use]
pub struct Turn {
    _file: Option<File>,
}

impl Turns {
    /// To look at the files of the game, or to change them.
    pub fn game(&self, progress: &Progress) -> Result<Turn> {
        self.wait("game.lock", || progress.check())
    }

    /// To write the texts of a translation.
    pub fn texts(&self) -> Turn {
        self.brief("texts.lock")
    }

    /// To change the settings. The file manager can start the program several times at once.
    fn settings(&self) -> Turn {
        self.brief("settings.lock")
    }

    /// For what takes an instant: a program that keeps its turn is stuck.
    fn brief(&self, name: &str) -> Turn {
        let start = Instant::now();
        let is_patient = || if start.elapsed() < Duration::from_secs(3) { Ok(()) } else { Err(()) };
        self.wait(name, is_patient).unwrap_or(Turn { _file: None })
    }

    /// Waits until the other programs are done, or until `check` fails.
    fn wait<E>(&self, name: &str, check: impl Fn() -> std::result::Result<(), E>) -> std::result::Result<Turn, E> {
        // Without a place for the file, the work still has to be done.
        let file = self.folder.as_ref().and_then(|folder| File::create(folder.join(name)).ok());
        while let Some(Err(TryLockError::WouldBlock)) = file.as_ref().map(File::try_lock) {
            check()?;
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(Turn { _file: file })
    }
}

/// Held while the program is open. Two of them would write the same files.
pub struct Lock {
    file: Option<File>,
}

impl Lock {
    /// Nothing if another window of the program has it.
    pub fn take() -> Option<Self> {
        let file = folder().and_then(|folder| File::create(folder.join("lock")).ok());
        match file.as_ref().map(File::try_lock) {
            Some(Err(TryLockError::WouldBlock)) => None,
            // Without a place for the lock, the program still has to work.
            _ => Some(Self { file }),
        }
    }

    /// Lets another window open while this one closes.
    pub fn free(&mut self) {
        self.file = None;
    }
}

/// The folder of the settings, created if needed.
fn folder() -> Option<PathBuf> {
    let folder = place("APPDATA", "XDG_CONFIG_HOME", ".config")?.join(FOLDER);
    fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// The folder of the drafts, which is created with the first one.
fn drafts() -> PathBuf {
    let place = place("LOCALAPPDATA", "XDG_DATA_HOME", ".local/share").map(|place| place.join(FOLDER));
    // Next to the program, on a system that says nothing.
    let program = || std::env::current_exe().ok().and_then(|program| program.parent().map(Path::to_owned));
    place.or_else(program).unwrap_or_default().join("drafts")
}

/// Where the system keeps the files of the programs: the names of a variable of Windows and of Linux, and the usual
/// place on Linux.
fn place(windows: &str, linux: &str, usual: &str) -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    if cfg!(windows) {
        variable(windows)
    } else if cfg!(target_os = "macos") {
        Some(std::env::home_dir()?.join("Library/Application Support"))
    } else {
        variable(linux).or_else(|| Some(std::env::home_dir()?.join(usual)))
    }
}

#[cfg(test)]
mod tests {
    use sgp_engine::testing::Folder;

    use super::*;

    /// Someone wrote in the file with a text editor.
    #[test]
    fn a_window_can_always_be_used() {
        for (text, size) in [
            ("[window]\nwidth = 3", view::SMALLEST),
            ("[window]\nwidth = 1000\nheight = 4000000000", vec2(1000.0, 20_000.0)),
            ("zoom = 200", 2.0 * view::USUAL),
        ] {
            assert_eq!(toml::from_str::<Config>(text).unwrap().window().size(), size, "{text}");
        }
    }

    #[test]
    fn keeps_every_setting() {
        let mut config = Config {
            language: Some(Language::French),
            zoom: Some(150),
            window: Some(WindowSize { is_maximized: true, ..WindowSize::new(vec2(1280.0, 800.0)) }),
            game: Some("/games/STEINS;GATE".into()),
            translations: vec!["/home/me/fr.sgpatch".into()],
            ..Config::default()
        };
        config.set_last(Path::new("/home/me/fr"), "tips", 12);
        let read = toml::from_str::<Config>(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(read, config);
        assert_eq!(read.last(Path::new("/home/me/fr")), Some(("tips", 12)));
        assert_eq!(toml::from_str::<Config>("translations = []").unwrap(), Config::default());
    }

    /// Nobody is told that the settings cannot be saved: they must at least last as long as the window.
    #[test]
    fn keeps_what_the_disk_refuses() {
        let folder = Folder::temporary();
        let file = folder.path.join("config.toml");
        let mut config = Config { file: Some(file.clone()), ..Config::default() };
        // A folder is in the way of the file.
        fs::create_dir(&file).unwrap();
        config.add(Path::new("/home/me/one.sgpatch"));
        config.renew();
        assert_eq!(config.translations.len(), 1);
        fs::remove_dir(&file).unwrap();
        config.add(Path::new("/home/me/two.sgpatch"));
        config.renew();
        assert_eq!(config.translations.len(), 2);
        assert!(fs::read_to_string(&file).unwrap().contains("one.sgpatch"));
        // A file that someone broke by hand says nothing.
        fs::write(&file, "translations = [").unwrap();
        config.renew();
        assert_eq!(config.translations.len(), 2);
    }

    #[test]
    fn the_window_takes_what_the_other_launches_leave() {
        let folder = Folder::temporary();
        let new = || Config { file: Some(folder.path.join("config.toml")), ..Config::default() };
        let mut window = new();
        window.add(Path::new("/home/me/one.sgpatch"));
        // Several files opened at once start the program as many times.
        std::thread::scope(|scope| {
            for number in 0..8 {
                scope.spawn(move || new().give(vec![format!("/home/me/{number}.sgpatch").into()]));
            }
        });
        window.renew();
        let mut given = window.take_given();
        given.sort();
        assert_eq!(given.len(), 8);
        assert_eq!(given[7], Path::new("/home/me/7.sgpatch"));
        assert_eq!(window.take_given(), Vec::<PathBuf>::new());
        assert_eq!(window.translations, [Path::new("/home/me/one.sgpatch")]);
        // Nothing is forgotten when the file cannot be read.
        fs::remove_file(folder.path.join("config.toml")).unwrap();
        window.renew();
        assert_eq!(window.translations.len(), 1);
    }

    #[test]
    fn a_draft_never_takes_the_place_of_another() {
        let folder = Folder::temporary();
        let config = Config { drafts: folder.path.join("drafts"), ..Config::default() };
        let info = Info { language: "pt-BR".into(), ..Info::default() };
        let first = config.new_draft(&info);
        assert_eq!(first, folder.path.join("drafts/steins-gate-pt-br"));
        fs::create_dir_all(first).unwrap();
        assert_eq!(config.new_draft(&info), folder.path.join("drafts/steins-gate-pt-br-2"));
    }

    #[test]
    fn each_program_waits_for_its_turn() {
        let folder = Folder::temporary();
        let turns = Turns { folder: Some(folder.path.clone()) };
        let (progress, turn) = (Progress::default(), turns.game(&Progress::default()).unwrap());
        progress.cancel();
        assert!(turns.game(&progress).is_err(), "the player stopped waiting");
        // The texts have their own turn.
        drop(turns.texts());
        let other = std::thread::spawn({
            let turns = turns.clone();
            move || turns.game(&Progress::default()).is_ok()
        });
        std::thread::sleep(Duration::from_millis(60));
        assert!(!other.is_finished());
        drop(turn);
        assert!(other.join().unwrap());
    }
}
