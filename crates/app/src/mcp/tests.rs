//! An agent that translates the small game.

mod videos;

use std::fs;

use serde_json::{Value, json};
use sgp_engine::testing::{self, Folder};
use sgp_engine::{Game, Image, State, state};

use super::*;

struct Agent {
    folder: Folder,
    game: Game,
    server: Server,
    calls: Calls,
}

impl Agent {
    fn new() -> Self {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        Self::with(folder, game)
    }

    fn with(folder: Folder, game: Game) -> Self {
        let mut config = Config::default();
        config.game = Some(game.root().to_owned());
        config.drafts = folder.path.join("drafts");
        Self { folder, game, server: Server::new(config, None), calls: Calls::default() }
    }

    /// An agent whose translation is new.
    fn at_work() -> Self {
        let mut agent = Self::new();
        let folder = agent.path("eo");
        agent.call("create_translation", json!({ "folder": folder, "name": "Esperanto", "language": "eo" }));
        agent
    }

    fn path(&self, name: &str) -> String {
        // With the separators of the system.
        self.folder.path.join(name).components().collect::<PathBuf>().display().to_string()
    }

    fn ask(&mut self, method: &str, params: &Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        self.server.answer(&request, &self.calls).expect("a request has an answer")
    }

    /// What a tool answers: its texts and its pictures.
    fn answer(&mut self, tool: &str, arguments: &Value, is_error: bool) -> (String, Vec<Vec<u8>>) {
        let answer = self.ask("tools/call", &json!({ "name": tool, "arguments": arguments }));
        let result = &answer["result"];
        assert_eq!(result["isError"], is_error, "{answer}");
        let (mut texts, mut pictures) = (String::new(), Vec::new());
        for content in result["content"].as_array().unwrap() {
            match content["type"].as_str().unwrap() {
                "text" => texts += content["text"].as_str().unwrap(),
                _ => pictures.push(BASE64_STANDARD.decode(content["data"].as_str().unwrap()).unwrap()),
            }
        }
        (texts, pictures)
    }

    #[expect(clippy::needless_pass_by_value, reason = "shorter to write")]
    fn call(&mut self, tool: &str, arguments: Value) -> String {
        self.answer(tool, &arguments, false).0
    }

    /// Why a tool refuses to work.
    #[expect(clippy::needless_pass_by_value, reason = "shorter to write")]
    fn refusal(&mut self, tool: &str, arguments: Value) -> String {
        self.answer(tool, &arguments, true).0
    }
}

#[track_caller]
fn assert_has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "“{part}” is not in:\n{text}");
    }
}

/// Width and height of a JPEG file.
fn size(file: &[u8]) -> (u32, u32) {
    let picture = image::load_from_memory_with_format(file, image::ImageFormat::Jpeg).unwrap();
    (picture.width(), picture.height())
}

#[test]
fn presents_itself_and_its_tools() {
    let mut agent = Agent::new();
    let hello = agent.ask("initialize", &json!({ "protocolVersion": "2025-06-18", "capabilities": {} }));
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(hello["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(INSTRUCTIONS.len() <= 2048, "{} bytes", INSTRUCTIONS.len());
    let unknown = agent.ask("initialize", &json!({ "protocolVersion": "1.0" }));
    assert_eq!(unknown["result"]["protocolVersion"], VERSIONS[0]);

    let list = agent.ask("tools/list", &Value::Null);
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    for name in &names {
        assert_eq!(names.iter().filter(|other| *other == name).count(), 1, "{name}");
    }
    // Each word between ` in what an agent reads first is a tool.
    for name in INSTRUCTIONS.split('`').skip(1).step_by(2) {
        assert!(names.contains(&name), "{name}");
    }
    let write = tools.iter().find(|tool| tool["name"] == "write_texts").unwrap();
    assert_eq!(write["inputSchema"]["required"], json!(["file", "texts"]));
    assert_eq!(write["annotations"]["readOnlyHint"], false);
}

#[test]
fn follows_the_protocol() {
    let mut agent = Agent::new();
    assert_eq!(agent.ask("ping", &Value::Null)["result"], json!({}));
    assert_eq!(agent.ask("resources/list", &Value::Null)["error"]["code"], -32601);
    assert_eq!(agent.ask("tools/call", &json!({ "name": "dance" }))["error"]["code"], -32602);
    let Agent { server, calls, .. } = &mut agent;
    let mut answer = |message: Value| server.answer(&message, calls);
    assert_eq!(answer(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })), None);
    assert_eq!(answer(json!({ "jsonrpc": "2.0", "id": 4, "result": {} })), None);
    let ping = |id| json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
    let answers = answer(json!([ping("a"), { "method": "notifications/initialized" }, ping("b")])).unwrap();
    assert_eq!((answers[0]["id"].as_str(), answers[1]["id"].as_str()), (Some("a"), Some("b")));
    // The agent gave up the first request before its turn.
    calls.give_up(&json!("a"));
    assert_eq!(server.answer(&ping("a"), calls), None);
    assert!(server.answer(&ping("a"), calls).is_some());
}

#[test]
fn says_what_is_wrong_with_a_call() {
    let mut agent = Agent::new();
    assert_has(&agent.refusal("read_texts", json!({ "file": "names" })), &["No translation is open"]);
    assert_has(&agent.refusal("read_texts", json!({})), &["needs `file`"]);
    let unknown = agent.refusal("read_texts", json!({ "file": "names", "line": 3 }));
    assert_has(&unknown, &["no argument `line`", "It takes file, from, count, state."]);
    assert_has(&agent.refusal("status", json!({ "a": 1 })), &["It takes none."]);
    let state = agent.refusal("list_files", json!({ "state": "done" }));
    assert_has(&state, &["to_translate, or to_review, or problem"]);
    assert_has(&agent.refusal("read_texts", json!({ "file": "names", "from": 0 })), &["`from` must be a number"]);
    assert_has(&agent.refusal("search", json!({})), &["`words`, `speaker`, or both"]);
    let path = agent.path("STEINS;GATE");
    assert_has(&agent.refusal("open_translation", json!({ "path": path })), &["no translation in this folder"]);
}

#[test]
fn translates_the_texts() {
    let mut agent = Agent::new();
    assert_has(&agent.call("status", json!({})), &["original version", "No translation is open"]);
    let folder = agent.path("eo");
    let details = json!({ "folder": folder, "name": "Esperanto", "language": "eo", "authors": "Mayuri, Daru" });
    let status = agent.call("create_translation", details);
    assert_has(
        &status,
        &["Esperanto (eo, from English), version 0.1, by Mayuri, Daru", "0% of the game", "names, from 1", "no notes"],
    );

    let scene = agent.call("read_texts", json!({ "file": "SG00_01" }));
    assert_eq!(
        scene,
        "story/00-prologue/SG00_01: 0 of 3 translated\n1 Rintaro: “Who is it?”\n2: I open the door.\n3 Mayuri: “Me.”\n"
    );
    let first = agent.call("read_texts", json!({ "file": "SG00_01", "from": "2", "count": 1 }));
    assert_has(&first, &["2: I open the door.\nGo on from 3."]);

    // Nothing is written when a number is wrong.
    let wrong = agent.refusal("write_texts", json!({ "file": "SG00_01", "texts": { "1": "Kiu?", "9": "Mi." } }));
    assert_has(&wrong, &["has no text 9", "from 1 to 3"]);
    let texts = json!({ "1": "“Kiu {tip}estas?”", "2": "Mi malfermas\\nla pordon." });
    let written = agent.call("write_texts", json!({ "file": "SG00_01", "texts": texts }));
    assert_has(
        &written,
        &["2 texts changed", "1 with a problem", "1 Rintaro", "! {/tip} is missing after {tip}.", "here is 3."],
    );
    assert_has(&agent.call("read_texts", json!({ "file": "SG00_01", "state": "problem" })), &["1 Rintaro"]);
    assert_has(&agent.call("list_files", json!({ "state": "problem" })), &["SG00_01: 2 of 3 translated, 1 with a"]);
    // Another way to write the same thing.
    let texts = json!([{ "line": 1, "text": "“Kiu estas?”" }, { "line": "3", "text": "“Mi.”" }]);
    let written = agent.call("write_texts", json!({ "file": "SG00_01", "texts": texts, "to_review": true }));
    assert_has(&written, &["1 of 3 translated, 2 to review", "no text left"]);
    let approved = agent.call("review_texts", json!({ "file": "SG00_01", "texts": "1-2", "to_review": false }));
    assert_has(&approved, &["1 text changed", "2 of 3 translated, 1 to review"]);
    let file = fs::read_to_string(agent.folder.path.join("eo/text/story/00-prologue/SG00_01.po")).unwrap();
    assert_has(&file, &["msgstr \"“Kiu estas?”\"", "\"Mi malfermas\\n\"\n\"la pordon.\"", "#, fuzzy\nmsgctxt \"2\""]);

    let found = agent.call("search", json!({ "words": "MALFERMAS" }));
    assert_eq!(found, "1 text found.\nstory/00-prologue/SG00_01\n2: I open the door.\n  = Mi malfermas\\nla pordon.\n");
    let found = agent.call("search", json!({ "speaker": "mayuri", "words": "me" }));
    assert_has(&found, &["1 text found.", "3 Mayuri: “Me.”\n  ~ “Mi.”"]);
    assert_has(&agent.call("search", json!({ "speaker": "Mayuri", "from": 7 })), &["1 text found."]);

    agent.call("write_notes", json!({ "notes": "Tutturu stays as it is." }));
    agent.call("write_notes", json!({ "notes": "Okabe says “mi” a lot.", "add": true }));
    let status = agent.call("status", json!({}));
    assert_has(&status, &["Tutturu stays as it is.\n\nOkabe says", "the state to_review says where these 1 are"]);
}

#[test]
fn looks_at_the_scenes_and_at_the_pictures() {
    let mut agent = Agent::at_work();
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "1": "“Kiu estas?”" } }));
    let (texts, scenes) = agent.answer("show_texts", &json!({ "file": "SG00_01", "line": 1, "count": 9 }), false);
    assert_has(&texts, &["1 Rintaro", "= “Kiu estas?”", "3 Mayuri"]);
    assert_eq!(scenes.iter().map(|scene| size(scene)).collect::<Vec<_>>(), [(1024, 576); 3]);
    let original = agent.answer("show_texts", &json!({ "file": "SG00_01", "line": 1, "original": true }), false).1;
    assert_ne!(original[0], scenes[0]);

    let list = agent.call("list_pictures", json!({}));
    assert_has(&list, &["2 pictures.\nsystem/DATA01: ", "system/SIGN: 320 × 160, words in the file pictures: 33-34\n"]);
    let all = agent.call("list_pictures", json!({ "archive": "system" }));
    assert_has(&all, &["system/FONT: 3072 × 2208", "system/TITLE: 4 × 2"]);
    let official = agent.answer("show_picture", &json!({ "name": "system/sign" }), false).1.remove(0);
    agent.call("write_texts", json!({ "file": "pictures", "texts": { "33": "MALFERMITA" } }));
    let translated = agent.answer("show_picture", &json!({ "name": "system/SIGN" }), false).1.remove(0);
    assert_eq!(size(&translated), (320, 160));
    assert_ne!(official, translated);
    assert_has(&agent.refusal("show_picture", json!({ "name": "system/NOTHING" })), &["no picture named"]);

    let saved = agent.call("save_picture", json!({ "name": "system/TITLE" }));
    assert_has(&saved, &["TITLE.png", "4 × 2"]);
    let own = agent.path("own.png");
    fs::write(&own, Image { width: 4, height: 2, pixels: vec![200; 32] }.to_png()).unwrap();
    let wrong = agent.refusal("replace_picture", json!({ "name": "system/SIGN", "png": own }));
    assert_has(&wrong, &["4 × 2", "320 × 160"]);
    let replaced = agent.call("replace_picture", json!({ "name": "system/TITLE", "png": own }));
    assert_has(&replaced, &["system/TITLE: 4 × 2, replaced by"]);
    assert_has(&agent.call("list_pictures", json!({})), &["3 pictures.", "system/TITLE"]);
    // An editor leaves half of the file.
    let whole = fs::read(agent.path("eo/images/system/TITLE.png")).unwrap();
    fs::write(agent.path("eo/images/system/TITLE.png"), &whole[..whole.len() / 2]).unwrap();
    assert_has(&agent.call("check", json!({})), &["images/system/TITLE.png: This PNG can’t be read"]);
    agent.refusal("show_picture", json!({ "name": "system/TITLE" }));
    assert_has(&agent.call("show_picture", json!({ "name": "system/TITLE" })), &["This PNG can’t be read"]);
    assert_has(&agent.call("restore_picture", json!({ "name": "system/TITLE" })), &["was deleted"]);
    assert_has(&agent.call("restore_picture", json!({ "name": "system/TITLE" })), &["does not replace"]);
}

/// The texts of the menus come with their screen, and with its name.
#[test]
fn looks_at_the_menus() {
    let folder = Folder::temporary();
    let game = testing::game_with_a_phone(&folder);
    let mut agent = Agent::with(folder, game);
    let place = agent.path("eo");
    agent.call("create_translation", json!({ "folder": place, "name": "Esperanto", "language": "eo" }));
    assert_has(&agent.call("status", json!({})), &["dialogue 0%, menus 0%, phone 0%, glossary 0%, forums 0%"]);

    // Two mails: those of the first one are on the same picture.
    let arguments = json!({ "file": "phone/mails", "line": 1, "count": 6 });
    let (texts, screens) = agent.answer("show_texts", &arguments, false);
    assert_has(&texts, &["Daru", "Where are you?", "Mayuri", "Tutturu!"]);
    assert!(screens.len() < 6, "{} pictures", screens.len());
    assert!(screens.iter().all(|screen| size(screen) == (1024, 576)));

    let (_, terms) = agent.answer("show_texts", &json!({ "file": "tips", "line": 2 }), false);
    let (_, definitions) = agent.answer("show_texts", &json!({ "file": "tips", "line": 3 }), false);
    assert_ne!(terms, definitions, "the frame is around another text");

    let interface = agent.call("read_texts", json!({ "file": "interface" }));
    assert_has(&interface, &[" [Phone menu]: Open Mailbox\n"]);

    let launcher = agent.call("read_texts", json!({ "file": "launcher", "count": 300 }));
    assert_has(&launcher, &["[First page; play; First page]: Play\n", "[Screen settings; ", "[Controller settings; "]);
    let (_, english) = agent.answer("show_texts", &json!({ "file": "launcher", "line": 1 }), false);
    agent.call("write_texts", json!({ "file": "launcher", "texts": { "1": "Komenci" } }));
    let (_, esperanto) = agent.answer("show_texts", &json!({ "file": "launcher", "line": 1 }), false);
    assert_ne!(english, esperanto);
}

#[test]
fn shares_and_installs_the_translation() {
    let mut agent = Agent::at_work();
    assert_has(&agent.refusal("install", json!({})), &["Nothing is translated yet."]);
    let texts = json!({ "file": "SG00_01", "texts": { "1": "“Kiu?”" }, "to_review": true });
    agent.call("write_texts", texts);
    assert_has(&agent.refusal("install", json!({})), &["All that is translated is still to review."]);
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "1": "“Kiu {estas?”", "2": "Mi eniras." } }));
    // One is accepted and broken, the other is to review.
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "2": "Mi eniras." }, "to_review": true }));
    assert_has(&agent.refusal("install", json!({})), &["What is accepted has a problem"]);
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "2": "Mi eniras." } }));
    fs::write(agent.path("eo/text/other.po"), "").unwrap();
    let report = agent.call("check", json!({}));
    assert_has(
        &report,
        &["of the game (dialogue", "in the game (2):", "SG00_01 1: A { is never closed", "text/other.po: "],
    );
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "1": "“Kiu estas?”" } }));
    fs::remove_file(agent.path("eo/text/other.po")).unwrap();
    assert_has(&agent.call("check", json!({})), &["Nothing is wrong."]);

    assert_has(&agent.refusal("edit_details", json!({ "language": "espéranto" })), &["language code"]);
    assert_has(&agent.call("edit_details", json!({ "version": 0.2 })), &["name = \"Esperanto\"", "version = \"0.2\""]);
    let place = agent.path("");
    for _ in 0..2 {
        assert_has(&agent.call("export_translation", json!({ "path": place })), &["steins-gate-eo-0.2.sgpatch"]);
    }
    fs::write(agent.path("mine.sgpatch"), "not a translation").unwrap();
    let mine = agent.path("mine.sgpatch");
    assert_has(&agent.refusal("export_translation", json!({ "path": mine })), &["is not this translation"]);
    let zip = agent.path("eo.zip");
    assert_has(&agent.refusal("export_translation", json!({ "path": zip })), &["must end with .sgpatch"]);

    assert_has(&agent.call("install", json!({})), &["Esperanto is installed", "Nothing is wrong."]);
    assert!(matches!(state(&agent.game).unwrap(), State::Translated(_)));
    assert_has(&agent.call("status", json!({})), &["Installed: Esperanto, version 0.2"]);
    assert_has(&agent.call("restore_game", json!({})), &["original version"]);
    assert_eq!(state(&agent.game).unwrap(), State::Original);
}

/// The translation of a file is written in a draft. The file only changes when it is exported again.
#[test]
fn goes_on_from_a_file() {
    let mut agent = Agent::new();
    let created = agent.call("create_translation", json!({ "name": "Esperanto", "language": "eo" }));
    assert_has(&created, &["Esperanto (eo, from English)", &agent.path("drafts/steins-gate-eo")]);
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "1": "“Kiu estas?”" } }));
    let file = agent.path("shared.sgpatch");
    agent.call("export_translation", json!({ "path": file }));
    let shared = fs::read(&file).unwrap();
    // The draft has this version already.
    assert_has(&agent.call("open_translation", json!({ "path": file })), &["Folder: ", "steins-gate-eo\n"]);
    agent.call("edit_details", json!({ "version": "0.2" }));
    let opened = agent.call("open_translation", json!({ "path": file }));
    assert_has(&opened, &["version 0.1", &agent.path("drafts/steins-gate-eo-2")]);
    agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "2": "Mi eniras." } }));
    assert_has(&agent.call("read_texts", json!({ "file": "SG00_01" })), &["= “Kiu estas?”", "= Mi eniras."]);
    assert_eq!(fs::read(&file).unwrap(), shared);
}

/// Someone sends a file with other texts and the same version. The draft does not have them.
#[test]
fn a_draft_does_not_take_the_place_of_another_file() {
    let mut agent = Agent::new();
    let files = ["mine", "theirs"].map(|name| agent.path(&format!("{name}.sgpatch")));
    let drafts = ["steins-gate-eo", "steins-gate-eo-2"].map(|name| agent.path(&format!("drafts/{name}")));
    let theirs = agent.path("theirs");
    for (file, folder, text) in [(&files[0], &drafts[0], "“Kiu estas?”"), (&files[1], &theirs, "“Kiu?”")] {
        let translation = json!({ "folder": folder, "name": "Esperanto", "language": "eo" });
        agent.call("create_translation", translation);
        agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "1": text } }));
        agent.call("export_translation", json!({ "path": file }));
    }
    fs::remove_dir_all(&theirs).unwrap();
    // A download that stopped halfway: nobody repairs it in a text editor.
    let whole = fs::read(&files[0]).unwrap();
    fs::write(agent.path("half.sgpatch"), &whole[..whole.len() / 2]).unwrap();
    let half = agent.refusal("open_translation", json!({ "path": agent.path("half.sgpatch") }));
    assert!(half.contains("Download it again") && !half.contains("text editor"), "{half}");
    for _ in 0..2 {
        for (file, draft) in files.iter().zip(&drafts) {
            let opened = agent.call("open_translation", json!({ "path": file }));
            assert_has(&opened, &["version 0.1", &format!("Folder: {draft}\n")]);
        }
    }
    assert_has(&agent.call("read_texts", json!({ "file": "SG00_01" })), &["= “Kiu?”"]);
}

#[test]
fn sees_what_the_others_write() {
    let mut agent = Agent::at_work();
    let path = agent.folder.path.join("eo/text/story/00-prologue/SG00_01.po");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("msgid \"“Me.”\"\nmsgstr \"\"", "msgid \"“Me.”\"\nmsgstr \"“Mi!”\"")).unwrap();
    assert_has(&agent.call("read_texts", json!({ "file": "SG00_01" })), &["3 Mayuri: “Me.”\n  = “Mi!”"]);
    // A file that cannot be read is left as it is.
    fs::write(&path, "msgid “Me.”").unwrap();
    let texts = json!({ "file": "SG00_01", "texts": { "1": "“Kiu?”" } });
    assert_has(&agent.refusal("write_texts", texts), &["SG00_01.po, line 1", "Repair it first."]);
    assert_has(&agent.call("list_files", json!({})), &["! text/story/00-prologue/SG00_01.po, line 1"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), "msgid “Me.”");
}

#[test]
fn tells_an_agent_what_to_do_next() {
    let mut agent = Agent::at_work();
    let answer = agent.call("write_texts", json!({ "file": "SG00_01", "texts": { "1": "“Kiu {link}estas{/link}?”" } }));
    assert_has(&answer, &["The original has no {link}…{/link}: remove them."]);
    assert_has(&format!("{:?}", Refusal::from(Error::GameRunning)), &["Ask the user to save and close it"]);
    let path = agent.game.root().join("USRDIR/script.mpk");
    let held = Error::Io { path, source: std::io::ErrorKind::PermissionDenied.into() };
    assert_has(&format!("{:?}", Refusal::from(held)), &["script.mpk", "Ask the user"]);
}
