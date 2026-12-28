//! What the page of the translations does with quick hands, unexpected files and bad luck.

use eframe::egui::{Context, RawInput};

use super::buttons::boxes;
use super::*;
use crate::app::Action;
use crate::system;

/// Clicks twice on a place, as someone who opens a file does.
pub fn double_click(window: &mut Harness<'_, App>, place: Pos2) {
    window.hover_at(place);
    window.run_steps(3);
    for pressed in [true, false, true, false] {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        window.event(Event::PointerButton { pos: place, button, pressed, modifiers });
        window.run_steps(6);
    }
    window.run_steps(10);
}

/// The second click falls on the button that has just come there, and must do nothing.
#[test]
fn a_double_click_is_one_answer() {
    let bench = Bench::new();
    let names = ["Esperanto", "Lojban"];
    let translations = names.map(|name| testing::translation(&bench.folder, name, SCENE).path);
    // Real hands and a real clock: a picture of the window lasts 20 ms.
    let mut window = open_at(bench.app(Language::English, translations.to_vec()), USUAL, true, 0.02);
    settle(&mut window);
    click(&mut window, "Install");
    settle(&mut window);
    window.get_by_label_contains("Lojban, ").click();
    settle(&mut window);
    choose_in_the_menu(&mut window, "Remove from the list");
    settle(&mut window);
    let is_installed = |window: &Harness<'_, App>| matches!(window.state().state(), State::Translated(_));
    let place = window.get_by_label("Put it back").rect().center();
    double_click(&mut window, place);
    settle(&mut window);
    assert_eq!(window.state().translations().len(), 2);
    assert!(is_installed(&window), "the original came back with the second click");

    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    click(&mut window, "Enlarge the screen");
    // The button, before the screen that says the same.
    let place = window.query_all_by_label("Reduce (Esc)").next().unwrap().rect().center();
    double_click(&mut window, place);
    assert!(window.state().is_in_studio && !studio(&window).is_large);
}

/// The button that closes a dialog can stand over one of the page.
#[test]
fn a_double_click_closes_a_dialog_and_nothing_else() {
    let bench = Bench::new();
    let long = Picture {
        name: "a long list",
        language: Language::French,
        size: SMALLEST,
        set: |app| {
            app.found.as_mut().unwrap().state = State::Original;
            find_problems(app);
            let problems = app.reports.values_mut().flatten().map(|report| &mut report.problems);
            problems.for_each(|problems| *problems = vec![problems.clone(); 60].concat());
        },
        play: |window| click(window, "180 problèmes"),
    };
    let mut covered = 0;
    for height in (420..=740).step_by(40) {
        let mut window = open_as_at(&bench, &Picture { size: vec2(SMALLEST.x, height as f32), ..long }, 0.02);
        assert!(matches!(window.state().dialog, Some(Dialog::Problems)));
        let place = window.get_by_label("Fermer").rect().center();
        double_click(&mut window, place);
        let app = window.state();
        assert!(app.dialog.is_none() && app.asked.is_none(), "{height}");
        assert!(window.query_by_label("Retirer de la liste").is_none(), "{height}: the menu is open");
        covered += window.query_all_by_role(Role::Button).filter(|button| button.rect().contains(place)).count();
    }
    assert!(covered > 0, "no button was under the one that closes");
}

/// Someone whose finger stays on Enter has not read what it has just opened.
#[test]
fn a_key_that_is_held_down_answers_once() {
    let bench = Bench::new();
    let wrong = SCENE.replace("“Qui est là ?”", "“Qui {em}est là ?”");
    let translation = testing::translation(&bench.folder, "Esperanto", &wrong);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    let hold = |window: &mut Harness<'_, App>, label: &str| {
        window.get_by_label(label).focus();
        window.run_steps(2);
        for pressed in [true, true, true, true, false] {
            let (key, modifiers) = (Key::Enter, Modifiers::NONE);
            window.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
            window.run_steps(3);
        }
    };
    hold(&mut window, "1 problem");
    assert!(matches!(window.state().dialog, Some(Dialog::Problems)));
    press(&mut window, &[Key::Enter]);
    assert!(window.state().dialog.is_none());
    // In a field too, where the key would say that the form is filled in.
    click(&mut window, "Add");
    hold(&mut window, "Start a translation…");
    assert!(matches!(window.state().dialog, Some(Dialog::New(_))));
    assert_eq!(focused(&window), "Name");
}

/// Nothing is known of the computer yet: the window would be empty.
#[test]
fn a_crash_is_told_before_the_game_is_known() {
    let bench = Bench::new();
    let mut app = bench.app(Language::English, vec![]);
    app.notice = Some(Notice::Crashed);
    let mut window = open(app, USUAL, false);
    window.run_steps(3);
    window.get_by_role_and_label(Role::Heading, "SteinsGatePatcher ran into a bug");
    assert!(tells(&window, "Press F5 to look at the game again."));
}

#[test]
fn what_someone_enlarged_is_still_large_the_next_time() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    for (key, zoom) in [(Key::Plus, Some(110)), (Key::Plus, Some(120)), (Key::Minus, Some(110)), (Key::Num0, None)] {
        press_with(&mut window, Modifiers::COMMAND, key);
        assert_eq!(window.state().config.zoom, zoom, "after {key:?}");
    }
}

#[test]
fn a_window_opens_as_it_was_left() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), vec2(1200.0, 800.0), true);
    settle(&mut window);
    let leave = |window: &mut Harness<'_, App>, [is_maximized, is_minimized]: [bool; 2]| {
        let view = window.input_mut().viewports.get_mut(&ViewportId::ROOT).unwrap();
        (view.maximized, view.minimized) = (Some(is_maximized), Some(is_minimized));
        window.event(Event::WindowFocused(false));
        window.run_steps(2);
        let config = &window.state().config;
        (config.window().size(), config.window().is_maximized)
    };
    assert_eq!(leave(&mut window, [false, false]), (vec2(1200.0, 800.0), false));
    window.set_size(vec2(1920.0, 1040.0));
    assert_eq!(leave(&mut window, [true, false]), (vec2(1200.0, 800.0), true));
    // Windows says that it is not maximized anymore, but this is how it comes back.
    assert_eq!(leave(&mut window, [false, true]), (vec2(1200.0, 800.0), true));

    window.set_size(USUAL);
    window.input_mut().viewports.get_mut(&ViewportId::ROOT).unwrap().events.push(ViewportEvent::Close);
    assert_eq!(leave(&mut window, [false, false]), (USUAL, false));
    assert_eq!(window.state().config.room(), USUAL + vec2(0.0, 100.0), "as if nobody had changed it");
}

#[test]
fn every_translation_that_left_the_list_can_come_back() {
    let bench = Bench::new();
    let names = ["Esperanto", "Lojban", "Volapük"];
    let translations = names.map(|name| testing::translation(&bench.folder, name, SCENE).path);
    let mut window = open(bench.app(Language::English, translations.to_vec()), USUAL, true);
    settle(&mut window);
    for _ in 0..2 {
        choose_in_the_menu(&mut window, "Remove from the list");
        settle(&mut window);
    }
    click(&mut window, "Put them back");
    settle(&mut window);
    assert_eq!(window.state().translations().len(), 3);
}

#[test]
fn what_is_dropped_during_the_work_waits_for_its_end() {
    let bench = Bench::new();
    let [first, second] = ["Esperanto", "Lojban"].map(|name| testing::translation(&bench.folder, name, SCENE).path);
    let mut window = open(bench.app(Language::English, vec![first]), USUAL, true);
    settle(&mut window);
    let ctx = window.ctx.clone();
    window.state_mut().act(&ctx, Action::Install);
    window.step();
    // One of the two is not a translation. The other one still comes in the list.
    let wrong = bench.folder.path.join("picture.jpg");
    std::fs::write(&wrong, "hello").unwrap();
    for path in [wrong, second] {
        window.input_mut().dropped_files.push(Arc::new(Dropped(path)));
    }
    window.step();
    settle(&mut window);
    assert!(matches!(window.state().state(), State::Translated(_)));
    assert_eq!(window.state().selected.as_ref().unwrap().name(), "Lojban");
    window.get_by_label("This is not a translation");
}

/// The folder of the game is asked for, and there can be a translation in it.
#[test]
fn takes_the_folder_of_the_game() {
    let bench = Bench::new();
    let root = bench.game.root().to_owned();
    let inside = root.join("Esperanto");
    copy_folder(&testing::translation(&bench.folder, "Esperanto", SCENE).path, &inside);
    let mut config = Config::default();
    config.language = Some(Language::English);
    let mut window = open(App::new(config), USUAL, true);
    settle(&mut window);
    assert!(window.state().game().is_none(), "the tests never touch the game of this computer");
    let nothing = bench.folder.path.join("nothing");
    std::fs::create_dir(&nothing).unwrap();
    drop_on(&mut window, &nothing);
    window.get_by_label("The game was not found here");
    drop_on(&mut window, &root);
    settle(&mut window);
    assert_eq!(window.state().game().unwrap().root(), root);
    assert_eq!(window.state().translations().len(), 1);
}

/// The list of problems follows the files, down to the last one.
#[test]
fn the_list_of_problems_closes_with_the_last_one() {
    let bench = Bench::new();
    let wrong = SCENE.replace("“Qui est là ?”", "“Qui {em}est là ?”");
    let translation = testing::translation(&bench.folder, "Esperanto", &wrong);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    click(&mut window, "1 problem");
    assert!(matches!(window.state().dialog, Some(Dialog::Problems)));
    bench.folder.write("Esperanto/text/story/SG00_01.po", SCENE);
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    assert!(window.state().dialog.is_none());
}

#[test]
fn closes_without_losing_a_detail() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    choose_in_the_menu(&mut window, "Details…");
    window.get_by_label("Authors").focus();
    window.run_steps(2);
    window.event(Event::Text("Okabe".into()));
    window.step();
    assert!(!is_kept_open(&mut window));
    assert!(String::from_utf8(bench.folder.read("Esperanto/patch.toml")).unwrap().contains("Okabe"));
}

/// An orange “Reinstall” would do the opposite of what the player has just asked for.
#[test]
fn an_error_does_not_ask_to_install_again() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    let calls = |window: &Harness<'_, App>| boxes(window).1.iter().any(|case| case.is_main);
    assert!(calls(&window), "there is something to install");
    click(&mut window, "Install");
    settle(&mut window);
    assert!(!calls(&window));
    let nothing = bench.folder.path.join("nothing");
    std::fs::create_dir(&nothing).unwrap();
    window.state_mut().chosen(Choice::Game, nothing);
    window.run_steps(4);
    window.get_by_label("The game was not found here");
    window.get_by_label("Reinstall");
    assert!(!calls(&window));
}

/// During the work, the buttons of the empty pages are gray and say why.
#[test]
fn the_empty_pages_wait_too() {
    let bench = Bench::new();
    let without_a_game = vec!["Choose the game folder…"];
    let without_a_translation = vec!["Choose a .sgpatch file…", "Start a translation…", "Choose a translation folder…"];
    for (game, labels) in [(None, without_a_game), (Some(bench.game.clone()), without_a_translation)] {
        let mut app = bench.app(Language::English, vec![]);
        app.found =
            Some(Found { game, edition: None, state: State::Original, translations: vec![], seen: HashMap::new() });
        app.asked = Some(Job::Restore(bench.game.clone()));
        let mut window = open(app, USUAL, false);
        window.run_steps(3);
        for label in labels {
            window.get_by_label(label).focus();
            window.run_steps(2);
            assert_eq!(focused(&window), label, "the keyboard goes there, to read why");
            let button = window.get_by_label(label).accesskit_node();
            assert!(button.is_disabled(), "{label}");
            assert_eq!(button.description().as_deref(), Some("Wait until the work is done."), "{label}");
        }
    }
}

/// Two people who write the same draft can break its first file, and one of them has to repair it.
#[test]
fn a_draft_that_is_broken_is_for_its_author_to_repair() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let shared = testing::share(&bench.game, &translation);
    let good = bench.folder.read("Esperanto/patch.toml");
    bench.folder.write("Esperanto/patch.toml", "format = 1\n<<<<<<< HEAD\nname = \"Esperanto\"\n");
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    window.get_by_label_contains("Repair this file in a text editor, and SteinsGatePatcher reads it again by itself:");
    bench.folder.write("Esperanto/patch.toml", good);
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    window.get_by_label("Edit the texts");

    // Nobody repairs a file that comes from someone else.
    std::fs::write(&shared, "hello").unwrap();
    let mut window = open(bench.app(Language::English, vec![shared]), USUAL, true);
    settle(&mut window);
    assert_eq!(window.query_all_by_label_contains("Repair this file").count(), 0);
}

#[test]
fn a_double_click_leaves_a_menu_open() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    // A picture of the window lasts 20 ms, as on a screen.
    let mut window = open_at(bench.app(Language::English, vec![translation.path]), USUAL, true, 0.02);
    settle(&mut window);
    for (button, line) in [("Add", "Start a translation…"), ("More actions", "Open the folder")] {
        let place = window.get_by_label(button).rect().center();
        double_click(&mut window, place);
        assert!(window.query_by_label(line).is_some(), "{button}");
        press(&mut window, &[Key::Escape]);
        assert!(window.query_by_label(line).is_none(), "{button}");
        // Two clicks that are not so quick open the menu, then close it.
        for is_open in [true, false] {
            window.run_steps(40);
            click_at(&mut window, place);
            window.run_steps(4);
            assert_eq!(window.query_by_label(line).is_some(), is_open, "{button}");
        }
    }
}

/// The second click on a line of a menu falls on the list that is behind.
#[test]
fn a_double_click_in_a_menu_leaves_the_list_alone() {
    let bench = Bench::new();
    let names = ["Esperanto", "Interlingua", "Lojban", "Volapük"];
    let translations = names.map(|name| testing::translation(&bench.folder, name, SCENE).path);
    let mut window = open_at(bench.app(Language::English, translations.to_vec()), USUAL, true, 0.02);
    settle(&mut window);
    for line in ["Choose a .sgpatch file…", "Choose a translation folder…"] {
        let selected = window.state().selected.clone();
        click(&mut window, "Add");
        let place = window.get_by_label(line).rect().center();
        double_click(&mut window, place);
        assert_eq!(window.state().selected, selected, "{line}");
        window.run_steps(40);
    }
}

/// The size of the screen comes before the first picture, still without the zoom that was kept.
#[test]
fn a_kept_zoom_fits_a_small_screen() {
    let is_maximized = |ctx: &Context, screen: Vec2| {
        let mut input = RawInput::default();
        input.viewports.entry(ViewportId::ROOT).or_default().monitor_size = Some(screen / ctx.zoom_factor());
        let output = ctx.run_ui(input, |ui| system::fit_a_small_screen(ui.ctx()));
        let is_maximized =
            output.viewport_output[&ViewportId::ROOT].commands.contains(&ViewportCommand::Maximized(true));
        output.drop_without_applying_deltas();
        is_maximized
    };
    for (screen, is_small) in [(vec2(1366.0, 768.0), true), (vec2(1920.0, 1080.0), false)] {
        for zoom in [1.0, 1.5] {
            let ctx = Context::default();
            ctx.set_zoom_factor(zoom);
            system::need_room(&ctx, Config::default().room());
            assert_eq!((0..6).any(|_| is_maximized(&ctx, screen)), is_small, "{screen:?} at {zoom}");
        }
    }
}

/// What a translation starts from depends on the game that is installed.
#[test]
fn a_new_translation_says_what_it_starts_from() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    for edition in Edition::ALL {
        window.state_mut().found.as_mut().unwrap().edition = Some(edition);
        window.state_mut().dialog = Some(Dialog::New(Form::blank()));
        window.run_steps(3);
        assert_eq!(shows(&window, &Language::English.starts_from(edition)), 1);
    }
}

/// The files are those of the game in English, and the window is told that it is in another language.
#[test]
fn a_translation_made_from_another_language_asks_before_the_installation() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    let has_another_language =
        |window: &mut Harness<'_, App>| window.state_mut().found.as_mut().unwrap().edition = Some(Edition::Japanese);
    assert_eq!(shows(&window, "Français · version\u{a0}1 · from English"), 1);
    // The list says it before anyone clicks on something.
    let warns = |window: &Harness<'_, App>| {
        window.query_by_label_contains(&Language::English.better_in(Edition::English)).is_some()
    };
    assert!(!warns(&window));

    has_another_language(&mut window);
    window.run_steps(2);
    assert!(warns(&window) && window.state().dialog.is_none());
    click(&mut window, "Install");
    assert_eq!(shows(&window, &Language::English.other_language_help(Edition::English, Edition::Japanese)), 1);
    click(&mut window, "Cancel");
    settle(&mut window);
    assert!(window.state().dialog.is_none() && matches!(window.state().state(), State::Original));

    click(&mut window, "Install");
    click(&mut window, "Continue");
    settle(&mut window);
    assert!(window.state().dialog.is_none() && matches!(window.state().state(), State::Translated(_)));

    // The next versions of the same translation do not ask again.
    has_another_language(&mut window);
    window.run_steps(2);
    assert!(!warns(&window));
    let ctx = window.ctx.clone();
    window.state_mut().act(&ctx, Action::Install);
    assert!(window.state().dialog.is_none() && window.state().work().is_some());
    settle(&mut window);
}
