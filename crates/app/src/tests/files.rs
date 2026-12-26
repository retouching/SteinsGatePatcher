//! What the page says of a file, of its draft and of the game, when their texts are not the same.

use super::buttons::boxes;
use super::*;
use crate::app::Action;

const TEXTS: &str = "Esperanto/text/story/SG00_01.po";
/// A text more than in `SCENE`.
const ONE_MORE: &str = "\nmsgctxt \"1\"\nmsgid \"I open the door.\"\nmsgstr \"Another one opens.\"\n";

/// What the list says of the translations.
fn lines(window: &Harness<'_, App>) -> Vec<String> {
    let lines = window.query_all_by_role(Role::ListBoxOption);
    lines.map(|line| line.accesskit_node().label().unwrap()).collect()
}

fn select(window: &mut Harness<'_, App>, line: &str) {
    click(window, line);
    settle(window);
}

/// Opens the studio without any question.
#[track_caller]
fn edit(window: &mut Harness<'_, App>) {
    click(window, "Edit the texts");
    wait_for_the_studio(window);
    assert!(window.state().is_in_studio && window.state().dialog.is_none());
}

fn leave(window: &mut Harness<'_, App>) {
    click(window, "Back to the translations");
    settle(window);
}

/// A file for the players of the translation, as it is now. The former one stays under its name.
fn share_as(bench: &Bench, source: &Location, name: &str) -> PathBuf {
    let file = bench.folder.path.join(name);
    std::fs::rename(testing::share(&bench.game, source), &file).unwrap();
    file
}

/// Whether the page has an orange button.
fn calls(window: &Harness<'_, App>) -> bool {
    boxes(window).1.iter().any(|case| case.is_main)
}

/// The studio opens the draft of a file. What is installed on the way back is the draft too.
#[test]
fn installs_what_was_written_from_a_file() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let file = share_as(&bench, &source, "one.sgpatch");
    let mut window = open(bench.app(Language::English, vec![file]), USUAL, true);
    settle(&mut window);
    for text in ["Rintaro enters.", "Mayuri enters."] {
        select(&mut window, "Esperanto, Français · 1");
        edit(&mut window);
        press_with(&mut window, Modifiers::COMMAND, Key::A);
        write(&mut window, text);
        leave(&mut window);
        let label = if window.query_by_label("Install").is_some() { "Install" } else { "Update" };
        click(&mut window, label);
        settle(&mut window);
        assert!(testing::says(&bench.game, text), "{text}");
        assert_eq!(lines(&window), ["Esperanto, Français · 1", "Esperanto, Installed · draft"]);
        // Another day: the draft is in the list already.
        window.state_mut().studio = None;
    }
}

/// The number of the version is the same all along.
#[test]
fn a_correction_calls_for_an_update() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![source.path.clone()]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Install");
    settle(&mut window);
    window.get_by_label("Translation installed");

    // To look at the texts is not to change them.
    edit(&mut window);
    leave(&mut window);
    assert_eq!(lines(&window), ["Esperanto, Installed · draft"]);
    assert!(window.query_by_label("Reinstall").is_some() && !calls(&window));

    edit(&mut window);
    write(&mut window, "Rintaro enters.");
    leave(&mut window);
    assert!(window.query_by_label("Translation installed").is_none(), "what was written is not there");
    assert_eq!(lines(&window), ["Esperanto, Français · 1 · draft"]);
    assert!(window.query_by_label("Update").is_some() && calls(&window));
    // The next window says the same.
    let mut window = open(bench.app(Language::English, vec![source.path.clone()]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Update");
    settle(&mut window);
    assert!(testing::says(&bench.game, "Rintaro enters."));
    assert_eq!(lines(&window), ["Esperanto, Installed · draft"]);

    // The studio is still open behind the page.
    edit(&mut window);
    write(&mut window, " Mayuri too.");
    click(&mut window, "Install");
    settle(&mut window);
    window.get_by_label("Translation installed");
    edit(&mut window);
    write(&mut window, " Daru stays outside.");
    leave(&mut window);
    assert!(window.query_by_label("Translation installed").is_none());
    window.get_by_label("Update");

    // Someone else changes the folder.
    click(&mut window, "Update");
    settle(&mut window);
    let scene = String::from_utf8(bench.folder.read(TEXTS)).unwrap();
    bench.folder.write(TEXTS, scene.replace("Rintaro enters.", "Rintaro is there."));
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    window.get_by_label("Update");
}

/// Two people translate together, and send each other files with the same number.
#[test]
fn asks_before_it_opens_the_draft_of_another_file() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let first = share_as(&bench, &source, "one.sgpatch");
    bench.folder.write(TEXTS, format!("{SCENE}{ONE_MORE}"));
    let second = share_as(&bench, &source, "two.sgpatch");
    let mut window = open(bench.app(Language::English, vec![first, second]), USUAL, true);
    settle(&mut window);
    let [one, two] = ["one", "two"].map(|name| format!("Esperanto, Français · 1 · {name}.sgpatch"));
    assert_eq!(lines(&window), [one.clone(), two.clone()]);
    click(&mut window, "Install");
    settle(&mut window);
    assert_eq!(lines(&window), ["Esperanto, Installed · one.sgpatch", &two], "only one of them is in the game");
    select(&mut window, &two);
    assert!(window.query_by_label("Update").is_some() && calls(&window));

    select(&mut window, "Esperanto, Installed · one.sgpatch");
    edit(&mut window);
    let draft = bench.folder.path.join("drafts/steins-gate-fr");
    assert_eq!(studio(&window).folder(), draft);
    leave(&mut window);
    select(&mut window, &two);
    click(&mut window, "Edit the texts");
    assert!(matches!(window.state().dialog, Some(Dialog::OtherDraft { .. })));
    window.get_by_label_contains("both version\u{a0}1, but your draft was not made from this file.");
    click(&mut window, "Open my draft");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).folder(), draft);
    leave(&mut window);
    assert_eq!(window.state().selected, Some(Location::new(draft.clone())));

    // The answer holds for this file.
    select(&mut window, &two);
    edit(&mut window);
    assert_eq!(studio(&window).folder(), draft);

    // A file made from the draft has nothing that the draft does not have.
    write(&mut window, "Rintaro enters.");
    let third = bench.folder.path.join("three.sgpatch");
    window.state_mut().chosen(Choice::Export, third.clone());
    settle(&mut window);
    write(&mut window, " Mayuri too.");
    leave(&mut window);
    drop_on(&mut window, &third);
    settle(&mut window);
    edit(&mut window);
    assert_eq!(studio(&window).folder(), draft);
    assert_eq!(&*studio(&window).project.line(studio(&window).current).translation, "Rintaro enters. Mayuri too.");
}

/// Each file keeps the draft that was made from it.
#[test]
fn two_files_have_two_drafts() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let first = share_as(&bench, &source, "one.sgpatch");
    bench.folder.write(TEXTS, format!("{SCENE}{ONE_MORE}"));
    let second = share_as(&bench, &source, "two.sgpatch");
    let mut window = open(bench.app(Language::English, vec![first, second]), USUAL, true);
    settle(&mut window);
    let [one, two] = ["one", "two"].map(|name| format!("Esperanto, Français · 1 · {name}.sgpatch"));
    let drafts = ["steins-gate-fr", "steins-gate-fr-2"].map(|name| bench.folder.path.join("drafts").join(name));
    edit(&mut window);
    leave(&mut window);
    select(&mut window, &two);
    click(&mut window, "Edit the texts");
    click(&mut window, "Start from the file");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).folder(), drafts[1]);
    leave(&mut window);
    for (line, draft) in [(&one, &drafts[0]), (&two, &drafts[1])] {
        select(&mut window, line);
        edit(&mut window);
        assert_eq!(studio(&window).folder(), draft);
        leave(&mut window);
    }
}

/// The downloads folder is emptied, or a download stopped halfway. The one who plays cannot repair a file.
#[test]
fn a_file_that_is_gone_is_not_a_draft() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let file = share_as(&bench, &source, "one.sgpatch");
    let whole = std::fs::read(&file).unwrap();
    let mut window = open(bench.app(Language::English, vec![file.clone()]), USUAL, true);
    settle(&mut window);
    std::fs::remove_file(&file).unwrap();
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    assert_eq!(lines(&window), ["one.sgpatch, Not found"]);
    window.get_by_label_contains("Put it back in");
    std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    assert_eq!(lines(&window), ["one.sgpatch, Unreadable"]);
    window.get_by_label_contains("Download it again");
    std::fs::write(&file, whole).unwrap();
    window.event(Event::WindowFocused(true));
    settle(&mut window);
    assert_eq!(lines(&window), ["Esperanto, Français · 1"]);
}

/// The folder and the file have the same texts. The next window opens on the one that was installed.
#[test]
fn opens_on_what_was_installed() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let file = share_as(&bench, &source, "one.sgpatch");
    let list = vec![source.path.clone(), file];
    for name in ["Esperanto", "one.sgpatch"] {
        let mut window = open(bench.app(Language::English, list.clone()), USUAL, true);
        settle(&mut window);
        let place = window.state().translations().iter().find(|(place, _)| place.name() == name).unwrap().0.clone();
        let ctx = window.ctx.clone();
        for action in [Action::Select(place.clone()), Action::Install] {
            window.state_mut().act(&ctx, action);
            settle(&mut window);
        }
        let mut window = open(bench.app(Language::English, list.clone()), USUAL, true);
        settle(&mut window);
        assert_eq!(window.state().selected, Some(place));
        assert_eq!(lines(&window), ["Esperanto, Installed · draft", "Esperanto, Installed"]);
    }
}

/// The draft of a file left the list. It only comes back once someone wants it.
#[test]
fn a_draft_comes_back_when_it_is_opened() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let first = share_as(&bench, &source, "one.sgpatch");
    let mut window = open(bench.app(Language::English, vec![first]), USUAL, true);
    settle(&mut window);
    edit(&mut window);
    leave(&mut window);
    select(&mut window, "Esperanto, Français · 1 · draft");
    choose_in_the_menu(&mut window, "Remove from the list");
    settle(&mut window);
    let details = String::from_utf8(bench.folder.read("Esperanto/patch.toml")).unwrap();
    bench.folder.write("Esperanto/patch.toml", details.replace("version = \"1\"", "version = \"2\""));
    let second = share_as(&bench, &source, "two.sgpatch");
    drop_on(&mut window, &second);
    settle(&mut window);
    let before = (lines(&window), window.state().selected.clone());
    click(&mut window, "Edit the texts");
    assert!(matches!(window.state().dialog, Some(Dialog::OtherDraft { .. })));
    press(&mut window, &[Key::Escape]);
    settle(&mut window);
    assert_eq!((lines(&window), window.state().selected.clone()), before);
    // What is installed next is the file that is selected.
    click(&mut window, "Install");
    settle(&mut window);
    let State::Translated(installed) = window.state().state() else { panic!("nothing is installed") };
    assert_eq!(installed.translation.version, "2");

    click(&mut window, "Edit the texts");
    click(&mut window, "Open my draft");
    wait_for_the_studio(&mut window);
    leave(&mut window);
    assert_eq!(lines(&window).len(), before.0.len() + 1);
}

/// Some versions are words, which have no order.
#[test]
fn a_version_in_words_is_the_same_version() {
    let bench = Bench::new();
    let source = testing::translation(&bench.folder, "Esperanto", SCENE);
    let details = String::from_utf8(bench.folder.read("Esperanto/patch.toml")).unwrap();
    bench.folder.write("Esperanto/patch.toml", details.replace("version = \"1\"", "version = \"beta\""));
    let file = share_as(&bench, &source, "one.sgpatch");
    let mut window = open(bench.app(Language::English, vec![file]), USUAL, true);
    settle(&mut window);
    for _ in 0..2 {
        select(&mut window, "Esperanto, Français · beta");
        edit(&mut window);
        leave(&mut window);
    }
}
