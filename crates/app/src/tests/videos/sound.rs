//! The sound of a video, along its lines.

use eframe::egui::accesskit::Toggled;
use eframe::egui::{MouseWheelSource, MouseWheelUnit, TouchPhase, pos2};

use super::*;

/// Where a moment is along the sound of a video of this length, all of which shows. `up` counts from the bottom.
pub(super) fn moment(window: &Harness<'_, App>, (at, length): (f32, f32), up: f32) -> Pos2 {
    let sound = window.get_by_label("Sound and lines").rect();
    pos2(sound.left() + sound.width() * at / length, sound.bottom() - up)
}

/// The length of `prologue01`, in seconds.
const LENGTH: f32 = 90.0 / 29.97;
/// How far the lines are from the bottom, and the sound.
const LINE: f32 = 19.0;
const WAVE: f32 = 70.0;

/// Moves what is at a moment to another one.
pub(super) fn pull(window: &mut Harness<'_, App>, from: f32, to: f32, up: f32, modifiers: Modifiers) {
    let [from, to] = [from, to].map(|at| moment(window, (at, LENGTH), up));
    drag_at(window, from, to, modifiers);
}

/// Both clicks come in one picture of the window: the test goes slower than a hand.
pub(super) fn double_click(window: &mut Harness<'_, App>, pos: Pos2) {
    window.hover_at(pos);
    window.run_steps(2);
    let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
    let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers };
    window.input_mut().events.extend([true, false, true, false].map(event));
    window.run_steps(4);
}

/// When the lines start and end, in the file.
fn moments(window: &mut Harness<'_, App>, bench: &Bench) -> Vec<[f64; 2]> {
    let text = saved(window, bench);
    let all = |name: &str| -> Vec<f64> {
        text.lines().filter_map(|line| line.strip_prefix(name)).map(|value| value.parse().unwrap()).collect()
    };
    all("from = ").into_iter().zip(all("to = ")).map(|(from, to)| [from, to]).collect()
}

#[test]
fn a_click_along_the_sound_goes_there() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    let place = moment(&window, (2.01, LENGTH), WAVE);
    click_at(&mut window, place);
    assert_eq!(image(&mut window), 60);
    // It plays again once the mouse lets go.
    click(&mut window, "Play");
    let button = |pressed, pos| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let place = moment(&window, (0.51, LENGTH), WAVE);
    window.hover_at(place);
    window.run_steps(1);
    window.event(button(true, place));
    window.run_steps(2);
    assert!(!booth(&mut window).player.is_playing());
    assert_eq!(image(&mut window), 15);
    let place = moment(&window, (0.81, LENGTH), WAVE);
    window.hover_at(place);
    window.run_steps(2);
    assert_eq!(image(&mut window), 24);
    window.event(button(false, place));
    window.run_steps(1);
    assert!(booth(&mut window).player.is_playing());
    assert_eq!(saved(&mut window, &bench), LINES);
}

#[test]
fn a_double_click_along_the_sound_writes_a_line() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, "");
    let place = moment(&window, (2.01, LENGTH), WAVE);
    double_click(&mut window, place);
    write(&mut window, "Tuturu!");
    assert_eq!(lines(&window), ["0:02.00, Tuturu!"]);
    assert_eq!(moments(&mut window, &bench), [[2.002, 3.003]]);
}

#[test]
fn the_ends_of_a_line_are_dragged() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    let undo = |window: &mut Harness<'_, App>| press_with(window, Modifiers::COMMAND, Key::Z);
    // The next line attracts it.
    pull(&mut window, 0.6, 0.98, LINE, Modifiers::NONE);
    assert_eq!(moments(&mut window, &bench)[0], [0.2, 1.001]);
    undo(&mut window);
    assert_eq!(saved(&mut window, &bench), LINES, "all of it is one change");
    // Without anything that attracts it, it stops on an image.
    pull(&mut window, 0.6, 0.98, LINE, Modifiers::ALT);
    assert_eq!(moments(&mut window, &bench)[0], [0.2, 0.968]);
    undo(&mut window);
    // The line that is open has its ends along the sound too.
    pull(&mut window, 0.2, 0.41, WAVE, Modifiers::NONE);
    assert_eq!(moments(&mut window, &bench)[0], [0.4, 0.6]);
    // One image is left.
    pull(&mut window, 0.4, 0.9, WAVE, Modifiers::NONE);
    assert_eq!(moments(&mut window, &bench)[0], [0.567, 0.6]);
    undo(&mut window);
    undo(&mut window);
    // Someone speaks at the second 2.
    pull(&mut window, 1.4, 2.02, LINE, Modifiers::NONE);
    assert_eq!(moments(&mut window, &bench)[1], [1.0, 2.002]);
    assert_eq!(studio(&window).videos.current().current(), Some(1));
}

#[test]
fn the_lines_are_dragged_together() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    pull(&mut window, 0.4, 0.7, LINE, Modifiers::NONE);
    assert_eq!(moments(&mut window, &bench), [[0.501, 0.901], [1.0, 1.4]]);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    window.get_by_label("0:01.00, Two").click_modifiers(Modifiers::COMMAND);
    window.run_steps(4);
    window.get_by_label("2 lines chosen");
    pull(&mut window, 0.4, 0.7, LINE, Modifiers::ALT);
    assert_eq!(moments(&mut window, &bench), [[0.501, 0.901], [1.301, 1.702]]);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(saved(&mut window, &bench), LINES);
    // The menu of the line that is under the mouse, and not of the one that is chosen.
    click(&mut window, "0:00.20, One");
    let place = moment(&window, (1.2, LENGTH), LINE);
    window.hover_at(place);
    for pressed in [true, false] {
        let (button, modifiers) = (PointerButton::Secondary, Modifiers::NONE);
        window.event(Event::PointerButton { pos: place, button, pressed, modifiers });
        window.run_steps(2);
    }
    click(&mut window, "Delete");
    assert_eq!(lines(&window), ["0:00.20, One"]);
}

#[test]
fn the_mouse_lets_go_of_a_line_that_leaves() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "0:01.00, Two");
    press_with(&mut window, Modifiers::COMMAND, Key::D);
    assert_eq!(lines(&window).len(), 3);
    // On the second row: they show at the same time.
    let place = moment(&window, (1.2, LENGTH), LINE);
    let button = |pressed, pos| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    window.hover_at(place);
    window.run_steps(2);
    window.event(button(true, place));
    window.run_steps(2);
    window.hover_at(place + vec2(30.0, 0.0));
    window.run_steps(2);
    // What it did, then the copy itself.
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    window.hover_at(place + vec2(60.0, 0.0));
    window.run_steps(2);
    window.event(button(false, place + vec2(60.0, 0.0)));
    window.run_steps(2);
    assert_eq!(lines(&window), ["0:00.20, One", "0:01.00, Two"]);
}

#[test]
fn the_sound_shows_as_someone_likes() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    booth(&mut window).go_to(0);
    let options = |window: &mut Harness<'_, App>| click(window, "Display and speed");
    let is_on = |window: &Harness<'_, App>, name: &str| {
        window.get_by_role_and_label(Role::Switch, name).accesskit_node().toggled() == Some(Toggled::True)
    };
    options(&mut window);
    click(&mut window, "Wave");
    assert_eq!(["Wave", "Spectrogram"].map(|name| is_on(&window, name)), [false, true]);
    click(&mut window, "Spectrogram");
    assert_eq!(["Wave", "Spectrogram"].map(|name| is_on(&window, name)), [true, false], "one of them stays");
    window.get_by_role_and_label(Role::Slider, "Zoom on the sound").focus();
    window.run_steps(2);
    press(&mut window, &[Key::End]);
    click(&mut window, "Keyboard shortcuts");
    assert_eq!(shows(&window, "Play the line again"), 1);
    press(&mut window, &[Key::Enter]);
    assert!(is_on(&window, "Wave"), "the keyboard was on the button that goes back");
    press(&mut window, &[Key::Escape]);
    // The images are 64 points wide.
    let sound = window.get_by_label("Sound and lines").rect();
    click_at(&mut window, sound.left_bottom() + vec2(64.0 * 3.5, -WAVE));
    assert_eq!(image(&mut window), 3);
    // Back to all of it with the wheel.
    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    for _ in 0..12 {
        let delta = vec2(0.0, -120.0);
        let (unit, phase, source) = (MouseWheelUnit::Point, TouchPhase::Move, MouseWheelSource::Wheel);
        window.event(Event::MouseWheel { unit, delta, phase, source, modifiers: Modifiers::COMMAND });
        window.run_steps(4);
    }
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    let place = moment(&window, (2.01, LENGTH), WAVE);
    click_at(&mut window, place);
    assert_eq!(image(&mut window), 60);

    window.get_by_role_and_label(Role::RadioButton, "Images").click();
    wait_for_the_studio(&mut window);
    window.get_by_role_and_label(Role::RadioButton, "Time").click();
    window.run_steps(3);
    click(&mut window, "Enlarge the screen");
    assert!(window.query_by_label("Sound and lines").is_none());
    options(&mut window);
    assert!(window.query_by_label("Wave").is_none());
}

#[test]
fn a_mute_video_has_lines_too() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, "", USUAL);
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    write(&mut window, "imv005");
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    assert_eq!(shows(&window, "This video has no sound."), 1);
    let place = moment(&window, (0.51, 45.0 / 29.97), LINE);
    double_click(&mut window, place);
    write(&mut window, "Tuturu!");
    assert_eq!(lines(&window), ["0:00.50, Tuturu!"]);
}
