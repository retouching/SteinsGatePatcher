//! The program finds its next version, and leaves its place to it. No test asks the real GitHub.

use super::*;
use crate::update::tests::{github, out, program};
use crate::update::{self, Failure, Update};

/// A window whose program is a file of the test, and what its next version says when it is asked for its number.
fn open_with_a_next_version(bench: &Bench, says: &str) -> (PathBuf, Harness<'static, App>) {
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut app = bench.app(Language::English, vec![translation.path]);
    let program = program(&bench.folder, "patcher");
    app.program = Some(program.clone());
    app.update = Update::Out(update::find(&github("99.1.0", says)).unwrap().unwrap());
    let mut window = open(app, USUAL, true);
    settle(&mut window);
    (program, window)
}

#[test]
fn leaves_its_place_to_the_next_version() {
    let bench = Bench::new();
    let (program, mut window) = open_with_a_next_version(&bench, "SteinsGatePatcher 99.1.0");
    click(&mut window, "New version");
    assert!(tells(&window, "Version\u{A0}99.1.0 is out."));
    assert_eq!(focused(&window), "Update and relaunch");
    press(&mut window, &[Key::Enter]);
    settle(&mut window);
    assert!(std::fs::read_to_string(&program).unwrap().contains("99.1.0"));
    // It starts once this window is closed.
    assert_eq!(window.state().next.as_ref(), Some(&program));
    assert!(!is_kept_open(&mut window));
    assert_eq!(window.state().next.as_ref(), Some(&program));
}

/// The new version is there, and the texts that cannot be saved are not lost for it.
#[test]
fn starts_again_when_nothing_is_lost() {
    let bench = Bench::new();
    let (program, mut window) = open_with_a_next_version(&bench, "SteinsGatePatcher 99.1.0");
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    write(&mut window, "J’ouvre.");
    // Nothing can be written in this file any more.
    let file = bench.folder.path.join("Esperanto/text/story/SG00_01.po");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    window.state_mut().update = Update::InPlace { version: "99.1.0".into(), program };
    let ctx = window.ctx.clone();
    window.state_mut().act(&ctx, crate::app::Action::Restart);
    assert!(is_kept_open(&mut window));
    assert_eq!(window.state().next, None, "closing the window later is not starting again");
}

#[test]
fn says_why_it_was_not_updated() {
    let bench = Bench::new();
    let (program, mut window) = open_with_a_next_version(&bench, "another program");
    click(&mut window, "New version");
    click(&mut window, "Update and relaunch");
    settle(&mut window);
    assert!(tells(&window, "SteinsGatePatcher was not updated. The new version does not start"));
    window.get_by_label("Download page");
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "this version");
    assert_eq!(window.state().next, None);
    // It can be tried again.
    window.get_by_label("New version");
}

#[test]
fn the_player_chooses_whether_it_looks() {
    let bench = Bench::new();
    let mut window = open(bench.app(Language::English, vec![]), USUAL, true);
    settle(&mut window);
    click(&mut window, "About");
    let label = "Look for new versions when the program opens";
    for is_ignored in [true, false] {
        window.get_by_role_and_label(Role::Switch, label).click();
        window.run_steps(3);
        assert_eq!(window.state().config.ignores_updates, is_ignored);
    }
    window.get_by_label("Look for a new version");
    window.state_mut().update = Update::Latest;
    window.run_steps(2);
    assert!(tells(&window, "This is the latest version."));
    assert!(window.query_by_label("Look for a new version").is_none());
}

/// All that the dialog can say, in the smallest window and in both languages.
#[test]
fn the_dialog_fits_in_a_small_window() {
    let bench = Bench::new();
    for language in Language::ALL {
        let ready = || Update::InPlace { version: "99.1.0".into(), program: PathBuf::new() };
        for update in [Update::Unknown, Update::Latest, Update::Unreachable, out("99.10.10"), ready()] {
            let mut app = bench.app(language, vec![]);
            (app.update, app.dialog) = (update, Some(Dialog::About(None)));
            let mut window = open(app, SMALLEST, true);
            settle(&mut window);
            assert_named(&window);
            let inside = Rect::from_min_size(Pos2::ZERO, SMALLEST).shrink(20.0);
            for button in [language.close(), language.licenses(), language.source_code()] {
                let area = window.get_by_label(button).rect();
                assert!(inside.contains_rect(area), "{button}: {area:?}");
            }
            if let Some(state) = language.update_state(&window.state().update) {
                let area = window.get_by_role_and_label(Role::Label, &state).rect();
                assert!(inside.contains_rect(area), "{state}: {area:?}");
            }
        }
    }
}

#[test]
fn a_failure_is_told_in_a_window_without_a_game() {
    let bench = Bench::new();
    let mut app = bench.app(Language::English, vec![]);
    app.found =
        Some(Found { game: None, edition: None, state: State::Original, translations: vec![], seen: HashMap::new() });
    app.notice = Some(Notice::NotUpdated(Failure::Offline));
    let mut window = open(app, USUAL, false);
    window.run_steps(3);
    assert!(tells(&window, "SteinsGatePatcher was not updated. Can’t reach GitHub."));
}

/// The button does what the words ask for.
#[test]
fn a_failure_can_be_tried_again_if_that_helps() {
    use std::io::ErrorKind::{PermissionDenied, StorageFull};
    let bench = Bench::new();
    let folder = |kind: std::io::ErrorKind| Failure::Folder("SteinsGatePatcher.new".into(), kind.into());
    let failures = [Failure::Offline, Failure::Damaged, folder(StorageFull), folder(PermissionDenied), Failure::Broken];
    for (failure, helps) in failures.into_iter().zip([true, true, true, false, false]) {
        let mut app = bench.app(Language::English, vec![]);
        app.found = Some(Found {
            game: None,
            edition: None,
            state: State::Original,
            translations: vec![],
            seen: HashMap::new(),
        });
        app.update = out("99.1.0");
        app.notice = Some(Notice::NotUpdated(failure));
        let mut window = open(app, USUAL, false);
        window.run_steps(3);
        let [again, page] = ["Try again", "Download page"].map(|label| window.query_by_label(label).is_some());
        assert_eq!([again, page], [helps, !helps], "{:?}", window.state().notice);
    }
}
