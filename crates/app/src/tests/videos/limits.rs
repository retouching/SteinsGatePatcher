//! Lines, shapes and numbers against their limits.

use eframe::egui::pos2;

use super::sound::pull;
use super::*;

#[test]
fn lines_keep_their_length_against_the_start() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    pull(&mut window, 0.5, 0.1, 19.0, Modifiers::ALT);
    let [from, to] = times(&window)[0];
    assert!(from < 0.01 && (to - from - 0.4).abs() < 0.04, "{from} {to}");
}

#[test]
fn chosen_lines_stay_apart_against_the_end() {
    let bench = Bench::with_videos();
    let text = LINES.replace("from = 1\nto = 1.4", "from = 2.4\nto = 2.8");
    let mut window = open_the_lines(&bench, &text);
    click(&mut window, "0:00.20, One");
    window.get_by_label("0:02.40, Two").click_modifiers(Modifiers::COMMAND);
    window.run_steps(4);
    pull(&mut window, 0.4, 1.2, 19.0, Modifiers::ALT);
    let found = times(&window);
    let gap = found[1][0] - found[0][0];
    let length = found[1][1] - found[1][0];
    assert!((gap - 2.2).abs() < 0.05 && (length - 0.4).abs() < 0.05, "{found:?}");
}

#[test]
fn chosen_lines_stay_apart_against_the_start() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "0:00.20, One");
    window.get_by_label("0:01.00, Two").click_modifiers(Modifiers::COMMAND);
    window.run_steps(4);
    pull(&mut window, 1.2, 0.4, 19.0, Modifiers::ALT);
    let found = times(&window);
    let gap = found[1][0] - found[0][0];
    let length = found[0][1] - found[0][0];
    assert!((gap - 0.8).abs() < 0.05 && (length - 0.4).abs() < 0.05, "{found:?}");
}

#[test]
fn a_line_keeps_its_length_against_the_end() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    pull(&mut window, 1.2, 2.95, 19.0, Modifiers::ALT);
    let [from, to] = times(&window)[1];
    assert!((to - from - 0.4).abs() < 0.04, "{from} {to}");
}

#[test]
fn a_line_keeps_its_keys_against_the_start() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.4\nto = 1.001\ntext = \"One\"\n\n[[line.key]]\nat = 0.501\nopacity = 0\n\n[[line.key]]\nat = 0.801\nopacity = 1\n";
    let mut window = open_the_lines(&bench, text);
    assert_eq!(problems(&window), [""; 0]);
    pull(&mut window, 0.9, 0.3, 19.0, Modifiers::ALT);
    assert_eq!(problems(&window), [""; 0]);
    assert_eq!(all_lines(&window)[0].keys.len(), 2);
}

#[test]
fn a_line_keeps_its_keys_against_the_end() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 1.4\nto = 2.002\ntext = \"One\"\n\n[[line.key]]\nat = 1.502\nopacity = 0\n\n[[line.key]]\nat = 1.802\nopacity = 1\n\n[[line.key]]\nat = 1.902\nopacity = 0.5\n";
    let mut window = open_the_lines(&bench, text);
    assert_eq!(problems(&window), [""; 0]);
    pull(&mut window, 1.7, 2.95, 19.0, Modifiers::ALT);
    assert_eq!(problems(&window), [""; 0]);
    assert_eq!(all_lines(&window)[0].keys.len(), 3);
}

#[test]
fn a_start_after_the_video_leaves_a_line_that_shows() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    write_in(&mut window, "Start", "0:09");
    let [from, to] = times(&window)[0];
    assert!(from < to, "{from} {to}");
}

#[test]
fn an_end_at_zero_leaves_a_line_that_shows() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    write_in(&mut window, "End", "0");
    let [from, to] = times(&window)[0];
    assert!(from < to, "{from} {to}");
}

#[test]
fn a_copy_at_the_end_has_room_for_an_image() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 2.99\nto = 3.003\ntext = \"One\"\n";
    let mut window = open_the_lines(&bench, text);
    press_with(&mut window, Modifiers::COMMAND, Key::D);
    let found = times(&window);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|[from, to]| from < to), "{found:?}");
}

#[test]
fn a_copy_at_the_end_keeps_the_keys_that_have_room() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 1.502\nto = 2.903\ntext = \"One\"\n\n[[line.key]]\nat = 1.502\nopacity = 0\n\n[[line.key]]\nat = 2.503\nopacity = 1\n";
    let mut window = open_the_lines(&bench, text);
    press_with(&mut window, Modifiers::COMMAND, Key::D);
    let lines = all_lines(&window);
    assert_eq!((lines.len(), problems(&window)), (2, Vec::new()));
    let copy = &lines[1];
    assert_eq!((copy.from.seconds(), copy.keys[0].at), (2.903, copy.from));
}

/// A line that starts between two images gets on one when it moves, and its keys too.
#[test]
fn keys_stay_in_a_line_that_gets_on_an_image() {
    for from in [0.985, 0.99, 0.995, 1.005, 1.01, 1.015] {
        let bench = Bench::with_videos();
        let text = format!(
            "[[line]]\nfrom = {from}\nto = 1.095\ntext = \"One\"\n\n[[line.key]]\nat = 1.034\nopacity = 0\n\n[[line.key]]\nat = 1.05\nopacity = 0.5\n\n[[line.key]]\nat = 1.068\nopacity = 1\n"
        );
        let mut window = open_the_lines(&bench, &text);
        assert_eq!(problems(&window), [""; 0]);
        for to in [0.5, 0.76, 1.31, 1.57, 2.03] {
            pull(&mut window, 1.04, to, 19.0, Modifiers::ALT);
            assert_eq!(problems(&window), [""; 0], "from {from} to {to}");
            press_with(&mut window, Modifiers::COMMAND, Key::Z);
        }
    }
}

#[test]
fn words_stay_apart_against_an_edge_of_the_picture() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"{pos 400 400}One\"\n\n[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"{pos 900 700}Two\"\n";
    let mut window = open_the_lines(&bench, text);
    click(&mut window, "0:00.20, One");
    window.get_by_label("0:00.20, Two").click_modifiers(Modifiers::COMMAND);
    window.run_steps(4);
    drag(&mut window, (900.0, 680.0), (100.0, 680.0), Modifiers::ALT);
    let found: Vec<_> = all_lines(&window).iter().map(|line| line.pos().unwrap()).collect();
    assert_eq!((found[0][0], found[1][0]), (0.0, 500.0));
}

#[test]
fn a_place_out_of_the_picture_stays_until_someone_changes_it() {
    let bench = Bench::with_videos();
    let text = LINES.replace("One", "{pos -40 540.25}One");
    let mut window = open_the_lines(&bench, &text);
    click(&mut window, "Place");
    write_in(&mut window, "Y", "600");
    assert_eq!(all_lines(&window)[0].text, "{pos -40 600}One");
}

#[test]
fn a_long_stroke_can_be_shown() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Draw");
    click(&mut window, "Stroke");
    let place = |window: &Harness<'_, App>, turn: u32| {
        let (x, y) = (300.0 + turn as f32, if turn.is_multiple_of(2) { 300.0 } else { 700.0 });
        on_the_picture(window, x, y)
    };
    let start = place(&window, 0);
    mouse(&mut window, start, true);
    for turn in 1..1200 {
        let to = place(&window, turn);
        window.hover_at(to);
        window.step();
    }
    let end = place(&window, 1199);
    mouse(&mut window, end, false);
    assert_eq!(problems(&window), [""; 0]);
}

#[test]
fn a_number_out_of_its_limits_does_not_break_the_line() {
    let bench = Bench::with_videos();
    let text = "[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"{pos 960 540}{box #000000}One\"\ndraw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 200], color = \"#ffffff\" },\n]\n";
    let mut window = open_the_lines(&bench, text);
    let mut wrong = Vec::new();
    let mut fill = |window: &mut Harness<'_, App>, panel: &str| {
        let fields: Vec<String> = window
            .query_all_by_role(Role::TextInput)
            .filter_map(|node| node.accesskit_node().label())
            .filter(|name| !["Start", "End", "Written color"].contains(&name.as_str()))
            .collect();
        for field in fields {
            for number in ["99999", "-99999", "0", "1e300", "nan"] {
                write_in(window, &field, number);
                for problem in problems(window).into_iter().filter(|problem| !problem.ends_with("OffScreen)")) {
                    wrong.push(format!("{panel}, {field}: {number} gives {problem}"));
                }
                while studio(window).videos.current().can_go(true) {
                    press_with(window, Modifiers::COMMAND, Key::Z);
                }
            }
        }
        assert_eq!(problems(window), [""; 0]);
    };
    for panel in ["Style", "Place"] {
        click(&mut window, panel);
        fill(&mut window, panel);
        press(&mut window, &[Key::Escape]);
    }
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    let middle = on_the_picture(&window, 600.0, 400.0);
    click_at(&mut window, middle);
    click(&mut window, "Numbers");
    fill(&mut window, "Numbers");
    let mut window = follow::open_the_squares(&bench);
    follow::show_a_surface(&mut window);
    while studio(&window).videos.current().can_go(true) && all_lines(&window)[0].surface.is_none() {
        press_with(&mut window, Modifiers::COMMAND, Key::Z);
    }
    wait(&mut window);
    click(&mut window, "Corners");
    for number in ["99999", "-99999", "1e300"] {
        write_in(&mut window, "Top left corner, X", number);
        for problem in problems(&window) {
            wrong.push(format!("Corners: {number} gives {problem}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_tiny_window_keeps_the_page() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    for tool in ["Style", "Place", "Draw"] {
        click(&mut window, tool);
        for (width, height) in [(640.0, 420.0), (640.0, 900.0), (1400.0, 420.0)] {
            window.set_size(vec2(width, height));
            window.run_steps(4);
            let at = pos2(width / 2.0, height / 2.0);
            drag_at(&mut window, at, at + vec2(10.0, 10.0), Modifiers::NONE);
            wheel(&mut window, vec2(0.0, 60.0), 2, Modifiers::COMMAND);
        }
        window.set_size(USUAL);
        window.run_steps(4);
        press(&mut window, &[Key::Escape, Key::Escape]);
        while studio(&window).videos.current().can_go(true) {
            press_with(&mut window, Modifiers::COMMAND, Key::Z);
        }
    }
    assert_eq!(saved(&mut window, &bench), LINES);
}

#[test]
fn the_largest_zoom_is_exact_at_the_edges() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, &LINES.replace("One", "{pos 5 40}One"));
    click(&mut window, "Draw");
    for (x, y) in [(1.0, 1.0), (1919.0, 1.0), (1919.0, 1079.0), (1.0, 1079.0)] {
        let at = on_the_picture(&window, x, y);
        window.hover_at(at);
        window.run_steps(1);
        wheel(&mut window, vec2(0.0, 120.0), 40, Modifiers::COMMAND);
        let [left, top, right, bottom] = studio(&window).videos.part();
        assert!(left >= 0.0 && top >= 0.0 && right <= 1920.0 && bottom <= 1080.0);
        assert!((left..=right).contains(&f64::from(x)) && (top..=bottom).contains(&f64::from(y)));
        wheel(&mut window, vec2(0.0, -120.0), 40, Modifiers::COMMAND);
        assert_eq!(studio(&window).videos.part(), [0.0, 0.0, 1920.0, 1080.0]);
    }
}
