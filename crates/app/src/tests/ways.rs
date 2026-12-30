//! How the lines get in the videos: what the window asks before it installs them.

use eframe::egui::accesskit::Toggled;

use super::*;

const LINES: &str = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\n";
const BURNED: &str = "Burned into the videos";
const SHOWN: &str = "Shown by the game";

/// The page of a translation that has a line in a video.
fn open_the_page(bench: &Bench) -> Harness<'static, App> {
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    bench.folder.write("Esperanto/videos/imv005.toml", LINES);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    window
}

fn videos(bench: &Bench) -> Vec<Vec<u8>> {
    let read = |quality| bench.folder.read(&format!("STEINS;GATE/USRDIR/movie/{quality}/imv005.bk2"));
    ["1280x720", "1920x1080"].map(read).to_vec()
}

fn way(window: &Harness<'_, App>) -> Option<Way> {
    match window.state().state() {
        State::Translated(installed) => installed.way,
        state => panic!("{state:?}"),
    }
}

/// One of the two ways in the dialog.
fn choice<'a>(window: &'a Harness<'_, App>, name: &'a str) -> egui_kittest::Node<'a> {
    window.get_by(move |node| {
        node.role() == Role::RadioButton && node.label().is_some_and(|label| label.starts_with(name))
    })
}

fn is_chosen(window: &Harness<'_, App>, name: &str) -> bool {
    choice(window, name).accesskit_node().toggled() == Some(Toggled::True)
}

fn is_asking(window: &Harness<'_, App>) -> bool {
    matches!(window.state().dialog, Some(Dialog::Videos { .. }))
}

#[test]
fn the_player_chooses_how_the_lines_get_in_the_videos() {
    let bench = Bench::with_videos();
    let official = videos(&bench);
    let mut window = open_the_page(&bench);
    click(&mut window, "Install");
    assert!(is_asking(&window) && is_chosen(&window, BURNED) && !is_chosen(&window, SHOWN));
    assert_named(&window);
    press(&mut window, &[Key::Escape]);
    settle(&mut window);
    assert_eq!((window.state().state(), is_asking(&window)), (&State::Original, false));

    // Enter installs at once.
    click(&mut window, "Install");
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert_eq!(way(&window), Some(Way::Burned));
    assert!(videos(&bench).iter().zip(&official).all(|(now, before)| now != before));

    // Installing again is how to change.
    click(&mut window, "Reinstall");
    choice(&window, SHOWN).click();
    window.run_steps(4);
    assert!(is_asking(&window) && is_chosen(&window, SHOWN));
    click(&mut window, "Install");
    settle(&mut window);
    assert_eq!(way(&window), Some(Way::Shown));
    assert!(videos(&bench) == official, "the videos are not those of the game");

    // It is the answer from now on, and the arrows change it.
    click(&mut window, "Reinstall");
    assert!(is_chosen(&window, SHOWN));
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run_steps(3);
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run_steps(3);
    press(&mut window, &[Key::ArrowUp]);
    assert!(is_chosen(&window, BURNED), "{}", focused(&window));
    click(&mut window, "Cancel");
    assert_eq!(window.state().config.way, Way::Shown, "nothing was installed this way");
}

#[test]
fn the_studio_asks_before_it_closes() {
    let bench = Bench::with_videos();
    let mut window = open_the_page(&bench);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    click(&mut window, "Install");
    assert!(is_asking(&window));
    click(&mut window, "Cancel");
    assert!(window.state().is_in_studio && !is_asking(&window));
    assert_eq!(*window.state().state(), State::Original);

    click(&mut window, "Install");
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert!(!window.state().is_in_studio);
    assert_eq!(way(&window), Some(Way::Burned));
}
