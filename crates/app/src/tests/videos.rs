//! The page of the videos.

use super::*;

const LINES: &str = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\n\n[[line]]\nfrom = 1\nto = 1.4\ntext = \"Two\"\n";

/// The studio on its videos. `prologue01` has these lines.
fn open_the_videos(bench: &Bench, lines: &str, size: Vec2) -> Harness<'static, App> {
    if !lines.is_empty() {
        bench.folder.write("Esperanto/videos/prologue01.toml", lines);
    }
    let mut window = open_the_studio(bench, SCENE, size);
    click(&mut window, "Videos");
    wait_for_the_studio(&mut window);
    window
}

/// The names of the lines of a list, from the top.
fn rows(window: &Harness<'_, App>, list: &str) -> Vec<String> {
    let list = window.get_by_role_and_label(Role::ListBox, list);
    list.query_all_by_role(Role::ListBoxOption).map(|row| row.accesskit_node().label().unwrap()).collect()
}

#[test]
fn lists_the_videos_of_the_game() {
    let bench = Bench::with_videos();
    let window = open_the_videos(&bench, LINES, vec2(1280.0, 2600.0));
    let rows = rows(&window, "List of videos");
    assert_eq!(rows.len(), 37);
    assert!(rows.contains(&"prologue01, 0:03, 2 lines".to_owned()), "{rows:?}");
    assert!(rows.contains(&"imv005, 0:02, no line".to_owned()), "{rows:?}");
    // The small game does not have the others: each one says so, and stops nothing.
    assert_eq!(rows.iter().filter(|row| row.ends_with(", missing")).count(), 35);
    // Nothing says that something is left to do.
    for word in ["To review", "Problems", "With lines"] {
        assert!(window.query_by_label(word).is_none(), "{word}");
    }
    assert_eq!(studio(&window).videos.current().movie.name, "prologue01", "the one that has lines");
}

#[test]
fn a_damaged_video_stays_in_the_list() {
    let bench = Bench::with_videos();
    bench.folder.write("STEINS;GATE/USRDIR/movie/1280x720/imv005.bk2", b"not a video");
    let mut window = open_the_videos(&bench, "", vec2(1280.0, 2600.0));
    let rows = rows(&window, "List of videos");
    assert!(rows.contains(&"imv005, unreadable".to_owned()), "{rows:?}");
    assert!(rows.contains(&"prologue01, 0:03, no line".to_owned()), "{rows:?}");
    click(&mut window, "imv005, unreadable");
    window.get_by_label_contains("imv005.bk2");
}

#[test]
fn filters_come_with_something_to_look_at() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, LINES, USUAL);
    assert!(window.query_by_label("To review").is_none());
    // Someone else writes in the file: it is read again.
    bench
        .folder
        .write("Esperanto/videos/prologue01.toml", LINES.replace("text = \"One\"", "text = \"One\"\nreview = true"));
    bench.folder.write("Esperanto/videos/imv005.toml", LINES.replace("to = 0.6", "to = 0.1"));
    wait(&mut window);
    click(&mut window, "To review");
    assert_eq!(rows(&window, "List of videos"), ["prologue01, 0:03, 2 lines, 1 to review"]);
    click(&mut window, "Problems");
    assert_eq!(rows(&window, "List of videos"), ["imv005, 0:02, 2 lines, 1 problem"]);
    click(&mut window, "With lines");
    assert_eq!(rows(&window, "List of videos").len(), 2);

    // They leave with it, and all the videos come back.
    bench.folder.write("Esperanto/videos/prologue01.toml", LINES);
    bench.folder.write("Esperanto/videos/imv005.toml", "");
    wait(&mut window);
    assert!(window.query_by_label("With lines").is_none());
    assert!(rows(&window, "List of videos").len() > 2);
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    write(&mut window, "PROLOGUE01");
    assert_eq!(rows(&window, "List of videos"), ["prologue01, 0:03, 2 lines"]);
    write(&mut window, "zz");
    assert!(tells(&window, "No video here."));
}
