//! What someone does with the mouse and the keyboard, one thing after the other.

use super::sound::pull;
use super::*;

fn hold(window: &mut Harness<'_, App>, key: Key, pressed: bool) {
    window.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    window.run_steps(2);
}

#[test]
fn a_change_is_undone_beside_the_list_of_videos() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, LINES, USUAL);
    drag(&mut window, (960.0, 980.0), (560.0, 380.0), Modifiers::NONE);
    assert_ne!(all_lines(&window)[0].text, "One");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(all_lines(&window)[0].text, "One");
    assert_eq!(rows(&window, "Lines of the video"), ["0:00.20, One", "0:01.00, Two"]);
}

#[test]
fn the_tools_open_beside_the_list_of_videos() {
    let bench = Bench::with_videos();
    let mut window = open_the_videos(&bench, LINES, USUAL);
    click(&mut window, "Draw");
    assert!(has_tools(&window));
}

#[test]
fn the_tools_stay_in_their_video() {
    let bench = Bench::with_videos();
    bench.folder.write(IMV, "[[line]]\nfrom = 0.1\nto = 1.2\ntext = \"{bold}Other\"\n");
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "0:00.20, One");
    click(&mut window, "Draw");
    assert!(has_tools(&window));
    click(&mut window, "Dialogue");
    wait_for_the_studio(&mut window);
    click(&mut window, "Problems");
    click(&mut window, "Go to the first one");
    wait_for_the_studio(&mut window);
    assert_eq!(studio(&window).videos.current().movie.name, "imv005");
    assert!(!has_tools(&window));
}

#[test]
fn a_key_held_in_a_video_marks_nothing_in_another() {
    let bench = Bench::with_videos();
    let other = "[[line]]\nfrom = 0.9\nto = 1.2\ntext = \"Other\"\n";
    bench.folder.write(IMV, other);
    let mut window = open_the_lines(&bench, LINES);
    booth(&mut window).go_to(3);
    window.run_steps(4);
    hold(&mut window, Key::F7, true);
    click(&mut window, "Videos");
    hold(&mut window, Key::F7, false);
    open_a_video(&mut window, "imv005");
    assert_eq!(lines(&window), ["0:00.90, Other"]);
}

#[test]
fn a_video_is_found_from_the_text() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    window.get_by_role_and_label(Role::MultilineTextInput, "Text of the line").focus();
    window.run_steps(2);
    window.event(Event::Text("a".into()));
    window.run_steps(1);
    open_a_video(&mut window, "imv005");
    assert_eq!(studio(&window).videos.current().movie.name, "imv005");
}

#[test]
fn a_click_on_a_corner_changes_nothing() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\ndraw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 2], color = \"#ffffff\" },\n]\n";
    let mut window = open_the_lines(&bench, text);
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    let middle = on_the_picture(&window, 600.0, 301.0);
    click_at(&mut window, middle);
    let corner = on_the_picture(&window, 800.0, 302.0);
    click_at(&mut window, corner);
    assert_eq!(saved(&mut window, &bench), text);
}

#[test]
fn a_click_on_the_handle_changes_nothing() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\ndraw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 200], color = \"#ffffff\", turn = 1.3 },\n]\n";
    let mut window = open_the_lines(&bench, text);
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    let middle = on_the_picture(&window, 600.0, 400.0);
    click_at(&mut window, middle);
    let scale = 1920.0 / picture(&window).width();
    let handle = on_the_picture(&window, 602.0, 300.0 - 30.5 * scale);
    click_at(&mut window, handle);
    assert_eq!(saved(&mut window, &bench), text);
}

#[test]
fn escape_puts_back_what_the_mouse_holds() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    let place = on_the_picture(&window, 960.0, 980.0);
    mouse(&mut window, place, true);
    window.hover_at(place - vec2(100.0, 100.0));
    window.run_steps(2);
    assert_ne!(all_lines(&window)[0].text, "One");
    press(&mut window, &[Key::Escape]);
    mouse(&mut window, place - vec2(100.0, 100.0), false);
    assert_eq!(all_lines(&window)[0].text, "One");
    assert!(!studio(&window).videos.current().can_go(true));
}

#[test]
fn escape_puts_back_a_line_that_moves_along_the_sound() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    let [from, to] = [0.4, 0.8].map(|at| sound::moment(&window, (at, sound::LENGTH), 19.0));
    mouse(&mut window, from, true);
    window.hover_at(to);
    window.run_steps(2);
    assert_ne!(times(&window)[0], [0.2, 0.6]);
    press(&mut window, &[Key::Escape]);
    mouse(&mut window, to, false);
    assert_eq!(times(&window)[0], [0.2, 0.6]);
}

#[test]
fn escape_puts_back_a_shape() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\ndraw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 200], color = \"#ffffff\" },\n]\n";
    let mut window = open_the_lines(&bench, text);
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    let before = all_lines(&window);
    let [from, to] = [(600.0, 400.0), (700.0, 500.0)].map(|(x, y)| on_the_picture(&window, x, y));
    mouse(&mut window, from, true);
    window.hover_at(to);
    window.run_steps(2);
    assert_ne!(all_lines(&window), before);
    press(&mut window, &[Key::Escape]);
    mouse(&mut window, to, false);
    assert_eq!(all_lines(&window), before);
    assert!(has_tools(&window));
}

#[test]
fn a_corner_taken_while_it_plays_is_put_on_one_image() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    follow::show_a_surface(&mut window);
    booth(&mut window).player.play();
    window.run_steps(1);
    let place = on_the_picture(&window, 1200.0, 500.0);
    mouse(&mut window, place, true);
    for turn in 1..12 {
        window.hover_at(place + vec2(4.0 * turn as f32, 0.0));
        window.step();
        std::thread::sleep(Duration::from_millis(40));
    }
    mouse(&mut window, place + vec2(44.0, 0.0), false);
    let surface = all_lines(&window)[0].surface.clone().unwrap();
    assert!(surface.fix.len() <= 1, "{:?}", surface.fix);
}

#[test]
fn a_shape_taken_while_it_plays_stops_the_video() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0\nto = 2.9\ntext = \"One\"\ndraw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 200], color = \"#ffffff\" },\n]\n\n[[line.key]]\nat = 0\ndraw = [{ number = 1, at = [400, 300] }]\n";
    let mut window = open_the_lines(&bench, text);
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    booth(&mut window).player.play();
    window.run_steps(1);
    let place = on_the_picture(&window, 600.0, 400.0);
    mouse(&mut window, place, true);
    for turn in 1..12 {
        window.hover_at(place + vec2(4.0 * turn as f32, 0.0));
        window.step();
        std::thread::sleep(Duration::from_millis(40));
    }
    mouse(&mut window, place + vec2(44.0, 0.0), false);
    let line = &all_lines(&window)[0];
    assert!(line.keys.len() <= 2, "{:?}", line.keys);
}

#[test]
fn a_search_goes_on_when_the_line_ends_at_another_time() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    follow::show_a_surface(&mut window);
    window.get_by_role_and_label(Role::Button, "Track").click();
    window.step();
    window.key_press(Key::F8);
    window.run_steps(4);
    wait_until(&mut window, |window| window.query_by_label("Stop").is_none());
    wait_for_the_studio(&mut window);
    assert!(all_lines(&window)[0].surface.as_ref().unwrap().path.len() > 1);
}

#[test]
fn a_search_that_is_dropped_says_so() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    follow::show_a_surface(&mut window);
    window.get_by_role_and_label(Role::Button, "Track").click();
    window.step();
    // The last corner goes back to where it was.
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    wait_until(&mut window, |window| window.query_by_label("Stop").is_none());
    assert_eq!(all_lines(&window)[0].surface.as_ref().unwrap().path.len(), 1);
    assert!(tells(&window, "What the line tracks has changed. The search has stopped."));
}

#[test]
fn words_that_follow_a_surface_go_where_the_mouse_goes() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.1\nto = 2.9\ntext = \"{pos 900 600}One\"\n\n[line.track]\nstart = 0.1\npath = [[0.1, 500, 500]]\n";
    let mut window = open_the_lines(&bench, text);
    let place = |window: &Harness<'_, App>| all_lines(window)[0].text.clone();
    drag(&mut window, (900.0, 580.0), (952.0, 580.0), Modifiers::NONE);
    let snapped = place(&window);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    drag(&mut window, (900.0, 580.0), (952.0, 580.0), Modifiers::ALT);
    assert_eq!(snapped, place(&window));
}

#[test]
fn the_arrows_move_words_that_are_partly_outside() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, &LINES.replace("One", "{pos -40 540.25}A long line of words"));
    window.get_by_label("Text on the screen").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowRight]);
    assert_eq!(all_lines(&window)[0].text, "{pos -39 540.25}A long line of words");
}

#[test]
fn a_key_passes_over_another_one() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 2.002\ntext = \"One\"\n\n[[line.key]]\nat = 0.501\nopacity = 0\n\n[[line.key]]\nat = 1.001\nopacity = 1\n";
    let mut window = open_the_lines(&bench, text);
    let keys = |window: &Harness<'_, App>| -> Vec<_> {
        all_lines(window)[0].keys.iter().map(|key| (key.at.seconds(), key.opacity)).collect()
    };
    pull(&mut window, 0.501, 1.501, 8.0, Modifiers::ALT);
    assert_eq!(keys(&window), [(1.001, Some(1.0)), (1.502, Some(0.0))]);
    // Put on the other one, it takes its place.
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    pull(&mut window, 0.501, 1.001, 8.0, Modifiers::ALT);
    assert_eq!(keys(&window), [(1.001, Some(0.0))]);
}

fn open_at_the_lines(bench: &Bench, lines: &str, pace: f32) -> Harness<'static, App> {
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    bench.folder.write(PROLOGUE, lines);
    let mut window = open_at(bench.app(Language::English, vec![translation.path]), USUAL, true, pace);
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    click(&mut window, "Videos");
    wait_for_the_studio(&mut window);
    open_a_video(&mut window, "prologue01");
    window
}

#[test]
fn two_fields_are_two_changes() {
    let bench = Bench::with_videos();
    let mut window = open_at_the_lines(&bench, LINES, 0.02);
    for name in ["Start", "End"] {
        window.get_by_role_and_label(Role::TextInput, name).focus();
        window.run_steps(2);
        press(&mut window, &[Key::ArrowUp]);
    }
    let after = times(&window);
    assert!(after[0][0] != 0.2 && after[0][1] != 0.6, "{after:?}");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    let undone = times(&window);
    assert_eq!((undone[0][0], undone[0][1]), (after[0][0], 0.6));
}

#[test]
fn two_numbers_of_a_shape_are_two_changes() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\ndraw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 200], color = \"#ffffff\" },\n]\n";
    let mut window = open_at_the_lines(&bench, text, 0.02);
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    let middle = on_the_picture(&window, 600.0, 400.0);
    click_at(&mut window, middle);
    click(&mut window, "Numbers");
    for name in ["X of the shape", "Width of the shape"] {
        window.get_by_role_and_label(Role::TextInput, name).focus();
        window.run_steps(2);
        press(&mut window, &[Key::ArrowUp]);
    }
    let shape = |window: &Harness<'_, App>| format!("{:?}", all_lines(window)[0].shapes[0].form);
    assert_eq!(shape(&window), "Rect { at: [401.0, 300.0], size: [401.0, 200.0] }");
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(shape(&window), "Rect { at: [401.0, 300.0], size: [400.0, 200.0] }");
}

#[test]
fn all_that_the_keyboard_goes_through_has_a_name() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    let tour = |window: &mut Harness<'_, App>, title: &str| {
        let mut seen = Vec::new();
        for _ in 0..70 {
            press(window, &[Key::Tab]);
            let name = focused(window);
            assert!(!name.is_empty(), "{title}: something has no name after {:?}", seen.last());
            seen.push(name);
        }
        assert!(seen[1..].contains(&seen[0]), "{title}: the keyboard never comes back");
    };
    tour(&mut window, "the line");
    click(&mut window, "Draw");
    drag(&mut window, (400.0, 300.0), (800.0, 500.0), Modifiers::NONE);
    tour(&mut window, "the drawing");
    press(&mut window, &[Key::Escape, Key::Escape]);
    follow::show_a_surface(&mut window);
    tour(&mut window, "the surface");
    click(&mut window, "Done");
    for panel in ["Style", "Place"] {
        click(&mut window, panel);
        tour(&mut window, panel);
        press(&mut window, &[Key::Escape]);
    }
}

#[test]
fn a_panel_opens_and_closes_with_the_keyboard() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    for panel in ["Style", "Place"] {
        enter(&mut window, panel);
        let mut seen = Vec::new();
        for _ in 0..5 {
            press(&mut window, &[Key::Tab]);
            seen.push(focused(&window));
        }
        press(&mut window, &[Key::Escape]);
        assert_eq!(focused(&window), panel);
    }
}

#[test]
fn a_shape_is_added_with_the_keyboard() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    enter(&mut window, "Draw");
    enter(&mut window, "More actions on the shape");
    enter(&mut window, "Add in the middle");
    let shape = |window: &Harness<'_, App>| format!("{:?}", all_lines(window)[0].shapes[0].form);
    assert_eq!(shape(&window), "Rect { at: [720.0, 405.0], size: [480.0, 270.0] }");
    window.get_by_label("Drawing on the screen").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowRight]);
    assert_eq!(shape(&window), "Rect { at: [721.0, 405.0], size: [480.0, 270.0] }");
}

#[test]
fn a_surface_is_shown_with_the_keyboard() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    enter(&mut window, "Place");
    enter(&mut window, "Track a surface");
    enter(&mut window, "Frame in the middle");
    let line = &all_lines(&window)[0];
    let corners = line.surface.as_ref().unwrap().at(line.from).0;
    assert_eq!(corners, [[720.0, 405.0], [1200.0, 405.0], [1200.0, 675.0], [720.0, 675.0]]);
}

#[test]
fn a_point_is_shown_with_the_keyboard() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    enter(&mut window, "Place");
    enter(&mut window, "Track a point");
    enter(&mut window, "Point in the middle");
    window.get_by_label("Track");
    // The keyboard is on the picture: from the middle to a square.
    let far = |window: &mut Harness<'_, App>, key: Key, times: usize| {
        (0..times).for_each(|_| press_with(window, Modifiers::SHIFT, key));
    };
    far(&mut window, Key::ArrowLeft, 46);
    far(&mut window, Key::ArrowUp, 4);
    press(&mut window, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowRight]);
    assert!(all_lines(&window)[0].track.is_none());
    press(&mut window, &[Key::Enter]);
    follow::wait_for_the_search(&mut window);
    let point = |window: &Harness<'_, App>, image: u32| follow::point(window, image);
    assert_eq!(point(&window, 20), [501.0, 502.0]);
    follow::is_close(point(&window, 39), [396.0, 502.0], 5.0);

    // The arrows go on from what was found.
    window.get_by_label("Tracking on the screen").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowRight]);
    press(&mut window, &[Key::Enter]);
    follow::wait_for_the_search(&mut window);
    assert_eq!(point(&window, 20), [502.0, 502.0]);
    // Without another place, Enter ends it.
    press(&mut window, &[Key::Enter]);
    assert!(window.query_by_label("Tracking on the screen").is_none());
}
