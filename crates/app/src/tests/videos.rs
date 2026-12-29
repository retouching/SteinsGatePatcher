//! The page of the videos.

mod agents;
mod draw;
mod follow;
mod gestures;
mod keys;
mod limits;
mod settings;
mod sound;
mod zoom;

use eframe::egui::{MouseWheelSource, MouseWheelUnit, TouchPhase};
use sgp_engine::videos::{Line, Time};

use super::*;
use crate::studio::Booth;

/// The files of two videos.
const PROLOGUE: &str = "Esperanto/videos/prologue01.toml";
const IMV: &str = "Esperanto/videos/imv005.toml";

const LINES: &str = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\n\n[[line]]\nfrom = 1\nto = 1.4\ntext = \"Two\"\n";

/// The studio on its videos. `prologue01` has these lines.
fn open_the_videos(bench: &Bench, lines: &str, size: Vec2) -> Harness<'static, App> {
    if !lines.is_empty() {
        bench.folder.write(PROLOGUE, lines);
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
        assert!(window.query_by_role_and_label(Role::RadioButton, word).is_none(), "{word}");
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
    assert!(window.query_by_role_and_label(Role::RadioButton, "To review").is_none());
    // Someone else writes in the file: it is read again.
    bench.folder.write(PROLOGUE, LINES.replace("text = \"One\"", "text = \"One\"\nreview = true"));
    bench.folder.write(IMV, LINES.replace("to = 0.6", "to = 0.1"));
    wait(&mut window);
    window.get_by_role_and_label(Role::RadioButton, "To review").click();
    window.run_steps(4);
    assert_eq!(rows(&window, "List of videos"), ["prologue01, 0:03, 2 lines, 1 to review"]);
    click(&mut window, "Problems");
    assert_eq!(rows(&window, "List of videos"), ["imv005, 0:02, 2 lines, 1 problem"]);
    click(&mut window, "With lines");
    assert_eq!(rows(&window, "List of videos").len(), 2);

    // They leave with it, and all the videos come back.
    bench.folder.write(PROLOGUE, LINES);
    bench.folder.write(IMV, "");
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
    click(&mut window, "List of videos");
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

/// What the file of `prologue01` has, once it is saved.
fn saved(window: &mut Harness<'_, App>, bench: &Bench) -> String {
    wait(window);
    assert!(studio(window).is_saved());
    String::from_utf8(bench.folder.read(PROLOGUE)).unwrap()
}

/// The studio on the lines of `prologue01`.
fn open_the_lines(bench: &Bench, lines: &str) -> Harness<'static, App> {
    let mut window = open_the_videos(bench, lines, USUAL);
    open_a_video(&mut window, "prologue01");
    window
}

/// Goes to another video from anywhere.
fn open_a_video(window: &mut Harness<'_, App>, name: &str) {
    press_with(window, Modifiers::COMMAND, Key::F);
    write(window, name);
    press(window, &[Key::Enter]);
    wait_for_the_studio(window);
}

/// The lines of the video that is open, as they are in the studio.
fn all_lines(window: &Harness<'_, App>) -> Vec<Line> {
    studio(window).videos.current().video.lines().cloned().collect()
}

/// When they start and end.
fn times(window: &Harness<'_, App>) -> Vec<[f64; 2]> {
    all_lines(window).iter().map(|line| [line.from, line.to].map(Time::seconds)).collect()
}

/// What is wrong with them.
fn problems(window: &Harness<'_, App>) -> Vec<String> {
    let problems = &studio(window).videos.current().problems;
    problems.iter().map(|(line, problem)| format!("{line:?} {:?}", problem.kind)).collect()
}

fn lines(window: &Harness<'_, App>) -> Vec<String> {
    rows(window, "Lines of the video")
}

/// Writes in a field of the window, in the place of what it has.
fn write_in(window: &mut Harness<'_, App>, field: &str, text: &str) {
    window.get_by_role_and_label(Role::TextInput, field).focus();
    window.run_steps(2);
    press_with(window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text(text.to_owned()));
    window.run_steps(2);
    press(window, &[Key::Enter]);
}

#[test]
fn someone_writes_the_lines_of_a_video() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, "");
    assert_eq!(shows(&window, "No line.\nA video can stay as it is."), 1);
    booth(&mut window).go_to(15);
    window.run_steps(2);
    click(&mut window, "New line");
    // The keyboard is in the text.
    write(&mut window, "Tuturu!");
    assert_eq!(lines(&window), ["0:00.50, Tuturu!"]);
    let text = saved(&mut window, &bench);
    assert_eq!(text, "[[line]]\nfrom = 0.501\nto = 2.503\ntext = \"Tuturu!\"\n");

    write_in(&mut window, "End", "1.5");
    write_in(&mut window, "Start", "0:01");
    assert_eq!(lines(&window), ["0:01.00, Tuturu!"]);
    click(&mut window, "Images");
    assert_eq!(lines(&window), ["30, Tuturu!"]);
    let end = |window: &Harness<'_, App>| {
        window.get_by_role_and_label(Role::TextInput, "End").accesskit_node().value().unwrap()
    };
    assert_eq!(end(&window), "44", "the last image where it shows");
    window.get_by_role_and_label(Role::TextInput, "End").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowUp]);
    press_with(&mut window, Modifiers::SHIFT, Key::ArrowDown);
    assert_eq!(end(&window), "35");
    window.get_by_label("One image later (↑)").click();
    window.run_steps(4);
    assert_eq!(end(&window), "36");
    // An end before the start takes it along.
    booth(&mut window).go_to(19);
    window.run_steps(2);
    press(&mut window, &[Key::F9]);
    assert_eq!((end(&window), lines(&window)), ("19".into(), vec!["0, Tuturu!".into()]));
    press(&mut window, &[Key::F8]);
    assert_eq!(lines(&window), ["19, Tuturu!"]);
    let text = saved(&mut window, &bench);
    assert_eq!(text, "[[line]]\nfrom = 0.634\nto = 0.667\ntext = \"Tuturu!\"\n");
    // What cannot be read changes nothing.
    write_in(&mut window, "End", "soon");
    assert_eq!(end(&window), "19");
}

#[test]
fn lines_are_cut_copied_and_deleted() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, &LINES.replace("One", "One more time"));
    assert_eq!(lines(&window), ["0:00.20, One more time", "0:01.00, Two"]);
    booth(&mut window).go_to(12);
    press_with(&mut window, Modifiers::COMMAND, Key::K);
    assert_eq!(lines(&window), ["0:00.20, One more", "0:00.40, time", "0:01.00, Two"]);
    press_with(&mut window, Modifiers::COMMAND, Key::D);
    assert_eq!(lines(&window), ["0:00.20, One more", "0:00.40, time", "0:00.40, One more", "0:01.00, Two"]);
    press_with(&mut window, Modifiers::COMMAND, Key::Delete);
    assert!(tells(&window, "Line deleted."));
    assert_eq!(lines(&window), ["0:00.20, One more", "0:00.40, time", "0:01.00, Two"]);
    // One thing at a time, in both ways.
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(lines(&window).len(), 4);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(lines(&window), ["0:00.20, One more time", "0:01.00, Two"]);
    press_with(&mut window, Modifiers::COMMAND, Key::Y);
    press_with(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(lines(&window).len(), 4);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    // Back to the file as it was, to the letter.
    assert_eq!(saved(&mut window, &bench), LINES.replace("One", "One more time"));
}

#[test]
fn what_is_typed_is_undone_together() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    press(&mut window, &[Key::Enter]);
    for letter in [" ", "a", "b"] {
        write(&mut window, letter);
    }
    assert_eq!(lines(&window)[0], "0:00.20, One ab");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(lines(&window)[0], "0:00.20, One");
    // Enter goes on with the next line, and Ctrl + Enter too, once this one is accepted.
    press(&mut window, &[Key::Enter]);
    write(&mut window, "!");
    assert_eq!(lines(&window)[1], "0:01.00, Two!");
    assert_eq!(image(&mut window), 30, "the video goes with it");
    press_with(&mut window, Modifiers::SHIFT, Key::Enter);
    write(&mut window, "Three");
    assert_eq!(studio(&window).videos.current().current_line().unwrap().text, "Two!\nThree");
}

#[test]
fn several_lines_change_together() {
    let bench = Bench::with_videos();
    let third = "\n[[line]]\nfrom = 2\nto = 2.5\ntext = \"Three\"\n";
    let mut window = open_the_lines(&bench, &format!("{LINES}{third}"));
    let click_with = |window: &mut Harness<'_, App>, modifiers, name: &str| {
        window.get_by_label(name).click_modifiers(modifiers);
        window.run_steps(4);
    };
    click(&mut window, "0:00.20, One");
    click_with(&mut window, Modifiers::SHIFT, "0:02.00, Three");
    window.get_by_label("3 lines chosen");
    click_with(&mut window, Modifiers::COMMAND, "0:01.00, Two");
    window.get_by_label("2 lines chosen");
    click(&mut window, "To review");
    assert_eq!(lines(&window), ["0:00.20, One, To review", "0:01.00, Two", "0:02.00, Three, To review"]);
    // The menu of a click on one of them is for both.
    window.get_by_label("0:00.20, One, To review").click_secondary();
    window.run_steps(4);
    click(&mut window, "Versions of the game");
    window.run_steps(4);
    for version in ["Simplified Chinese", "Traditional Chinese", "English"] {
        click(&mut window, version);
    }
    // One of them is left at least.
    click(&mut window, "Japanese");
    press(&mut window, &[Key::Escape]);
    assert_eq!(lines(&window), ["0:00.20, One, To review, JA", "0:01.00, Two", "0:02.00, Three, To review, JA"]);
    press_with(&mut window, Modifiers::COMMAND, Key::Delete);
    assert!(tells(&window, "2 lines deleted."));
    assert_eq!(lines(&window), ["0:01.00, Two"]);
}

#[test]
fn a_problem_shows_where_it_is() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, &LINES.replace("Two", "{bold}Two"), USUAL);
    click(&mut window, "Problems");
    click(&mut window, "prologue01, 0:03, 2 lines, 1 problem");
    wait_for_the_studio(&mut window);
    // It opens on it.
    const PROBLEM: &str = "The tag {bold} does not exist.";
    assert_eq!(lines(&window)[1], format!("0:01.00, {{bold}}Two, {PROBLEM}"));
    assert_eq!(image(&mut window), 30);
    assert_eq!(shows(&window, PROBLEM), 1);
    click(&mut window, "Problems");
    assert_eq!(lines(&window).len(), 1);
    window.get_by_role_and_label(Role::MultilineTextInput, "Text of the line").focus();
    window.run_steps(2);
    press_with(&mut window, Modifiers::COMMAND, Key::A);
    write(&mut window, "Two");
    assert_eq!(shows(&window, PROBLEM), 0);
    assert_eq!(lines(&window), ["0:00.20, One", "0:01.00, Two"], "the filter leaves with it");
    assert_eq!(saved(&mut window, &bench), LINES);
}

#[test]
fn someone_else_writes_in_the_same_file() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    press(&mut window, &[Key::Enter]);
    write(&mut window, "!");
    // Before this change is saved.
    let theirs = format!("[[line]]\nfrom = 0.05\nto = 0.1\ntext = \"Zero\"\n\n{}", LINES.replace("Two", "Deux"));
    bench.folder.write(PROLOGUE, &theirs);
    assert_eq!(saved(&mut window, &bench), theirs.replace("One", "One!"));
    assert_eq!(lines(&window), ["0:00.05, Zero", "0:00.20, One!", "0:01.00, Deux"]);
    // The same line is open, and the undo is about it only.
    write(&mut window, "?");
    assert_eq!(lines(&window)[1], "0:00.20, One!?");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(saved(&mut window, &bench), theirs);
}

#[test]
fn a_broken_file_is_not_written() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, "line = 3\n");
    window.get_by_label("Unreadable file");
    window.get_by_label("prologue01.toml:1");
    assert!(window.query_by_label("New line").is_none());
    press_with(&mut window, Modifiers::COMMAND, Key::D);
    assert_eq!(saved(&mut window, &bench), "line = 3\n");
    bench.folder.write(PROLOGUE, LINES);
    wait(&mut window);
    assert_eq!(lines(&window), ["0:00.20, One", "0:01.00, Two"]);
}

#[test]
fn a_line_is_marked_and_played() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    booth(&mut window).go_to(50);
    press(&mut window, &[Key::Space]);
    window.event(Event::Key {
        key: Key::F7,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    wait_until(&mut window, |window| image(window) >= 60);
    window.event(Event::Key {
        key: Key::F7,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(2);
    press(&mut window, &[Key::Space]);
    let line = studio(&window).videos.current().current_line().unwrap().clone();
    assert!((1.6..1.8).contains(&line.from.seconds()) && line.to.seconds() >= 2.0, "{line:?}");
    click(&mut window, "0:00.20, One");
    assert_eq!(image(&mut window), 6);
    press(&mut window, &[Key::F5]);
    assert!(booth(&mut window).player.is_playing());
    wait_until(&mut window, |window| !booth(window).player.is_playing());
    assert_eq!(image(&mut window), 17, "its last image");
}

#[test]
fn the_problems_of_the_studio_lead_to_the_videos() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, &LINES.replace("Two", "{bold}Two"), USUAL);
    click(&mut window, "Dialogue");
    wait_for_the_studio(&mut window);
    click(&mut window, "Problems");
    assert_eq!(shows(&window, "No problem here.\n1 line is in the videos."), 1);
    click(&mut window, "Go to the first one");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).videos.current().current(), Some(1));
    assert_eq!(image(&mut window), 30);
}

/// The disk is full, or the folder has left: nothing is lost as long as the window is open.
#[test]
fn lines_that_cannot_be_saved_stay() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, "");
    // A file stands where the folder of the lines has to be.
    bench.folder.write("Esperanto/videos", b"");
    click(&mut window, "New line");
    write(&mut window, "Tuturu!");
    wait(&mut window);
    window.run_steps(8);
    assert!(!studio(&window).is_saved());
    assert_eq!(studio(&window).videos.changes(), 1);
    window.get_by_label("Your last changes are not saved");
    std::fs::remove_file(bench.folder.path.join("Esperanto/videos")).unwrap();
    window.run_steps(16);
    assert!(studio(&window).is_saved());
    assert_eq!(lines(&window), ["0:00.00, Tuturu!"]);
}

/// The text of a line in the file, without the rest.
fn texts(window: &mut Harness<'_, App>, bench: &Bench) -> Vec<String> {
    let file = saved(window, bench);
    file.lines().filter_map(|line| line.strip_prefix("text = ")).map(|text| text.trim_matches('"').to_owned()).collect()
}

/// Chooses some letters in the text of the line, with the keyboard.
fn select(window: &mut Harness<'_, App>, start: usize, count: usize) {
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run_steps(2);
    press_with(window, Modifiers::COMMAND, Key::Home);
    press(window, &vec![Key::ArrowRight; start]);
    for _ in 0..count {
        press_with(window, Modifiers::SHIFT, Key::ArrowRight);
    }
}

#[test]
fn the_words_change_how_they_look() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Style");
    click(&mut window, "72");
    click(&mut window, "Yellow");
    click(&mut window, "Bold");
    assert_eq!(texts(&mut window, &bench)[0], "{size 72}{color #ffd24a}{b}One");
    click(&mut window, "54");
    click(&mut window, "Bold");
    let choose = |window: &mut Harness<'_, App>, group: &str, value: &str| {
        window.get_by_role_and_label(Role::RadioGroup, group).get_by_label(value).click();
        window.run_steps(4);
    };
    choose(&mut window, "Outline", "White");
    assert_eq!(texts(&mut window, &bench)[0], "{edge #ffffff}{color #ffd24a}One");
    choose(&mut window, "Outline", "None");
    assert_eq!(texts(&mut window, &bench)[0], "{edge none}{color #ffd24a}One");
    // Words in a box have no edge without being told.
    choose(&mut window, "Background", "Blue");
    assert_eq!(texts(&mut window, &bench)[0], "{box #2b4fa8}{color #ffd24a}One");
    choose(&mut window, "Outline", "Black");
    choose(&mut window, "Background", "None");
    assert_eq!(texts(&mut window, &bench)[0], "{color #ffd24a}One");
    press(&mut window, &[Key::Escape]);

    // The panel stays there for what is undone.
    click(&mut window, "Style");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&mut window, &bench)[0], "{edge #000000}{box #2b4fa8}{color #ffd24a}One");
    window.get_by_role_and_label(Role::Slider, "Fade in").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowRight, Key::ArrowRight, Key::ArrowRight]);
    click(&mut window, "Fade the background too");
    let file = saved(&mut window, &bench);
    assert!(file.contains("fade = [0.1, 0]\nfade_box = true"), "{file}");
}

#[test]
fn a_style_goes_to_the_chosen_words() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, &LINES.replace("One", "One two three"));
    select(&mut window, 4, 3);
    click(&mut window, "Style");
    assert_eq!(shows(&window, "Size, color, bold and italic are for the words that are chosen in the text."), 1);
    click(&mut window, "Italic");
    assert_eq!(texts(&mut window, &bench)[0], "One {i}two{/i} three");
    // The same words are still chosen.
    click(&mut window, "96");
    assert_eq!(texts(&mut window, &bench)[0], "One {i}{size 96}two{/size}{/i} three");
    click(&mut window, "Italic");
    click(&mut window, "54");
    assert_eq!(texts(&mut window, &bench)[0], "One two three");
}

#[test]
fn a_style_goes_to_all_the_chosen_lines() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    window.get_by_label_contains("Two").click_modifiers(Modifiers::SHIFT);
    window.run_steps(4);
    click(&mut window, "Style");
    click(&mut window, "Italic");
    assert_eq!(texts(&mut window, &bench), ["{i}One", "{i}Two"]);
}

#[test]
fn the_words_go_to_a_place() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Place");
    let field = |window: &Harness<'_, App>, name: &str| {
        window.get_by_role_and_label(Role::TextInput, name).accesskit_node().value().unwrap()
    };
    assert_eq!(["X", "Y"].map(|name| field(&window, name)), ["960", "1000"]);
    click(&mut window, "Center");
    let text = texts(&mut window, &bench)[0].clone();
    assert!(text.starts_with("{pos 960 5") && text.ends_with("}One"), "{text}");
    click(&mut window, "Bottom center");
    assert_eq!(texts(&mut window, &bench)[0], "One", "the usual place needs no tag");
    window.get_by_role_and_label(Role::RadioGroup, "Place").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowUp, Key::ArrowUp]);
    let top = texts(&mut window, &bench)[0].clone();
    assert!(top.starts_with("{pos 960 1"), "{top}");
    click(&mut window, "Use for the whole video");
    assert!(tells(&window, "The lines without {pos} now go to 960, 1"));
    let file = saved(&mut window, &bench);
    assert!(file.starts_with("place = [960, 1") && file.contains("\"One\"") && file.contains("\"Two\""), "{file}");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&mut window, &bench), [top.as_str(), "Two"]);

    write_in(&mut window, "X", "612,25");
    assert_eq!(texts(&mut window, &bench)[0], top.replace("960", "612.25"));
    press_with(&mut window, Modifiers::COMMAND, Key::Z);

    write_in(&mut window, "Angle at the start", "12,5°");
    assert_eq!(texts(&mut window, &bench)[0], format!("{{rot 12.5}}{top}"));
    window.get_by_role_and_label(Role::TextInput, "Angle at the end").focus();
    window.run_steps(2);
    press_with(&mut window, Modifiers::SHIFT, Key::ArrowUp);
    assert_eq!(texts(&mut window, &bench)[0], format!("{{rot 12.5 22.5}}{top}"));
    press(&mut window, &[Key::Escape]);
    press_with(&mut window, Modifiers::COMMAND, Key::ArrowDown);
    click(&mut window, "Place");
    click(&mut window, "Same as the line before");
    assert_eq!(texts(&mut window, &bench)[1], top.replace("One", "Two"));
}

/// The picture of the video, whatever someone does on it.
fn picture(window: &Harness<'_, App>) -> Rect {
    let is_it = |name: Option<String>| name.is_some_and(|name| name.ends_with("on the screen"));
    let mut parts = window.query_all_by_role(Role::GraphicsObject);
    parts.find(|part| is_it(part.accesskit_node().label())).expect("a video is open").rect()
}

/// Where a place of the screen of the game is on the window.
fn on_the_picture(window: &Harness<'_, App>, x: f32, y: f32) -> Pos2 {
    let picture = picture(window);
    picture.min + vec2(x, y) * picture.width() / 1920.0
}

/// The button of the mouse goes down somewhere, or up.
fn mouse(window: &mut Harness<'_, App>, pos: Pos2, pressed: bool) {
    window.hover_at(pos);
    window.run_steps(2);
    window.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    window.run_steps(2);
}

/// Whether the tools to draw are open.
fn has_tools(window: &Harness<'_, App>) -> bool {
    window.query_by_role_and_label(Role::RadioGroup, "Tool").is_some()
}

/// Turns the wheel so many times where the mouse is.
fn wheel(window: &mut Harness<'_, App>, delta: Vec2, times: usize, modifiers: Modifiers) {
    window.event(Event::ModifiersChanged(modifiers));
    for _ in 0..times {
        let (unit, phase, source) = (MouseWheelUnit::Point, TouchPhase::Move, MouseWheelSource::Wheel);
        window.event(Event::MouseWheel { unit, delta, phase, source, modifiers });
        window.run_steps(4);
    }
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    window.run_steps(2);
}

/// Holds what is at a place of the screen of the game, and moves it.
fn drag(window: &mut Harness<'_, App>, from: (f32, f32), to: (f32, f32), modifiers: Modifiers) {
    let [from, to] = [from, to].map(|(x, y)| on_the_picture(window, x, y));
    drag_at(window, from, to, modifiers);
}

#[test]
fn the_words_are_dragged_on_the_picture() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    drag(&mut window, (960.0, 980.0), (560.0, 380.0), Modifiers::NONE);
    let text = texts(&mut window, &bench)[0].clone();
    let place: Vec<f64> =
        text.trim_start_matches("{pos ").split(['}', ' ']).take(2).map(|side| side.parse().unwrap()).collect();
    assert!((place[0] - 560.0).abs() < 3.0 && (place[1] - 400.0).abs() < 3.0, "{text}");
    assert_eq!(studio(&window).videos.current().current(), Some(0));
    // All of it is one change.
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&mut window, &bench)[0], "One");
    // The middle attracts it, unless Alt is down.
    drag(&mut window, (960.0, 980.0), (966.0, 580.0), Modifiers::NONE);
    let text = texts(&mut window, &bench)[0].clone();
    assert!(text.starts_with("{pos 960 "), "{text}");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    drag(&mut window, (960.0, 980.0), (970.0, 580.0), Modifiers::ALT);
    let text = texts(&mut window, &bench)[0].clone();
    assert!(!text.starts_with("{pos 960 "), "{text}");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);

    // The keyboard goes by pixels.
    window.get_by_label("Text on the screen").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowLeft, Key::ArrowUp, Key::ArrowUp]);
    press_with(&mut window, Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(texts(&mut window, &bench)[0], "{pos 969 998}One");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&mut window, &bench)[0], "{pos 959 998}One");
    while studio(&window).videos.current().can_go(true) {
        press_with(&mut window, Modifiers::COMMAND, Key::Z);
    }
    assert_eq!(texts(&mut window, &bench)[0], "One");
    // A place without any word does nothing.
    drag(&mut window, (300.0, 300.0), (500.0, 500.0), Modifiers::NONE);
    assert_eq!(saved(&mut window, &bench), LINES);
}

#[test]
fn the_handle_turns_the_words() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, &LINES.replace("One", "{pos 960 540}{box #000000}One"));
    // Somewhere above the words.
    let at = on_the_picture(&window, 960.0, 520.0);
    window.hover_at(at);
    window.run_steps(3);
    let scale = 1920.0 / window.get_by_label("Text on the screen").rect().width();
    let handle = 540.0 - 80.0 - 33.0 * scale;
    drag(&mut window, (960.0, handle), (960.0 + 200.0, 507.0), Modifiers::NONE);
    assert_eq!(texts(&mut window, &bench)[0], "{rot 90}{pos 960 540}{box #000000}One");
}

/// Nothing else has to be translated, and the game shows nothing that someone still has to accept.
#[test]
fn the_lines_alone_can_be_installed() {
    let bench = Bench::with_videos();
    bench.folder.write(PROLOGUE, LINES.replace("text", "review = true\ntext"));
    let mut window = open_the_studio(&bench, "", USUAL);
    assert!(window.get_by_label("Install").accesskit_node().is_disabled());
    bench.folder.write(PROLOGUE, LINES);
    wait(&mut window);
    assert!(!window.get_by_label("Install").accesskit_node().is_disabled());
}

#[test]
fn a_video_says_when_the_game_does_not_show_its_lines() {
    let bench = Bench::with_videos();
    let video = bench.folder.read("STEINS;GATE/USRDIR/movie/1280x720/imv005.bk2");
    bench.folder.write("STEINS;GATE/USRDIR/movie/1280x720/imv001.bk2", video);
    let mut window = open_the_videos(&bench, "", vec2(1280.0, 2600.0));
    for (video, is_told) in [("imv005, 0:02, no line", false), ("imv001, 0:02, no line", true)] {
        click(&mut window, video);
        wait_for_the_studio(&mut window);
        assert_eq!(tells(&window, "The game does not show the lines of this video."), is_told, "{video}");
        // Back to the list.
        click(&mut window, "Videos");
    }
}
