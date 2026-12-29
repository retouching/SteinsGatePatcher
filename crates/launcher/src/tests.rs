//! The window, with the settings of a player and controllers that come and go.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, vec2};
use egui_kittest::wgpu::WgpuTestRenderer;
use egui_kittest::{Harness, LazyRenderer, kittest::Queryable};
use sgp_engine::testing::{self, Folder};
use sgp_engine::{
    Edition, Game, LAUNCHER_LOG, LauncherPage, LauncherPainter, LauncherWords, Progress, Project, Section,
};

use crate::Preview;
use crate::controller::{Connected, Found};
use crate::fonts;
use crate::game::Play;
use crate::pages::SIZE;
use crate::texts::Texts;
use crate::window::{SEARCH, Start, Window};

const XBOX: &str = "{B7ADDFE0-25D6-11F0-8001-444553540000}";
const OTHER: &str = "{0A1B2C3D-0000-11F0-8002-444553540000}";
const NONE: &str = "{00000000-0000-0000-0000-000000000000}";

/// The texts of a translation, as the patcher leaves them.
pub fn words(toml: &str) -> LauncherWords {
    let folder = Folder::temporary();
    folder.write("SteinsGatePatcher/launcher.toml", toml);
    LauncherWords::read(&folder.path).unwrap()
}

/// A program that takes the place of the game. Only for Unix.
#[cfg(unix)]
pub fn write_game(folder: &Folder, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    folder.write("Game.exe", format!("#!/bin/sh\n{script}\n"));
    let path = folder.path.join("Game.exe");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn connected(number: &str, name: &str) -> Connected {
    Connected { number: number.into(), name: name.into() }
}

fn xbox() -> Connected {
    connected(XBOX, "Xbox One")
}

/// The settings of someone who plays in a window of 1280 by 720.
fn played_with(controller: &str) -> Option<Vec<u8>> {
    let mut data = vec![0; 108];
    data[4..42].copy_from_slice(controller.as_bytes());
    for (at, number) in [(44, 1280i32), (48, 720), (56, 1), (60, 300), (64, 200), (68, 1)] {
        data[at..at + 4].copy_from_slice(&number.to_le_bytes());
    }
    Some(data)
}

/// What a window opens with.
struct Setup {
    game: Option<Game>,
    texts: Texts,
    font: Option<Vec<u8>>,
    /// `config.dat`. Someone who has not played yet has none.
    settings: Option<Vec<u8>>,
    connected: Vec<Connected>,
    /// How many pixels a point has.
    scale: f32,
}

impl Default for Setup {
    fn default() -> Self {
        let texts = Texts::new(Edition::English, &LauncherWords::default());
        Self { game: None, texts, font: None, settings: played_with(XBOX), connected: vec![xbox()], scale: 1.5 }
    }
}

/// A window, the folder of the game and the one of its settings.
struct Bench {
    harness: Harness<'static, Option<Window>>,
    game: Folder,
    settings: Folder,
    controllers: Arc<Mutex<Vec<Connected>>>,
}

impl Bench {
    fn new(setup: Setup) -> Self {
        let (game, settings) = (Folder::temporary(), Folder::temporary());
        std::fs::create_dir_all(game.path.join("SteinsGatePatcher")).unwrap();
        if let Some(data) = setup.settings {
            settings.write("config.dat", data);
        }
        let controllers = Arc::new(Mutex::new(setup.connected));
        let list = controllers.clone();
        let source = move || Found { controllers: list.lock().unwrap().clone(), note: "controllers".into() };
        let play = Arc::new(Mutex::new(Play::new(game.path.clone())));
        let mut start = Some(Start {
            game: setup.game,
            texts: setup.texts,
            font: setup.font,
            settings: Some(settings.path.clone()),
            controllers: Arc::new(source),
        });
        let show = move |ui: &mut egui::Ui, window: &mut Option<Window>| match window {
            Some(window) => window.draw(ui),
            // The fonts are there from the next picture.
            None => *window = start.take().map(|start| Window::new(ui.ctx(), play.clone(), start)),
        };
        // Most tests need no graphics driver.
        let renderer = LazyRenderer::new(|| WgpuTestRenderer::with_render_options(Default::default()));
        let builder = Harness::builder().with_size(SIZE).with_pixels_per_point(setup.scale).with_max_steps(40);
        let harness = builder.renderer(renderer).build_ui_state(show, None);
        let mut bench = Self { harness, game, settings, controllers };
        bench.wait();
        bench
    }

    fn window(&self) -> &Window {
        self.harness.state().as_ref().unwrap()
    }

    /// Until the pages have moved into place, with the controllers that the window looks for by itself.
    fn wait(&mut self) {
        for _ in 0..60 {
            self.harness.step();
        }
        let since = std::time::Instant::now();
        while self.window().search.as_ref().is_some_and(|search| !search.is_wanted) {
            assert!(since.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.harness.step();
        }
        self.harness.step();
    }

    fn click(&mut self, name: &str) {
        self.harness.get_by_label(name).click();
        self.wait();
    }

    fn press(&mut self, key: egui::Key) {
        self.harness.key_press(key);
        self.wait();
    }

    fn shows(&self, name: &str) -> bool {
        self.harness.query_by_label(name).is_some()
    }

    fn chosen(&self) -> String {
        String::from_utf8(self.settings.read("config.dat")[4..42].to_vec()).unwrap()
    }

    fn display(&self) -> [i32; 7] {
        let data = self.settings.read("config.dat");
        [44, 48, 52, 56, 60, 64, 68].map(|at| i32::from_le_bytes(data[at..at + 4].try_into().unwrap()))
    }

    fn open_the_controller(&mut self) {
        self.click("Settings");
        self.click("Controller");
    }

    /// Clicks on the arrow, and waits for the answer.
    fn look(&mut self) {
        self.harness.get_by_label(LOOK).click();
        self.harness.step();
        self.harness.step();
        assert!(self.shows(LOOKING) && !self.shows(LOOK), "the dial takes the place of the arrow");
        std::thread::sleep(SEARCH + std::time::Duration::from_millis(50));
        self.wait();
        assert!(self.shows(LOOK));
    }

    fn notice(&self) -> Option<&str> {
        self.window().notice.as_deref()
    }

    fn problem(&self) -> Option<&str> {
        self.window().problem.as_deref()
    }

    fn log(&self) -> String {
        String::from_utf8(self.game.read(LAUNCHER_LOG)).unwrap()
    }
}

const LOOK: &str = "Look for controllers";
const LOOKING: &str = "Looking for controllers";

#[test]
fn the_settings_of_the_screen_are_written_at_once() {
    let mut bench = Bench::new(Setup::default());
    assert!(!bench.shows("Window"), "the first page does not show the settings");
    bench.click("Settings");
    bench.click("1920×1080");
    bench.click("Full screen");
    bench.click("High");
    // On the full screen, the size of the window does not change.
    bench.click("1024×576");
    assert_eq!(bench.display(), [1920, 1080, 1, 2, 300, 200, 0]);
    bench.click("Default");
    assert_eq!(bench.display(), [1280, 720, 0, 1, 300, 200, 1]);
    bench.click("Back");
    assert!(bench.shows("Play"));
}

#[test]
fn a_button_takes_the_action_of_another() {
    let mut bench = Bench::new(Setup::default());
    bench.open_the_controller();
    assert!(!bench.settings.path.join(XBOX).exists(), "opening the page writes nothing");
    bench.click("Y, Backlog");
    bench.click("Confirm");
    assert!(bench.shows("Y, Confirm") && bench.shows("A, Backlog"));
    assert_eq!(bench.settings.read(XBOX)[4..19], [0, 0, 0, 0, 3, 1, 2, 5, 7, 6, 4, 0, 9, 10, 11]);
    // Escape closes the list, then the page.
    bench.click("LS, Nothing");
    assert!(bench.shows("Quick save"));
    bench.press(egui::Key::Escape);
    assert!(!bench.shows("Quick save"));
    bench.click("Default");
    assert!(bench.shows("Y, Backlog"));
    bench.press(egui::Key::Escape);
    assert!(bench.shows("Play"));
}

#[test]
fn another_controller_can_be_chosen() {
    let both = vec![xbox(), connected(OTHER, "Wireless Controller")];
    let mut bench = Bench::new(Setup { connected: both, ..Setup::default() });
    bench.open_the_controller();
    bench.click("Change the controller");
    bench.click("Wireless Controller");
    assert_eq!(bench.chosen(), OTHER);
    assert_eq!(bench.settings.read(OTHER)[4..19], [1, 0, 0, 0, 0, 1, 2, 5, 7, 6, 4, 3, 9, 10, 11]);
}

#[test]
fn a_controller_that_comes_later_is_found() {
    let mut bench = Bench::new(Setup::default());
    bench.open_the_controller();
    assert!(!bench.shows("Change the controller") && bench.notice().is_none());
    bench.look();
    assert_eq!(bench.notice(), Some("No new controller."));
    bench.controllers.lock().unwrap().push(connected(OTHER, "Wireless Controller"));
    bench.look();
    assert_eq!(bench.notice(), Some("New controller: Wireless Controller."));
    assert_eq!(bench.chosen(), XBOX, "the choice of the player stays");
    bench.click("Change the controller");
    bench.click("Wireless Controller");
    assert_eq!(bench.chosen(), OTHER);
}

/// The controller of the settings is gone, and its buttons with it. The game will find it again.
#[test]
fn a_controller_that_leaves_is_not_shown() {
    let mut bench = Bench::new(Setup::default());
    bench.open_the_controller();
    assert!(bench.shows("Y, Backlog"));
    bench.controllers.lock().unwrap().clear();
    bench.look();
    assert!(!bench.shows("Y, Backlog") && !bench.shows("Default") && !bench.shows("Change the controller"));
    assert_eq!(bench.chosen(), XBOX);
    // Another one is there when the page opens again: the player chooses.
    bench.click("Screen");
    bench.controllers.lock().unwrap().push(connected(OTHER, "A wireless controller with a very long name"));
    bench.click("Controller");
    assert!(!bench.shows("Y, Backlog") && bench.shows("Change the controller"));
    assert_eq!(bench.chosen(), XBOX);
    bench.controllers.lock().unwrap().push(xbox());
    bench.look();
    assert!(bench.shows("Y, Backlog"));
    assert_eq!(bench.chosen(), XBOX);
}

#[test]
fn the_first_controller_works_at_once() {
    let mut bench = Bench::new(Setup { settings: played_with(NONE), connected: Vec::new(), ..Setup::default() });
    bench.open_the_controller();
    assert!(!bench.shows("Default"), "no controller to set");
    bench.controllers.lock().unwrap().push(xbox());
    bench.look();
    assert!(bench.shows("Y, Backlog"));
    assert_eq!(bench.chosen(), XBOX);
}

/// The official launcher never ran: there is no file of settings, and the controller has to work all the same.
#[test]
fn someone_who_has_never_played_has_nothing_to_set() {
    let bench = Bench::new(Setup { settings: None, ..Setup::default() });
    assert_eq!((bench.chosen().as_str(), bench.display()), (XBOX, [1280, 720, 0, 1, 0, 0, 1]));
    assert_eq!(bench.settings.read(XBOX)[4..9], [1, 0, 0, 0, 0]);
    // The choice of someone who has played is never made for them.
    let bench = Bench::new(Setup { settings: played_with(NONE), ..Setup::default() });
    assert_eq!(bench.chosen(), NONE);
}

#[test]
fn the_game_starts_without_its_settings() {
    let settings = Some(b"damaged".to_vec());
    let mut bench = Bench::new(Setup { settings, connected: Vec::new(), ..Setup::default() });
    bench.click("Settings");
    assert!(!bench.shows("Default"));
    bench.click("Controller");
    bench.click("Back");
    bench.click("Play");
    assert_eq!(bench.problem(), Some("The game does not start."));
    let log = bench.log();
    assert!(log.contains("not started") && log.contains("settings not read"), "{log}");
    assert_eq!(bench.settings.read("config.dat"), b"damaged");
}

/// A dial turns while the game starts, then the game stops at once.
#[cfg(unix)]
#[test]
fn a_dial_turns_while_the_game_starts() {
    use crate::window::STARTING;

    let mut bench = Bench::new(Setup::default());
    write_game(&bench.game, "sleep 2");
    assert!(!bench.shows(STARTING));
    bench.click("Play");
    assert!(bench.shows(STARTING));
    let drawn = |bench: &Bench| format!("{:?}", bench.harness.output().shapes);
    let before = drawn(&bench);
    for _ in 0..20 {
        bench.harness.step();
    }
    assert!(before != drawn(&bench), "the dial does not turn");
    std::thread::sleep(std::time::Duration::from_millis(2200));
    bench.wait();
    assert!(!bench.shows(STARTING));
    assert_eq!(bench.problem(), Some("The game closed right away."));
}

/// The small game of the tests has none of the pictures.
#[test]
fn a_game_without_the_pictures_still_starts() {
    let folder = Folder::temporary();
    let mut bench = Bench::new(Setup { game: Some(testing::game(&folder)), ..Setup::default() });
    std::thread::sleep(std::time::Duration::from_millis(100));
    bench.wait();
    assert_eq!(bench.log().matches("picture missing").count(), 2, "{}", bench.log());
    assert!(!bench.window().textures.has_the_game());
}

/// A translation much longer than any of ours, in another alphabet.
fn long() -> Texts {
    let mut toml = String::from("name = \"Перевод\"\nauthors = [\"Анна Ковалёва\", \"Zoë Łukasz\"]\n[texts]\n");
    for key in "play settings quit screen controller back default display full_screen window size videos high standard \
        confirm cancel auto skip menu tips skip_all backlog quick_save zoom_out zoom_in nothing search"
        .split_whitespace()
    {
        toml += &format!("{key} = \"{key} Настройки изображения\"\n");
    }
    toml += "help = \"Нажмите на кнопку, чтобы изменить её действие, а потом нажмите ещё раз, чтобы вернуть.\"\n";
    toml += "translated_by = \"Перевод подготовили: {authors}\"\n";
    Texts::new(Edition::English, &words(&toml))
}

fn all() -> Vec<(&'static str, Texts)> {
    let official = Edition::ALL.map(|edition| (edition.name(), Texts::new(edition, &LauncherWords::default())));
    official.into_iter().chain([("long", long())]).collect()
}

/// A damaged font in the translation does not stop anyone from playing.
#[test]
fn every_letter_has_a_font() {
    for (name, texts) in all() {
        let font = Some(b"not a font".to_vec());
        let mut bench = Bench::new(Setup { texts: texts.clone(), font, ..Setup::default() });
        let letters: String = texts.letters().chars().filter(|letter| !letter.is_whitespace()).collect();
        for font in [fonts::title(20.0), fonts::text(20.0)] {
            let missing: String = bench.harness.ctx.fonts_mut(|fonts| {
                letters.chars().filter(|letter| !fonts.has_glyphs(&font, &letter.to_string())).collect()
            });
            assert_eq!(missing, "", "{name}, {font:?}");
        }
        bench.click(&texts.play);
        assert_eq!(bench.problem(), Some(texts.not_started.as_str()), "{name}");
        assert_eq!(bench.log().matches("the font of the translation cannot be read").count(), 1, "{name}");
    }
    let font = include_bytes!("../assets/fonts/other-title.ttf");
    assert!(fonts::is_readable(&long(), font));
    // A font that was cut loses letters, and nothing else.
    let texts = long();
    let mut bench = Bench::new(Setup { texts: texts.clone(), font: Some(font[..90_000].to_vec()), ..Setup::default() });
    bench.click(&texts.settings);
    assert!(bench.shows(&texts.controller));
}

/// Each page in each language, in `$SGP_PICTURES`, with the pictures of the game of `$STEINSGATE_DIR`. `$SGP_WORDS` is
/// the `launcher.toml` of a translation, whose pages come last.
#[test]
#[ignore = "draws pictures to look at, with the installed game"]
fn pictures_of_the_launcher() {
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let game = std::env::var_os("STEINSGATE_DIR").map(PathBuf::from).expect("STEINSGATE_DIR");
    let scale = std::env::var("SGP_SCALE").map_or(1.5, |scale| scale.parse().unwrap());
    let translation = std::env::var_os("SGP_WORDS").map(|path| {
        let words = words(&std::fs::read_to_string(path).unwrap());
        ("translation", Texts::new(Edition::English, &words))
    });
    std::fs::create_dir_all(&folder).unwrap();
    let save = |bench: &mut Bench, name: &str| {
        bench.wait();
        bench.harness.render().unwrap().save(folder.join(format!("launcher-{name}.png"))).unwrap();
    };
    for (name, texts) in all().into_iter().chain(translation) {
        let game = Some(Game::open(&game).unwrap());
        let mut bench = Bench::new(Setup { game, texts: texts.clone(), scale, ..Setup::default() });
        let since = std::time::Instant::now();
        while !bench.window().textures.has_the_game() {
            assert!(since.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(5));
            bench.harness.step();
        }
        println!("{name}: pictures after {:?}", since.elapsed());
        let id = bench.harness.ctx.viewport_id();
        let monitor = Some(vec2(2560.0, 1440.0) / 1.5);
        bench.harness.input_mut().viewports.entry(id).or_default().monitor_size = monitor;
        save(&mut bench, &format!("{name}-1-home"));
        bench.click(&texts.settings);
        save(&mut bench, &format!("{name}-2-window"));
        if name == Edition::English.name() {
            bench.click("Full screen");
            save(&mut bench, &format!("{name}-3-full-screen"));
            bench.click("Window");
        }
        bench.click(&texts.controller);
        save(&mut bench, &format!("{name}-4-controller"));
        bench.click(&format!("Y, {}", texts.actions[7][0]));
        save(&mut bench, &format!("{name}-5-list"));
    }
}

/// A project where each text of the launcher is its own name.
fn project(folder: &Folder) -> Project {
    let game = testing::game_with_a_phone(folder);
    let words = sgp_engine::LAUNCHER_TEXTS.map(|(key, _)| {
        let word = sgp_engine::launcher_word(key).unwrap_or_default();
        format!("msgctxt \"{key}\"\nmsgid \"\"\nmsgstr \"<{key}>{word}\"\n")
    });
    let translation = testing::translation(folder, "Esperanto", "");
    folder.write("Esperanto/text/launcher.po", words.join("\n"));
    let mut project = Project::open(&game, &translation.path, &Progress::default()).unwrap();
    project.draw_the_launcher_with(Arc::new(Preview::new(&game)));
    project
}

/// Every text of a page shows on the picture that the studio draws for it, and nothing else does.
#[test]
fn the_pictures_for_the_studio_show_each_text() {
    let folder = Folder::temporary();
    let mut project = project(&folder);
    let menus = || (0..3).map(|menu| (menu, [3, 3, 20][menu]));
    assert_eq!(project.menus().iter().filter(|menu| menu.section == Section::Launcher).count(), 3);
    let first = project.menus().iter().position(|menu| menu.section == Section::Launcher).unwrap();
    for (menu, screens) in menus().map(|(menu, screens)| (first + menu, screens)) {
        assert_eq!(project.menus()[menu].screens(), screens);
        for screen in 0..screens {
            for is_translated in [true, false] {
                let preview = project.preview_of_menu(menu, screen, is_translated).unwrap();
                let texts: BTreeSet<_> = project.menus()[menu].texts_of(screen).iter().map(|text| text.line).collect();
                let places: BTreeSet<_> = preview.spots().iter().map(|spot| spot.place.line).collect();
                let name = |lines: BTreeSet<usize>| {
                    lines.into_iter().map(|line| sgp_engine::LAUNCHER_TEXTS[line].0).collect::<Vec<_>>()
                };
                let (places, mut texts) = (name(places), name(texts));
                // A sentence has the names of what no button does.
                if places.contains(&"not_set") {
                    texts.retain(|key| !key.starts_with("zoom_"));
                }
                assert_eq!(places, texts, "{menu}, {screen}");
                let (width, height) = preview.size().unwrap();
                let is_inside = |[left, top, right, bottom]: [i32; 4]| {
                    left >= 0 && top >= 0 && right <= width as i32 && bottom <= height as i32
                };
                assert!(preview.spots().iter().all(|spot| is_inside(spot.area)), "{:?}", preview.spots());
            }
        }
    }
}

/// The picture for the studio is the window itself.
#[test]
#[ignore = "needs a graphics driver"]
fn the_pictures_for_the_studio_look_like_the_window() {
    let folder = Folder::temporary();
    let game = testing::game(&folder);
    let edition = Edition::Japanese;
    let mut bench = Bench::new(Setup {
        game: Some(game.clone()),
        texts: Texts::new(edition, &LauncherWords::default()),
        scale: 1.0,
        ..Setup::default()
    });
    let window = bench.harness.render().unwrap();
    let page = LauncherPage { key: "play", edition, words: Arc::default(), font: None };
    let picture = Preview::new(&game).draw(&page, 1);
    assert_eq!((picture.width as u32, picture.height as u32), window.dimensions());
    let far = window.as_raw().iter().zip(&picture.pixels).filter(|(one, other)| one.abs_diff(**other) > 24).count();
    assert!(far < window.as_raw().len() / 500, "{far} of {}", window.as_raw().len());
}

/// Each page as the studio shows it, in `$SGP_PICTURES`, with the pictures of the game of `$STEINSGATE_DIR`.
#[test]
#[ignore = "draws pictures to look at, with the installed game"]
fn pictures_for_the_studio() {
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let game = std::env::var_os("STEINSGATE_DIR").map(PathBuf::from).expect("STEINSGATE_DIR");
    std::fs::create_dir_all(&folder).unwrap();
    let preview = Preview::new(&Game::open(&game).unwrap());
    for (key, zoom) in [("play", 1), ("play", 2), ("display", 1), ("confirm_help", 1), ("searching", 1), ("help", 2)] {
        let page = LauncherPage { key, edition: Edition::English, words: Arc::default(), font: None };
        let start = std::time::Instant::now();
        let picture = preview.draw(&page, zoom);
        let drawn = start.elapsed();
        preview.texts(&page);
        println!("{key} × {zoom}: drawn in {drawn:?}, places in {:?}", start.elapsed() - drawn);
        std::fs::write(folder.join(format!("studio-{key}-{zoom}.png")), picture.to_png()).unwrap();
    }
}
