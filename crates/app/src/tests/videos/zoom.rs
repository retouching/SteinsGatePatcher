//! What shows of a video closely, and the lines as the game can show them.

use super::follow::{corners, is_close, open_the_squares, show_a_surface};
use super::*;

const NONE: Modifiers = Modifiers::NONE;

/// The part of the screen that shows: its left, top, right and bottom.
fn part(window: &Harness<'_, App>) -> [f64; 4] {
    studio(window).videos.part()
}

#[test]
fn a_corner_goes_where_the_mouse_alone_could_not() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    show_a_surface(&mut window);
    assert!(window.query_by_label("1×").is_none());
    let mouse = on_the_picture(&window, 1500.0, 300.0);
    window.hover_at(mouse);
    wheel(&mut window, vec2(0.0, 120.0), 12, Modifiers::COMMAND);
    window.get_by_label("16×");
    // The place under the mouse has stayed there.
    let [left, top, right, bottom] = part(&window);
    assert_eq!((right - left, bottom - top), (120.0, 67.5));
    let picture = picture(&window);
    let at = |mouse: Pos2| {
        let share = (mouse - picture.min) / picture.size();
        [left + 120.0 * f64::from(share.x), top + 67.5 * f64::from(share.y)]
    };
    is_close(at(mouse), [1500.0, 300.0], 0.05);
    drag_at(&mut window, mouse, mouse + vec2(5.0, 2.0), NONE);
    let moved = corners(&window, 20)[1];
    is_close(moved, at(mouse + vec2(5.0, 2.0)), 0.05);
    is_close(moved, [1501.0, 300.5], 1.0);
    // Where there is nothing to take, the video goes with the mouse. The wheel and the middle button do it anywhere.
    let before = corners(&window, 20);
    let empty = picture.left_top() + vec2(30.0, 20.0);
    drag_at(&mut window, empty, empty + vec2(16.0, 0.0), NONE);
    let slid = part(&window);
    assert!(slid[0] < left && slid[1] == top, "{slid:?}");
    assert_eq!(corners(&window, 20), before);
    wheel(&mut window, vec2(0.0, 40.0), 1, NONE);
    assert!(part(&window)[1] < top);
    // The button that shows all of it does not touch what is under.
    click(&mut window, "16×");
    assert_eq!(part(&window), [0.0, 0.0, 1920.0, 1080.0]);
    assert_eq!(corners(&window, 20), before);
}

#[test]
fn the_zoom_is_in_the_settings_too() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Display and speed");
    window.get_by_label("Zoom on the video").focus();
    press(&mut window, &[Key::End]);
    press(&mut window, &[Key::Escape]);
    let [left, top, right, bottom] = part(&window);
    assert_eq!([(left + right) / 2.0, (top + bottom) / 2.0, right - left], [960.0, 540.0, 120.0]);
    wait_for_the_studio(&mut window);
    // The words are drawn for what shows, and the mouse still finds them.
    click(&mut window, "Display and speed");
    window.get_by_label("Zoom on the video").focus();
    press(&mut window, &[Key::Home]);
    press(&mut window, &[Key::Escape]);
    let mouse = on_the_picture(&window, 960.0, 980.0);
    window.hover_at(mouse);
    wheel(&mut window, vec2(0.0, 120.0), 2, Modifiers::COMMAND);
    assert!(part(&window)[0] > 0.0);
    drag_at(&mut window, mouse, mouse - vec2(40.0, 40.0), Modifiers::ALT);
    let text = &texts(&mut window, &bench)[0];
    assert!(text.starts_with("{pos 9") && !text.starts_with("{pos 960"), "{text}");
    // Another video shows whole.
    click(&mut window, "List of videos");
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    press_with(&mut window, Modifiers::COMMAND, Key::A);
    write(&mut window, "imv005");
    press(&mut window, &[Key::Enter]);
    wait_for_the_studio(&mut window);
    assert_eq!(part(&window), [0.0, 0.0, 1920.0, 1080.0]);
}

#[test]
fn the_lines_can_be_late_like_in_the_game() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    let has_lines = |window: &mut Harness<'_, App>, image| {
        booth(window).go_to(image);
        wait_for_the_studio(window);
        let ctx = window.ctx.clone();
        booth(window).overlay.picture(&ctx).is_some()
    };
    let around = |window: &mut Harness<'_, App>| [5, 6, 17, 18].map(|image| has_lines(window, image));
    assert_eq!(around(&mut window), [false, true, true, false]);
    for (choice, seen, said) in [
        ("Late", [false, false, true, true], "The texts are one image late, which can happen in the game."),
        ("Early", [true, true, false, false], "The texts are one image early, which can happen in the game."),
    ] {
        click(&mut window, "Display and speed");
        window.get_by_role_and_label(Role::RadioButton, choice).click();
        window.run_steps(3);
        press(&mut window, &[Key::Escape]);
        assert_eq!(around(&mut window), seen, "{choice}");
        assert!(tells(&window, said));
    }
    // The first image has none before it, and the last one none after.
    booth(&mut window).go_to(89);
    wait_for_the_studio(&mut window);
}
