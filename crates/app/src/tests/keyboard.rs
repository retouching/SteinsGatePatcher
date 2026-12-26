//! What someone does without a mouse, or with one hand on the keyboard.

use eframe::egui::MissingGlyphPolicy;

use super::*;
use crate::language;

/// What Tab comes on, from the control that has the keyboard and back to it. Shift goes the other way.
#[track_caller]
fn stops(window: &mut Harness<'_, App>) -> Vec<String> {
    let start = focused(window);
    let mut round = |modifiers| {
        let mut stops = vec![start.clone()];
        loop {
            press_with(window, modifiers, Key::Tab);
            match focused(window) {
                stop if stop == start => return stops,
                stop => stops.push(stop),
            }
            assert!(stops.len() < 40, "the keyboard never comes back to {start}: {stops:?}");
        }
    };
    let (there, mut back) = (round(Modifiers::NONE), round(Modifiers::SHIFT));
    back[1..].reverse();
    assert_eq!(there, back, "the same stops both ways");
    there
}

#[test]
fn tab_goes_round_every_control() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    window.get_by_label("Add").focus();
    window.run_steps(2);
    let page = ["Add", "Esperanto, Français · 1 · draft", "Edit the texts", "More actions", "Install"];
    assert_eq!(stops(&mut window), [&page[..], &["Change the game folder…", "About", "English"]].concat());

    click(&mut window, "Add");
    click(&mut window, "Start a translation…");
    assert_eq!(stops(&mut window), ["Name", "Language", "Common languages", "Authors", "Cancel", "Start"]);
    press(&mut window, &[Key::Escape]);

    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    let bar = ["Back to the translations", "More actions", "Export…", "Install", "Dialogue"];
    let list = ["Search the whole game", "All chapters", "All", "2, To do, I open the door.", "Enlarge the screen"];
    let text = ["Translation", "Start from the original", "To review", "Next"];
    assert_eq!(stops(&mut window), [&text[..], &bar, &list].concat());
    choose_in_the_menu(&mut window, "Notes…");
    assert_eq!(stops(&mut window).len(), 2, "the notes, and the button that closes them");
}

/// What a control says shows over something else, for the keyboard only.
#[test]
fn the_words_of_a_control_are_never_in_the_way() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    // It is always on the line of the button too.
    let folder = language::short(bench.game.root());
    let edit = window.get_by_label("Edit the texts").rect().center();
    window.hover_at(edit);
    window.run_steps(2);
    let come = |window: &mut Harness<'_, App>| {
        window.get_by_label("Install").focus();
        press(window, &[Key::Tab]);
        assert_eq!(focused(window), "Change the game folder…");
        assert_eq!(shows(window, &folder), 2);
    };
    come(&mut window);
    press(&mut window, &[Key::Escape]);
    assert_eq!(shows(&window, &folder), 1, "after Escape");
    come(&mut window);
    window.hover_at(edit + vec2(1.0, 0.0));
    window.run_steps(2);
    assert_eq!(shows(&window, &folder), 1, "once the mouse moves");

    come(&mut window);
    // Which button is under the words depends on their length: each computer has its own temporary folder.
    type HasAnswered = fn(&Harness<'_, App>) -> bool;
    let buttons: [(&str, HasAnswered); 3] = [
        ("Edit the texts", |window| window.state().is_in_studio),
        ("More actions", |window| window.query_by_label("Remove from the list").is_some()),
        ("Install", |window| matches!(window.state().state(), State::Translated(_))),
    ];
    let words = places_of(&window, &folder);
    let covered = buttons.iter().find_map(|(name, has_answered)| {
        let button = window.get_by_label(name).rect();
        let shared = words.iter().map(|words| words.intersect(button)).find(Rect::is_positive)?;
        Some((name, has_answered, shared.center()))
    });
    let (name, has_answered, pos) = covered.expect("the words cover a button");
    for pressed in [true, false] {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        window.event(Event::PointerButton { pos, button, pressed, modifiers });
        window.run_steps(2);
    }
    settle(&mut window);
    assert!(has_answered(&window), "the click on {name} went to the words");
}

/// Enter does nothing on the list of the translations. On the main button, it would change the game.
#[test]
fn a_lost_keyboard_goes_to_the_list() {
    let bench = Bench::new();
    let names = ["Esperanto", "Lojban", "Volapük"];
    let translations = names.map(|name| testing::translation(&bench.folder, name, SCENE).path);
    let mut window = open(bench.app(Language::English, translations.to_vec()), USUAL, true);
    settle(&mut window);
    // The button of the menu leaves with the translation that it was for.
    window.get_by_label("More actions").focus();
    press(&mut window, &[Key::Enter]);
    click(&mut window, "Remove from the list");
    window.state_mut().notice = Some(Notice::Failed(Error::GameRunning));
    window.run_steps(2);
    window.get_by_label("Close").focus();
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert!(focused(&window).starts_with("Lojban, "), "{}", focused(&window));

    // Whoever clicks next to everything does not look for the keyboard.
    window.get_by_label("Add").focus();
    window.run_steps(2);
    click_at(&mut window, Pos2::new(500.0, 40.0));
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert_eq!(*window.state().state(), State::Original);

    // After a click on a line, the arrows go on from there.
    window.get_by_label_contains("Volapük, ").click();
    window.run_steps(4);
    press(&mut window, &[Key::ArrowUp]);
    assert_eq!(window.state().selected.as_ref().unwrap().name(), "Lojban");
}

/// In a form, the keyboard only leaves a field for another one.
#[test]
fn a_click_next_to_a_field_does_not_leave_it() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Start a translation…");
    write(&mut window, "STEINS;GATE in Esperanto");
    // The name of a field stands for it.
    let name = window.get_by_role_and_label(Role::Label, "Authors").rect().center();
    click_at(&mut window, name);
    write(&mut window, "Okabe");
    click_at(&mut window, name - vec2(0.0, 12.0));
    write(&mut window, ", Daru");
    let Some(Dialog::New(form)) = &window.state().dialog else { panic!("the form is gone") };
    assert_eq!([&*form.name, &*form.authors], ["STEINS;GATE in Esperanto", "Okabe, Daru"]);
}

#[test]
fn a_menu_opens_on_its_first_line() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), vec2(760.0, 560.0), true);
    settle(&mut window);
    // This button shows its name to the keyboard, in the same place as its menu.
    window.get_by_label("More actions").focus();
    window.run_steps(3);
    press(&mut window, &[Key::Enter]);
    assert_eq!(focused(&window), "Open the folder");
    press(&mut window, &[Key::ArrowDown]);
    assert_eq!(focused(&window), "Remove from the list");
    press(&mut window, &[Key::Escape]);
    assert_eq!(focused(&window), "More actions");
}

/// A field only follows what is typed in it. What a button wrote there is undone too.
#[test]
fn undoes_what_a_button_wrote() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let project = &studio(&window).project;
    let texts = |file: usize| (0..project.documents()[file].lines.len()).map(move |line| Place { file, line });
    let mut places = (0..project.documents().len()).flat_map(texts);
    let place = places.find(|&place| project.original(place).text.contains("{tip}")).unwrap();
    let original = project.original(place).text.to_owned();
    let written = |window: &Harness<'_, App>| studio(window).project.line(place).translation.to_string();
    for (button, expected) in [("Start from the original", original.as_str()), ("{tip}…{/tip}", "{tip}")] {
        let studio = window.state_mut().studio.as_mut().unwrap();
        studio.write(place, "J’ouvre la porte.", false);
        studio.open_set(Set::File(place.file));
        studio.browse(place);
        window.run_steps(3);
        // The keyboard has not been in the field yet.
        window.get_by_role(Role::ListBox).focus();
        window.run_steps(3);
        click(&mut window, button);
        assert!(written(&window).contains(expected), "{button}: {}", written(&window));
        press_with(&mut window, Modifiers::COMMAND, Key::Z);
        assert_eq!(written(&window), "J’ouvre la porte.", "{button}");
    }
}

#[test]
fn escape_gives_the_keyboard_back_to_the_text() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    press(&mut window, &[Key::Escape]);
    assert_eq!(focused(&window), "Translation");
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    press(&mut window, &[Key::Escape]);
    write(&mut window, "J’ouvre.");
    assert_eq!(&*studio(&window).project.line(studio(&window).current).translation, "J’ouvre.");
}

#[test]
fn a_click_in_a_field_leaves_a_menu_for_it() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    // The computer may have no font for the names of some languages.
    window.ctx.set_missing_glyph_policy(MissingGlyphPolicy::Tofu);
    click(&mut window, "Start a translation…");
    click(&mut window, "Common languages");
    assert!(window.query_by_label("Magyar").is_some());
    let name = window.get_by_role_and_label(Role::TextInput, "Name").rect();
    click_at(&mut window, name.left_center() + vec2(40.0, 0.0));
    window.run_steps(4);
    assert!(window.query_by_label("Magyar").is_none());
    write(&mut window, "Esperanto");
    let Some(Dialog::New(form)) = &window.state().dialog else { panic!("the form is gone") };
    assert_eq!(form.name, "Esperanto");
}

/// The key that chose a line of a menu is still down when the field that it opens takes the keyboard.
#[test]
fn a_key_that_is_held_down_writes_nothing() {
    for (key, text) in [(Key::Enter, None), (Key::Space, Some(" "))] {
        let bench = Bench::new();
        let mut window = open_the_studio(&bench, SCENE, USUAL);
        window.get_by_label("More actions").focus();
        press(&mut window, &[Key::Enter]);
        while focused(&window) != "Notes…" {
            press(&mut window, &[Key::ArrowDown]);
        }
        let hold = |window: &mut Harness<'_, App>, times: usize| {
            for pressed in std::iter::repeat_n(true, times).chain([false]) {
                let modifiers = Modifiers::NONE;
                window.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
                window.input_mut().events.extend(text.filter(|_| pressed).map(|text| Event::Text(text.into())));
                window.run_steps(3);
            }
        };
        hold(&mut window, 6);
        assert!(matches!(window.state().dialog, Some(Dialog::Notes)));
        assert_eq!(studio(&window).notes(), "", "{key:?}");
        // Once it was released, it writes again, held down or not.
        hold(&mut window, 3);
        assert_eq!(studio(&window).notes(), text.unwrap_or("\n").repeat(3));
    }
}

/// The button that someone pressed leaves while GitHub answers.
#[test]
fn the_keyboard_stays_in_a_dialog_that_changes() {
    let bench = Bench::new();
    for next in [Update::Latest, out("99.0")] {
        let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
        settle(&mut window);
        click(&mut window, "About");
        let (_sender, answer) = std::sync::mpsc::channel();
        for update in [Update::Looking(answer), next] {
            window.state_mut().update = update;
            window.run_steps(12);
            let has_it =
                |node: &AccessKitNode<'_>| node.is_focused() && !node.is_hidden() && node.role() != Role::Window;
            assert!(window.query_all_by(has_it).next().is_some(), "nothing has the keyboard");
        }
    }
}
