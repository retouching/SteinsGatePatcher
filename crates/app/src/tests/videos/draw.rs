//! What someone draws on a video.

use sgp_engine::videos::{Color, Form, Shape};

use super::*;

/// The shapes of the line that is open.
fn shapes(window: &Harness<'_, App>) -> Vec<Shape> {
    studio(window).videos.current().current_line().unwrap().shapes.clone()
}

/// A click at a place of the screen of the game.
fn click_on(window: &mut Harness<'_, App>, x: f32, y: f32) {
    let place = on_the_picture(window, x, y);
    click_at(window, place);
}

/// The studio with the tools open, on the first line of `prologue01`.
fn open_the_tools(bench: &Bench) -> Harness<'static, App> {
    let mut window = open_the_lines(bench, LINES);
    click(&mut window, "Draw");
    window
}

fn has_tools(window: &Harness<'_, App>) -> bool {
    window.query_by_role_and_label(Role::RadioGroup, "Tool").is_some()
}

/// Whether numbers are the same, give or take what the mouse cannot do on this window.
fn is_close(numbers: &[f64], wanted: &[f64]) {
    let is_it = numbers.len() == wanted.len() && numbers.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 4.0);
    assert!(is_it, "{numbers:?} is not {wanted:?}");
}

fn sides(shape: &Shape) -> [f64; 4] {
    let ([x, y], [width, height]) = match &shape.form {
        Form::Rect { at, size } | Form::Oval { at, size } => (*at, *size),
        other => panic!("{other:?}"),
    };
    [x, y, width, height]
}

const NONE: Modifiers = Modifiers::NONE;

#[test]
fn someone_draws_each_shape() {
    let bench = Bench::with_videos();
    let mut window = open_the_tools(&bench);
    drag(&mut window, (300.0, 300.0), (700.0, 420.0), NONE);
    is_close(&sides(&shapes(&window)[0]), &[300.0, 300.0, 400.0, 120.0]);
    assert_eq!(shapes(&window)[0].color, Color::WHITE);

    click(&mut window, "Oval");
    drag(&mut window, (900.0, 300.0), (1100.0, 350.0), Modifiers::SHIFT);
    let [.., width, height] = sides(&shapes(&window)[1]);
    assert!(matches!(shapes(&window)[1].form, Form::Oval { .. }));
    assert_eq!(width, height, "a circle");
    click(&mut window, "Yellow");
    assert_eq!(shapes(&window).iter().map(|shape| shape.color.to_string()).collect::<Vec<_>>(), ["#ffffff", "#ffd24a"]);

    click(&mut window, "Stroke");
    drag(&mut window, (300.0, 600.0), (800.0, 700.0), NONE);
    let Form::Pen { points, width } = &shapes(&window)[2].form else { panic!("a stroke") };
    assert_eq!((points.len(), *width), (2, 14.0), "a straight one needs no other point");
    window.get_by_role_and_label(Role::Slider, "Width").focus();
    window.run_steps(2);
    press(&mut window, &[Key::ArrowRight, Key::ArrowRight]);
    assert!(matches!(shapes(&window)[2].form, Form::Pen { width: 16.0, .. }));

    click(&mut window, "Free shape");
    for (x, y) in [(1200.0, 300.0), (1500.0, 280.0), (1560.0, 480.0), (1250.0, 520.0)] {
        click_on(&mut window, x, y);
    }
    assert_eq!(shapes(&window).len(), 3, "it is not closed yet");
    press(&mut window, &[Key::Enter]);
    assert!(matches!(&shapes(&window)[3].form, Form::Polygon { points } if points.len() == 4));
    assert!(has_tools(&window), "someone can draw another one");
    // A click on the first point closes it too.
    for (x, y) in [(1200.0, 700.0), (1500.0, 700.0), (1400.0, 900.0), (1204.0, 704.0)] {
        click_on(&mut window, x, y);
    }
    assert!(matches!(&shapes(&window)[4].form, Form::Polygon { points } if points.len() == 3));
    // Each shape is one change.
    for left in (0..5).rev() {
        while shapes(&window).len() > left {
            press_with(&mut window, Modifiers::COMMAND, Key::Z);
        }
        assert!(has_tools(&window));
    }
    assert_eq!(saved(&mut window, &bench), LINES);
    press(&mut window, &[Key::Escape]);
    assert!(!has_tools(&window));
    window.get_by_role(Role::MultilineTextInput);
}

#[test]
fn a_shape_moves_grows_and_turns() {
    let bench = Bench::with_videos();
    let mut window = open_the_tools(&bench);
    drag(&mut window, (400.0, 300.0), (800.0, 500.0), NONE);
    click(&mut window, "Choose");
    let shape = |window: &Harness<'_, App>| shapes(window)[0].clone();
    drag(&mut window, (600.0, 400.0), (700.0, 500.0), NONE);
    is_close(&sides(&shape(&window)), &[500.0, 400.0, 400.0, 200.0]);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    is_close(&sides(&shape(&window)), &[400.0, 300.0, 400.0, 200.0]);
    let start = sides(&shape(&window));
    press(&mut window, &[Key::ArrowRight]);
    press_with(&mut window, Modifiers::SHIFT, Key::ArrowUp);
    assert_eq!(sides(&shape(&window)), [start[0] + 1.0, start[1] - 10.0, start[2], start[3]]);
    press_with(&mut window, Modifiers::SHIFT, Key::ArrowDown);

    // The opposite corner stays where it is.
    drag(&mut window, (801.0, 500.0), (900.0, 600.0), NONE);
    is_close(&sides(&shape(&window)), &[401.0, 300.0, 499.0, 300.0]);
    drag(&mut window, (401.0, 300.0), (451.0, 400.0), NONE);
    is_close(&sides(&shape(&window)), &[451.0, 400.0, 449.0, 200.0]);
    let [.., width, height] = sides(&shape(&window));
    drag(&mut window, (900.0, 600.0), (1100.0, 610.0), Modifiers::SHIFT);
    let [left, top, wider, higher] = sides(&shape(&window));
    is_close(&[left, top, wider], &[451.0, 400.0, 649.0]);
    assert!((wider / higher - width / height).abs() < 0.01, "{wider} × {higher}");

    // The handle is above its middle.
    let (middle, half) = ((left + wider / 2.0) as f32, (higher / 2.0) as f32);
    let scale = 1920.0 / picture(&window).width();
    let up = 30.5 * scale;
    let centre = top as f32 + half;
    drag(&mut window, (middle, top as f32 - up), (middle + half + up, centre + 8.0), Modifiers::SHIFT);
    assert_eq!(shape(&window).turn, 90.0);
    // Its corners have turned with it: the first one is at the top right now.
    let wide = (wider / 2.0) as f32;
    drag(&mut window, (middle + half, centre - wide), (middle + half, centre - wide - 100.0), NONE);
    let [.., grown, same] = sides(&shape(&window));
    is_close(&[grown, same], &[wider + 100.0, higher]);
    assert_eq!(shape(&window).turn, 90.0);

    press(&mut window, &[Key::Delete]);
    assert_eq!(shapes(&window), []);
}

#[test]
fn shapes_change_places_in_the_pile() {
    let bench = Bench::with_videos();
    let mut window = open_the_tools(&bench);
    drag(&mut window, (400.0, 300.0), (800.0, 500.0), NONE);
    click(&mut window, "Red");
    // A click with a tool chooses what is there.
    click_on(&mut window, 100.0, 100.0);
    click(&mut window, "Black");
    drag(&mut window, (600.0, 400.0), (1000.0, 600.0), NONE);
    let colors = |window: &Harness<'_, App>| shapes(window).iter().map(|shape| shape.color.0[0]).collect::<Vec<_>>();
    assert_eq!(colors(&window), [216, 0]);
    click(&mut window, "More actions on the shape");
    click(&mut window, "Send backward");
    assert_eq!(colors(&window), [0, 216]);
    click(&mut window, "Choose");
    click_on(&mut window, 700.0, 450.0);
    click(&mut window, "White");
    assert_eq!(colors(&window), [0, 255], "the one in front was chosen");
    click(&mut window, "More actions on the shape");
    click(&mut window, "Delete");
    assert_eq!(colors(&window), [0]);
}

#[test]
fn a_color_is_taken_from_the_video() {
    let bench = Bench::with_videos();
    let mut window = open_the_tools(&bench);
    drag(&mut window, (400.0, 300.0), (800.0, 500.0), NONE);
    let color = booth(&mut window).color_at([1500.0, 200.0]).unwrap();
    click(&mut window, "Take a color in the video");
    click_on(&mut window, 1500.0, 200.0);
    assert_eq!(shapes(&window)[0].color, color);
    assert_ne!(color, Color::WHITE);
    // Escape leaves the color first, then the tools.
    click(&mut window, "Take a color in the video");
    press(&mut window, &[Key::Escape]);
    assert!(has_tools(&window));
    click_on(&mut window, 100.0, 100.0);
    assert_eq!(shapes(&window)[0].color, color);
    click_on(&mut window, 600.0, 400.0);
    write_in(&mut window, "Written color", "d08a20");
    assert_eq!(shapes(&window)[0].color.to_string(), "#d08a20");
    write_in(&mut window, "Written color", "brown");
    assert_eq!(shapes(&window)[0].color.to_string(), "#d08a20");
    // Escape in a field only leaves the field.
    window.get_by_role_and_label(Role::TextInput, "Written color").focus();
    window.run_steps(2);
    press(&mut window, &[Key::Escape]);
    assert!(has_tools(&window));
}

#[test]
fn a_double_click_goes_back_to_a_shape() {
    let bench = Bench::with_videos();
    let mut window = open_the_tools(&bench);
    drag(&mut window, (400.0, 300.0), (800.0, 500.0), NONE);
    drag(&mut window, (1000.0, 300.0), (1200.0, 500.0), NONE);
    click(&mut window, "Done");
    assert!(!has_tools(&window));
    let place = on_the_picture(&window, 600.0, 400.0);
    sound::double_click(&mut window, place);
    assert!(has_tools(&window));
    press(&mut window, &[Key::Delete]);
    is_close(&sides(&shapes(&window)[0]), &[1000.0, 300.0, 200.0, 200.0]);
    // Another line has no tool open.
    press_with(&mut window, Modifiers::COMMAND, Key::ArrowDown);
    assert!(!has_tools(&window));
    press_with(&mut window, Modifiers::COMMAND, Key::ArrowUp);
    assert!(!has_tools(&window));
}

#[test]
fn a_shape_changes_during_the_line() {
    let bench = Bench::with_videos();
    let mut window = open_the_tools(&bench);
    drag(&mut window, (400.0, 300.0), (800.0, 500.0), NONE);
    click(&mut window, "Numbers");
    let key = |window: &mut Harness<'_, App>, name: &str| {
        window.get_by_role_and_label(Role::CheckBox, name).click();
        window.run_steps(4);
    };
    write_in(&mut window, "X of the shape", "400");
    write_in(&mut window, "Y of the shape", "300,25");
    key(&mut window, "Place: key at this image");
    booth(&mut window).go_to(16);
    window.run_steps(2);
    write_in(&mut window, "X of the shape", "500");
    let line = |window: &Harness<'_, App>| studio(window).videos.current().current_line().unwrap().clone();
    let keys: Vec<_> = line(&window).keys.iter().map(|key| (key.at.seconds(), key.shapes[0].at, key.hold)).collect();
    assert_eq!(keys, [(0.2, Some([400.0, 300.25]), false), (0.534, Some([500.0, 300.25]), false)]);
    is_close(&sides(&line(&window).shapes[0]), &[400.0, 300.0, 400.0, 200.0]);
    window.get_by_label("Key 2 of 2");
    key(&mut window, "Place: hold until the next key");
    assert!(line(&window).keys[1].hold);
    click(&mut window, "Previous key");
    assert_eq!(image(&mut window), 6);
    // Without any key, the shape stays where it shows.
    key(&mut window, "Place: key at this image");
    click(&mut window, "Next key");
    key(&mut window, "Place: key at this image");
    assert_eq!(line(&window).keys, []);
    assert_eq!(sides(&line(&window).shapes[0])[..2], [500.0, 300.25]);
}
