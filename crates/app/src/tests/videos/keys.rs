//! What a line does at one image: its keys, in the panels, on the picture and along the sound.

use sgp_engine::videos::{Key as Setting, Line};

use super::*;

const NONE: Modifiers = Modifiers::NONE;
/// Images of `prologue01` each second.
const RATE: f64 = 29.97;
/// A line from the image 6 to the image 17, whose words are in a box.
const BOX: &str = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"{pos 960 540}{box #ffffff}One\"\n";

fn line(window: &Harness<'_, App>) -> Line {
    studio(window).videos.current().current_line().unwrap().clone()
}

/// What each key says about something, with its image.
fn keys<T>(window: &Harness<'_, App>, get: impl Fn(&Setting) -> Option<T>) -> Vec<(u32, T)> {
    line(window).keys.iter().filter_map(|key| Some((key.at.image(RATE), get(key)?))).collect()
}

fn go_to(window: &mut Harness<'_, App>, image: u32) {
    booth(window).go_to(image);
    window.run_steps(3);
}

/// Clicks on the mark of a setting.
fn mark(window: &mut Harness<'_, App>, setting: &str) {
    window.get_by_role_and_label(Role::CheckBox, &format!("{setting}: key at this image")).click();
    window.run_steps(4);
}

fn undo(window: &mut Harness<'_, App>) {
    press_with(window, Modifiers::COMMAND, Key::Z);
}

#[test]
fn the_words_get_transparent_during_the_line() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    go_to(&mut window, 10);
    click(&mut window, "Style");
    // Without a mark, it is for all of the line.
    write_in(&mut window, "Opacity", "40 %");
    assert_eq!(keys(&window, |key| key.opacity), [(6, 0.4)]);
    write_in(&mut window, "Opacity", "100");
    assert_eq!(line(&window).keys, [], "as if nothing was said");
    write_in(&mut window, "Opacity", "40");
    mark(&mut window, "Opacity");
    write_in(&mut window, "Opacity", "80");
    assert_eq!(keys(&window, |key| key.opacity), [(6, 0.4), (10, 0.8)]);
    go_to(&mut window, 8);
    window.get_by_label("2 keys in the line");
    let shown = window.get_by_role_and_label(Role::TextInput, "Opacity").accesskit_node().value().unwrap();
    assert_eq!(shown, "60%");
    window.get_by_role_and_label(Role::Slider, "Opacity").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowRight]);
    assert_eq!(keys(&window, |key| key.opacity), [(6, 0.4), (8, 0.61), (10, 0.8)]);
    undo(&mut window);
    click(&mut window, "Next key");
    assert_eq!(image(&mut window), 10);
    mark(&mut window, "Opacity");
    assert_eq!(keys(&window, |key| key.opacity), [(6, 0.4)]);
    write_in(&mut window, "Blur up and down", "2,5");
    assert_eq!(keys(&window, |key| key.blur), [(6, [0.0, 2.5])]);
    write_in(&mut window, "Blur up and down", "0");
    assert_eq!(keys(&window, |key| key.blur), []);
    let file = saved(&mut window, &bench);
    assert!(file.contains("[[line.key]]\nat = 0.2\nopacity = 0.4\n"), "{file}");
}

#[test]
fn the_words_change_their_size_and_their_place() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Style");
    write_in(&mut window, "Size", "60,5");
    assert_eq!(texts(&mut window, &bench)[0], "{size 60.5}One");
    mark(&mut window, "Size");
    go_to(&mut window, 12);
    click(&mut window, "96");
    assert_eq!(keys(&window, |key| key.size), [(6, 60.5), (12, 96.0)]);
    assert_eq!(line(&window).text, "{size 60.5}One");
    press(&mut window, &[Key::Escape]);
    click(&mut window, "Place");
    mark(&mut window, "Place");
    go_to(&mut window, 6);
    click(&mut window, "Center");
    let places = keys(&window, |key| key.pos);
    assert!(matches!(places[..], [(6, [960.0, y]), (12, [960.0, 1000.0])] if y < 600.0), "{places:?}");
    write_in(&mut window, "Angle at the end", "11");
    // Two angles become two keys.
    go_to(&mut window, 11);
    mark(&mut window, "Angle");
    let angles = keys(&window, |key| key.turn);
    assert!(matches!(angles[..], [(6, 0.0), (11, middle), (17, 11.0)] if (middle - 5.0).abs() < 0.6), "{angles:?}");
    write_in(&mut window, "Angle", "-3");
    assert_eq!(keys(&window, |key| key.turn)[1], (11, -3.0));
    press(&mut window, &[Key::Escape]);

    // The mouse and the keyboard change the same keys.
    go_to(&mut window, 12);
    drag(&mut window, (960.0, 970.0), (700.0, 770.0), Modifiers::ALT);
    let places = keys(&window, |key| key.pos);
    assert!(matches!(places[..], [(6, [960.0, _]), (12, [x, _])] if (x - 700.0).abs() < 3.0), "{places:?}");
    press(&mut window, &[Key::ArrowUp]);
    assert_eq!(keys(&window, |key| key.pos)[1].1[1], places[1].1[1] - 1.0);
}

#[test]
fn the_edges_of_the_background_are_dragged() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, BOX);
    let sides = |window: &Harness<'_, App>| keys(window, |key| key.bounds);
    let close = |found: &[f64; 4], wanted: [f64; 4]| found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 4.0);
    click(&mut window, "Style");
    let numbers = [("Left edge", "800,25"), ("Right edge", "1120"), ("Top edge", "440"), ("Bottom edge", "560,5")];
    for (side, number) in numbers {
        write_in(&mut window, side, number);
    }
    assert_eq!(sides(&window), [(6, [800.25, 440.0, 1120.0, 560.5])]);
    press(&mut window, &[Key::Escape]);
    // The mouse takes an edge anywhere, by whole pixels.
    drag(&mut window, (800.0, 460.0), (700.0, 470.0), NONE);
    drag(&mut window, (900.0, 440.0), (960.0, 400.0), NONE);
    assert!(close(&sides(&window)[0].1, [700.0, 400.0, 1120.0, 560.0]), "{:?}", sides(&window));
    assert_eq!(sides(&window)[0].1.map(f64::fract), [0.0, 0.0, 0.0, 0.5]);
    undo(&mut window);
    assert!(close(&sides(&window)[0].1, [700.0, 440.0, 1120.0, 560.0]), "one change for each edge");
    // It never turns inside out.
    drag(&mut window, (1120.0, 460.0), (300.0, 460.0), NONE);
    let [left, _, right, _] = sides(&window)[0].1;
    assert_eq!(right, left + 4.0);
    undo(&mut window);

    // It goes with the words, and turns with them.
    let [left, top, right, bottom] = sides(&window)[0].1;
    drag(&mut window, (960.0, 510.0), (960.0, 710.0), Modifiers::ALT);
    let by = line(&window).pos().unwrap()[1] - 540.0;
    assert!((by - 200.0).abs() < 3.0);
    assert_eq!(sides(&window), [(6, [left, top + by, right, bottom + by])]);
    undo(&mut window);
    click(&mut window, "Place");
    write_in(&mut window, "Angle at the start", "90");
    press(&mut window, &[Key::Escape]);
    // The words turn around their middle. Their left is at the top now.
    let spots = {
        let Studio { videos, project, .. } = studio(&window);
        let show = videos.current().video.in_studio(project.info().edition, project.fonts());
        show.spots(line(&window).from)
    };
    let [first, .., last] = spots.iter().find(|spot| spot.what == sgp_engine::videos::What::Box).unwrap().corners;
    let edge = [(first[0] + last[0]) / 2.0 + 12.0, first[1]].map(|side| side as f32);
    drag(&mut window, (edge[0], edge[1]), (edge[0], edge[1] + 50.0), NONE);
    let turned = sides(&window)[0].1;
    assert!(close(&turned, [left + 50.0, top, right, bottom]), "{turned:?}");

    // Without a number, it is around the words again. It has no edge without a color.
    click(&mut window, "Style");
    window.get_by_role_and_label(Role::TextInput, "Left edge").focus();
    window.run_steps(2);
    press_with(&mut window, Modifiers::COMMAND, Key::A);
    press(&mut window, &[Key::Backspace, Key::Enter]);
    assert_eq!(sides(&window), []);
    undo(&mut window);
    window.get_by_role_and_label(Role::RadioGroup, "Background").get_by_label("None").click();
    window.run_steps(4);
    assert_eq!(sides(&window), []);
    assert!(window.query_by_label("Left edge").is_none());
}

#[test]
fn a_background_grows_at_some_images() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, BOX);
    go_to(&mut window, 12);
    click(&mut window, "Style");
    mark(&mut window, "Background");
    window.get_by_role_and_label(Role::CheckBox, "Background: hold until the next key").click();
    window.run_steps(4);
    let first = keys(&window, |key| key.bounds)[0].1;
    go_to(&mut window, 13);
    write_in(&mut window, "Top edge", "300");
    assert_eq!(keys(&window, |key| key.bounds.map(|sides| sides[1])), [(12, first[1]), (13, 300.0)]);
    // What comes after a key that is held is held too.
    assert_eq!(keys(&window, |key| Some(key.hold)), [(12, true), (13, true)]);
}

#[test]
fn a_color_of_the_video_goes_to_the_words() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    for (name, place, tag) in [("letters", [1500.0, 200.0], "color"), ("background", [300.0, 700.0], "box")] {
        let color = booth(&mut window).color_at(place).unwrap();
        click(&mut window, "Style");
        click(&mut window, &format!("Take the color of the {name} in the video"));
        assert!(window.query_by_label("Fade in").is_none(), "nothing is over the video");
        let place = on_the_picture(&window, place[0] as f32, place[1] as f32);
        click_at(&mut window, place);
        let text = texts(&mut window, &bench)[0].clone();
        assert!(text.contains(&format!("{{{tag} {color}}}")), "{text}");
    }
}

#[test]
fn keys_are_dragged_along_the_sound() {
    let bench = Bench::with_videos();
    let keys_of_the_line = "key = [{ at = 0.334, opacity = 0.5 }, { at = 0.4, pos = [900, 900], hold = true }]\n";
    let mut window = open_the_lines(&bench, &LINES.replacen("\n\n", &format!("\n{keys_of_the_line}\n"), 1));
    // Near the bottom of the line, which is the first one of its row.
    const UP: f32 = 8.0;
    let all = |window: &Harness<'_, App>| keys(window, |key| Some((key.opacity, key.pos)));
    let (faint, placed) = ((Some(0.5), None), (None, Some([900.0; 2])));
    assert_eq!(all(&window), [(10, faint), (12, placed)]);
    sound::pull(&mut window, 0.335, 0.51, UP, NONE);
    assert_eq!(all(&window), [(12, placed), (15, faint)]);
    assert_eq!(image(&mut window), 15, "the video shows what changes");
    undo(&mut window);
    assert_eq!(all(&window), [(10, faint), (12, placed)], "it is one change");
    // It stays in its line.
    sound::pull(&mut window, 0.401, 2.0, UP, NONE);
    assert_eq!(all(&window), [(10, faint), (17, placed)]);
    // A click goes there.
    let place = sound::moment(&window, (0.335, 3.0), UP);
    click_at(&mut window, place);
    assert_eq!((image(&mut window), all(&window).len()), (10, 2));

    // All of them go with the line, image by image.
    sound::pull(&mut window, 0.45, 1.95, 18.0, Modifiers::ALT);
    let start = line(&window).from.image(RATE);
    assert!(start > 40);
    assert_eq!(all(&window), [(start + 4, faint), (start + 11, placed)]);
    let from = line(&window).from.seconds() as f32;
    // A line that starts later has what showed there.
    sound::pull(&mut window, from, from + 7.0 / RATE as f32, 18.0, Modifiers::ALT);
    assert_eq!(line(&window).from.image(RATE), start + 7);
    let shown = line(&window).keys;
    assert_eq!(Setting::value(&shown, line(&window).from, |key| key.opacity), Some(0.5));
}
