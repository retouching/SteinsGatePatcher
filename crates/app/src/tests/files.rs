//! What the page says of a file, of its draft and of the game, when their texts are not the same.

use super::*;
use crate::app::Action;

/// What the list says of the translations.
fn lines(window: &Harness<'_, App>) -> Vec<String> {
    let lines = window.query_all_by_role(Role::ListBoxOption);
    lines.map(|line| line.accesskit_node().label().unwrap()).collect()
}

/// A file for the players of the translation, as it is now. The former one stays under its name.
fn share_as(bench: &Bench, source: &Location, name: &str) -> PathBuf {
    let file = bench.folder.path.join(name);
    std::fs::rename(testing::share(&bench.game, source), &file).unwrap();
    file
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
