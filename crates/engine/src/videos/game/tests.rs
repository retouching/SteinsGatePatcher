//! Plays the videos in a game that has only its scripts, and compares what shows with what the lines ask for.

use std::fs;

use super::super::line::{Color, Form, Key, Line, Row, Shape, Track};
use super::super::show::Show;
use super::super::{Mistake, Time, Video};
use super::code::{Block, constant, number, put, variable};
use super::follower::{Action, EARLY, MEMORY, Reel, SLOTS, TICKS};
use super::machine::{Machine, Picture, Setting, Shown};
use super::plates::{Film, Plan, plan};
use super::sites::{self, Reels};
use super::{GameLines, SILENCE, silence};
use crate::catalog::Catalog;
use crate::drawing::Fonts;
use crate::game_tests::the_game;
use crate::image::{Image, Pixel, blend};
use crate::install::State;
use crate::movies::Movie;
use crate::mpk::Archive;
use crate::report::{Problem, ProblemKind, Report};
use crate::sc3::{Parts, Script};
use crate::testing::{self, Folder};
use crate::translation::Files;
use crate::{Game, Location, Progress};

const SCENE: i32 = 3;
/// The priority of the videos that are behind a scene, in these tests.
const BEHIND: i32 = 21;
/// Those of the videos that wait for their first plates.
const ABOVE: [i32; 3] = [40, 34, 3000];
const PLACE: [f64; 2] = [960.0, 1000.0];

fn seconds(seconds: f64) -> Time {
    Time::new(seconds).unwrap()
}

fn line(from: f64, to: f64, text: &str) -> Line {
    Line { from: seconds(from), to: seconds(to), text: text.into(), ..Line::default() }
}

fn show(lines: &[Line]) -> Show {
    Show::new(PLACE, lines.iter().enumerate(), &Fonts::default())
}

fn script(block: Block) -> Parts {
    let mut parts = Parts { labels: vec![], code: vec![], places: vec![], strings: vec![vec![0xFF]] };
    put(&mut parts, vec![(0..0, block)]).unwrap();
    parts
}

/// What empties the screen, as in the script that all the scenes call, and some code that nothing runs.
fn common() -> Parts {
    let mut block = Block::default();
    block
        .label("reset")
        .raw(&[0x01, 0x23, 0x02, 0xFE, 0x28, 0x0A])
        .raw(&number(0x18BA))
        .raw(&[0x14, 0x14, 0, 0x8E, 0, 0]);
    block.back().label("other").set(1, 2).back();
    script(block)
}

/// Puts the follower and what each place needs in the scripts of a scene.
fn installed(name: &str, scene: &Parts, plan: &Plan) -> Machine {
    let (mut machine, reels) = follower(plan);
    let played = add(&mut machine, &reels, SCENE, name, scene);
    assert_eq!(played, plan.reels.iter().map(|(number, _)| *number).collect::<Vec<_>>());
    machine
}

/// A game that only has the follower.
fn follower(plan: &Plan) -> (Machine, Reels) {
    let mut common = common();
    let labels = common.labels.len();
    let reels = Reels::new(plan.reels.iter().cloned().collect(), labels).unwrap();
    assert_eq!(reels.put(sites::COMMON, &mut common), Ok(Some(vec![])));
    let mut machine = Machine::new();
    machine.load(MEMORY, common, labels);
    (machine, reels)
}

/// Puts a script in memory with what its videos need, and gives those that it plays.
fn add(machine: &mut Machine, reels: &Reels, memory: i32, name: &str, script: &Parts) -> Vec<usize> {
    let mut changed = script.clone();
    let played = reels.put(name, &mut changed).unwrap().expect("something changes");
    machine.load(memory, changed, script.labels.len());
    played
}

/// What the table of a video asks for at some time, in ticks.
fn wanted(reel: &Reel, rank: i32, now: f64) -> Vec<Shown> {
    let mut slots = [None::<Shown>; SLOTS.len()];
    let mut loaded = [None; SLOTS.len()];
    let mut widths = [(0, 0); SLOTS.len()];
    let mut opacities = [0; SLOTS.len()];
    let mut play = |from: usize, now: f64| {
        for row in reel.rows[from..].iter().take_while(|row| f64::from(row.at) <= now) {
            let slot = row.slot;
            match row.action {
                Action::Load(entry) => loaded[slot] = Some(entry),
                Action::Hide => slots[slot] = None,
                Action::Size(width, above) => widths[slot] = (width, above),
                Action::Opacity(opacity) => {
                    opacities[slot] = opacity;
                    if let Some(shown) = &mut slots[slot] {
                        shown.opacity = opacity;
                    }
                }
                Action::Show(left, top) => {
                    let (width, above) = widths[slot];
                    slots[slot] = Some(Shown {
                        entry: loaded[slot].unwrap(),
                        place: [left, top],
                        width,
                        opacity: opacities[slot],
                        priority: rank + above,
                    });
                }
            }
        }
    };
    let end = f64::from(reel.end);
    match reel.again {
        Some(again) if now >= end => {
            play(0, end);
            play(again, now % end);
        }
        _ => play(0, now),
    }
    let mut shown: Vec<_> = slots.into_iter().flatten().collect();
    shown.sort_by_key(|shown| shown.priority);
    shown
}

/// The longest time for which the first plates of a video that is behind a scene wait for the sound, in seconds.
const SOON: f64 = 0.25;

/// Compares each picture with the table. `most` is how far the time can be, in seconds. Gives how many pictures had
/// something to show.
fn compare(pictures: &[Picture], reel: &Reel, rank: i32, most: f64, name: &str) -> usize {
    let steps = (most * 480.0) as i32;
    let mut tries: Vec<_> = (-steps..=steps).map(|step| f64::from(step) / 480.0).collect();
    tries.sort_by(|one, other| one.abs().total_cmp(&other.abs()));
    let mut count = 0;
    for Picture { at, shown } in pictures {
        let now = |by: f64| (at + by) * TICKS + f64::from(EARLY);
        let is_right = |by: &f64| now(*by) >= 0.0 && wanted(reel, rank, now(*by)) == *shown;
        let is_over = reel.again.is_none() && now(most) >= f64::from(reel.end);
        let is_starting = !ABOVE.contains(&rank) && *at < most.max(SOON) && shown.is_empty();
        assert!(
            is_over || is_starting || tries.iter().any(is_right),
            "{name}: {shown:?} at {at:.3}, {:?}",
            wanted(reel, rank, now(0.0))
        );
        count += usize::from(!shown.is_empty());
    }
    count
}

/// Words that stay, others that fade, some that move with the image, and a label that turns.
fn lines(length: f64) -> Vec<Line> {
    let path = (0..=20).map(|step| {
        let share = f64::from(step) / 20.0;
        Row { at: seconds(2.0 + share), values: [300.0 * share, -80.0 * share, 1.0] }
    });
    let track = Track { start: seconds(2.0), turn: false, path: path.collect() };
    vec![
        line(0.0, 1.5, "First words"),
        Line { fade: [seconds(0.3), seconds(0.2)], ..line(1.5, 3.4, "Fading words") },
        Line { track: Some(track), ..line(2.0, 3.0, "{pos 500 300}Moving words") },
        line(length - 1.6, length, "Last words"),
    ]
}

fn planned(number: usize, lines: &[Line], length: f64, loops: bool) -> Plan {
    let plan = plan(&[Film { number, show: show(lines), rate: 30.0, end: seconds(length), loops }]);
    assert!(plan.left_out.is_empty(), "{:?}", plan.left_out);
    plan
}

/// Everything that the sound, the pictures and the player can do, with how far from its time a line can be.
fn settings() -> Vec<(&'static str, Setting, f64)> {
    let usual = Setting::default;
    vec![
        ("usual", usual(), 0.03),
        ("60 pictures", Setting { paces: &[1.0 / 60.0], ..usual() }, 0.03),
        ("144 pictures", Setting { paces: &[1.0 / 144.0], ..usual() }, 0.03),
        ("30 pictures", Setting { paces: &[1.0 / 30.0], ..usual() }, 0.08),
        ("uneven pictures", Setting { paces: &[0.016, 0.017, 0.05, 0.033, 0.016], ..usual() }, 0.08),
        ("samples", Setting { unit: 44_100.0, ..usual() }, 0.03),
        ("bytes", Setting { unit: 176_400.0, ..usual() }, 0.03),
        ("sixtieths", Setting { unit: 60.0, ..usual() }, 0.05),
        ("coarse sound", Setting { grain: 0.1, ..usual() }, 0.15),
        ("late sound", Setting { delay: 0.3, ..usual() }, 0.35),
        ("the first sound fails", Setting { failures: 1, ..usual() }, 0.2),
        ("no sound", Setting { failures: 9, ..usual() }, 0.05),
        ("slow loads", Setting { load: 0.25, ..usual() }, 0.3),
        ("held window", Setting { held: Some((1.2, 3.0)), ..usual() }, 0.1),
    ]
}

/// A script that plays a video and waits for its end.
fn waited(video: usize) -> Parts {
    let mut block = Block::default();
    block.label("scene").wait(3).raw(&[0x01, 0x22, 0x01, 0x00]).raw(&constant(video as i32)).raw(&constant(1));
    block.set(600, 1).raw(&[0x01, 0x23, 0x00]).set(601, 1).wait(2).stop_running();
    script(block)
}

/// A script that goes round while a video plays.
fn watched(video: &[u8], draws: usize, stops: usize) -> Parts {
    let mut block = Block::default();
    block.label("scene").wait(3).raw(&[0x01, 0x22, 0x01, 0x00]).raw(video).raw(&constant(0)).label("again").wait(1);
    (0..draws).for_each(|_| _ = block.raw(&[0x01, 0x23, 0x03]));
    block.jump_if_flag(1851, "again");
    (0..stops).for_each(|_| _ = block.wait(2).raw(&[0x01, 0x23, 0x02]));
    block.set(601, 1).wait(2).stop_running();
    script(block)
}

/// A scene with a video behind it, for some pictures of the game.
fn behind(video: usize, in_two: bool, rank: i32, pictures: i32) -> Parts {
    let video = constant(video as i32);
    let mut block = Block::default();
    block.label("scene").wait(3);
    if in_two {
        block.raw(&[0x01, 0x24]).raw(&video).raw(&[0x01, 0x26, 0x05, 0x00]).raw(&constant(0));
        block.set(0x18BB, rank).set(0x18BC, 256);
    } else {
        block.set(0x18BA, rank).set(0x18C2, 256);
        block.raw(&[0x01, 0x22, 0x0D, 0x00]).raw(&video).raw(&constant(0));
    }
    block.wait(pictures).raw(&[0x01, 0x23, 0x02]).set(601, 1).wait(2).stop_running();
    script(block)
}

fn phone() -> Parts {
    let mut block = Block::default();
    let video = constant(8);
    block.label("scene").wait(3).jump_if_flag(700, "in two");
    block.raw(&[0x01, 0x22, 0x04, 0x00]).raw(&video).raw(&constant(0)).wait(1).raw(&[0x01, 0x23, 0x00]);
    block.jump("over").label("in two");
    block.raw(&[0x01, 0x24]).raw(&video).raw(&[0x01, 0x26, 0x04, 0x00]).raw(&constant(1)).wait(1);
    block.raw(&[0x01, 0x23, 0x00]).label("over").set(601, 1).wait(2).stop_running();
    script(block)
}

#[test]
fn lines_show_at_their_time_whatever_the_sound_does() {
    let plan = planned(34, &lines(7.0), 7.0, false);
    let scene = waited(34);
    for (name, setting, most) in settings() {
        let mut machine = installed("SG00_01.SCX", &scene, &plan);
        machine.set(setting, [(34, 7.0, false)]);
        machine.start(SCENE, 0);
        machine.play(20.0);
        let shown = compare(&machine.pictures, &plan.reels[0].1, 40, most, name);
        assert!(shown * 10 > machine.pictures.len() * 7, "{name}: {shown} of {}", machine.pictures.len());
        assert_eq!([600, 601].map(|name| machine.variables[&name]), [1, 1], "the scene goes on");
        assert!([1221, 1287, 1282, 2487, 3001].iter().all(|flag| !machine.flags[flag]), "{name}");
        assert!(machine.deepest <= 2, "the calls go {} deep", machine.deepest);
    }
}

#[test]
fn a_click_ends_the_video() {
    let plan = planned(32, &lines(7.0), 7.0, false);
    let scene = waited(32);
    for click in [0.0, 0.5, 2.4, 6.5] {
        for script in ["MAIN00.SCX", "_STARTUP_WIN.SCX"] {
            let mut machine = installed(script, &scene, &plan);
            machine.set(Setting { click: Some(click), ..Setting::default() }, [(32, 7.0, false)]);
            machine.start(SCENE, 0);
            machine.play(20.0);
            let last = machine.pictures.last().unwrap().at;
            assert!((click - 0.02..click + 0.1).contains(&last), "{click}: {last}");
            assert!(machine.flags[&1856], "the script has to know that someone clicked");
            compare(&machine.pictures, &plan.reels[0].1, 40, 0.05, script);
        }
    }
}

#[test]
fn lines_show_during_the_videos_that_the_script_goes_round_with() {
    const VIDEO_OF_THE_MACRO: [u8; 5] = [0x28, 0x0A, 0x81, 0x14, 0];
    const CREDITS: [u8; 6] = [0x2D, 0x0A, 0xA0, 0x3F, 0x14, 0];
    let prologue = constant(35);
    let places: [(&str, usize, &[u8], usize, usize); 4] = [
        ("SG00_01.SCX", 35, &prologue, 0, 1),
        ("SG00_01.SCX", 10, &[0x8A, 0, 0], 2, 1),
        ("MACROSYS2.SCX", 11, &VIDEO_OF_THE_MACRO, 2, 1),
        ("MACROSYS2.SCX", 4, &CREDITS, 3, 2),
    ];
    for (script, video, expression, draws, stops) in places {
        let plan = planned(video, &lines(7.0), 7.0, false);
        let scene = watched(expression, draws, stops);
        for (name, setting, most) in settings() {
            let mut machine = installed(script, &scene, &plan);
            machine.set(setting, [(video, 7.0, false)]);
            machine.variables.insert(1, video as i32);
            machine.start(SCENE, 0);
            machine.keep(0x3F, video as i32);
            machine.play(20.0);
            let name = format!("{video}, {name}");
            let shown = compare(&machine.pictures, &plan.reels[0].1, 40, most, &name);
            assert!(shown * 10 > machine.pictures.len() * 7, "{name}: {shown} of {}", machine.pictures.len());
            assert_eq!(machine.variables[&601], 1);
        }
        // The same script with a video that has no line does what it always did.
        let mut machine = installed(script, &scene, &plan);
        let other = if video == 4 { 5 } else { 12 };
        if script == "MACROSYS2.SCX" {
            machine.set(Setting::default(), [(other, 3.0, false)]);
            machine.variables.insert(1, other as i32);
            machine.start(SCENE, 0);
            machine.keep(0x3F, other as i32);
            machine.play(20.0);
            for picture in &machine.pictures {
                assert_eq!(picture.shown, [], "{script}: {other} at {}", picture.at);
            }
            assert!((3.0..3.1).contains(&machine.pictures.last().unwrap().at));
        }
    }
}

#[test]
fn lines_show_above_the_videos_behind_a_scene() {
    let cases =
        [(9, 4.0, true), (9, 4.004, true), (23, 2.0, true), (28, 7.0, false), (36, 30.0, false), (37, 5.0, true)];
    for (video, length, loops) in cases {
        let lines = [line(0.0, length * 0.4, "First words"), line(length * 0.6, length, "Last words")];
        let plan = planned(video, &lines, length, loops);
        let reel = &plan.reels[0].1;
        assert_eq!(reel.again.is_some(), loops);
        for in_two in [false, true] {
            let scene = behind(video, in_two, BEHIND, if loops { 2000 } else { 300 });
            for (name, setting, most) in settings() {
                // The times of a loop that starts again are found from the sound: a held window takes some.
                let mut machine = installed("SG02_03.SCX", &scene, &plan);
                machine.set(setting, [(video, length, loops)]);
                machine.start(SCENE, 0);
                machine.play(120.0);
                let name = format!("{video} of {length} s, {name}");
                let shown = compare(&machine.pictures, reel, BEHIND, most, &name);
                let during = machine.pictures.iter().filter(|picture| loops || picture.at < length).count();
                assert!(shown * 10 > during * 6, "{name}: {shown} of {during}");
            }
        }
    }
}

#[test]
fn a_new_loop_takes_the_place_of_the_last_one() {
    let mut block = Block::default();
    block.label("scene");
    for _ in 0..4 {
        block.set(0x18BA, 21).raw(&[0x01, 0x22, 0x0D, 0x00]).raw(&constant(9)).raw(&constant(0)).wait(100);
    }
    block.raw(&[0x01, 0x23, 0x02]).wait(2).stop_running();
    let plan = planned(9, &[line(0.2, 1.4, "Words")], 4.0, true);
    let mut machine = installed("SG02_03.SCX", &script(block), &plan);
    machine.set(Setting::default(), [(9, 4.0, true)]);
    machine.start(SCENE, 0);
    machine.play(20.0);
    compare(&machine.pictures, &plan.reels[0].1, BEHIND, 0.05, "four times");
}

#[test]
fn lines_show_on_the_phone_scene() {
    let plan = planned(8, &lines(7.0), 7.0, false);
    for in_two in [false, true] {
        let mut machine = installed("SG05_01.SCX", &phone(), &plan);
        machine.set(Setting::default(), [(8, 7.0, false)]);
        machine.flags.insert(700, in_two);
        machine.start(SCENE, 0);
        machine.play(20.0);
        let shown = compare(&machine.pictures, &plan.reels[0].1, 34, 0.05, "phone");
        assert!(shown * 10 > machine.pictures.len() * 7);
        assert!((6.9..7.1).contains(&machine.pictures.last().unwrap().at));
    }
}

/// Side of the squares whose colors are compared: a cell that is smaller than the screen is less sharp.
const SQUARE: usize = 8;

/// The colors of the squares of a screen, when what it shows is some pixels to the left and to the top.
fn squares(screen: &Image, [right, down]: [usize; 2]) -> Vec<[f64; 3]> {
    let square = |left: usize, top: usize| {
        let mut sum = [0.0; 3];
        for y in top..top + SQUARE {
            for x in left..left + SQUARE {
                let pixel = screen.row((y + down).min(screen.height - 1))[(x + right).min(screen.width - 1)];
                sum.iter_mut().zip(pixel).for_each(|(sum, value)| *sum += f64::from(value));
            }
        }
        sum.map(|sum| sum / (SQUARE * SQUARE) as f64)
    };
    let tops = (0..screen.height).step_by(SQUARE);
    tops.flat_map(|top| (0..screen.width).step_by(SQUARE).map(move |left| square(left, top))).collect()
}

/// Lays what a background shows on the screen, as large as it.
fn show_on(screen: &mut Image, plate: &Image, cell: &Shown) {
    let scale = f64::from(cell.width) / 1280.0;
    let [left, top] = cell.place.map(|units| f64::from(units) * 1.5);
    let limits = [f64::from(cell.width), f64::from(cell.width) * 9.0 / 16.0].map(|size| size * 1.5 - 1.0);
    for y in 0..screen.height {
        for x in 0..screen.width {
            let [x_there, y_there] =
                [(x, limits[0]), (y, limits[1])].map(|(at, limit)| ((at as f64 + 0.5) * scale - 0.5).clamp(0.0, limit));
            let [first, row] = [left + x_there.floor(), top + y_there.floor()].map(|at| at as usize);
            let [right, down] = [x_there.fract(), y_there.fract()];
            let mut pixel = [0.0; 4];
            for (dx, dy, share) in [
                (0, 0, (1.0 - right) * (1.0 - down)),
                (1, 0, right * (1.0 - down)),
                (0, 1, (1.0 - right) * down),
                (1, 1, right * down),
            ] {
                if share > 0.0 {
                    let there = plate.row(row + dy)[first + dx];
                    pixel.iter_mut().zip(there).for_each(|(sum, value)| *sum += f64::from(value) * share);
                }
            }
            pixel[3] *= f64::from(cell.opacity) / 256.0;
            let at = 4 * (y * screen.width + x);
            blend((&mut screen.pixels[at..at + 4]).try_into().unwrap(), pixel.map(|value| value.round() as u8));
        }
    }
}

/// Compares the plates with what the studio draws for some images of the video.
fn check_the_plates(lines: &[Line], length: f64, loops: bool, images: &[u32]) {
    const UNDER: Pixel = [90, 120, 60, 255];
    let show = show(lines);
    let films = [Film { number: 9, show: show.clone(), rate: 30.0, end: seconds(length), loops }];
    let plan = plan(&films);
    assert!(plan.left_out.is_empty(), "{:?}", plan.left_out);
    let plates: Vec<_> = plan.plates.iter().map(|plate| plate.draw(&films)).collect();
    for at in images.iter().map(|&image| Time::of_image(image, 30.0)) {
        let shown = wanted(&plan.reels[0].1, 0, at.seconds() * TICKS + 0.5);
        let (mut screen, mut wanted) = (Image::filled(1920, 1080, UNDER), Image::filled(1920, 1080, UNDER));
        shown.iter().for_each(|cell| show_on(&mut screen, &plates[cell.entry as usize], cell));
        let drawn = show.draw(at, (1920, 1080));
        for (under, &over) in wanted.pixels.as_chunks_mut::<4>().0.iter_mut().zip(drawn.pixels.as_chunks::<4>().0) {
            blend(under, over);
        }
        let is_sharp = shown.iter().all(|cell| cell.width == 1280);
        // The game moves a background by whole units: what it shows can be a pixel away.
        let away = if is_sharp { 0..1 } else { 0..3 };
        let there = squares(&screen, [away.end / 2; 2]);
        let tries: Vec<_> = away
            .clone()
            .flat_map(|down| away.clone().map(move |right| [right, down]))
            .map(|by| squares(&wanted, by))
            .collect();
        for (number, colors) in there.iter().enumerate() {
            let far =
                |other: &[f64; 3]| colors.iter().zip(other).map(|(one, other)| (one - other).abs()).fold(0.0, f64::max);
            let difference = tries.iter().map(|squares| far(&squares[number])).fold(f64::MAX, f64::min);
            let place = [number % (1920 / SQUARE), number / (1920 / SQUARE)].map(|at| at * SQUARE);
            assert!(difference < if is_sharp { 3.0 } else { 20.0 }, "{difference} at {place:?}, {at:?}, {shown:?}");
        }
    }
}

#[test]
fn plates_have_what_the_studio_draws() {
    check_the_plates(&lines(7.0), 7.0, false, &[1, 44, 45, 48, 57, 60, 70, 78, 87, 89, 90, 97, 100, 120, 165, 207]);
    check_the_plates(&lines(4.0), 4.0, true, &[0, 1, 44, 47, 69, 78, 87, 93, 119]);
    let back = Line { fade: [seconds(0.3), seconds(0.2)], ..line(1.0, 2.0, "{box #000000}Words on a box") };
    let turning = Line {
        keys: vec![
            Key { at: seconds(1.0), turn: Some(0.0), ..Key::default() },
            Key { at: seconds(2.0), turn: Some(40.0), ..Key::default() },
        ],
        ..line(1.0, 2.0, "{pos 700 400}Turning words")
    };
    let still = line(0.5, 2.5, "{pos 1200 300}Still words");
    check_the_plates(&[back, still, turning], 3.0, false, &[14, 15, 20, 30, 33, 38, 45, 55, 58, 60, 74, 75]);
}

/// Words that follow one another for the whole video, on two lines of the screen, with some that fade, move or turn.
fn many_lines(length: f64, each: f64) -> Vec<Line> {
    let count = (length / each) as usize;
    let of = |number: usize| {
        let from = number as f64 * each;
        let mut line = line(from, from + each * 0.95, &format!("Words number {number}"));
        match number % 5 {
            1 => line.fade = [seconds(0.2), seconds(0.2)],
            2 => line.text.insert_str(0, "{pos 960 200}"),
            3 => {
                let row = |share: f64| Row { at: seconds(from + share * each), values: [300.0 * share, 0.0, 1.0] };
                line.track = Some(Track { start: line.from, turn: false, path: vec![row(0.0), row(0.9)] });
            }
            _ => {}
        }
        line
    };
    let title = Line { fade: [seconds(1.0), seconds(1.0)], ..line(1.0, length - 1.0, "{pos 300 120}A title") };
    (0..count).map(of).chain([title]).collect()
}

#[test]
fn a_long_video_can_have_many_lines() {
    let length = 118.0;
    let lines = many_lines(length, 1.7);
    let plan = planned(34, &lines, length, false);
    assert!(plan.plates.len() <= 11, "{} plates", plan.plates.len());
    for (name, setting, most) in settings().into_iter().filter(|(name, ..)| ["usual", "samples"].contains(name)) {
        let mut machine = installed("SG00_01.SCX", &waited(34), &plan);
        machine.set(setting, [(34, length, false)]);
        machine.start(SCENE, 0);
        machine.play(140.0);
        let shown = compare(&machine.pictures, &plan.reels[0].1, 40, most, name);
        assert!(shown * 100 > machine.pictures.len() * 95, "{name}: {shown} of {}", machine.pictures.len());
    }
}

fn turning(from: f64, to: f64, place: &str) -> Line {
    Line {
        keys: vec![
            Key { at: seconds(from), turn: Some(0.0), size: Some(40.0), ..Key::default() },
            Key { at: seconds(to), turn: Some(3000.0), size: Some(200.0), ..Key::default() },
        ],
        ..line(from, to, &format!("{{pos {place}}}Words that turn"))
    }
}

/// The lines of the other videos do not slow it down.
#[test]
fn what_changes_is_as_smooth_as_the_video() {
    let film = |number: usize| {
        let lines = [line(0.5, 1.5, "Words"), turning(2.0, 6.0, "960 540"), line(7.0, 9.0, "Other words")];
        Film { number, show: show(&lines), rate: 30.0, end: seconds(10.0), loops: false }
    };
    let plan = plan(&(0..35).map(film).collect::<Vec<_>>());
    assert!(plan.left_out.is_empty() && plan.plates.len() > 100, "{} plates", plan.plates.len());
    for (number, reel) in &plan.reels {
        let is_during = |at: i32| (2 * TICKS as i32..6 * TICKS as i32).contains(&at);
        let shows = reel.rows.iter().filter(|row| matches!(row.action, Action::Show(..)) && is_during(row.at));
        assert_eq!(shows.count(), 4 * 30, "video {number}");
    }
}

/// Everything that can change does, at each image, for longer than what the plates have room for.
#[test]
fn lines_that_always_change_do_it_less_often() {
    let lines = [turning(1.0, 100.0, "960 540"), line(105.0, 108.0, "Words"), turning(2.0, 90.0, "300 300")];
    let film = |number: usize, lines: &[Line], length: f64, loops: bool| Film {
        number,
        show: show(lines),
        rate: 30.0,
        end: seconds(length),
        loops,
    };
    let around = turning(0.0, 4.0, "960 540");
    let films = [film(34, &lines, 118.0, false), film(9, &[around], 4.0, true), film(11, &lines[..1], 118.0, false)];
    let plan = plan(&films);
    assert!(plan.left_out.is_empty());
    assert!((100..=400).contains(&plan.plates.len()), "{} plates", plan.plates.len());
    for ((number, reel), (script, scene, rank)) in plan.reels.iter().zip([
        ("SG00_01.SCX", waited(34), 40),
        ("SG02_03.SCX", behind(9, false, BEHIND, 1000), BEHIND),
        ("MACROSYS2.SCX", watched(&[0x28, 0x0A, 0x81, 0x14, 0], 2, 1), 40),
    ]) {
        let alone = Plan { reels: vec![(*number, reel.clone())], ..Plan::default() };
        let mut machine = installed(script, &scene, &alone);
        machine.set(Setting::default(), [(34, 118.0, false), (9, 4.0, true), (11, 118.0, false)]);
        machine.variables.insert(1, *number as i32);
        machine.start(SCENE, 0);
        machine.play(140.0);
        assert!(compare(&machine.pictures, reel, rank, 0.05, script) > 800);
    }
}

const VIDEO: &str = "[[line]]\nfrom = 0.5\nto = 1.5\ntext = \"First words\"\n\n\
    [[line]]\nfrom = 1.6\nto = 2.8\ntext = \"{pos 500 300}Other words\"\n";

struct Bench {
    folder: Folder,
    game: Game,
    translation: Location,
}

impl Bench {
    fn new() -> Self {
        let folder = Folder::temporary();
        let game = testing::game_with_videos(&folder);
        let translation = testing::translation(&folder, "fr", "");
        let sounds: Vec<_> = (0..140).map(|number| format!("SE{number}.OGG")).collect();
        let sounds: Vec<_> = sounds.iter().map(|name| (name.as_str(), &b"a sound"[..])).collect();
        folder.write("STEINS;GATE/USRDIR/se.mpk", testing::archive(&sounds));
        Self { folder, game, translation }
    }

    fn write(&self, video: &str, lines: &str) {
        self.folder.write(&format!("fr/videos/{video}.toml"), lines);
    }

    fn install(&self) -> Report {
        let info = Files::open(&self.translation).unwrap().info().unwrap();
        crate::install(&self.game, &self.translation, &info, None, crate::videos::Way::Shown, &Progress::default())
            .unwrap()
    }

    fn archives(&self) -> Vec<Vec<u8>> {
        ["script", "bg", "se", "system"].map(|name| fs::read(self.game.archive(name)).unwrap()).to_vec()
    }

    fn parts(&self, name: &str) -> Parts {
        let mut archive = Archive::open(&self.game.archive("script")).unwrap();
        Script::parse(name, archive.read_named(name).unwrap()).unwrap().parts().unwrap()
    }
}

#[test]
fn a_translation_can_have_nothing_but_lines() {
    let bench = Bench::new();
    let official = (bench.archives(), bench.parts(sites::COMMON).labels.len(), bench.parts("SG00_01.SCX"));
    bench.write("prologue01", VIDEO);
    bench.write("IMV005", VIDEO);
    let report = bench.install();
    // The other video ends before its second line.
    let problem =
        Problem { file: "videos/IMV005.toml".into(), line: 8, kind: ProblemKind::Video(Mistake::AfterTheEnd) };
    assert_eq!(report.problems, [problem]);
    assert_eq!((report.lines, report.is_empty()), (4, false));
    assert!(matches!(crate::state(&bench.game).unwrap(), State::Translated(_)));

    // The plates come after the background of the game, which is the same.
    let mut backgrounds = Archive::open(&bench.game.archive("bg")).unwrap();
    let names: Vec<_> = backgrounds.entries().iter().map(|entry| entry.name.clone()).collect();
    assert_eq!(names, ["BG00.PNG", "ADDED_1.PNG", "ADDED_2.PNG"]);
    let plates: Vec<_> =
        [1, 2].map(|entry| crate::format::decode(&backgrounds.read(entry).unwrap()).unwrap()).into_iter().collect();
    assert!(plates.iter().all(|plate| (plate.width, plate.height) == (1920, 3240)));
    let mut sounds = Archive::open(&bench.game.archive("se")).unwrap();
    assert_eq!(sounds.read(SILENCE).unwrap(), silence());
    assert_eq!(sounds.read(SILENCE + 1).unwrap(), b"a sound");
    // Wine does not replace a file that is open.
    drop((backgrounds, sounds));

    // The scene plays both videos.
    let scene = bench.parts("SG00_01.SCX");
    for (label, video, length, times) in [(1, 34, 3.0, 0.5..2.8), (2, 10, 1.5, 0.5..1.42)] {
        let mut machine = Machine::new();
        machine.load(MEMORY, bench.parts(sites::COMMON), official.1);
        machine.load(SCENE, scene.clone(), official.2.labels.len());
        machine.set(Setting::default(), [(video, length, false)]);
        machine.start(SCENE, label);
        machine.play(10.0);
        let shown: Vec<_> = machine.pictures.iter().filter(|picture| !picture.shown.is_empty()).collect();
        let [first, last] = [shown.first(), shown.last()].map(|picture| picture.unwrap().at);
        assert!((first - times.start).abs() < 0.05 && (last - times.end).abs() < 0.05, "{first} to {last}");
        assert!(shown.iter().all(|picture| [1, 2].contains(&picture.shown[0].entry)));
    }

    crate::restore(&bench.game).unwrap();
    assert!(bench.archives() == official.0);
    assert_eq!(crate::state(&bench.game).unwrap(), State::Original);
}

#[test]
fn nothing_changes_without_a_line_to_show() {
    let bench = Bench::new();
    let official = bench.archives();
    bench.write("prologue01", &VIDEO.replace("text", "review = true\ntext"));
    bench.write("imv005", "[[line]]\nfrom = 0.5\nto = 1\nonly = [\"japanese\"]\ntext = \"Words\"\n");
    // Nobody sees it in the game.
    bench.write("imv036", VIDEO);
    bench.write("imv999", VIDEO);
    bench.write("op", "[[line]]\nfrom = 3\nto = 2\ntext = \"Words\"\n");
    // The game does not have its file. The length of the line does not matter.
    bench.write("op2", "[[line]]\nfrom = 0.5\nto = 86000\ntext = \"Words\"\n");
    bench.write("imv006", "[[line]]\nfrom = 0.5\nto = 86000\ntext = \"Words\"\n");
    let report = bench.install();
    let problems: Vec<_> =
        report.problems.iter().map(|problem| (&*problem.file, problem.line, &problem.kind)).collect();
    assert_eq!(
        problems,
        [
            ("videos/imv006.toml", 0, &ProblemKind::Video(Mistake::NoVideo)),
            ("videos/imv036.toml", 0, &ProblemKind::UnknownFile),
            ("videos/imv999.toml", 0, &ProblemKind::UnknownFile),
            ("videos/op.toml", 3, &ProblemKind::Video(Mistake::Backwards)),
            ("videos/op2.toml", 0, &ProblemKind::Video(Mistake::NoVideo)),
        ]
    );
    assert_eq!((report.lines, report.to_review, report.is_empty()), (0, 2, true));
    assert!(bench.archives() == official);
}

/// A version of the game that nobody knew.
#[test]
fn a_video_that_is_played_in_another_way_leaves_the_others() {
    let bench = Bench::new();
    bench.write("prologue01", VIDEO);
    // No script of this game plays it.
    bench.write("op", VIDEO);
    let video = bench.folder.read("STEINS;GATE/USRDIR/movie/1280x720/prologue01.bk2");
    bench.folder.write("STEINS;GATE/USRDIR/movie/1280x720/op.bk2", video);
    let not_shown = |file: &str| Problem { file: file.into(), line: 0, kind: ProblemKind::Video(Mistake::NotShown) };
    let report = bench.install();
    assert_eq!((report.lines, report.problems), (2, vec![not_shown("videos/op.toml")]));

    crate::restore(&bench.game).unwrap();
    let scene = bench.folder.read("STEINS;GATE/USRDIR/script.mpk");
    // It waits for the end of the video in the place of someone.
    let place = scene.windows(4).position(|code| code == [0x01, 0x23, 0x00, 0x00]).unwrap();
    let other = [&scene[..place], &[0x01, 0x23, 0x04], &scene[place + 3..]].concat();
    bench.folder.write("STEINS;GATE/USRDIR/script.mpk", other);
    bench.write("imv005", "[[line]]\nfrom = 0.5\nto = 1\ntext = \"Words\"\n");
    let report = bench.install();
    assert_eq!(report.lines, 1);
    assert_eq!(report.problems, [not_shown("videos/op.toml"), not_shown("videos/prologue01.toml")]);
}

#[test]
#[ignore = "needs the game"]
fn the_scripts_of_the_game_play_the_videos_where_they_should() {
    let game = the_game();
    let folder = Folder::temporary();
    let translation = testing::translation(&folder, "fr", "");
    let movies = Movie::all(&game);
    for movie in &movies {
        folder
            .write(&format!("fr/{}", Video::path_of(movie.name)), "[[line]]\nfrom = 0.5\nto = 0.9\ntext = \"Words\"\n");
    }
    let catalog = Catalog::read(&game).unwrap();
    let files = Files::open(&translation).unwrap();
    let mut report = Report::default();
    let scripts = (catalog.edition, &catalog.scripts[..]);
    let lines =
        GameLines::read(&game, &files, scripts, (&Fonts::default(), Some(crate::videos::Way::Shown)), &mut report)
            .unwrap();
    assert_eq!((report.problems, report.lines), (vec![], movies.len()));
    // The plates that a save can have come first.
    let loads = |(number, reel): &(usize, Reel)| {
        let loads = reel.rows.iter().filter(|row| matches!(row.action, Action::Load(_))).count();
        (sites::is_in_the_saves(*number), loads)
    };
    let first: usize = lines.plan.reels.iter().map(loads).take_while(|(is_there, _)| *is_there).map(|it| it.1).sum();
    assert!((6..=9).contains(&first), "{first} plates");
    assert_eq!(lines.films.iter().filter(|film| sites::is_in_the_saves(film.number)).count(), 6);
    assert!(lines.films.is_sorted_by_key(|film| !sites::is_in_the_saves(film.number)));

    for (entry, script) in &lines.scripts {
        let (before, after) = (catalog.scripts[*entry].parts().unwrap(), script.parts().unwrap());
        assert_eq!(before.strings, after.strings);
        // Each label still has the same instruction, or what takes its place.
        let is_the_same = |(one, other): (&usize, &usize)| {
            assert_eq!(one % 4, other % 4);
            before.code[*one..].iter().take(8).eq(after.code[*other..].iter().take(8))
        };
        let count = before.labels.iter().zip(&after.labels).filter(|&pair| !is_the_same(pair)).count();
        assert!(count <= 10, "{count} labels of {} have something else", script.name);
        let is_kept = |(one, other): (&usize, &usize)| before.code[..*one].last() == after.code[..*other].last();
        assert!(before.places.iter().zip(&after.places).all(is_kept), "{}", script.name);
        println!("{}: {} bytes in more", script.name, after.code.len() - before.code.len());
        if script.name.eq_ignore_ascii_case("_STARTUP_WIN.SCX") {
            // What starts the video of a save is there twice: with lines, and without any.
            let count = |code: &[u8], start: [u8; 3]| code.windows(3).filter(|there| *there == start).count();
            for start in [[0x01, 0x22, 0x63], [0x01, 0x26, 0x63]] {
                assert_eq!(count(&after.code, start), count(&before.code, start) + 1);
            }
        }
    }
}

#[test]
fn words_on_the_left_of_the_screen_do_not_stop_the_installation() {
    let bench = Bench::new();
    bench.write("prologue01", "[[line]]\nfrom = 0.5\nto = 1.5\ntext = \"{pos -300 500}First words\"\n");
    assert_eq!(bench.install().lines, 1);
}

#[test]
fn a_shape_beyond_the_corner_of_the_screen_can_be_drawn() {
    let shape = Shape::new(Form::Rect { at: [1950.0, 900.0], size: [100.0, 300.0] }, Color::BLACK);
    let line = Line { shapes: vec![shape], ..line(0.0, 2.0, "Words") };
    show(&[line]).draw(seconds(1.0), (1920, 1080));
}

fn rows(rows: &[(f64, [f64; 3])]) -> Option<Track> {
    let path: Vec<_> = rows.iter().map(|&(at, values)| Row { at: seconds(at), values }).collect();
    Some(Track { start: path[0].at, turn: false, path })
}

/// What the plates and the studio show at some images, over black: how much of the screen is white.
fn whites(line: Line, length: f64, images: &[u32]) -> Vec<(f64, f64)> {
    let show = show(&[line]);
    let films = [Film { number: 9, show: show.clone(), rate: 30.0, end: seconds(length), loops: false }];
    let plan = plan(&films);
    assert!(plan.left_out.is_empty());
    let plates: Vec<_> = plan.plates.iter().map(|plate| plate.draw(&films)).collect();
    let white = |image: &Image| {
        image.pixels.as_chunks::<4>().0.iter().map(|pixel| f64::from(pixel[1]) / 255.0).sum::<f64>().round()
    };
    let one = |&image: &u32| {
        let at = Time::of_image(image, 30.0);
        let black = || Image::filled(1920, 1080, [0, 0, 0, 255]);
        let (mut game, mut studio) = (black(), black());
        for cell in wanted(&plan.reels[0].1, 0, at.seconds() * TICKS + 0.5) {
            show_on(&mut game, &plates[cell.entry as usize], &cell);
        }
        studio.lay(&show.draw(at, (1920, 1080)), 0, 0);
        (white(&game), white(&studio))
    };
    images.iter().map(one).collect()
}

fn is_whole(whites: &[(f64, f64)]) {
    assert!(whites.iter().all(|(game, studio)| *game > studio * 0.9), "game, studio: {whites:?}");
}

#[test]
fn credits_that_scroll_are_whole() {
    let names: Vec<_> = (1..=40).map(|number| format!("Name number {number}")).collect();
    let credits = Line {
        track: rows(&[(0.0, [0.0; 3]), (10.0, [0.0, -3700.0, 0.0])]),
        ..line(0.0, 10.0, &format!("{{pos 960 3715}}{}", names.join("\n")))
    };
    is_whole(&whites(credits, 10.0, &[30, 100, 150, 200, 250, 280]));
}

#[test]
fn words_that_come_from_far_show() {
    let words = Line {
        track: rows(&[(0.0, [0.0; 3]), (4.0, [0.0, -2400.0, 0.0])]),
        ..line(0.0, 6.0, "{pos 960 2940}Words that come from far")
    };
    is_whole(&whites(words, 6.0, &[110, 140, 170]));
}

/// The plates of the start load while the video plays: the lines that come later must still be on time.
#[test]
fn loads_do_not_delay_the_whole_video() {
    let turning = Line {
        keys: vec![
            Key { at: seconds(0.1), turn: Some(0.0), ..Key::default() },
            Key { at: seconds(1.9), turn: Some(90.0), ..Key::default() },
        ],
        ..line(0.1, 2.0, "{pos 960 540}Turning words")
    };
    let plan = planned(36, &[turning, line(6.0, 8.0, "Last words")], 10.0, false);
    let mut machine = installed("SG02_03.SCX", &behind(36, false, BEHIND, 700), &plan);
    machine.set(Setting { load: 0.1, ..Setting::default() }, [(36, 10.0, false)]);
    machine.start(SCENE, 0);
    machine.play(60.0);
    let last = machine.pictures.iter().find(|picture| picture.at > 4.0 && !picture.shown.is_empty()).unwrap().at;
    assert!(last < 6.15, "{} plates: the line of 6 s shows at {last:.2} s", plan.plates.len());
}

#[test]
fn comments_and_lines_to_review_do_not_change_what_goes_in_the_game() {
    let bench = Bench::new();
    let content = |lines: &str| {
        bench.write("prologue01", lines);
        crate::check(&bench.game, &bench.translation, &Progress::default()).unwrap().content
    };
    let first = content(VIDEO);
    let review = "\n[[line]]\nfrom = 1\nto = 2\ntext = \"To review\"\nreview = true\n";
    let others = [format!("# a comment\n{VIDEO}"), format!("{VIDEO}{review}")];
    assert_eq!(others.map(|lines| content(&lines) == first), [true; 2]);
}

/// The scripts of the menus are at the same time in memory.
const MENUS: i32 = 1;
const START: &str = "_STARTUP_WIN.SCX";

#[test]
fn nothing_is_left_on_the_title_screen() {
    let plan = planned(36, &[line(0.5, 8.0, "Words")], 10.0, false);
    let mut machine = installed("SG02_03.SCX", &behind(36, false, BEHIND, 700), &plan);
    let (_, reels) = follower(&plan);
    let mut leave = Block::default();
    leave.label("leave").raw(&[0x01, 0x23, 0x02]).stop_running();
    assert_eq!(add(&mut machine, &reels, MENUS, START, &script(leave)), []);
    machine.set(Setting::default(), [(36, 10.0, false)]);
    machine.start(SCENE, 0);
    while machine.pictures.last().is_none_or(|picture| picture.at < 2.0) {
        machine.picture();
    }
    assert!(!machine.pictures.last().unwrap().shown.is_empty());
    machine.start(MENUS, 0);
    // The machine looks at what shows without a video.
    (0..30).for_each(|_| _ = machine.picture());
    assert_eq!(machine.video, None);
}

#[test]
fn lines_show_above_the_videos_of_the_gallery() {
    const CHOSEN: i32 = 0x8FD;
    let menu = [(0x864, 9), (0x865, 256), (0x863, 32)];
    let mut block = Block::default();
    block.label("scene").wait(3).raw(&[0x10, 0x3F, 0x0A]);
    let play = [&[0x01, 0x22, 0x01, 0x00], &variable(CHOSEN)[..], &constant(1)].concat();
    block.raw(&play).raw(&[0x01, 0x23, 0x00]).raw(&[0x10, 0x3F, 0x09]).set(601, 1).wait(2).stop_running();
    // The script has the same video at a place where nothing goes.
    block.raw(&play).raw(&[0x01, 0x23, 0x00]).stop_running();
    let scene = script(block);
    let plan = planned(33, &lines(7.0), 7.0, false);
    for (video, click) in [(33, None), (33, Some(2.4)), (0, None)] {
        let mut machine = installed(START, &scene, &plan);
        machine.set(Setting { click, ..Setting::default() }, [(33, 7.0, false), (0, 7.0, false)]);
        machine.variables.extend([(CHOSEN, video)].into_iter().chain(menu));
        machine.flags.extend([(1240, true), (1810, true)]);
        machine.start(SCENE, 0);
        while machine.pictures.last().is_none_or(|picture| picture.at < 1.0) {
            machine.picture();
        }
        // The game leaves the menu out by itself when the video is alone on the screen.
        let is_there = video == 0;
        assert_eq!([1240, 1810].map(|flag| machine.flags[&flag]), [is_there; 2]);
        assert_eq!(menu.map(|(name, _)| machine.variables[&name] > 0), [is_there; 3]);
        machine.play(20.0);
        assert_eq!([1240, 1810].map(|flag| machine.flags[&flag]), [true; 2]);
        assert_eq!(menu.map(|(name, _)| (name, machine.variables[&name])), menu);
        assert_eq!(machine.variables[&601], 1);
        if video == 33 {
            compare(&machine.pictures, &plan.reels[0].1, 3000, 0.05, "gallery");
            assert!((click.unwrap_or(7.0) - machine.pictures.last().unwrap().at).abs() < 0.1);
        } else {
            assert!(machine.pictures.iter().all(|picture| picture.shown.is_empty()));
        }
    }
}

#[test]
fn lines_show_above_the_video_of_the_phone() {
    let plan = planned(6, &[line(0.1, 0.9, "Words")], 1.0, true);
    // The game puts it as high as it can, where the lines would have no room.
    for (rank, theirs) in [(10_000, 9990), (43, 43)] {
        for in_two in [false, true] {
            let mut block = Block::default();
            block.label("scene").wait(3).set(0x18BA, rank).set(0x18C2, 256);
            if in_two {
                block.raw(&[0x01, 0x24, 0x86, 0, 0, 0x01, 0x26, 0x05, 0x02, 0x80, 0, 0]);
            } else {
                block.raw(&[0x01, 0x22, 0x05, 0x02, 0x86, 0, 0, 0x80, 0, 0]);
            }
            block.wait(420).raw(&[0x01, 0x23, 0x02]).wait(2).stop_running();
            let mut machine = installed("SG11_05.SCX", &script(block), &plan);
            machine.set(Setting::default(), [(6, 1.0, true)]);
            machine.start(SCENE, 0);
            machine.play(20.0);
            let shown = compare(&machine.pictures, &plan.reels[0].1, theirs, 0.05, "phone");
            assert!(shown * 10 > machine.pictures.len() * 6);
        }
    }
}

/// What the game does with the video of a save, and then what stops it.
fn loaded(in_two: bool) -> Parts {
    let [second, first, mode, plane] = [0x18C0, 0x18BD, 0x18BE, 0x18BF].map(variable);
    let choice = [0x29, 0x0A, 0xA9, 0xBC, 0x14, 0];
    let mut block = Block::default();
    block.label("load");
    if in_two {
        block.raw(&[0x01, 0x24]).raw(&second).raw(&[0x01, 0x26, 0x63]).raw(&mode).raw(&plane).raw(&choice);
    } else {
        block.raw(&[0x01, 0x22, 0x63]).raw(&mode).raw(&plane).raw(&first).raw(&choice);
    }
    block.wait(1000).raw(&[0x01, 0x23, 0x02]).wait(2).stop_running();
    script(block)
}

#[test]
fn the_lines_of_a_loop_come_back_with_a_save() {
    let plan = planned(9, &[line(0.0, 1.6, "First words"), line(2.4, 4.0, "Last words")], 4.0, true);
    for in_two in [false, true] {
        for video in [9, 23] {
            let (mut machine, reels) = follower(&plan);
            assert_eq!(add(&mut machine, &reels, SCENE, START, &loaded(in_two)), []);
            machine.set(Setting::default(), [(9, 4.0, true), (23, 4.0, true)]);
            let numbers =
                if in_two { [(0x18C0, video), (0x18BB, BEHIND)] } else { [(0x18BD, video), (0x18BA, BEHIND)] };
            machine.variables.extend(numbers.into_iter().chain([(0x18BE, 13), (0x18BF, 0)]));
            // A plate showed. It can be the one of another translation, and the game puts it back.
            machine.flags.extend([(2404, true), (1240, true)]);
            machine.start(SCENE, 0);
            machine.play(60.0);
            if video == 9 {
                let shown = compare(&machine.pictures, &plan.reels[0].1, BEHIND, 0.05, "save");
                assert!(shown * 10 > machine.pictures.len() * 7, "{shown} of {}", machine.pictures.len());
            } else {
                assert!(machine.pictures.iter().all(|picture| picture.shown.is_empty()));
            }
        }
    }
}
