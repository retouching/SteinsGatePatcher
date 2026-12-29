//! What Discord gets from the studio. The one of these tests is a socket in a temporary folder: whoever runs them has
//! nothing new on their profile.

use std::io::{ErrorKind, Read, Result, Write};
use std::os::unix::net::{UnixListener, UnixStream};

use serde_json::{Value, json};

use super::*;
use crate::discord::{APPLICATION, Presence};

/// What a message is: the first number of each.
const HELLO: u32 = 0;
const COMMAND: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// The end of a conversation where Discord is.
struct Line(UnixStream);

impl Line {
    /// Waits for the program to come and to say who it is.
    fn wait(discord: &UnixListener) -> Self {
        discord.set_nonblocking(true).unwrap();
        let come = (0..1000).find_map(|_| discord.accept().ok().or_else(|| rest(10)));
        let (stream, _) = come.expect("nobody speaks to Discord");
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut line = Self(stream);
        assert_eq!(line.hear().unwrap(), (HELLO, json!({ "v": 1, "client_id": APPLICATION })));
        line
    }

    fn hear(&mut self) -> Result<(u32, Value)> {
        let mut head = [0; 8];
        self.0.read_exact(&mut head)?;
        let [kind, length] = [0, 4].map(|at| u32::from_le_bytes(head[at..at + 4].try_into().unwrap()));
        let mut words = vec![0; length as usize];
        self.0.read_exact(&mut words)?;
        Ok((kind, serde_json::from_slice(&words)?))
    }

    fn say(&mut self, kind: u32, words: &Value) {
        let words = words.to_string();
        let head = [kind.to_le_bytes(), (words.len() as u32).to_le_bytes()].concat();
        // The program may have left.
        let _ = self.0.write_all(&[&head, words.as_bytes()].concat());
    }

    /// The next activity whose title has these words. The same one can be said several times.
    #[track_caller]
    fn hear_of(&mut self, place: &str) -> Value {
        for _ in 0..50 {
            let (kind, command) = self.hear().unwrap();
            assert_eq!((kind, &command["cmd"]), (COMMAND, &json!("SET_ACTIVITY")));
            assert!(command["nonce"].is_string() && command["args"]["pid"] == std::process::id());
            self.say(COMMAND, &json!({ "cmd": "SET_ACTIVITY", "nonce": command["nonce"] }));
            let activity = &command["args"]["activity"];
            if activity["details"].as_str().unwrap().contains(place) {
                return activity.clone();
            }
        }
        panic!("Discord never hears of {place}");
    }

    /// Whether the program goes away. Discord then forgets what it said.
    fn is_left(&mut self) -> bool {
        for _ in 0..10 {
            match self.hear() {
                Ok(_) => self.say(COMMAND, &json!({})),
                Err(error) => return error.kind() == ErrorKind::UnexpectedEof,
            }
        }
        false
    }
}

fn rest<T>(time: u64) -> Option<T> {
    std::thread::sleep(Duration::from_millis(time));
    None
}

/// The studio, and a Discord that is open in the second place where the program looks.
fn open_with_discord(bench: &Bench) -> (Harness<'static, App>, UnixListener) {
    let mut window = open_the_studio(bench, SCENE, USUAL);
    let places = ["nowhere", "discord"].map(|name| bench.folder.path.join(name));
    let discord = UnixListener::bind(&places[1]).unwrap();
    window.state_mut().presence = Presence::with(places.to_vec());
    window.run_steps(2);
    (window, discord)
}

#[test]
fn discord_follows_the_studio() {
    let bench = Bench::new();
    let (mut window, discord) = open_with_discord(&bench);
    let mut line = Line::wait(&discord);
    // It can ask whether the program is still there before it answers.
    line.say(PING, &json!("still there?"));
    assert_eq!(line.hear().unwrap(), (PONG, json!("still there?")));
    line.say(COMMAND, &json!({ "cmd": "DISPATCH", "evt": "READY" }));
    let first = line.hear_of("Prologue");
    assert_eq!(first["details"], "Prologue [SG00_01] (33%)");
    assert_eq!(first["state"], "Progress: 2%");
    let page = "https://github.com/retouching/SteinsGatePatcher";
    let buttons = json!([
        { "label": "Go to the repo", "url": page },
        { "label": "Download the release", "url": format!("{page}/releases/latest") },
    ]);
    assert_eq!(first["buttons"], buttons);
    // The picture is the one of the repository, as it was in this version.
    let picture = first["assets"]["large_image"].as_str().unwrap();
    let (_, picture) = picture.split_once(concat!("/v", env!("CARGO_PKG_VERSION"), "/")).unwrap();
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(picture).exists(), "{picture}");
    click(&mut window, "Menus");
    let second = line.hear_of("Menus");
    assert_eq!(second["details"], "Menus (0%)");
    // The time goes on from the opening of the studio.
    assert_eq!(first["timestamps"], second["timestamps"]);
    click(&mut window, "Pictures");
    let third = line.hear_of("Pictures");
    assert_eq!(third["details"], "Pictures");
    for activity in [first, second, third] {
        assert_eq!((&activity["state"], &activity["buttons"]), (&json!("Progress: 2%"), &buttons));
        assert!(!activity.to_string().contains("Who is it"), "a text of the game is out: {activity}");
    }
    click(&mut window, "Back to the translations");
    assert!(line.is_left());
    window.run_steps(8);
    assert!(discord.accept().is_err(), "the page of the translations is not the studio");
    click(&mut window, "Edit the texts");
    let mut line = Line::wait(&discord);
    line.say(COMMAND, &json!({}));
    line.hear_of("Pictures");
}

/// Only the scenes and the pages of the forums have brackets.
#[test]
fn each_part_has_its_title() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let title = |window: &Harness<'_, App>, language| studio(window).activity(language).place;
    assert_eq!(title(&window, Language::French), "Prologue [SG00_01] (33\u{a0}%)");
    assert_eq!(studio(&window).activity(Language::French).progress, "Progression\u{a0}: <1\u{a0}%");
    for (part, all, menu, one) in [
        ("Menus", "Menus", "In-game menu", "In-game menu"),
        ("Phone", "Phone", "Mails", "Mails"),
        ("Glossary", "Glossary", "Terms", "Terms"),
        ("Forums", "Forums", "Page 1", "Forums [Page 1]"),
        ("Launcher", "Launcher", "First page", "First page"),
    ] {
        click(&mut window, part);
        assert_eq!(title(&window, Language::English), format!("{all} (0%)"));
        open_a_menu(&mut window, part, menu);
        window.run_steps(4);
        assert_eq!(title(&window, Language::English), format!("{one} (0%)"));
    }
}

#[test]
fn discord_can_close_and_open_again() {
    let bench = Bench::new();
    let (_window, discord) = open_with_discord(&bench);
    let mut line = Line::wait(&discord);
    // It does not know this program.
    line.say(CLOSE, &json!({ "code": 4000, "message": "Invalid Client ID" }));
    drop(line);
    let mut line = Line::wait(&discord);
    line.say(COMMAND, &json!({}));
    line.hear_of("Prologue");
    drop(line);
    let mut line = Line::wait(&discord);
    line.say(COMMAND, &json!({}));
    line.hear_of("Prologue");
}

#[test]
fn a_translator_can_hide_from_discord() {
    let bench = Bench::new();
    let (mut window, discord) = open_with_discord(&bench);
    let mut line = Line::wait(&discord);
    line.say(COMMAND, &json!({}));
    line.hear_of("Prologue");
    choose_in_the_menu(&mut window, "Discord…");
    let switch = |window: &mut Harness<'_, App>| {
        window.get_by_role_and_label(Role::Switch, "Show the studio on my profile").click();
        window.run_steps(3);
    };
    window.get_by_label("What the others see");
    switch(&mut window);
    assert!(window.state().config.hides_from_discord && window.query_by_label("What the others see").is_none());
    assert!(line.is_left());
    window.run_steps(8);
    assert!(discord.accept().is_err());
    switch(&mut window);
    Line::wait(&discord);
}
