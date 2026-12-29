//! Each setting of a line has its control in the studio.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use sgp_engine::videos::{Form, KEYS, Key as Setting, Line, Shape, ShapeKey, Surface, Track};

use super::follow::open_the_squares;
use super::*;

const NONE: Modifiers = Modifiers::NONE;

/// What a line says, setting by setting. The parts are written one by one: one that is added to the engine does not
/// compile here, then the test asks for its control.
fn settings(line: &Line) -> BTreeMap<String, Vec<String>> {
    let mut all = BTreeMap::new();
    let mut add = |name: &str, values: &[(&str, &dyn Debug)]| {
        for (part, value) in values {
            let name = if part.is_empty() { name.to_owned() } else { format!("{name}.{part}") };
            all.entry(name).or_insert_with(Vec::new).push(format!("{value:?}"));
        }
    };
    let Line { from, to, text, review, only, shapes, fade, fade_box, track, surface, keys } = line;
    add("from", &[("", from)]);
    add("to", &[("", to)]);
    add("text", &[("", text)]);
    add("review", &[("", review)]);
    add("only", &[("", only)]);
    add("fade", &[("", fade)]);
    add("fade_box", &[("", fade_box)]);
    for Shape { form, color, opacity, turn } in shapes {
        match form {
            Form::Rect { at, size } => add("draw.rect", &[("at", at), ("size", size)]),
            Form::Oval { at, size } => add("draw.oval", &[("at", at), ("size", size)]),
            Form::Pen { points, width } => add("draw.pen", &[("points", points), ("width", width)]),
            Form::Polygon { points } => add("draw.polygon", &[("points", points)]),
        }
        add("draw", &[("color", color), ("opacity", opacity), ("turn", turn)]);
    }
    if let Some(Track { start, turn, path }) = track {
        add("track", &[("start", start), ("turn", turn), ("path", path)]);
    }
    if let Some(Surface { start, path, fix, blur }) = surface {
        add("surface", &[("start", start), ("path", path), ("fix", fix), ("blur", blur)]);
    }
    for Setting { at, hold, opacity, bounds, pos, size, turn, blur, shapes } in keys {
        add("key", &[("at", at), ("hold", hold), ("opacity", opacity), ("bounds", bounds), ("pos", pos)]);
        add("key", &[("size", size), ("turn", turn), ("blur", blur)]);
        for ShapeKey { number, at, size, points, width, turn, opacity, color } in shapes {
            add("key.draw", &[("number", number), ("at", at), ("size", size), ("points", points)]);
            add("key.draw", &[("width", width), ("turn", turn), ("opacity", opacity), ("color", color)]);
        }
    }
    all
}

/// What someone does in the studio to change a setting.
type Way = fn(&mut Harness<'_, App>);

fn mark(window: &mut Harness<'_, App>, name: &str) {
    window.get_by_role_and_label(Role::CheckBox, name).click();
    window.run_steps(4);
}

fn go_to(window: &mut Harness<'_, App>, image: u32) {
    booth(window).go_to(image);
    window.run_steps(3);
}

fn choose(window: &mut Harness<'_, App>, group: &str, value: &str) {
    window.get_by_role_and_label(Role::RadioGroup, group).get_by_label(value).click();
    window.run_steps(4);
}

fn wait_for_the_search(window: &mut Harness<'_, App>) {
    wait_until(window, |window| window.query_by_label("Stop").is_none());
    wait_for_the_studio(window);
}

/// Each setting, with where someone changes it. They come one after the other, on the same line.
const WAYS: &[(&[&str], Way)] = &[
    (&["from"], |window| write_in(window, "Start", "0:00.20")),
    (&["to"], |window| write_in(window, "End", "0:01.30")),
    (&["text"], |window| {
        window.get_by_role_and_label(Role::MultilineTextInput, "Text of the line").focus();
        window.run_steps(2);
        press_with(window, Modifiers::COMMAND, Key::End);
        write(window, "!");
    }),
    (&["review"], |window| click(window, "To review")),
    (&["only"], |window| {
        click(window, "More actions on the line");
        click(window, "Versions of the game");
        window.run_steps(4);
        click(window, "Japanese");
        press(window, &[Key::Escape]);
    }),
    (&["fade"], |window| {
        click(window, "Style");
        window.get_by_role_and_label(Role::Slider, "Fade in").focus();
        window.run_steps(2);
        press(window, &[Key::ArrowRight]);
    }),
    (&["fade_box"], |window| {
        choose(window, "Background", "Blue");
        click(window, "Fade the background too");
    }),
    (&["key.at", "key.opacity"], |window| write_in(window, "Opacity", "40")),
    (&["key.size"], |window| mark(window, "Size: key at this image")),
    (&["key.hold"], |window| mark(window, "Size: hold until the next key")),
    (&["key.bounds"], |window| write_in(window, "Left edge", "800,25")),
    (&["key.blur"], |window| {
        write_in(window, "Blur across", "2");
        press(window, &[Key::Escape]);
    }),
    (&["key.pos"], |window| {
        click(window, "Place");
        mark(window, "Place: key at this image");
    }),
    (&["key.turn"], |window| {
        mark(window, "Angle: key at this image");
        press(window, &[Key::Escape]);
    }),
    (&["draw.rect.at", "draw.rect.size"], |window| {
        click(window, "Draw");
        click(window, "Rectangle");
        drag(window, (100.0, 100.0), (400.0, 300.0), NONE);
    }),
    (&["draw.oval.at", "draw.oval.size"], |window| {
        click(window, "Oval");
        drag(window, (500.0, 100.0), (700.0, 300.0), NONE);
    }),
    (&["draw.polygon.points"], |window| {
        click(window, "Free shape");
        for (x, y) in [(100.0, 600.0), (400.0, 600.0), (300.0, 800.0)] {
            let place = on_the_picture(window, x, y);
            click_at(window, place);
        }
        press(window, &[Key::Enter]);
    }),
    (&["draw.pen.points"], |window| {
        click(window, "Stroke");
        drag(window, (900.0, 100.0), (1300.0, 200.0), NONE);
    }),
    (&["draw.pen.width"], |window| {
        window.get_by_role_and_label(Role::Slider, "Width").focus();
        window.run_steps(2);
        press(window, &[Key::ArrowRight]);
    }),
    (&["draw.color"], |window| click(window, "Yellow")),
    (&["draw.opacity"], |window| {
        click(window, "Numbers");
        write_in(window, "Opacity of the shape", "50");
    }),
    (&["draw.turn"], |window| write_in(window, "Angle of the shape", "10")),
    (&["key.draw.number", "key.draw.points"], |window| mark(window, "Points: key at this image")),
    (&["key.draw.width"], |window| mark(window, "Width: key at this image")),
    (&["key.draw.turn"], |window| mark(window, "Angle: key at this image")),
    (&["key.draw.opacity"], |window| mark(window, "Opacity: key at this image")),
    (&["key.draw.color"], |window| {
        mark(window, "Color: key at this image");
        press(window, &[Key::Escape]);
    }),
    (&["key.draw.at", "key.draw.size"], |window| {
        click(window, "Choose");
        let place = on_the_picture(window, 200.0, 200.0);
        click_at(window, place);
        click(window, "Numbers");
        mark(window, "Place: key at this image");
        mark(window, "Size: key at this image");
        press(window, &[Key::Escape]);
        click(window, "Done");
    }),
    (&["track.start", "track.path"], |window| {
        click(window, "Place");
        click(window, "Track a point");
        let place = on_the_picture(window, 500.0, 500.0);
        click_at(window, place);
        wait_for_the_search(window);
    }),
    (&["track.turn"], |window| {
        click(window, "Turn with the point");
        click(window, "Stop tracking");
    }),
    (&["surface.start"], |window| {
        click(window, "Place");
        click(window, "Track a surface");
        drag(window, (900.0, 300.0), (1500.0, 750.0), NONE);
    }),
    (&["surface.path"], |window| {
        click(window, "Track");
        wait_for_the_search(window);
    }),
    (&["surface.fix"], |window| {
        go_to(window, 30);
        click(window, "Corners");
        write_in(window, "Top left corner, X", "700");
    }),
    (&["surface.blur"], |window| click(window, "Blurred like the video")),
];

#[test]
fn every_setting_has_its_control() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    let line = |window: &Harness<'_, App>| studio(window).videos.current().current_line().unwrap().clone();
    let mut seen = BTreeSet::new();
    for (names, change) in WAYS {
        let before = settings(&line(&window));
        change(&mut window);
        let after = settings(&line(&window));
        for name in *names {
            assert_ne!(before.get(*name), after.get(*name), "{name} does not change");
        }
        seen.extend(after.into_keys());
    }
    let known: BTreeSet<_> = WAYS.iter().flat_map(|(names, _)| *names).map(|&name| name.to_owned()).collect();
    assert_eq!(seen, known, "a setting has no control here");
    // The engine reads nothing else in the file.
    let read: BTreeSet<_> = KEYS.map(str::to_owned).into();
    assert_eq!(known.iter().map(|name| name.split('.').next().unwrap().to_owned()).collect::<BTreeSet<_>>(), read);
}
