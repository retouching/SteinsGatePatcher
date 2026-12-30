//! The window, used and looked at without a screen.

mod buttons;
#[cfg(unix)]
mod discord;
mod drawings;
mod files;
mod keyboard;
mod page;
mod rest;
mod sizes;
mod studio;
mod update;
mod videos;
mod ways;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::layers::PaintList;
use eframe::egui::{
    DroppedFile, Event, Key, LayerId, Modifiers, PointerButton, Pos2, Rect, Role, Shape, UiBuilder, Vec2,
    ViewportCommand, ViewportEvent, ViewportId, vec2,
};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use egui_kittest::wgpu::WgpuTestRenderer;
use egui_kittest::{Harness, LazyRenderer};
use sgp_engine::testing::{self, Folder};
use sgp_engine::{
    Coverage, Edition, Error, Game, Info, Installed, Location, Place, Problem, ProblemKind, Report, Section, State, Way,
};

use crate::app::{App, Notice};
use crate::card::desk::Desk;
use crate::config::Config;
use crate::dialogs::{Dialog, Form, Work};
use crate::language::Language;
use crate::studio::{Part, Set, Studio};
use crate::system::Choice;
use crate::task::{Found, Job};
use crate::theme;
use crate::update::tests::out;
use crate::update::{Failure, Update};
use crate::view::{SMALLEST, USUAL};

const SCENE: &str = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";

struct Bench {
    folder: Folder,
    game: Game,
    /// Where the sound goes: nothing is heard on the computer.
    desk: Desk,
}

impl Bench {
    fn new() -> Self {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        Self::of(folder, game)
    }

    /// A game that has something in each part of the studio.
    fn with_all() -> Self {
        let folder = Folder::temporary();
        let game = testing::game_with_a_phone(&folder);
        testing::add_videos(&folder);
        Self::of(folder, game)
    }

    fn of(folder: Folder, game: Game) -> Self {
        Self { folder, game, desk: Desk::with(&["Headphones", "Speakers"]) }
    }

    /// The same, with two videos.
    fn with_videos() -> Self {
        let mut bench = Self::new();
        bench.game = testing::game_with_videos(&bench.folder);
        bench
    }

    /// A window for the small game. Its settings are not saved.
    fn app(&self, language: Language, translations: Vec<PathBuf>) -> App {
        let mut config = Config::default();
        config.language = Some(language);
        config.game = Some(self.game.root().to_owned());
        config.translations = translations;
        config.drafts = self.folder.path.join("drafts");
        let mut app = App::new(config);
        app.cards = Arc::new(self.desk.clone());
        app
    }
}

/// A window that follows its work as the real one does, or that only shows the state it is given.
fn open(app: App, size: Vec2, is_live: bool) -> Harness<'static, App> {
    open_at(app, size, is_live, 0.25)
}

/// The same, for what depends on the pace of someone's hands: how long each picture of the window lasts.
fn open_at(app: App, size: Vec2, is_live: bool, pace: f32) -> Harness<'static, App> {
    // Rendered like the real window: the gradients need the dithering.
    let renderer = LazyRenderer::new(|| WgpuTestRenderer::with_render_options(Default::default()));
    // Windows often enlarges everything on the small screens.
    let scale = std::env::var("SGP_SCALE").map_or(1.0, |scale| scale.parse().unwrap());
    let builder = Harness::builder().with_size(size).with_pixels_per_point(scale).with_step_dt(pace).renderer(renderer);
    let show = move |ui: &mut eframe::egui::Ui, app: &mut App| {
        if is_live {
            app.update(ui.ctx());
        }
        // Without the margin of the test window.
        let window = ui.ctx().content_rect();
        ui.scope_builder(UiBuilder::new().max_rect(window), |ui| {
            ui.set_clip_rect(window);
            app.show(ui);
        });
        // This is where egui tells that two fields have the same name, and would both take what is typed.
        let is_quiet = ui.ctx().graphics(|layers| layers.get(LayerId::debug()).is_none_or(PaintList::is_empty));
        assert!(is_quiet, "two widgets have the same id");
        if is_live {
            app.start_next(ui.ctx());
        }
    };
    builder.with_context_setup(theme::install).build_ui_state(show, app)
}

/// Runs until the window has nothing left to do.
fn settle(window: &mut Harness<'_, App>) {
    for _ in 0..2000 {
        window.step();
        if window.state().is_idle() {
            window.run_steps(8);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the work never ends");
}

#[test]
fn installs_and_restores_with_clicks() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    window.get_by_label("Original version");

    window.get_by_label("Install").click();
    settle(&mut window);
    assert!(
        matches!(window.state().state(), State::Translated(installed) if installed.translation.name == "Esperanto")
    );
    window.get_by_label("Translation installed");
    window.get_by_label("Reinstall");

    window.get_by_label("Restore the original").click();
    settle(&mut window);
    assert_eq!(*window.state().state(), State::Original);
}

/// Types in the field that has the keyboard.
fn write(window: &mut Harness<'_, App>, text: &str) {
    window.event(Event::Text(text.into()));
    window.run_steps(2);
}

fn click(window: &mut Harness<'_, App>, label: &str) {
    window.get_by_label(label).click();
    window.run_steps(4);
}

/// Presses a button with the keyboard, which brings it into view.
fn enter(window: &mut Harness<'_, App>, label: &str) {
    window.get_by_label(label).focus();
    window.run_steps(4);
    press(window, &[Key::Enter]);
}

fn click_at(window: &mut Harness<'_, App>, place: Pos2) {
    window.hover_at(place);
    window.run_steps(2);
    for pressed in [true, false] {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        window.event(Event::PointerButton { pos: place, button, pressed, modifiers });
        window.run_steps(2);
    }
}

/// Runs the window until something is true. A video plays at its own pace.
fn wait_until(window: &mut Harness<'_, App>, mut is_true: impl FnMut(&mut Harness<'_, App>) -> bool) {
    for _ in 0..1000 {
        window.step();
        if is_true(window) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("it never happens");
}

fn drag_at(window: &mut Harness<'_, App>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    window.hover_at(from);
    window.run_steps(2);
    let press = |pressed, pos| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
    window.event(Event::ModifiersChanged(modifiers));
    window.event(press(true, from));
    window.run_steps(2);
    window.hover_at(from.lerp(to, 0.5));
    window.run_steps(2);
    window.hover_at(to);
    window.run_steps(2);
    window.event(press(false, to));
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    window.run_steps(4);
}

fn press(window: &mut Harness<'_, App>, keys: &[Key]) {
    for &key in keys {
        window.key_press(key);
        window.run_steps(3);
    }
}

fn press_with(window: &mut Harness<'_, App>, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run_steps(3);
}

/// A file or a folder that comes from the desktop.
#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

fn drop_on(window: &mut Harness<'_, App>, path: &Path) {
    window.input_mut().dropped_files.push(Arc::new(Dropped(path.to_owned())));
    window.run_steps(4);
}

/// Does something with the whole translation, from the menu of the page or of the studio.
fn choose_in_the_menu(window: &mut Harness<'_, App>, label: &str) {
    click(window, "More actions");
    click(window, label);
}

/// Whether the window says these words to the people who listen to it. What a dialog covers says nothing.
fn tells(window: &Harness<'_, App>, words: &str) -> bool {
    let is_told = |node: &AccessKitNode<'_>| {
        node.role() == Role::Status && !node.is_hidden() && node.label().is_some_and(|label| label.contains(words))
    };
    window.query_all_by(is_told).count() == 1
}

/// How many times these words are written in the window.
fn shows(window: &Harness<'_, App>, words: &str) -> usize {
    places_of(window, words).len()
}

/// Where they are.
fn places_of(window: &Harness<'_, App>, words: &str) -> Vec<Rect> {
    let place = |shape: &Shape| match shape {
        Shape::Text(text) if text.galley.text() == words => Some(text.visual_bounding_rect()),
        _ => None,
    };
    window.output().shapes.iter().filter_map(|clipped| place(&clipped.shape)).collect()
}

/// The studio, open on a translation of the small game whose scene is given.
fn open_the_studio(bench: &Bench, scene: &str, size: Vec2) -> Harness<'static, App> {
    let translation = testing::translation(&bench.folder, "Esperanto", scene);
    let mut window = open(bench.app(Language::English, vec![translation.path]), size, true);
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    window
}

fn studio<'a>(window: &'a Harness<'_, App>) -> &'a Studio {
    window.state().studio.as_ref().unwrap()
}

/// Lets the studio look at all its files as they are now.
fn let_it_look(window: &Harness<'_, App>) {
    let looks = || studio(window).looks().expect("the studio is in front");
    // The current look may have passed them already.
    let enough = looks() + 2;
    while looks() < enough {
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Lets the time go by, for the files to be saved and read again.
fn wait(window: &mut Harness<'_, App>) {
    window.run_steps(8);
    let_it_look(window);
    window.run_steps(8);
}

#[test]
fn translates_in_the_studio() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    let current = |window: &Harness<'_, App>| window.state().studio.as_ref().unwrap().current;
    assert_eq!(current(&window), Place { file: 0, line: 1 }, "the first text without a translation");

    write(&mut window, "J’ouvre la porte.");
    window.get_by_label_contains("Saving…");
    press_with(&mut window, Modifiers::SHIFT, Key::Enter);
    assert_eq!(current(&window), Place { file: 0, line: 1 }, "a new line of the same text");
    assert_eq!(&*studio(&window).project.line(current(&window)).translation, "J’ouvre la porte.\n");
    press(&mut window, &[Key::Backspace, Key::Enter]);
    assert_eq!(current(&window), Place { file: 0, line: 2 });
    write(&mut window, "« Moi. »");
    window.get_by_role_and_label(Role::Switch, "To review").click();
    // The texts are saved after an instant without a change.
    window.run_steps(12);
    window.get_by_label_contains("Saved");
    let scene = || String::from_utf8(bench.folder.read("Esperanto/text/story/SG00_01.po")).unwrap();
    assert!(scene().contains("msgstr \"J’ouvre la porte.\""));
    assert!(scene().contains("#, fuzzy\nmsgctxt \"2\"\nmsgid \"“Me.”\"\nmsgstr \"« Moi. »\""));

    // What another program writes shows in the list.
    let other = scene().replace("Qui est là ?", "C’est qui ?");
    std::thread::sleep(Duration::from_millis(20));
    bench.folder.write("Esperanto/text/story/SG00_01.po", other);
    wait(&mut window);
    window.get_by_label_contains("C’est qui ?");

    // The results show the text where the words are, here the original of a translated line.
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.run_steps(2);
    write(&mut window, "who is");
    window.get_by_label("SG00_01, Rintaro “Who is it?”");
    click(&mut window, "Clear");
    window.get_by_label("1, Rintaro “C’est qui ?”");

    window.key_press_modifiers(Modifiers::COMMAND, Key::ArrowUp);
    window.run_steps(2);
    assert_eq!(current(&window).line, 1);
    click(&mut window, "Back to the translations");
    settle(&mut window);
    assert!(!window.state().is_in_studio);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    assert_eq!(current(&window).line, 1, "it opens where it was left");
    click(&mut window, "Install");
    settle(&mut window);
    assert!(matches!(window.state().state(), State::Translated(_)));
}

#[test]
fn creates_a_translation_and_shares_it() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Start a translation…");
    window.get_by_label("Name").click();
    window.run_steps(3);
    write(&mut window, "STEINS;GATE em português");
    window.key_press(Key::Tab);
    window.run_steps(2);
    write(&mut window, "pt-BR");
    click(&mut window, "Start");
    wait_for_the_studio(&mut window);
    let folder = bench.folder.path.join("drafts/steins-gate-pt-br");
    assert!(folder.join("text/story/00-prologue/SG00_01.po").is_file());
    assert!(window.get_by_label("Install").accesskit_node().is_disabled(), "there is nothing to install yet");

    // A picture takes the place of one of the game.
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    click(&mut window, "Door, 0 of 2 translated");
    click(&mut window, "Save as a PNG");
    assert!(tells(&window, "SIGN.png is in the folder “originals/system”."));
    window.state_mut().chosen(Choice::Picture, folder.join("originals/system/SIGN.png"));
    window.run_steps(4);
    window.get_by_label("Door, Replaced");
    window.state_mut().chosen(Choice::Picture, bench.folder.path.join("missing.png"));
    window.run_steps(4);
    assert!(tells(&window, "missing.png"));
    click(&mut window, "Close");

    window.state_mut().chosen(Choice::Export, bench.folder.path.join("missing/translation.sgpatch"));
    window.run_steps(4);
    window.get_by_label("The export failed");
    assert!(tells(&window, "missing does not exist. Choose another one."));
    click(&mut window, "Close");
    // Someone who writes the name without its extension.
    let file = bench.folder.path.join(studio(&window).project.file_name());
    assert!(file.ends_with("steins-gate-pt-br-0.1.sgpatch"));
    std::fs::write(&file, "something else").unwrap();
    window.state_mut().chosen(Choice::Export, file.with_extension(""));
    window.run_steps(4);
    assert!(tells(&window, "Another file has this name"));
    std::fs::remove_file(&file).unwrap();
    window.state_mut().chosen(Choice::Export, file.with_extension(""));
    window.run_steps(4);
    assert!(tells(&window, "steins-gate-pt-br-0.1.sgpatch is in the folder"));
    let found = sgp_engine::find_translations(&file).unwrap();
    assert_eq!(found[0].1.as_ref().unwrap().name, "STEINS;GATE em português");

    // The picture comes back as easily as it left.
    click(&mut window, "Restore the original");
    window.get_by_label("Door, 0 of 2 translated");
    assert!(tells(&window, "The original is back."));
    click(&mut window, "Put yours back");
    window.get_by_label("Door, Replaced");
    click(&mut window, "Restore the original");
    click(&mut window, "Back to the translations");
    settle(&mut window);
    window.get_by_label("STEINS;GATE em português, Português (Brasil) · 0.1 · draft");
}

/// The translation of a file is written in a draft. The file never changes by itself.
#[test]
fn changes_a_shared_translation_in_a_draft() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let file = testing::share(&bench.game, &source);
    let shared = std::fs::read(&file).unwrap();
    let mut app = bench.app(Language::English, vec![]);
    // The file manager opened it with the program.
    app.receive(vec![file.clone()]);
    let mut window = open(app, USUAL, true);
    settle(&mut window);
    window.get_by_label("Esperanto, Français · 1");
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    let draft = bench.folder.path.join("drafts/steins-gate-fr");
    assert_eq!(studio(&window).folder(), draft);
    write(&mut window, "J’ouvre.");
    click(&mut window, "Back to the translations");
    settle(&mut window);
    assert_eq!(std::fs::read(&file).unwrap(), shared);
    assert_eq!(window.state().selected, Some(Location::new(draft.clone())));
    window.get_by_label("Esperanto, Français · 1 · draft");

    // The next day, the same draft opens again.
    window.state_mut().studio = None;
    click(&mut window, "Esperanto, Français · 1");
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).folder(), draft);
    assert_eq!(&*studio(&window).project.line(Place { file: 0, line: 1 }).translation, "J’ouvre.");
    click(&mut window, "Back to the translations");
    settle(&mut window);

    // So does one that left the list: another draft would not have this text.
    window.state_mut().studio = None;
    click(&mut window, "Esperanto, Français · 1 · draft");
    choose_in_the_menu(&mut window, "Remove from the list");
    settle(&mut window);
    assert!(window.query_by_label("Esperanto, Français · 1 · draft").is_none());
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).folder(), draft);
    click(&mut window, "Back to the translations");
    settle(&mut window);
    window.get_by_label("Esperanto, Français · 1 · draft");

    // A newer file asks what to go on from.
    let info = String::from_utf8(bench.folder.read("Esperanto/patch.toml")).unwrap();
    bench.folder.write("Esperanto/patch.toml", info.replace("version = \"1\"", "version = \"2\""));
    let newer = testing::share(&bench.game, &source);
    drop_on(&mut window, &newer);
    settle(&mut window);
    let ask = |window: &mut Harness<'_, App>| {
        click(window, "Esperanto, Français · 2");
        settle(window);
        click(window, "Edit the texts");
        assert!(matches!(window.state().dialog, Some(Dialog::OtherDraft { .. })));
    };
    ask(&mut window);
    click(&mut window, "Open my draft");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).folder(), draft);
    click(&mut window, "Back to the translations");
    settle(&mut window);
    ask(&mut window);
    click(&mut window, "Start from the file");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).folder(), bench.folder.path.join("drafts/steins-gate-fr-2"));
    assert_eq!(studio(&window).project.info().version, "2");
}

#[test]
fn the_keyboard_is_enough() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    assert_named(&window);
    window.get_by_label("Add").focus();
    // A menu that opens with the keyboard gives it to its first line.
    press(&mut window, &[Key::Enter]);
    assert_eq!(focused(&window), "Choose a .sgpatch file…");
    press(&mut window, &[Key::ArrowDown, Key::Enter]);
    assert_eq!(focused(&window), "Name", "the first field of a new translation");
    assert!(window.query_by_label("Start a translation…").is_none(), "the menu is closed");
    press(&mut window, &[Key::Escape]);
    assert_eq!(focused(&window), "Add");

    // Escape closes what is in front, one thing at a time.
    window.state_mut().notice = Some(Notice::Failed(Error::GameRunning));
    press(&mut window, &[Key::Enter, Key::Escape]);
    assert!(window.query_by_label("Choose a .sgpatch file…").is_none());
    window.get_by_label("The game or its launcher is open");
    press(&mut window, &[Key::Escape]);
    assert!(window.query_by_label("The game or its launcher is open").is_none());

    window.get_by_label("Edit the texts").focus();
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    assert_eq!(focused(&window), "Translation");
    assert_named(&window);
    window.get_by_label("More actions").focus();
    press(&mut window, &[Key::Enter, Key::ArrowDown, Key::Escape]);
    assert_eq!(focused(&window), "More actions");
    let is_large = |window: &Harness<'_, App>| window.state().studio.as_ref().unwrap().is_large;
    click(&mut window, "Enlarge the screen");
    assert!(is_large(&window));
    press(&mut window, &[Key::Escape]);
    assert!(!is_large(&window));
    assert_eq!(focused(&window), "Translation");
    click(&mut window, "Enlarge the screen");
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    assert!(!is_large(&window), "the search field is not on the large screen");
    assert_eq!(focused(&window), "Search the whole game");
    window.get_by_label("More actions").focus();
    press(&mut window, &[Key::Enter]);
    click(&mut window, "Notes…");
    write(&mut window, "Okabe says tu.");
    press(&mut window, &[Key::Escape]);
    assert_eq!(focused(&window), "Translation");
    assert_eq!(window.state().studio.as_ref().unwrap().project.notes().unwrap(), "Okabe says tu.");
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    assert_named(&window);
}

/// The keyboard stays where it was when a button changes its name or leaves.
#[test]
fn the_keyboard_is_never_lost() {
    let bench = Bench::new();
    let names = ["Esperanto", "Lojban"];
    let translations = names.map(|name| testing::translation(&bench.folder, name, SCENE).path);
    let mut window = open(bench.app(Language::English, translations.to_vec()), USUAL, true);
    settle(&mut window);
    // A list is one stop, whatever its length.
    window.get_by_label("Add").focus();
    press(&mut window, &[Key::Tab]);
    assert!(focused(&window).starts_with("Esperanto, "));
    press(&mut window, &[Key::ArrowDown]);
    settle(&mut window);
    assert!(focused(&window).starts_with("Lojban, "));
    assert_eq!(window.state().selected.as_ref().unwrap().name(), "Lojban");
    press(&mut window, &[Key::Tab]);
    assert_eq!(focused(&window), "Edit the texts");

    window.get_by_label("Install").focus();
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert_eq!(focused(&window), "Reinstall");
    window.get_by_label("Restore the original").focus();
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert!(focused(&window).starts_with("Lojban, "), "{}", focused(&window));

    // In the studio, looking for something then leaving it does not lose it either.
    window.get_by_label("Edit the texts").focus();
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.run_steps(2);
    write(&mut window, "door");
    press(&mut window, &[Key::Escape]);
    assert_eq!(focused(&window), "Search the whole game");
    write(&mut window, "who is");
    press(&mut window, &[Key::Enter]);
    assert_eq!(focused(&window), "Translation");
    assert_eq!(studio(&window).current, Place { file: 0, line: 0 }, "the first result");
}

#[test]
fn takes_a_translation_out_of_the_list_and_back() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    choose_in_the_menu(&mut window, "Remove from the list");
    settle(&mut window);
    assert!(window.query_by_label_contains("Esperanto, ").is_none());
    assert!(tells(&window, "Nothing was deleted: "));
    click(&mut window, "Put it back");
    settle(&mut window);
    window.get_by_label_contains("Esperanto, ");
    assert!(window.query_by_label("Removed from the list").is_none());
}

#[test]
fn a_form_says_what_it_lacks_and_loses_nothing() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Start a translation…");
    press(&mut window, &[Key::Enter]);
    window.get_by_label_contains("Write a name.");
    assert_eq!(focused(&window), "Name Write a name.");
    write(&mut window, "STEINS;GATE in Esperanto");
    press(&mut window, &[Key::Enter]);
    window.get_by_label_contains("Write a code");
    // The form is as it was left when it opens again. A language can be written in its own words.
    press(&mut window, &[Key::Escape]);
    assert!(window.state().dialog.is_none());
    click(&mut window, "Start a translation…");
    press(&mut window, &[Key::Tab]);
    write(&mut window, "Português (Brasil)");
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    let info = studio(&window).project.info().clone();
    assert_eq!([info.name, info.language], ["STEINS;GATE in Esperanto", "pt-BR"]);
}

/// Like the notes and the texts, the details are saved as they are typed.
#[test]
fn the_details_are_saved_as_they_are_typed() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let folder = studio(&window).folder().to_owned();
    let details = || std::fs::read_to_string(folder.join("patch.toml")).unwrap();
    choose_in_the_menu(&mut window, "Details…");
    assert_eq!(focused(&window), "Name");
    let in_the_way = folder.join("patch.tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    window.get_by_label("Authors").focus();
    press_with(&mut window, Modifiers::COMMAND, Key::A);
    write(&mut window, "Okabe, Daru");
    window.get_by_label("Saving…");
    wait(&mut window);
    window.get_by_label("Not saved");
    assert!(!details().contains("Daru"));
    insist(|| std::fs::remove_dir(&in_the_way));
    wait(&mut window);
    window.get_by_label("Saved");
    assert!(details().contains("Daru"));

    // What another program changes meanwhile stays as it wrote it.
    std::fs::write(folder.join("patch.toml"), details().replace("version = \"1\"", "version = \"2\"")).unwrap();
    window.get_by_label("Website").focus();
    window.run_steps(2);
    write(&mut window, "https://example.org");
    wait(&mut window);
    assert!(details().contains("https://example.org") && details().contains("version = \"2\""));

    // Without a name, the first try to leave says it. Then the name stays as it was.
    window.get_by_label("Name").focus();
    press_with(&mut window, Modifiers::COMMAND, Key::A);
    press(&mut window, &[Key::Backspace]);
    wait(&mut window);
    window.get_by_label("Saved with the former name");
    window.get_by_label("Authors").focus();
    press(&mut window, &[Key::Enter]);
    assert_eq!(focused(&window), "Name Write a name.");
    press(&mut window, &[Key::Escape]);
    assert!(window.state().dialog.is_none());
    let info = studio(&window).project.info();
    assert_eq!((info.name.as_str(), info.authors.len(), info.version.as_str()), ("Esperanto", 2, "2"));
}

#[test]
fn a_text_stays_to_review_until_it_is_accepted() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    write(&mut window, "J’ouvre.");
    window.get_by_role_and_label(Role::Switch, "To review").click();
    window.run_steps(2);
    let is_draft = |window: &Harness<'_, App>, line| studio(window).project.line(Place { file: 0, line }).is_draft;
    window.get_by_role_and_label(Role::MultilineTextInput, "Translation").focus();
    press(&mut window, &[Key::Enter]);
    assert_eq!(studio(&window).current.line, 2);
    assert!(is_draft(&window, 1), "going on accepts nothing");
    window.key_press_modifiers(Modifiers::COMMAND, Key::ArrowUp);
    window.run_steps(2);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    window.run_steps(2);
    assert!(!is_draft(&window, 1));
    assert_eq!(studio(&window).current.line, 2);
}

/// The studio, open on an empty translation of a small game that has menus, a phone, a glossary, message boards and a
/// launcher.
fn open_the_studio_with_a_phone() -> (Folder, Harness<'static, App>) {
    let bench = Bench::with_all();
    let window = open_the_studio(&bench, SCENE, USUAL);
    (bench.folder, window)
}

/// Each part of the studio has its list, and remembers where someone was.
#[test]
fn the_parts_of_the_studio_remember_their_place() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let place = |window: &Harness<'_, App>| {
        let studio = studio(window);
        (studio.part, studio.set, studio.current, studio.is_choosing)
    };
    let scene = place(&window);
    assert_eq!(scene, (Part::Texts(Section::Story), Set::File(0), Place { file: 0, line: 1 }, false));

    click(&mut window, "Phone");
    wait_for_the_studio(&mut window);
    assert!(studio(&window).is_choosing, "the menus are chosen from their pictures");
    assert_eq!(focused(&window), "Mails, 0%");
    press(&mut window, &[Key::ArrowRight]);
    assert!(studio(&window).is_choosing, "the arrows stay in the list");
    let menu = studio(&window).set;
    press(&mut window, &[Key::Enter]);
    assert_eq!((studio(&window).set, studio(&window).is_choosing), (menu, false));
    assert_eq!(focused(&window), "Translation");
    let phone = place(&window);

    press_with(&mut window, Modifiers::COMMAND, Key::PageUp);
    press_with(&mut window, Modifiers::COMMAND, Key::PageUp);
    assert_eq!(place(&window), scene, "the story is two parts before the phone");
    press_with(&mut window, Modifiers::COMMAND, Key::PageDown);
    assert!(studio(&window).is_choosing);
    press_with(&mut window, Modifiers::COMMAND, Key::PageDown);
    assert_eq!(place(&window), phone);

    // The way back says where it goes. Escape goes there and back.
    click(&mut window, "Phone screens");
    assert!(studio(&window).is_choosing);
    press(&mut window, &[Key::Escape]);
    assert_eq!(place(&window), phone);
    assert_eq!(focused(&window), "Phone screens");
    // So does the key of the part that is open.
    click(&mut window, "Phone");
    assert!(studio(&window).is_choosing);
    click(&mut window, "Dialogue");
    assert_eq!(place(&window), scene);
}

/// The window of the launcher is drawn again with what is typed, and its texts can be clicked too.
#[test]
fn the_launcher_is_translated_on_its_pages() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let places = |window: &Harness<'_, App>, original: &str| {
        let project = &studio(window).project;
        let found = project.search(original).into_iter().filter(|&place| project.original(place).text == original);
        found.filter(|&place| project.section_of(place) == Section::Launcher).collect::<Vec<_>>()
    };
    click(&mut window, "Launcher");
    wait_for_the_studio(&mut window);
    assert_eq!(focused(&window), "First page, 0%");
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    let (play, quit) = (places(&window, "Play")[0], places(&window, "Quit")[0]);
    let spot = |window: &Harness<'_, App>, text| {
        studio(window).spots().iter().find(|(place, _)| *place == text).map(|(_, spot)| *spot).unwrap()
    };
    let before = spot(&window, play);
    write(&mut window, "Lancer la partie");
    wait_for_the_studio(&mut window);
    assert!(spot(&window, play).width() > before.width());
    let screen = window.get_by_label("Enlarge the screen").rect().shrink(7.0);
    let at = screen.lerp_inside(spot(&window, quit).center().to_vec2());
    click_at(&mut window, at);
    assert_eq!(studio(&window).current, quit);

    // What the launcher puts in a text has to stay in it.
    let without = places(&window, "Without a button: {actions}.")[0];
    window.state_mut().studio.as_mut().unwrap().select(without);
    wait_for_the_studio(&mut window);
    write(&mut window, "Sans bouton");
    let problem =
        |window: &Harness<'_, App>| studio(window).project.line(studio(window).current).problem.as_deref().cloned();
    assert_eq!(problem(&window), Some(ProblemKind::MissingWord("{actions}")));
    write(&mut window, " : {actions}");
    assert_eq!(problem(&window), None);
}

/// The screens of the menus show each letter that is typed, and their texts can be clicked.
#[test]
fn the_menus_are_translated_on_their_screens() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let place = |file: &str, original: &str| {
        let project = &studio(&window).project;
        let file = project.file(file).unwrap();
        let count = project.documents()[file].lines.len();
        let mut places = (0..count).map(|line| Place { file, line });
        places.find(|&place| project.original(place).text == original).unwrap()
    };
    let (word, definition) = (place("tips", "IBN 5100"), place("tips", "An old computer."));
    window.state_mut().studio.as_mut().unwrap().select(word);
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).part, Part::Texts(Section::Tips));
    window.get_by_label("Term 1");

    let screen = window.get_by_label("Enlarge the screen").rect();
    let at = |window: &Harness<'_, App>, text| {
        let spots = studio(window).spots();
        let (_, spot) = spots.iter().find(|(place, _)| *place == text).unwrap();
        // Without the edge of the screen.
        screen.shrink(7.0).lerp_inside(spot.center().to_vec2())
    };
    let before = at(&window, word);
    write(&mut window, "IBN 5100, un ordinateur");
    wait_for_the_studio(&mut window);
    assert!(at(&window, word).x > before.x, "the word is longer on the screen");

    let definition_at = at(&window, definition);
    click_at(&mut window, definition_at);
    assert_eq!(studio(&window).current, definition);
    assert!(!studio(&window).is_large);
    assert_eq!(focused(&window), "Translation");
    // Elsewhere, the click enlarges the screen. There, a click on a text goes back to write it.
    click_at(&mut window, screen.left_top() + vec2(12.0, 12.0));
    assert!(studio(&window).is_large);

    // The other screens of the menu.
    press(&mut window, &[Key::Escape]);
    let count = studio(&window).screens();
    assert!(count > 1);
    let first = studio(&window).screen;
    click(&mut window, "Next screen");
    assert_eq!(studio(&window).screen, first + 1);
    assert_ne!(studio(&window).current, definition, "a text of this screen");
    click(&mut window, "Previous screen");
    assert_eq!(studio(&window).screen, first);
}

/// The pictures of the menus follow what is typed next to them.
#[test]
fn the_cards_of_the_menus_follow_the_texts() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    click(&mut window, "Glossary");
    wait_for_the_studio(&mut window);
    let before = studio(&window).card().cloned().expect("a picture on the card");
    let field = window.get_by_role_and_label(Role::MultilineTextInput, "Translation");
    field.focus();
    window.run_steps(2);
    write(&mut window, "Informatique et sciences");
    wait_for_the_studio(&mut window);
    assert!(studio(&window).is_choosing);
    assert!(studio(&window).card().unwrap().pixels() != before.pixels(), "the card still shows the former text");
}

/// What a filter keeps can be in another file than the one on the screen.
#[test]
fn a_filter_goes_on_in_the_other_files() {
    let bench = Bench::new();
    let line = |number: usize, text: &str| format!("msgctxt \"{number}\"\nmsgid \"{text}\"\nmsgstr \"…\"\n\n");
    let scene = [line(0, "“Who is it?”"), line(1, "I open the door."), line(2, "“Me.”")].concat();
    let mut window = open_the_studio(&bench, &scene, USUAL);
    let studio = window.state_mut().studio.as_mut().unwrap();
    studio.open_set(Set::File(0));
    window.run_steps(3);
    click(&mut window, "To do");
    assert!(tells(&window, "Nothing left to translate here."));
    click(&mut window, "Go to the first one");
    assert_ne!(self::studio(&window).current.file, 0);
    // Words that no text of the filter has are said to be missing from the filter only.
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.run_steps(2);
    write(&mut window, "who is");
    assert!(tells(&window, "No text in “To do” has these words."));
    click(&mut window, "Search all texts");
    window.get_by_label_contains("“Who is it?”");
}

#[test]
fn leaves_an_unreadable_file_alone() {
    const BROKEN: &str = "msgctxt \"0\"\nmsgid \"“Who is it?”\nmsgstr \"“Qui est là ?”\"\n";
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, BROKEN, USUAL);
    assert_ne!(self::studio(&window).current.file, 0, "nothing can be done there");
    assert_eq!(self::studio(&window).progress_of(Set::File(0)).wrong, 1);
    let studio = window.state_mut().studio.as_mut().unwrap();
    studio.open_set(Set::File(0));
    window.run_steps(3);
    assert!(window.query_all_by_label("Unreadable file").count() > 0);
    assert!(tells(&window, "lacks a quote"));
    window.get_by_label_contains("SG00_01.po:2");
    assert!(window.query_by_role(Role::MultilineTextInput).is_none(), "nothing can be written over it");
    // The keyboard goes along the texts, and on the button if a filter keeps none of them.
    assert_eq!(focused(&window), "1, Unreadable file, Rintaro “Who is it?”");
    click(&mut window, "Problems");
    assert_eq!(self::studio(&window).rows, [Place { file: 0, line: 0 }]);
    click(&mut window, "To do");
    assert!(tells(&window, "texts are elsewhere in the game."));
    let studio = window.state_mut().studio.as_mut().unwrap();
    studio.open_set(Set::File(0));
    window.run_steps(3);
    assert_eq!(focused(&window), "Open the folder");
    window.run_steps(12);
    assert_eq!(bench.folder.read("Esperanto/text/story/SG00_01.po"), BROKEN.as_bytes());
}

#[test]
fn does_not_close_over_texts_that_cannot_be_saved() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let texts = bench.folder.path.join("Esperanto/text");
    let aside = bench.folder.path.join("aside");
    write(&mut window, "J’ouvre.");
    // A file takes the place of the folder of the texts.
    insist(|| std::fs::rename(&texts, &aside));
    std::fs::write(&texts, "").unwrap();
    assert!(is_kept_open(&mut window));
    window.get_by_label("If you quit now, 1 text is lost.");
    std::fs::remove_file(&texts).unwrap();
    insist(|| std::fs::rename(&aside, &texts));
    click(&mut window, "Try again");
    assert!(window.state().dialog.is_none());
    let scene = String::from_utf8(bench.folder.read("Esperanto/text/story/SG00_01.po")).unwrap();
    assert!(scene.contains("msgstr \"J’ouvre.\""));
}

/// Whoever drops something looks at where it goes.
#[test]
fn takes_what_is_dropped() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Start a translation…");
    write(&mut window, "STEINS;GATE in Lojban");
    drop_on(&mut window, &translation.path);
    settle(&mut window);
    assert!(window.state().dialog.is_none());
    window.get_by_label_contains("Esperanto, ");
    assert_eq!(window.state().form.as_ref().unwrap().name, "STEINS;GATE in Lojban", "for the next time");

    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    click(&mut window, "Door, 0 of 2 translated");
    click(&mut window, "Save as a PNG");
    click(&mut window, "Close");
    let picture = translation.path.join("originals/system/SIGN.png");
    choose_in_the_menu(&mut window, "Notes…");
    drop_on(&mut window, &picture);
    press(&mut window, &[Key::Escape]);
    window.get_by_label("Door, 0 of 2 translated");
    drop_on(&mut window, &picture);
    window.get_by_label("Door, Replaced");

    // The drawing is kept until it can come back.
    click(&mut window, "Restore the original");
    let in_the_way = translation.path.join("images/system/SIGN.tmp");
    std::fs::create_dir_all(&in_the_way).unwrap();
    click(&mut window, "Put yours back");
    assert!(tells(&window, "Your picture could not be put back"));
    insist(|| std::fs::remove_dir(&in_the_way));
    click(&mut window, "Try again");
    window.get_by_label("Door, Replaced");
}

#[test]
fn the_words_of_a_picture_are_accepted_next_to_it() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let studio = window.state_mut().studio.as_mut().unwrap();
    let word = studio.project.words_in("system/SIGN")[0];
    studio.write(word, "Mot", true);
    let original = studio.project.original(word).text.to_owned();
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    click(&mut window, "Door, 0 of 2 translated, 1 to review");
    window.get_by_role_and_label(Role::Switch, &format!("To review, {original}")).click();
    window.run_steps(3);
    window.get_by_label("Door, 1 of 2 translated");
}

/// The screen shows where the words of a picture are. A click on them goes to their field.
#[test]
fn the_words_of_a_picture_are_found_on_the_screen() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    click(&mut window, "Door, 0 of 2 translated");
    wait_for_the_studio(&mut window);
    let screen = window.get_by_label("Enlarge the screen").rect().shrink(7.0);
    let words = studio(&window).project.words_in("system/SIGN").to_vec();
    assert_eq!(words.len(), 2);
    for word in words.into_iter().rev() {
        let spots = studio(&window).spots();
        let (_, spot) = spots.iter().find(|(place, _)| *place == word).unwrap();
        let place = screen.lerp_inside(spot.center().to_vec2());
        click_at(&mut window, place);
        assert_eq!(focused(&window), studio(&window).project.original(word).text);
    }
    assert!(!studio(&window).is_large);
}

/// A text that no screen shows says in which pictures it is.
#[test]
fn a_text_names_its_pictures() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let studio = window.state_mut().studio.as_mut().unwrap();
    studio.select(studio.project.words_in("system/SIGN")[0]);
    wait_for_the_studio(&mut window);
    window.get_by_label("Drawn in the picture “Door”");
}

/// The game cannot be read for a while: another program works on it, or its disk is away.
#[test]
fn a_look_that_fails_is_forgotten_after_a_good_one() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Install");
    settle(&mut window);
    // The patcher believes that it wrote an archive that nobody can read: a folder.
    let archive = bench.game.root().join("USRDIR/other.mpk");
    std::fs::create_dir(&archive).unwrap();
    let record = bench.game.root().join("SteinsGatePatcher/installed.toml");
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, text.replacen("name = \"script\"", "name = \"other\"", 1)).unwrap();
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    window.get_by_label("other.mpk cannot be read or written");
    insist(|| std::fs::remove_dir(&archive));
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    assert!(window.query_by_label("other.mpk cannot be read or written").is_none());
}

/// During the work, what would be in its way is out of use, and the rest is not.
#[test]
fn some_actions_wait_for_the_end_of_the_work() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), vec2(760.0, 560.0), true);
    settle(&mut window);
    let mut app = std::mem::replace(window.state_mut(), bench.app(Language::English, vec![]));
    app.asked = Some(Job::Restore(bench.game.clone()));
    // This window only shows the state it is given: the work never starts.
    let mut window = open(app, vec2(760.0, 560.0), false);
    window.run_steps(3);
    let is_off = |window: &Harness<'_, App>, label: &str| window.get_by_label(label).accesskit_node().is_disabled();
    assert!(["Add", "Edit the texts", "Install"].iter().all(|label| is_off(&window, label)));
    click(&mut window, "Add");
    assert!(window.query_by_label("Choose a .sgpatch file…").is_none());
    click(&mut window, "More actions");
    assert!(is_off(&window, "Remove from the list"));
    assert!(!is_off(&window, "Open the folder"));
}

/// With the keyboard, what is longer than its room goes by pages.
#[test]
fn a_long_text_goes_by_pages() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    choose_in_the_menu(&mut window, "Notes…");
    write(&mut window, &"Okabe says tu.\n".repeat(60));
    window.run_steps(4);
    let top = |window: &Harness<'_, App>| {
        window.get_by(|node| node.is_focused() && node.role() == Role::MultilineTextInput).rect().top()
    };
    let end = top(&window);
    press(&mut window, &[Key::PageUp]);
    let above = top(&window);
    assert!(above > end + 100.0, "{above} is not above {end}");
    press(&mut window, &[Key::PageDown]);
    assert!(top(&window) < above - 100.0);
}

/// There is nothing else in the file that people download.
#[test]
fn shows_the_licenses_of_all_that_is_in_the_program() {
    let bench = Bench::new();
    for language in Language::ALL {
        let mut window = open(bench.app(language, vec![]), SMALLEST, true);
        settle(&mut window);
        window.get_by_label(language.about()).focus();
        press(&mut window, &[Key::Enter]);
        click(&mut window, language.licenses());
        assert_eq!(focused(&window), "SteinsGatePatcher");
        assert_named(&window);
        // How far the text is that starts with these words.
        let top = |window: &Harness<'_, App>, words: &str| {
            let starts = |node: &AccessKitNode<'_>| node.value().is_some_and(|text| text.starts_with(words));
            window.get_by(|node| node.role() == Role::Label && starts(node)).rect().top()
        };
        let start = top(&window, "GNU AFFERO GENERAL PUBLIC LICENSE\n");
        press(&mut window, &[Key::ArrowDown, Key::PageDown]);
        assert!(top(&window, "GNU AFFERO GENERAL PUBLIC LICENSE\n") < start - 100.0);

        // The words above the text choose another one, which starts from its top.
        press_with(&mut window, Modifiers::SHIFT, Key::Tab);
        let others = [(language.fonts(), "Red Hat Text, Red Hat Display\n"), (language.libraries(), "MIT License\n")];
        for (name, words) in others {
            press(&mut window, &[Key::ArrowRight]);
            assert_eq!((focused(&window).as_str(), top(&window, words)), (name, start));
        }
        // One thing at a time: the licenses, then the dialog that opened them.
        press(&mut window, &[Key::Escape]);
        window.get_by_label(language.licenses());
        press(&mut window, &[Key::Escape]);
        assert_eq!(focused(&window), language.about());
    }
}

/// On a small screen, or when everything is enlarged, what the keyboard comes on is brought into view.
#[test]
fn a_tiny_window_can_still_be_used() {
    let bench = Bench::new();
    let size = vec2(400.0, 300.0);
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), size, true);
    settle(&mut window);
    let shows = |window: &mut Harness<'_, App>, role: Role, label: &str| {
        window.get_by_role_and_label(role, label).focus();
        window.run_steps(6);
        let area = window.get_by_role_and_label(role, label).rect();
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(area), "{label}: {area:?}");
    };
    for label in ["Add", "Edit the texts", "Install"] {
        shows(&mut window, Role::Button, label);
    }
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert_eq!(focused(&window), "Reinstall");
    shows(&mut window, Role::Button, "Edit the texts");
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    for label in ["Install", "Next"] {
        shows(&mut window, Role::Button, label);
    }
    // What the bar has no room for is in its menu.
    assert!(window.query_by_label("Export…").is_none());
    shows(&mut window, Role::Button, "More actions");
    press(&mut window, &[Key::Enter]);
    shows(&mut window, Role::MenuItem, "Export…");
}

/// Moves or removes a folder that the program may be looking at: Windows refuses meanwhile.
#[track_caller]
fn insist(act: impl Fn() -> std::io::Result<()>) {
    for _ in 0..100 {
        if act().is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    act().unwrap();
}

/// Closes the window, unless something keeps it open.
fn is_kept_open(window: &mut Harness<'_, App>) -> bool {
    let viewport = window.input_mut().viewports.entry(ViewportId::ROOT).or_default();
    viewport.events.push(ViewportEvent::Close);
    window.step();
    let is_kept = window.output().viewport_output[&ViewportId::ROOT].commands.contains(&ViewportCommand::CancelClose);
    window.run_steps(3);
    is_kept
}

/// The name of what has the keyboard, for a screen reader.
fn focused(window: &Harness<'_, App>) -> String {
    window.get_by(|node| node.is_focused() && !node.is_hidden()).accesskit_node().label().unwrap_or_default()
}

/// A screen reader can tell every control.
#[track_caller]
fn assert_named(window: &Harness<'_, App>) {
    let controls = [
        Role::Button,
        Role::ListBox,
        Role::ListBoxOption,
        Role::MultilineTextInput,
        Role::RadioButton,
        Role::RadioGroup,
        Role::Switch,
        Role::Tab,
        Role::TabList,
        Role::TextInput,
    ];
    let is_nameless = |node: &AccessKitNode<'_>| {
        controls.contains(&node.role()) && node.label().is_none_or(|name| name.trim().is_empty())
    };
    assert_eq!(window.query_all_by(is_nameless).count(), 0);
}

#[test]
fn closes_without_losing_a_text() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    window.event(Event::Text("J’ouvre.".into()));
    window.step();
    assert!(!is_kept_open(&mut window));
    let scene = String::from_utf8(bench.folder.read("Esperanto/text/story/SG00_01.po")).unwrap();
    assert!(scene.contains("msgstr \"J’ouvre.\""));
}

/// What a window looks like in a given state.
struct Picture {
    name: &'static str,
    language: Language,
    size: Vec2,
    set: fn(&mut App),
    play: fn(&mut Harness<'_, App>),
}

/// The states of the patcher.
fn pictures() -> Vec<Picture> {
    use Language::{English, French};
    let still = |name, language, size, set| Picture { name, language, size, set, play: |_| {} };
    let played = |name, set, play| Picture { name, language: French, size: USUAL, set, play };
    vec![
        still("installed-fr", French, USUAL, |_| {}),
        still("installed-en", English, USUAL, |app| app.found.as_mut().unwrap().translations.truncate(2)),
        still("readme-window", English, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            found.translations.truncate(2);
            found.translations[1].1.as_mut().unwrap().edition = Edition::Japanese;
            found.state = State::Original;
        }),
        still("original-en", English, USUAL, |app| app.found.as_mut().unwrap().state = State::Original),
        still("small-fr", French, vec2(760.0, 560.0), |_| {}),
        still("large-fr", French, vec2(1920.0, 1080.0), |_| {}),
        still("failed-fr", French, USUAL, |app| app.notice = Some(Notice::Failed(Error::GameRunning))),
        still("success-fr", French, USUAL, |app| app.notice = Some(Notice::Installed)),
        still("unreadable-fr", French, USUAL, |app| {
            app.selected = Some(shared("Téléchargements/steins-gate-es-2.0.sgpatch"));
        }),
        still("other-version-fr", French, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            found.state = State::Original;
            found.translations[0].1.as_mut().unwrap().edition = Edition::Japanese;
            let error = Error::WrongEdition { wanted: Edition::Japanese, found: Edition::English };
            app.reports.insert(shared(FRENCH), Err(error));
        }),
        still("drafts-fr", French, USUAL, add_a_draft),
        still("other-draft-fr", French, USUAL, |app| {
            add_a_draft(app);
            let list = &app.found.as_ref().unwrap().translations;
            let [file, mut draft] =
                [0, 3].map(|number: usize| (list[number].0.clone(), list[number].1.as_ref().unwrap().clone()));
            draft.1.version = "0.6".into();
            app.selected = Some(file.0.clone());
            app.dialog = Some(Dialog::OtherDraft { draft, file });
        }),
        still("warnings-fr", French, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            found.state = State::Original;
            let editions = [Edition::Japanese, Edition::TraditionalChinese];
            for ((_, info), edition) in found.translations.iter_mut().zip(editions) {
                info.as_mut().unwrap().edition = edition;
            }
        }),
        still("other-language-fr", French, USUAL, |app| {
            let info = Info { edition: Edition::Japanese, ..sample("STEINS;GATE en français", "fr", "0.7") };
            let found = app.found.as_mut().unwrap();
            (found.state, found.translations[0].1) = (State::Original, Ok(info.clone()));
            app.dialog = Some(Dialog::OtherLanguage { translation: (shared(FRENCH), info), game: Edition::English });
        }),
        still("ways-fr", French, USUAL, |app| {
            app.dialog = Some(Dialog::Videos { translation: None, way: Way::Burned });
        }),
        still("readme-ways", English, USUAL, |app| {
            app.dialog = Some(Dialog::Videos { translation: None, way: Way::Burned });
        }),
        still("small-ways-en", English, SMALLEST, |app| {
            app.dialog = Some(Dialog::Videos { translation: None, way: Way::Shown });
        }),
        still("new-usual-fr", French, USUAL, |app| app.dialog = Some(Dialog::New(Form::blank()))),
        still("no-game-fr", French, USUAL, |app| app.found.as_mut().unwrap().game = None),
        still("no-translation-fr", French, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            found.translations.clear();
            found.state = State::Original;
        }),
        still("incomplete-fr", French, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            let State::Translated(installed) = &found.state else { unreachable!() };
            found.state = State::Incomplete(Some(installed.clone()));
        }),
        still("installing-fr", French, USUAL, |app| {
            let game = app.game().unwrap().clone();
            app.asked =
                Some(Job::Install(game, shared(FRENCH), sample("STEINS;GATE en français", "fr", "0.7"), Way::Burned));
        }),
        played(
            "menu-fr",
            |_| {},
            |window| {
                window.get_by_label("Ajouter").click();
                window.run_steps(3);
            },
        ),
        Picture {
            name: "small-menu-fr",
            language: French,
            size: vec2(760.0, 560.0),
            set: |_| {},
            play: |window| {
                window.get_by_label("Plus d’actions").click();
                window.run_steps(3);
            },
        },
        still("new-version-fr", French, USUAL, |app| app.update = out("0.2.0")),
        still("about-fr", French, USUAL, |app| {
            (app.update, app.dialog) = (Update::Latest, Some(Dialog::About(None)));
        }),
        still("about-new-version-fr", French, USUAL, |app| {
            (app.update, app.dialog) = (out("0.2.0"), Some(Dialog::About(None)));
        }),
        still("small-about-en", English, SMALLEST, |app| {
            (app.update, app.dialog) = (out("0.2.0"), Some(Dialog::About(None)));
        }),
        still("licenses-fr", French, USUAL, |app| app.dialog = Some(Dialog::About(Some(Work::Program)))),
        still("small-licenses-en", English, SMALLEST, |app| {
            app.dialog = Some(Dialog::About(Some(Work::Libraries)));
        }),
        still("updating-fr", French, USUAL, |app| {
            let Update::Out(release) = out("0.2.0") else { unreachable!() };
            app.asked = Some(Job::Update(release, PathBuf::new()));
        }),
        still("not-updated-fr", French, USUAL, |app| app.notice = Some(Notice::NotUpdated(Failure::Broken))),
        still("to-review-fr", French, USUAL, find_problems),
        played("problems-fr", find_problems, |window| {
            window.get_by_label("3 problèmes").click();
            window.run_steps(3);
        }),
        played(
            "keyboard-fr",
            |_| {},
            |window| {
                for _ in 0..3 {
                    window.key_press(Key::Tab);
                    window.run_steps(2);
                }
            },
        ),
    ]
}

/// Writes a picture of each state of the window in `$SGP_PICTURES`, or only those named in `$SGP_ONLY`.
#[test]
#[ignore = "pictures to look at"]
fn pictures_of_the_window() {
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let bench = Bench::new();
    let only = std::env::var("SGP_ONLY").unwrap_or_default();
    // One after the other: the Vulkan loader does not stand several of them starting together.
    let is_wanted = |picture: &Picture| only.is_empty() || only.split(',').any(|name| name == picture.name);
    for picture in pictures().iter().filter(|picture| is_wanted(picture)) {
        let mut window = open_as(&bench, picture);
        window.render().unwrap().save(folder.join(format!("{}.png", picture.name))).unwrap();
    }
}

/// A window in the state of a picture.
fn open_as(bench: &Bench, picture: &Picture) -> Harness<'static, App> {
    open_as_at(bench, picture, 0.25)
}

/// The same, for someone whose hands have this pace.
fn open_as_at(bench: &Bench, picture: &Picture, pace: f32) -> Harness<'static, App> {
    let french = sample("STEINS;GATE en français", "fr", "0.7");
    let brazilian = "Téléchargements/steins-gate-pt-br-1.2.sgpatch";
    let spanish = "Téléchargements/steins-gate-es-2.0.sgpatch";
    let list = [FRENCH, brazilian, spanish, DRAFT].map(|path| shared(path).path);
    let mut app = bench.app(picture.language, list.to_vec());
    app.found = Some(Found {
        game: Some(testing::game_at(r"C:\Program Files (x86)\Steam\steamapps\common\STEINS;GATE")),
        edition: Some(Edition::English),
        state: State::Translated(Installed {
            translation: french.clone(),
            share: 0.571_046,
            source: None,
            content: None,
            launcher: None,
            way: None,
        }),
        translations: vec![
            (shared(FRENCH), Ok(french)),
            (shared(brazilian), Ok(sample("Tradução brasileira", "pt-BR", "1.2"))),
            (shared(spanish), Err(Error::NewerFormat("patch.toml".into()))),
        ],
        seen: HashMap::new(),
    });
    let share = |translated| Coverage { translated, total: 1000 };
    let sections = vec![
        (Section::Story, share(642)),
        (Section::Interface, share(1000)),
        (Section::Phone, share(903)),
        (Section::Tips, share(0)),
        (Section::Boards, share(310)),
    ];
    app.selected = Some(shared(FRENCH));
    let report = |sections| Ok(Report { sections, pictures: 12, ..Report::default() });
    let draft: Vec<_> = sections.iter().map(|&(section, _)| (section, share(1000))).collect();
    app.reports.insert(shared(FRENCH), report(sections));
    app.reports.insert(at_home(DRAFT), report(draft));
    (picture.set)(&mut app);
    let mut window = open_at(app, picture.size, false, pace);
    while !window.state().meter.is_drawn() {
        window.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    // Long enough for the tubes to light up.
    window.run_steps(12);
    (picture.play)(&mut window);
    window
}

/// A picture of the studio: what to do before it is taken.
struct Scene {
    name: &'static str,
    language: Language,
    size: Vec2,
    play: fn(&mut Harness<'_, App>),
}

/// Pictures of the studio with the installed game, for a copy of the translation in `$SGP_TRANSLATION`.
#[test]
#[ignore = "pictures to look at, reads the installed game"]
fn pictures_of_the_studio() {
    use Language::{English, French};
    let Some(source) = std::env::var_os("SGP_TRANSLATION").map(PathBuf::from) else { return };
    let game = match std::env::var_os("STEINSGATE_DIR") {
        Some(folder) => Game::open(folder.as_ref()).unwrap(),
        None => Game::find().expect("the game is not installed"),
    };
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let only = std::env::var("SGP_ONLY").unwrap_or_default();
    let large = vec2(1280.0, 800.0);
    let scene = |name, language, size, play| Scene { name, language, size, play };
    let scenes = [
        scene("studio-fr", French, large, |window| go_to(window, "SG00_01", 18)),
        scene("readme-studio", English, large, |window| {
            go_to(window, "SG00_01", 18);
            window.remove_cursor();
        }),
        scene("readme-menus", English, large, |window| {
            window.get_by_label("Menus").click();
            window.run_steps(4);
            window.remove_cursor();
        }),
        scene("readme-phone", English, large, |window| {
            open_a_menu(window, "Phone", "Phone menu");
            window.run_steps(4);
            window.remove_cursor();
        }),
        scene("readme-videos", English, large, |window| {
            open_a_line(window, 0);
            window.state_mut().studio.as_mut().unwrap().videos.booth().unwrap().go_to(60);
            wait_for_the_studio(window);
            window.remove_cursor();
        }),
        scene("studio-usual-fr", French, USUAL, |_| {}),
        scene("studio-small-fr", French, vec2(760.0, 560.0), |_| {}),
        scene("studio-large-en", English, vec2(1920.0, 1080.0), |_| {}),
        scene("studio-problem-fr", French, large, |window| {
            go_to(window, "SG00_01", 18);
            let text = "« Quoi !? {tip}L’Organisation est déjà en mouvement !? »";
            let studio = window.state_mut().studio.as_mut().unwrap();
            studio.write(studio.current, text, true);
        }),
        scene("studio-files-fr", French, large, |window| window.get_by_label("Tous les chapitres").click()),
        scene("studio-menus-fr", French, large, |window| window.get_by_label("Menus").click()),
        scene("studio-menus-usual-fr", French, USUAL, |window| window.get_by_label("Menus").click()),
        scene("studio-menus-small-fr", French, vec2(640.0, 420.0), |window| window.get_by_label("Menus").click()),
        scene("studio-menus-large-en", English, vec2(1920.0, 1080.0), |window| window.get_by_label("Menus").click()),
        scene("studio-menu-of-the-game-fr", French, large, |window| open_a_menu(window, "Menus", "Menu en jeu")),
        scene("studio-menu-small-fr", French, vec2(640.0, 420.0), |window| open_a_menu(window, "Menus", "Menu en jeu")),
        scene("studio-menu-pointed-fr", French, large, |window| {
            open_a_menu(window, "Menus", "Options");
            wait_for_the_studio(window);
            let screen = window.get_by_label("Agrandir l’écran").rect();
            window.hover_at(screen.lerp_inside(vec2(0.3, 0.42)));
        }),
        scene("studio-phone-fr", French, large, |window| window.get_by_label("Téléphone").click()),
        scene("studio-glossary-fr", French, large, |window| window.get_by_label("Glossaire").click()),
        scene("studio-boards-fr", French, large, |window| window.get_by_label("Forums").click()),
        scene("studio-page-fr", French, large, |window| open_a_menu(window, "Forums", "Page 1")),
        scene("studio-launcher-fr", French, large, |window| window.get_by_label("Launcher").click()),
        scene("studio-launcher-home-fr", French, large, |window| open_a_menu(window, "Launcher", "Accueil")),
        scene("studio-launcher-controller-fr", French, large, |window| {
            open_a_menu(window, "Launcher", "Réglages de la manette");
        }),
        scene("studio-search-fr", French, large, |window| {
            let studio = window.state_mut().studio.as_mut().unwrap();
            studio.words = "organisation".into();
            studio.search();
        }),
        scene("studio-tips-fr", French, large, |window| go_to(window, "tips", 0)),
        scene("studio-mails-fr", French, large, |window| go_to(window, "phone/mails", 0)),
        scene("studio-words-fr", French, large, |window| go_to(window, "pictures", 0)),
        scene("studio-names-fr", French, large, |window| go_to(window, "names", 0)),
        scene("studio-pictures-fr", French, large, |window| window.get_by_label("Images").click()),
        scene("studio-pictures-small-fr", French, vec2(760.0, 560.0), |window| window.get_by_label("Images").click()),
        scene("studio-scenes-fr", French, large, |window| {
            window.get_by_label("Images").click();
            window.run_steps(3);
            window.get_by_label("Toutes").click();
        }),
        scene("studio-menu-fr", French, large, open_the_menu),
        scene("studio-details-fr", French, large, |window| {
            open_the_menu(window);
            window.run_steps(3);
            window.get_by_label("Fiche de la traduction…").click();
        }),
        scene("studio-notes-fr", French, large, |window| {
            open_the_menu(window);
            window.run_steps(3);
            window.get_by_label("Notes…").click();
        }),
        scene("studio-agent-fr", French, large, |window| {
            open_the_menu(window);
            window.run_steps(3);
            window.get_by_label("Traduire avec un agent IA…").click();
        }),
        scene("studio-discord-fr", French, large, |window| {
            open_the_menu(window);
            window.run_steps(3);
            window.get_by_label("Discord…").click();
        }),
        scene("videos-list-fr", French, HD, |window| window.get_by_label("Vidéos").click()),
        scene("videos-empty-fr", French, HD, |window| {
            let studio = window.state_mut().studio.as_mut().unwrap();
            studio.open(Part::Videos);
            let is_the_title = |&&row: &&usize| studio.videos.reel(row).movie.name == "title";
            let title = *studio.videos.rows.iter().find(is_the_title).unwrap();
            studio.videos.open_lines(title);
        }),
        scene("videos-line-fr", French, HD, |window| open_a_line(window, 2)),
        scene("videos-line-en", English, HD, |window| open_a_line(window, 2)),
        scene("videos-line-middle-fr", French, vec2(980.0, 720.0), |window| open_a_line(window, 2)),
        scene("videos-line-high-fr", French, vec2(640.0, 720.0), |window| open_a_line(window, 2)),
        scene("videos-line-small-en", English, vec2(640.0, 420.0), |window| open_a_line(window, 2)),
        scene("videos-line-menu-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Autres actions sur la ligne");
        }),
        scene("videos-style-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Style");
        }),
        scene("videos-style-small-en", English, vec2(640.0, 420.0), |window| {
            open_a_line(window, 2);
            click(window, "Style");
        }),
        scene("videos-place-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Place");
        }),
        scene("videos-place-small-fr", French, vec2(640.0, 420.0), |window| {
            open_a_line(window, 2);
            click(window, "Place");
        }),
        scene("videos-options-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Affichage et vitesse");
        }),
        scene("videos-keys-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Affichage et vitesse");
            click(window, "Raccourcis clavier");
        }),
        scene("videos-keys-small-en", English, vec2(640.0, 420.0), |window| {
            open_a_line(window, 2);
            click(window, "Display and speed");
            click(window, "Keyboard shortcuts");
        }),
        scene("videos-images-fr", French, HD, |window| {
            open_a_line(window, 2);
            window.get_by_role_and_label(Role::RadioButton, "Images").click();
        }),
        scene("videos-style-keys-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Style");
            window.get_by_role_and_label(Role::RadioGroup, "Fond").get_by_label("Blanc").click();
            window.run_steps(4);
            for setting in ["Fond", "Opacité"] {
                window
                    .get_by_role_and_label(Role::CheckBox, &format!("{setting}\u{a0}: réglage à cette image"))
                    .click();
                window.run_steps(4);
            }
        }),
        scene("videos-place-keys-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Place");
            window.get_by_role_and_label(Role::CheckBox, "Place\u{a0}: réglage à cette image").click();
        }),
        scene("videos-box-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Style");
            window.get_by_role_and_label(Role::RadioGroup, "Fond").get_by_label("Blanc").click();
            window.run_steps(4);
            press(window, &[Key::Escape]);
            let picture = window.get_by_label("Texte à l’écran").rect();
            window.hover_at(picture.center_bottom() - vec2(0.0, picture.height() * 0.1));
        }),
        scene("videos-draw-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Dessin");
        }),
        scene("videos-shape-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Dessin");
            click(window, "Trait");
            pull_across(window, "Dessin à l’écran");
            click(window, "Nombres");
        }),
        scene("videos-dropper-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Dessin");
            click(window, "Prendre une couleur dans la vidéo");
            let picture = window.get_by_label("Dessin à l’écran").rect();
            window.hover_at(picture.lerp_inside(vec2(0.3, 0.4)));
        }),
        scene("videos-follow-fr", French, HD, |window| {
            follow_the_phone(window);
            window.hover_at(window.get_by_label("Suivi à l’écran").rect().lerp_inside(vec2(0.5, 0.6)));
        }),
        scene("videos-follow-small-fr", French, vec2(640.0, 420.0), follow_the_phone),
        scene("videos-corner-fr", French, HD, |window| {
            follow_the_phone(window);
            let picture = window.get_by_label("Suivi à l’écran").rect();
            window.drag_at(picture.lerp_inside(vec2(0.658, 0.785)));
            window.run_steps(2);
            window.hover_at(picture.lerp_inside(vec2(0.66, 0.77)));
        }),
        scene("videos-corners-fr", French, HD, |window| {
            follow_the_phone(window);
            click(window, "Coins");
        }),
        scene("videos-followed-fr", French, HD, |window| {
            follow_the_phone(window);
            click(window, "Terminé");
            click(window, "Place");
        }),
        scene("videos-point-fr", French, HD, follow_a_point),
        scene("videos-point-small-fr", French, vec2(640.0, 420.0), follow_a_point),
        scene("videos-point-keys-fr", French, HD, |window| {
            write_on_the_phone(window);
            click(window, "Place");
            enter(window, "Suivre un point");
            enter(window, "Point au milieu");
            press_with(window, Modifiers::SHIFT, Key::ArrowLeft);
        }),
        scene("videos-zoom-fr", French, HD, |window| {
            follow_the_phone(window);
            click(window, "Affichage et vitesse");
            window.get_by_label("Zoom de la vidéo").focus();
            press(window, &[Key::ArrowRight; 16]);
            press(window, &[Key::Escape]);
        }),
        scene("videos-late-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Affichage et vitesse");
            window.get_by_role_and_label(Role::RadioButton, "En retard").click();
        }),
        scene("videos-large-fr", French, HD, |window| {
            open_a_line(window, 2);
            click(window, "Agrandir l’écran");
        }),
        scene("videos-drag-fr", French, HD, |window| {
            open_a_line(window, 2);
            let picture = window.get_by_label("Texte à l’écran").rect();
            let words = picture.center_bottom() - vec2(0.0, picture.height() * 0.1);
            window.drag_at(words);
            window.run_steps(2);
            window.hover_at(words - vec2(60.0, 80.0));
            window.run_steps(2);
        }),
        scene("new-fr", French, USUAL, ask_for_a_new_translation),
        scene("new-languages-fr", French, USUAL, |window| {
            ask_for_a_new_translation(window);
            window.run_steps(3);
            window.get_by_label("Langues courantes").click();
        }),
    ];
    for Scene { name, language, size, play } in scenes {
        if !only.is_empty() && !only.split(',').any(|wanted| wanted == name) {
            continue;
        }
        // What a scene writes is not for the next one.
        let (copy, data) = (Folder::temporary(), Folder::temporary());
        copy_folder(&source, &copy.path);
        let mut config = Config::default();
        config.language = Some(language);
        config.game = Some(game.root().to_owned());
        config.translations = vec![copy.path.clone()];
        config.drafts = data.path.join("drafts");
        let mut window = open(App::new(config), size, true);
        settle(&mut window);
        window.get_by_label(language.edit()).click();
        wait_for_the_studio(&mut window);
        play(&mut window);
        window.run_steps(4);
        wait_for_the_studio(&mut window);
        window.render().unwrap().save(folder.join(format!("{name}.png"))).unwrap();
    }
}

/// The size of a small screen.
const HD: Vec2 = vec2(1280.0, 720.0);

/// Writes a line over the message that a phone sends, in one of the videos.
fn write_on_the_phone(window: &mut Harness<'_, App>) {
    let studio = window.state_mut().studio.as_mut().unwrap();
    studio.open(Part::Videos);
    let videos = &mut studio.videos;
    let row = *videos.rows.iter().find(|&&row| videos.reel(row).movie.name == "imv005").unwrap();
    videos.open_lines(row);
    for image in [40, 60] {
        wait_for_the_studio(window);
        window.state_mut().studio.as_mut().unwrap().videos.booth().unwrap().go_to(image);
        wait_for_the_studio(window);
        if image == 40 {
            click(window, "Nouvelle ligne");
            write(window, "{pos 960 532}{size 46}{color #e81010}{box #ffffff}Envoi du mail…");
        }
    }
}

/// The line goes with the screen of the phone.
fn follow_the_phone(window: &mut Harness<'_, App>) {
    write_on_the_phone(window);
    click(window, "Place");
    enter(window, "Suivre une surface");
    let picture = window.get_by_label("Suivi à l’écran").rect();
    let [from, to] = [(659.0, 86.0), (1264.0, 848.0)].map(|(x, y)| picture.lerp_inside(vec2(x / 1920.0, y / 1080.0)));
    drag_at(window, from, to, Modifiers::NONE);
    click(window, "Suivre");
    wait_until(window, |window| window.query_by_label("Arrêter").is_none());
}

/// The line goes with a corner of that screen.
fn follow_a_point(window: &mut Harness<'_, App>) {
    write_on_the_phone(window);
    click(window, "Place");
    enter(window, "Suivre un point");
    let place = window.get_by_label("Suivi à l’écran").rect().lerp_inside(vec2(0.343, 0.08));
    click_at(window, place);
    wait_until(window, |window| window.query_by_label("Arrêter").is_none());
}

/// Opens a line of the first video that has some, a little after its start.
fn open_a_line(window: &mut Harness<'_, App>, line: usize) {
    let studio = window.state_mut().studio.as_mut().unwrap();
    studio.open(Part::Videos);
    // Without the list, nothing waits for the thumbnails of all the videos.
    studio.videos.open_lines(studio.videos.current);
    wait_for_the_studio(window);
    let rows: Vec<_> = window.get_by_role(Role::ListBox).query_all_by_role(Role::ListBoxOption).collect();
    rows[line].click();
    drop(rows);
    window.run_steps(4);
    let booth = window.state_mut().studio.as_mut().unwrap().videos.booth().unwrap();
    let image = booth.image() + 35;
    booth.go_to(image);
    wait_for_the_studio(window);
}

fn ask_for_a_new_translation(window: &mut Harness<'_, App>) {
    window.get_by_label("Retour aux traductions").click();
    window.run_steps(30);
    window.get_by_label("Ajouter").click();
    window.run_steps(3);
    window.get_by_label("Commencer une traduction…").click();
}

/// Opens the menu at the top of the studio.
fn open_the_menu(window: &mut Harness<'_, App>) {
    window.get_by_label("Plus d’actions").click();
}

/// Shows a text of a file.
fn go_to(window: &mut Harness<'_, App>, file: &str, line: usize) {
    let studio = window.state_mut().studio.as_mut().unwrap();
    let file = studio.project.file(file).unwrap();
    let place = Place { file, line };
    studio.open_set(studio.set_of(place));
    studio.select(place);
}

/// Opens the texts of a menu of a part.
fn open_a_menu(window: &mut Harness<'_, App>, part: &str, name: &str) {
    window.get_by_label(part).click();
    window.run_steps(4);
    let is_card = |node: &AccessKitNode<'_>| {
        node.role() == Role::ListBoxOption && node.label().is_some_and(|label| label.starts_with(&format!("{name}, ")))
    };
    window.get_by(is_card).click();
}

/// Runs until the studio is open and has drawn everything. Behind the patcher, it has nothing to draw.
fn wait_for_the_studio(window: &mut Harness<'_, App>) {
    for _ in 0..12000 {
        window.step();
        let app = window.state_mut();
        let is_in_studio = app.is_in_studio;
        let is_drawn = app.studio.as_mut().is_some_and(|studio| studio.is_drawn() || !is_in_studio);
        if app.meter.is_drawn() && is_drawn && app.work().is_none() {
            window.run_steps(90);
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the studio never opens");
}

/// Pulls the current tool across the middle of the video.
fn pull_across(window: &mut Harness<'_, App>, picture: &str) {
    let picture = window.get_by_label(picture).rect();
    let [from, to] = [(0.3, 0.3), (0.7, 0.6)].map(|(x, y)| picture.lerp_inside(vec2(x, y)));
    drag_at(window, from, to, Modifiers::NONE);
}

/// Goes through what the studio shows: its parts, their texts, its messages and its dialogs.
fn visit_the_studio(window: &mut Harness<'_, App>, look: impl Fn(&mut Harness<'_, App>, &str)) {
    let look = |window: &mut Harness<'_, App>, name: &str| {
        wait_for_the_studio(window);
        look(window, name);
    };
    look(window, "a dialogue");
    write(window, "J’ouvre.");
    look(window, "a translated text");
    write(window, "{tip}");
    look(window, "a text with a problem");
    for part in ["Menus", "Phone", "Glossary", "Forums", "Launcher", "Pictures"] {
        click(window, part);
        look(window, part);
        window.get_by_role(Role::ListBox).focus();
        press(window, &[Key::ArrowDown, Key::Enter]);
        look(window, &format!("the texts of {part}"));
    }
    click(window, "Videos");
    look(window, "Videos");
    press_with(window, Modifiers::COMMAND, Key::F);
    write(window, "prologue01");
    press(window, &[Key::Enter]);
    look(window, "a video without a line");
    click(window, "New line");
    write(window, "{color #ffd24a}Tuturu!{/color}");
    look(window, "a line of a video");
    window.get_by_role_and_label(Role::TextInput, "Start").focus();
    look(window, "the start of a line");
    click(window, "More actions on the line");
    look(window, "what can be done with a line");
    click(window, "Versions of the game");
    look(window, "the versions of a line");
    press(window, &[Key::Escape]);
    click(window, "Style");
    look(window, "the style of a line");
    window.get_by_role_and_label(Role::RadioGroup, "Background").get_by_label("Blue").click();
    window.run_steps(4);
    window.get_by_role_and_label(Role::CheckBox, "Background: key at this image").click();
    look(window, "the box of a line");
    press(window, &[Key::Escape]);
    click(window, "Place");
    look(window, "the place of a line");
    for setting in ["Place", "Angle"] {
        window.get_by_role_and_label(Role::CheckBox, &format!("{setting}: key at this image")).click();
        window.run_steps(4);
    }
    look(window, "the keys of a place");
    press(window, &[Key::Escape]);
    window.get_by_label("Text on the screen").focus();
    look(window, "the text on the screen");
    click(window, "Draw");
    look(window, "the tools that draw");
    click(window, "Stroke");
    pull_across(window, "Drawing on the screen");
    look(window, "a shape");
    click(window, "Numbers");
    look(window, "the numbers of a shape");
    window.get_by_role_and_label(Role::CheckBox, "Angle: key at this image").click();
    look(window, "a key of a shape");
    press(window, &[Key::Escape]);
    click(window, "More actions on the shape");
    look(window, "what can be done with a shape");
    press(window, &[Key::Escape]);
    click(window, "Take a color in the video");
    look(window, "a color to take");
    press(window, &[Key::Escape]);
    click(window, "Free shape");
    look(window, "a free shape");
    click(window, "Done");
    click(window, "To review");
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run_steps(2);
    write(window, "{bold}A line with a tag that does not exist, and with a lot of words.");
    look(window, "a line with a problem");
    window.get_by_role_and_label(Role::Button, "Volume").click();
    look(window, "the volume");
    click(window, "Audio output");
    look(window, "the audio outputs");
    press(window, &[Key::Escape]);
    click(window, "Display and speed");
    window.get_by_role_and_label(Role::RadioButton, "Late").click();
    window.run_steps(3);
    window.get_by_label("Zoom on the video").focus();
    press(window, &[Key::End]);
    look(window, "how a video shows");
    click(window, "Keyboard shortcuts");
    look(window, "the keys of a video");
    press(window, &[Key::Escape]);
    click(window, "Enlarge the screen");
    look(window, "a large video");
    press(window, &[Key::Escape]);
    click(window, "List of videos");
    press_with(window, Modifiers::COMMAND, Key::F);
    press_with(window, Modifiers::COMMAND, Key::A);
    write(window, "imv005");
    press(window, &[Key::Enter]);
    click(window, "New line");
    write(window, "D-Mail");
    click(window, "Place");
    enter(window, "Track a surface");
    pull_across(window, "Tracking on the screen");
    look(window, "a surface to track");
    click(window, "Track");
    wait_until(window, |window| window.query_by_label("Stop").is_none());
    look(window, "a surface that is lost");
    window.get_by_label("Track again");
    click(window, "Corners");
    look(window, "the corners of a surface");
    press(window, &[Key::Escape]);
    click(window, "More actions on the tracking");
    look(window, "what can be done with what is tracked");
    press(window, &[Key::Escape]);
    click(window, "Done");
    click(window, "Place");
    look(window, "the place of a line with a surface");
    enter(window, "Stop tracking");
    enter(window, "Track a point");
    look(window, "a point to track");
    enter(window, "Point in the middle");
    look(window, "a point that the arrows move");
    let place = window.get_by_label("Tracking on the screen").rect().lerp_inside(vec2(0.5, 0.4));
    for name in ["a point on a plain image", "a point that is lost"] {
        click_at(window, place);
        wait_until(window, |window| window.query_by_label("Stop").is_none());
        look(window, name);
        window.get_by_label("Place in the video").focus();
        press(window, &[Key::Home]);
        wait_for_the_studio(window);
    }
    click(window, "Done");
    click(window, "Pictures");
    click(window, "Save as a PNG");
    look(window, "a message");
    click(window, "Close");
    click(window, "Dialogue");
    look(window, "the last text");
    press_with(window, Modifiers::COMMAND, Key::F);
    write(window, "El Psy Kongroo");
    look(window, "a search that finds nothing");
    press(window, &[Key::Escape]);
    for dialog in ["Details…", "Notes…", "Translate with an AI agent…", "Discord…"] {
        choose_in_the_menu(window, dialog);
        look(window, dialog);
        press(window, &[Key::Escape]);
    }
    choose_in_the_menu(window, "Details…");
    press_with(window, Modifiers::COMMAND, Key::A);
    press(window, &[Key::Backspace, Key::Escape]);
    assert_eq!(focused(window), "Name Write a name.");
    look(window, "the details without a name");
    press(window, &[Key::Escape]);
    click(window, "Enlarge the screen");
    look(window, "the large screen");
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for file in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(file.file_name());
        if file.path().is_dir() {
            copy_folder(&file.path(), &target);
        } else {
            std::fs::copy(file.path(), target).unwrap();
        }
    }
}

const FRENCH: &str = "Téléchargements/steins-gate-fr-0.7.sgpatch";
const DRAFT: &str = ".local/share/SteinsGatePatcher/drafts/steins-gate-fr";

fn at_home(path: &str) -> Location {
    Location::new(std::env::home_dir().unwrap().join(path))
}

/// The translation of a file.
fn shared(path: &str) -> Location {
    testing::file_at(at_home(path).path)
}

/// Someone writes the next version of the translation.
fn add_a_draft(app: &mut App) {
    let draft = (at_home(DRAFT), Ok(sample("STEINS;GATE en français", "fr", "0.8")));
    app.selected = Some(draft.0.clone());
    app.found.as_mut().unwrap().translations.push(draft);
}

fn sample(name: &str, language: &str, version: &str) -> Info {
    Info {
        name: name.into(),
        language: language.into(),
        version: version.into(),
        authors: vec!["Okabe".into(), "Daru".into()],
        description: "Traduit l’histoire jusqu’au chapitre 6, le téléphone et les menus.\nLe glossaire arrive avec la version 0.8.".into(),
        website: Some("https://example.org/steins-gate-fr".into()),
        edition: Edition::English,
    }
}

fn find_problems(app: &mut App) {
    let problem = |file: &str, line, kind| Problem { file: file.into(), line, kind };
    let Some(Ok(report)) = app.reports.get_mut(&shared(FRENCH)) else { unreachable!() };
    report.problems = vec![
        problem("text/story/01-prologue/SG01_02.po", 214, ProblemKind::UnknownTag("tp".into())),
        problem("images/system/TITLE.png", 0, ProblemKind::PictureSize((1920, 1080), (1280, 720))),
        problem("text/story/03-chapter-3/SG03_05.po", 88, ProblemKind::DialogueTooLong { lines: 5, room: 4 }),
    ];
}
