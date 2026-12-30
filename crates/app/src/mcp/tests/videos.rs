//! An agent that writes the lines of the videos.

use sgp_engine::Edition;
use sgp_engine::videos::{Color, Form, KEYS, Key, Line, Row, Shape, ShapeKey, Surface, Time, Track, Video};

use super::*;

fn seconds(seconds: f64) -> Time {
    Time::new(seconds).unwrap()
}

/// An agent whose game has videos: `imv005` with 45 images, and `prologue01` with 90.
fn at_the_movies() -> Agent {
    let folder = Folder::temporary();
    let game = testing::game_with_videos(&folder);
    let mut agent = Agent::with(folder, game);
    let place = agent.path("eo");
    agent.call("create_translation", json!({ "folder": place, "name": "Esperanto", "language": "eo" }));
    agent
}

impl Agent {
    fn file_of_the_lines(&self) -> PathBuf {
        self.folder.path.join("eo/videos/imv005.toml")
    }

    fn lines(&self) -> Video {
        Video::read("imv005", &fs::read(self.file_of_the_lines()).unwrap_or_default())
    }

    /// The lines as `read_lines` gives them, ready for `write_lines`.
    fn read(&mut self, times: &str) -> Vec<Value> {
        let text = self.call("read_lines", json!({ "video": "imv005", "times": times, "paths": true }));
        text.lines().filter(|row| row.starts_with('{')).map(|row| serde_json::from_str(row).unwrap()).collect()
    }
}

/// Lines that have every setting of the file. They name each field, so a new one has to come here too.
fn every_setting() -> Vec<Line> {
    let shape = |form: Form| Shape { form, color: Color([1, 2, 3, 128]), opacity: 0.25, turn: 30.5 };
    let rows = |values: [f64; 10]| {
        vec![Row { at: seconds(0.2), values }, Row { at: seconds(0.5), values: values.map(|value| value + 1.25) }]
    };
    let square = [100.0, 100.0, 500.0, 100.0, 500.0, 300.0, 100.0, 300.0, 2.5, 1.0];
    let points = vec![[300.0, 600.0], [800.0, 700.25], [500.0, 900.0]];
    let on_a_surface = Line {
        from: seconds(0.1),
        to: seconds(1.2),
        text: "{box #fff}“Two”\n\\rows {{ {b}{size 40}bold{/size}{/b} é\u{7f}".into(),
        review: true,
        only: vec![Edition::English, Edition::SimplifiedChinese],
        shapes: vec![
            shape(Form::Rect { at: [664.0, 470.5], size: [592.0, 84.0] }),
            shape(Form::Oval { at: [-10.0, 20.0], size: [80.0, 80.0] }),
            shape(Form::Pen { points: points.clone(), width: 14.0 }),
            shape(Form::Polygon { points: points.clone() }),
        ],
        fade: [seconds(0.3), seconds(0.5)],
        fade_box: true,
        track: None,
        surface: Some(Surface {
            start: seconds(0.3),
            path: rows(square),
            fix: vec![Row { at: seconds(0.4), values: [0.0, 0.0, 3.0, -1.5, 0.0, 0.0, 0.0, 0.0] }],
            blur: false,
        }),
        keys: vec![Key {
            at: seconds(0.6),
            hold: true,
            opacity: Some(0.5),
            bounds: Some([664.0, 470.0, 1256.0, 554.0]),
            pos: Some([960.0, 200.5]),
            size: Some(60.0),
            turn: Some(-12.0),
            blur: Some([2.0, 0.5]),
            shapes: vec![
                ShapeKey {
                    number: 0,
                    at: Some([1.0, 2.0]),
                    size: Some([3.0, 4.0]),
                    points: None,
                    width: None,
                    turn: Some(5.0),
                    opacity: Some(0.75),
                    color: Some(Color([9, 8, 7, 255])),
                },
                ShapeKey {
                    number: 2,
                    at: None,
                    size: None,
                    points: Some(points),
                    width: Some(7.0),
                    turn: None,
                    opacity: None,
                    color: None,
                },
            ],
        }],
    };
    let track = Some(Track {
        start: seconds(0.3),
        turn: true,
        path: vec![
            Row { at: seconds(0.3), values: [960.0, 540.0, 0.0] },
            Row { at: seconds(0.5), values: [1.0, 2.0, 3.0] },
        ],
    });
    vec![on_a_surface.clone(), Line { track, surface: None, ..on_a_surface }]
}

#[test]
fn every_setting_goes_through_the_tools() {
    let mut agent = at_the_movies();
    // As the studio writes them.
    let mut video = Video::new("imv005");
    every_setting().into_iter().for_each(|line| _ = video.add(line));
    let folder = agent.folder.path.join("eo");
    assert!(video.save(&folder).unwrap());
    let file = fs::read_to_string(agent.file_of_the_lines()).unwrap();
    assert!(video.problems(None, &Default::default()).iter().all(|(_, problem)| !problem.kind.is_ignored()));

    for times in ["seconds", "images"] {
        let read = agent.read(times);
        let known: Vec<_> = read.iter().flat_map(|line| line.as_object().unwrap().keys()).collect();
        assert!(KEYS.iter().all(|key| known.contains(&&(*key).to_owned())), "{known:?}");
        // What comes back as it was read changes nothing.
        agent.call("write_lines", json!({ "video": "imv005", "times": times, "lines": read }));
        assert_eq!(fs::read_to_string(agent.file_of_the_lines()).unwrap(), file);
    }

    // The same lines, written from nothing.
    let mut read = agent.read("seconds");
    agent.call("write_lines", json!({ "video": "imv005", "times": "seconds", "remove": "1-2" }));
    assert!(!agent.file_of_the_lines().exists());
    for line in &mut read {
        line.as_object_mut().unwrap().remove("number");
    }
    agent.call("write_lines", json!({ "video": "imv005", "times": "seconds", "lines": read }));
    assert_eq!(fs::read_to_string(agent.file_of_the_lines()).unwrap(), file);
    assert!(agent.lines().lines().eq(video.lines()));
}

/// What the guide and the tools say of the lines follows what the engine reads.
#[test]
fn the_guide_has_every_setting() {
    let mut agent = Agent::new();
    let guide = agent.call("guide", json!({ "about": "videos" }));
    let list = agent.ask("tools/list", &Value::Null);
    let tools = list["result"]["tools"].as_array().unwrap();
    let tool = tools.iter().find(|tool| tool["name"] == "write_lines").unwrap();
    let mut known = tool["inputSchema"]["properties"]["lines"]["items"]["properties"].as_object().unwrap().clone();
    assert!(known.remove("number").is_some());
    let mut keys = KEYS.to_vec();
    keys.sort_unstable();
    assert!(known.keys().eq(&keys), "{known:?}");
    for line in every_setting() {
        let text = line.written();
        let names = text.split(|c: char| !c.is_ascii_lowercase() && c != '_').collect::<Vec<_>>();
        let names = names.into_iter().filter(|name| text.contains(&format!("{name} = ")));
        for name in names.filter(|name| !name.is_empty()) {
            assert!(guide.contains(&format!("`{name}`")) || guide.contains(&format!("\"{name}\"")), "{name}");
        }
    }
    for name in tools.iter().filter_map(|tool| tool["name"].as_str()).filter(|name| name.contains("video")) {
        assert_has(&guide, &[&format!("`{name}`")]);
    }
    assert_has(&agent.call("guide", json!({})), &["`msgid` is the original"]);
}

#[test]
fn lists_the_videos() {
    let mut agent = at_the_movies();
    assert_has(&agent.call("status", json!({})), &["Videos: none has lines. Ask the user"]);
    let list = agent.call("list_videos", json!({}));
    assert_has(
        &list,
        &[
            "11 imv005: 1.502 s, 45 images, 29.97 each second; 0 lines\n",
            "35 prologue01: ",
            "12 imv006: 0 lines\n  ! imv006.bk2 is missing",
        ],
    );
    assert_eq!(list.lines().filter(|row| !row.starts_with(' ')).count(), 33);
    fs::create_dir(agent.path("eo/videos")).unwrap();
    fs::write(agent.file_of_the_lines(), "[[line]]\nfrom = 0\nto = 1\nreview = true\ntext = \"{b\"\n").unwrap();
    assert_has(&agent.call("list_videos", json!({})), &["; 1 line, 1 to review, 1 problem\n"]);
    assert_has(&agent.call("status", json!({})), &["Videos: 1 with lines (1 line, 1 to review, 1 problem)."]);
    // A damaged video says so, and the others stay.
    fs::write(agent.game.root().join("USRDIR/movie/1280x720/imv005.bk2"), "KB2j").unwrap();
    assert_has(
        &agent.call("list_videos", json!({})),
        &["11 imv005: 1 line, 1 to review, 1 problem\n  ! ", "imv005.bk2"],
    );
    assert_has(
        &agent.call("read_lines", json!({ "video": "imv005" })),
        &["imv005.bk2", "\"text\":\"{b\"", "never closed"],
    );
}

#[test]
fn writes_lines() {
    let mut agent = at_the_movies();
    let mut write = |arguments: Value| {
        let mut all = json!({ "video": "11", "times": "images" });
        all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
        agent.call("write_lines", all)
    };
    let written = write(
        json!({ "lines": [{ "from": 30, "to": 44, "text": "Two" }, { "from": 3, "to": 9, "text": "One\nrow" }] }),
    );
    assert_eq!(
        written,
        "videos/imv005.toml has 2 lines.\n\
         1: 0.1 to 0.334 s, images 3 to 9: One\\nrow\n\
         2: 1.001 to 1.502 s, images 30 to 44: Two\n"
    );
    // Only what is given changes. A list can be a text.
    let written = write(
        json!({ "lines": "[{\"number\": 2, \"review\": true, \"text\": \"{pos 960 500}Two\"}]", "place": [900, 950] }),
    );
    assert_has(&written, &["2: 1.001 to 1.502 s, images 30 to 44, to review: {pos 960 500}Two\n"]);
    assert!(!written.contains("1: "), "{written}");
    write(json!({ "lines": [{ "number": 2, "review": null, "to": 40 }, { "from": 10, "to": 12, "text": "Between" }] }));
    let order = write(json!({ "order": [3, "1-2"] }));
    assert_has(&order, &["1: 1.001 to 1.368 s", "2: 0.1 to", "3: 0.334 to 0.434 s, images 10 to 12: Between"]);
    assert_has(&write(json!({ "remove": 2 })), &["has 2 lines.\n1: 1.001", "\n2: 0.334"]);

    let video = agent.lines();
    assert_eq!(video.place(), [900.0, 950.0]);
    let line = |from: f64, to: f64, text: &str| Line {
        from: seconds(from),
        to: seconds(to),
        text: text.into(),
        ..Line::default()
    };
    assert!(video.lines().eq(&[line(1.001, 1.368, "{pos 960 500}Two"), line(0.334, 0.434, "Between")]));
}

#[test]
fn a_wrong_line_writes_nothing() {
    let mut agent = at_the_movies();
    let good = json!({ "from": 0.1, "to": 1, "text": "One", "draw": [{ "shape": "rect", "at": [1, 2], "size": [3, 4], "color": "#fff" }] });
    agent.call("write_lines", json!({ "video": "imv005", "times": "seconds", "lines": [good] }));
    let file = fs::read(agent.file_of_the_lines()).unwrap();
    let mut refused = |times: &str, line: Value, parts: &[&str]| {
        let lines = json!([{ "number": 1, "text": "Other" }, line]);
        let line_only = json!([lines[1]]);
        let lines = if lines[1]["number"] == 1 { line_only } else { lines };
        let reason = agent.refusal("write_lines", json!({ "video": "imv005", "times": times, "lines": lines }));
        assert_has(&reason, parts);
        assert_has(&reason, &["Nothing was written"]);
        assert!(fs::read(agent.file_of_the_lines()).unwrap() == file);
    };
    let new = |more: Value| {
        let mut line = json!({ "from": 0, "to": 1, "text": "Two" });
        line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        line
    };
    refused("seconds", json!({ "to": 1, "text": "Two" }), &["new line 1, ", "“from” is missing."]);
    refused("seconds", new(json!({ "mood": 1 })), &["new line 1, mood: “mood” has no meaning here."]);
    refused("seconds", new(json!({ "text": 3 })), &["new line 1, text: "]);
    refused("seconds", new(json!({ "to": 0 })), &["new line 1: The end is not after the start."]);
    refused("seconds", new(json!({ "text": "{bold}Two" })), &["new line 1: The tag {bold} does not exist."]);
    refused(
        "seconds",
        new(json!({ "track": { "start": 0, "path": [[0, 1, 2]] }, "surface": { "start": 0, "path": [] } })),
        &["surface"],
    );
    refused("seconds", new(json!({ "key": [{ "at": 0.1 }, { "at": null }] })), &["key 2: “at” is missing."]);
    let shape = json!({ "shape": "rect", "at": [1, 2], "size": [3, 4], "color": "red" });
    refused(
        "seconds",
        json!({ "number": 1, "draw": [good_shape(), shape] }),
        &["line 1, draw 2: “red” is not a color."],
    );
    refused("seconds", json!({ "number": 1, "track": { "path": [[0, null, 2]] } }), &["line 1, track: "]);
    refused("images", new(json!({ "to": 45 })), &["new line 1, to: there is no image 45: they go from 0 to 44"]);
    refused("images", new(json!({ "to": 4.5 })), &["to: 4.5 is not the number of an image"]);
    refused("images", new(json!({ "to": 9, "key": [{ "at": 70, "size": 4 }] })), &["key: there is no image 70"]);
    refused(
        "seconds",
        json!({ "number": 1, "surface": { "start": 0, "path": [[0, 0, 0, 9, 9, 9, 0, 0, 9]] } }),
        &["line 1: "],
    );

    let mut reason = |arguments: Value| agent.refusal("write_lines", arguments);
    let lines = json!([{ "number": 2, "text": "Two" }]);
    assert_has(
        &reason(json!({ "video": "imv005", "times": "seconds", "lines": lines })),
        &["no line 2: they go from 1 to 1"],
    );
    let twice = json!([{ "number": 1, "text": "Two" }]);
    assert_has(
        &reason(json!({ "video": "imv005", "times": "seconds", "lines": twice, "remove": "1" })),
        &["line 1 is there twice"],
    );
    assert_has(&reason(json!({ "video": "imv005", "times": "seconds", "order": "1, 1" })), &["each line once"]);
    assert_has(&reason(json!({ "video": "imv005", "times": "seconds" })), &["needs `lines`"]);
    assert_has(&reason(json!({ "video": "imv005", "lines": twice })), &["needs `times`"]);
    assert_has(
        &reason(json!({ "video": "imv099", "times": "seconds", "lines": twice })),
        &["no video named imv099", "`list_videos`"],
    );
    assert_has(&reason(json!({ "video": "imv006", "times": "seconds", "lines": twice })), &["imv006.bk2"]);
    assert!(!agent.folder.path.join("eo/videos/imv006.toml").exists());
    assert!(fs::read(agent.file_of_the_lines()).unwrap() == file);

    // A warning does not stop anything, and what was already wrong is told without being in the way.
    let warned = agent
        .call("write_lines", json!({ "video": "imv005", "times": "seconds", "lines": [{ "number": 1, "to": 5 }] }));
    assert_has(&warned, &["! line 1, videos/imv005.toml:3: The line goes on after the end of the video."]);
    fs::write(agent.file_of_the_lines(), "[[line]]\nfrom = 0\nto = 1\ntext = \"{b\"\nmood = 1\n").unwrap();
    agent.call("read_lines", json!({ "video": "imv005" }));
    let still = agent
        .call("write_lines", json!({ "video": "imv005", "times": "seconds", "lines": [{ "number": 1, "to": 1.2 }] }));
    assert_has(&still, &["! line 1, videos/imv005.toml:4: A { is never closed."]);
    assert_has(&fs::read_to_string(agent.file_of_the_lines()).unwrap(), &["mood = 1"]);
}

fn good_shape() -> Value {
    json!({ "shape": "rect", "at": [1, 2], "size": [3, 4], "color": "#fff" })
}

#[test]
fn what_someone_else_writes_is_not_lost() {
    let mut agent = at_the_movies();
    let write =
        |text: &str| json!({ "video": "imv005", "times": "seconds", "lines": [{ "from": 0, "to": 1, "text": text }] });
    agent.call("write_lines", write("One"));
    let mut theirs = agent.lines();
    theirs.add(Line { to: seconds(0.5), text: "Theirs".into(), ..Line::default() });
    theirs.shift(1, 0);
    assert!(theirs.save(&agent.folder.path.join("eo")).unwrap());
    let file = fs::read(agent.file_of_the_lines()).unwrap();

    let shown = agent.call("show_video", json!({ "video": "imv005", "images": 3 }));
    assert_has(&shown, &["Someone else changed the lines after you read them"]);
    // The line 1 of the agent is the second one now.
    let change = json!({ "video": "imv005", "times": "seconds", "lines": [{ "number": 1, "text": "Mine" }] });
    let refused = agent.refusal("write_lines", change);
    assert_has(&refused, &["nothing was written", "\n1: 0 to 0.5 s", ": Theirs\n2: 0 to 1 s", ": One\n"]);
    assert!(fs::read(agent.file_of_the_lines()).unwrap() == file);
    let change = json!({ "video": "imv005", "times": "seconds", "lines": [{ "number": 2, "text": "Mine" }] });
    agent.call("write_lines", change);
    let texts: Vec<_> = agent.lines().lines().map(|line| line.text.clone()).collect();
    assert_eq!(texts, ["Theirs", "Mine"]);

    // A file that cannot be read stays as it is.
    fs::write(agent.file_of_the_lines(), "line = 3\n").unwrap();
    assert_has(
        &agent.call("read_lines", json!({ "video": "imv005" })),
        &["! videos/imv005.toml:1: ", "It has no line."],
    );
    assert_has(&agent.refusal("write_lines", write("One")), &["imv005.toml"]);
    assert_eq!(fs::read(agent.file_of_the_lines()).unwrap(), b"line = 3\n");
}

#[test]
fn shows_images_of_a_video() {
    let mut agent = at_the_movies();
    let line = json!({ "from": 10, "to": 20, "text": "{pos 960 600}{box #ff0000}WORDS", "review": true });
    agent.call("write_lines", json!({ "video": "imv005", "times": "images", "lines": [line] }));
    let mut show = |arguments: Value| {
        let mut all = json!({ "video": "imv005" });
        all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
        let (text, mut pictures) = agent.answer("show_video", &all, false);
        let picture = image::load_from_memory(&pictures.remove(0)).unwrap().to_rgb8();
        (text, picture)
    };
    let is_red = |picture: &image::RgbImage, x: u32, y: u32| {
        let [red, green, _] = picture.get_pixel(x, y).0;
        red > 200 && green < 60
    };
    let (text, picture) = show(json!({ "images": 10 }));
    assert_has(&text, &["image 10 (0.334 s), line 1\n"]);
    assert_eq!(picture.dimensions(), (1280, 720));
    // The left of the box, on a screen of 1280 × 720.
    let left = (0..640).find(|&x| is_red(&picture, x, 385)).unwrap();
    assert!((400..600).contains(&left), "{left}");
    assert!(show(json!({ "images": 20 })).0.contains("line 1"));
    let (text, before) = show(json!({ "images": "9" }));
    assert!(text.contains("no line") && !is_red(&before, left + 5, 385));
    let (text, shifted) = show(json!({ "images": "9", "shift": 1 }));
    assert!(text.contains("lines of the image 10, line 1") && is_red(&shifted, left + 5, 385));
    for (lines, is_drawn) in [("all", true), ("game", false), ("none", false)] {
        assert_eq!(is_red(&show(json!({ "seconds": 0.5, "lines": lines })).1, left + 5, 385), is_drawn, "{lines}");
    }

    // The part around the left of the box, four times larger.
    let area = [f64::from(left) * 1.5 - 240.0, 450.0, f64::from(left) * 1.5 + 240.0, 720.0];
    let (_, part) = show(json!({ "images": 10, "area": area, "colors": [] }));
    let edge = (0..part.width()).find(|&x| is_red(&part, x, part.height() / 2)).unwrap();
    assert!(edge.abs_diff(part.width() / 2) < 60, "{edge} of {}", part.width());
    let grid = show(json!({ "images": 9, "grid": true })).1;
    // There is a line each 200 pixels of the screen.
    assert!(grid.get_pixel(400, 300).0[1] > before.get_pixel(400, 300).0[1] + 40);

    let (text, sheet) = show(json!({ "images": "0-44", "colors": [[0, 0], [1919.9, 1079]] }));
    assert_has(&text, &["Here are 12 of the 45 images", "image 0 (0 s), no line, [0, 0] is #", "image 44 (1.468 s)"]);
    assert_eq!(text.lines().count(), 13);
    assert!(sheet.width() <= 1536 && sheet.height() <= 1536);
    assert_eq!(show(json!({ "images": [3, "5-7"], "count": 30 })).0.lines().count(), 5);

    let mut refused = |arguments: Value| agent.refusal("show_video", arguments);
    assert_has(&refused(json!({ "video": "imv005", "images": "40-45" })), &["no image 45: they go from 0 to 44"]);
    assert_has(&refused(json!({ "video": "imv005", "seconds": 70 })), &["no image"]);
    assert_has(&refused(json!({ "video": "imv005" })), &["needs `images` or `seconds`"]);
    assert_has(&refused(json!({ "video": "imv005", "images": 1, "area": [9, 9, 9, 9] })), &["`area` must be"]);
    assert_has(&refused(json!({ "video": "imv005", "images": 1, "colors": [[2000, 9]] })), &["out of the screen"]);
    assert_has(&refused(json!({ "video": "imv006", "images": 1 })), &["imv006.bk2"]);
}

/// `prologue01` has a tone that is heard half of the time.
#[test]
fn shows_the_sound_of_a_video() {
    let mut agent = at_the_movies();
    let line = json!({ "from": 10, "to": 40, "text": "WORDS" });
    agent.call("write_lines", json!({ "video": "prologue01", "times": "images", "lines": [line] }));
    let mut show = |arguments: Value| {
        let mut all = json!({ "video": "prologue01" });
        all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
        let (text, mut pictures) = agent.answer("show_sound", &all, false);
        (text, image::load_from_memory(&pictures.remove(0)).unwrap().to_rgb8())
    };
    let (text, whole) = show(json!({}));
    assert_has(
        &text,
        &[
            "from the image 0 (0 s) to 89 (2.97 s)",
            "in green, on the images: 29 (0.968 s), 59 (1.969 s), 89 (2.97 s).",
            "in blue, on the images: 15 (0.501 s), 45 (1.502 s), 75 (2.503 s).",
        ],
    );
    assert_eq!(whole.dimensions(), (1536, 184));
    let (text, part) = show(json!({ "images": "20-40" }));
    assert_has(&text, &["in green, on the images: 29 (0.968 s).", "in blue, on the images: none."]);
    assert_eq!(part.dimensions(), whole.dimensions());
    assert_eq!(show(json!({ "seconds": 1 })).1.dimensions(), whole.dimensions());

    let mut refused = |arguments: Value| agent.refusal("show_sound", arguments);
    assert_has(&refused(json!({ "video": "imv005" })), &["imv005 has no sound."]);
    assert_has(&refused(json!({ "video": "prologue01", "images": "80-90" })), &["no image 90"]);
    assert_has(&refused(json!({ "video": "prologue01", "images": 1, "seconds": 1 })), &["and not both"]);
}

#[test]
fn follows_something() {
    let mut agent = at_the_movies();
    testing::put_squares_in_a_video(&agent.folder);
    let line = json!({ "from": 5, "to": 39, "text": "{pos 1200 600}WORDS" });
    agent.call("write_lines", json!({ "video": "imv005", "times": "images", "lines": [line] }));
    let track = |more: Value| {
        let mut all = json!({ "video": "imv005", "line": 1, "image": 20 });
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        all
    };
    let corners = json!([[900, 300], [1500, 300], [1500, 750], [900, 750]]);
    let answer = agent.call("track_video", track(json!({ "corners": corners })));
    assert_has(
        &answer,
        &["Found on the images 5 (0.167 s) to 39 (1.301 s).", "like the image 20", "It is written in the line 1"],
    );
    // They go to the left by 15 pixels every three images.
    let at = |agent: &Agent, image: u32| {
        let line = agent.lines().line(0).clone();
        line.surface.unwrap().at(Time::of_image(image, 30_000.0 / 1001.0)).0[0][0]
    };
    for (image, left) in [(5, 975.0), (20, 900.0), (39, 795.0)] {
        assert!((at(&agent, image) - left).abs() < 1.5, "{image}: {}", at(&agent, image));
    }
    // The long path is only told.
    let read = agent.call("read_lines", json!({ "video": "imv005", "times": "images" }));
    assert_has(&read, &["\"surface\":{\"start\":20}", "the path of its surface is left out: ", "from 5 to 39"]);

    let moved = json!([[850, 300], [1450, 300], [1450, 750], [850, 750]]);
    let by_hand = agent.call("track_video", track(json!({ "image": 30, "corners": moved, "by_hand": true })));
    assert_has(&by_hand, &["on the image 30 (1.001 s)", "between the images 20 and 39"]);
    assert!((at(&agent, 30) - 850.0).abs() < 0.1 && (at(&agent, 20) - 900.0).abs() < 1.5);
    // An image that is right can be kept from the next corrections.
    let kept = at(&agent, 34);
    assert_has(&agent.call("track_video", track(json!({ "image": 34, "by_hand": true }))), &["the image 34 "]);
    let again = json!({ "image": 36, "corners": [[700, 300], [1300, 300], [1300, 750], [700, 750]], "by_hand": true });
    assert_has(&agent.call("track_video", track(again)), &["between the images 34 and 39"]);
    assert!((at(&agent, 34) - kept).abs() < 0.1 && (at(&agent, 36) - 700.0).abs() < 0.1);
    // From there again, on one side: what is before stays, and what was put by hand after goes away.
    agent.call("track_video", track(json!({ "corners": corners, "side": "after" })));
    assert!((at(&agent, 30) - 840.0).abs() < 1.5 && (at(&agent, 5) - 975.0).abs() < 1.5);

    let point = agent.call("track_video", track(json!({ "point": [1200, 500], "turn": true })));
    assert_has(&point, &["does not follow its surface any more", "Found on the images 5"]);
    let line = agent.lines().line(0).clone();
    assert!(line.surface.is_none() && line.track.is_some_and(|track| track.turn && track.path.len() > 5));

    let file = fs::read(agent.file_of_the_lines()).unwrap();
    let mut refused = |more: Value| agent.refusal("track_video", track(more));
    assert_has(
        &refused(json!({ "image": 40, "corners": corners })),
        &["does not show on the image 40: it goes from 5 to 39"],
    );
    assert_has(&refused(json!({ "image": 45, "corners": corners })), &["no image 45"]);
    assert_has(&refused(json!({ "line": 2, "corners": corners })), &["no line 2"]);
    assert_has(&refused(json!({})), &["`point` or `corners`"]);
    assert_has(&refused(json!({ "corners": [[1, 2]] })), &["a list of 4 places"]);
    assert_has(&refused(json!({ "corners": [[1, 2], [1, 2], [1, 2], [1, 2]] })), &["top left, top right"]);
    assert_has(&refused(json!({ "point": [5000, 90_000] })), &["`point` must be on the screen"]);
    assert_has(&refused(json!({ "point": [5, 9], "by_hand": true })), &["corners of a surface"]);
    assert_has(&refused(json!({ "corners": corners, "by_hand": true })), &["follows no surface yet"]);
    // Each image of this video is plain.
    let line = json!({ "from": 5, "to": 39, "text": "WORDS" });
    agent.call("write_lines", json!({ "video": "prologue01", "times": "images", "lines": [line] }));
    let plain = json!({ "video": "prologue01", "line": 1, "image": 20, "corners": corners });
    assert_has(&agent.refusal("track_video", plain), &["Nothing can be followed there"]);
    assert!(fs::read(agent.file_of_the_lines()).unwrap() == file);
}

/// An agent that gives up gets no answer, and nothing is written.
#[test]
fn a_search_can_be_given_up() {
    let mut agent = at_the_movies();
    testing::put_squares_in_a_video(&agent.folder);
    let line = json!({ "from": 0, "to": 44, "text": "WORDS" });
    agent.call("write_lines", json!({ "video": "imv005", "times": "images", "lines": [line] }));
    let file = fs::read(agent.file_of_the_lines()).unwrap();
    let progress = Arc::new(Progress::default());
    progress.cancel();
    agent.server.progress = progress;
    let tool = TOOLS.iter().find(|tool| tool.name == "track_video").unwrap();
    let given = json!({ "video": "imv005", "line": 1, "image": 3, "point": [960, 500] });
    let answer = agent.server.call(tool, &given);
    assert_eq!((answer["isError"].as_bool(), answer["content"][0]["text"].as_str()), (Some(true), Some("Cancelled.")));
    assert!(fs::read(agent.file_of_the_lines()).unwrap() == file);
}

/// The game shows the lines even when nothing else is translated.
#[test]
fn installs_the_lines_alone() {
    let mut agent = at_the_movies();
    let line = |review: bool| json!({ "from": 0.5, "to": 1, "text": "Jen", "review": review });
    agent.call("write_lines", json!({ "video": "imv005", "times": "seconds", "lines": [line(true)] }));
    assert_has(&agent.refusal("install", json!({})), &["Nothing is translated yet."]);
    agent.call("write_lines", json!({ "video": "imv005", "times": "seconds", "lines": [line(false)] }));
    let said = agent.call("install", json!({}));
    assert_has(&said, &["Esperanto is installed", "Lines that the videos show: 1.", "Nothing is wrong."]);
    assert_has(&agent.call("status", json!({})), &["Its lines are burned into the videos."]);
    agent.call("install", json!({ "videos": "shown" }));
    assert_has(&agent.call("status", json!({})), &["The game shows its lines over the videos."]);
}
