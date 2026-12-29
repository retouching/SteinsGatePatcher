//! The page of the videos.

use super::*;
use crate::studio::Booth;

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
    rows_of(window, Role::ListBox, list)
}

fn rows_of(window: &Harness<'_, App>, role: Role, list: &str) -> Vec<String> {
    let row = if role == Role::ListBox { Role::ListBoxOption } else { Role::RadioButton };
    let list = window.get_by_role_and_label(role, list);
    list.query_all_by_role(row).map(|row| row.accesskit_node().label().unwrap()).collect()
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

fn booth<'a>(window: &'a mut Harness<'_, App>) -> &'a mut Booth {
    window.state_mut().studio.as_mut().unwrap().videos.booth().expect("a video is open")
}

fn image(window: &mut Harness<'_, App>) -> u32 {
    booth(window).image()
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

#[test]
fn a_video_plays_and_stops() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, "", USUAL);
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    write(&mut window, "prologue01");
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    assert_eq!(shows(&window, "0:00.00 / 0:03.00"), 1);
    press_with(&mut window, Modifiers::ALT, Key::ArrowRight);
    assert_eq!((image(&mut window), shows(&window, "0:00.03 / 0:03.00")), (1, 1));
    click(&mut window, "Next image");
    click(&mut window, "Next image");
    click(&mut window, "Previous image");
    assert_eq!(image(&mut window), 2);
    assert!(bench.desk.playing().is_empty());

    click(&mut window, "Play");
    wait_until(&mut window, |window| image(window) > 12 && !bench.desk.playing().is_empty());
    click(&mut window, "Pause");
    let stopped = image(&mut window);
    wait_for_the_studio(&mut window);
    assert_eq!(image(&mut window), stopped);

    // The list has the keyboard, and has no use for the space.
    press(&mut window, &[Key::Space]);
    assert!(booth(&mut window).player.is_playing());
    press_with(&mut window, Modifiers::ALT | Modifiers::SHIFT, Key::ArrowLeft);
    assert!(booth(&mut window).player.is_playing() && image(&mut window) < 12);
    press(&mut window, &[Key::Space]);
    assert!(!booth(&mut window).player.is_playing());
    press_with(&mut window, Modifiers::ALT | Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(image(&mut window), 89, "the last one");

    window.get_by_label("Place in the video").focus();
    press(&mut window, &[Key::Home, Key::ArrowRight]);
    assert_eq!(image(&mut window), 1);
    let rail = window.get_by_label("Place in the video").rect();
    click_at(&mut window, rail.center());
    assert!((44..=45).contains(&image(&mut window)));
}

#[test]
fn the_sound_stops_with_the_page() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, LINES, vec2(1280.0, 2600.0));
    let play = |window: &mut Harness<'_, App>| {
        click(window, "Play");
        wait_until(window, |_| !bench.desk.playing().is_empty());
    };
    let is_quiet = |window: &mut Harness<'_, App>| wait_until(window, |_| bench.desk.playing().is_empty());
    play(&mut window);
    click(&mut window, "Pictures");
    is_quiet(&mut window);
    click(&mut window, "Videos");
    wait_for_the_studio(&mut window);
    let place = image(&mut window);
    assert!(place > 0 && !booth(&mut window).player.is_playing(), "it is where it was left");

    play(&mut window);
    click(&mut window, "imv005, 0:02, no line");
    is_quiet(&mut window);
    click(&mut window, "prologue01, 0:03, 2 lines");
    play(&mut window);
    click(&mut window, "Back to the translations");
    is_quiet(&mut window);
}

#[test]
fn the_lines_show_over_the_video() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, LINES, USUAL);
    let has_lines = |window: &mut Harness<'_, App>| {
        wait_for_the_studio(window);
        let ctx = window.ctx.clone();
        booth(window).overlay.picture(&ctx).is_some()
    };
    assert_eq!(image(&mut window), 6, "on the first line");
    assert!(has_lines(&mut window));
    booth(&mut window).go_to(20);
    assert!(!has_lines(&mut window));
    booth(&mut window).go_to(40);
    assert!(has_lines(&mut window));
}

#[test]
fn the_volume_and_the_output_are_remembered() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, LINES, USUAL);
    window.get_by_role_and_label(Role::Button, "Volume").click();
    window.run_steps(4);
    window.get_by_role_and_label(Role::Slider, "Volume").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowDown, Key::ArrowDown]);
    assert_eq!(window.state().config.volume(), 90);
    press(&mut window, &[Key::Home]);
    assert_eq!(window.state().config.volume(), 0);
    press(&mut window, &[Key::End]);

    // The outputs are read each time.
    click(&mut window, "Audio output");
    wait_for_the_studio(&mut window);
    window.get_by_label("Default, Headphones");
    click(&mut window, "Speakers");
    let chosen = Some(("Speakers".to_owned(), "Speakers".to_owned()));
    assert_eq!(window.state().config.output, chosen);
    click(&mut window, "Play");
    wait_until(&mut window, |_| bench.desk.playing() == ["Speakers"]);
    bench.desk.change(&["Headphones", "Screen"]);
    wait_until(&mut window, |_| bench.desk.playing() == ["Headphones"]);
    wait_until(&mut window, |window| tells(window, "The chosen audio output is unplugged."));
    click(&mut window, "Pause");
    window.get_by_role_and_label(Role::Button, "Volume").click();
    window.run_steps(4);
    click(&mut window, "Audio output");
    wait_for_the_studio(&mut window);
    window.get_by_label("Screen");
    assert_eq!(rows_of(&window, Role::RadioGroup, "Audio output").last().unwrap(), "Speakers, unplugged");
    press(&mut window, &[Key::Escape]);

    // Without any output, the video plays all the same.
    bench.desk.change(&[]);
    click(&mut window, "Play");
    wait_until(&mut window, |window| tells(window, "No sound: no audio output is plugged in."));
}
