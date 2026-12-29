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
    assert_eq!(list.lines().filter(|row| !row.starts_with(' ')).count(), 37);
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
