//! The studio for agents. `SteinsGatePatcher mcp` is a server of the Model Context Protocol: an agent
//! starts it, writes a request on each line of its input, and reads the answers on its output.

mod pictures;
#[cfg(test)]
mod tests;
mod texts;
mod tools;
mod translation;
mod videos;

use std::io::{BufRead, ErrorKind, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use serde_json::{Value, json};
use sgp_engine::{Error, Game, Image, Info, Location, Place, Progress, Project, Screen, find_translations};

use self::tools::{Arguments, TOOLS, Tool};
use crate::app::is_same_version;
use crate::config::{Config, Turns};
use crate::language::Language;
use crate::launcher;
use crate::task;

/// Versions of the protocol, the latest first. A server that only has tools is the same in all of them.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// What an agent reads before anything else. Some of them cut it after 2,048 bytes.
const INSTRUCTIONS: &str = "\
SteinsGatePatcher translates the visual novel STEINS;GATE (on Steam, in English, Japanese or Chinese). These tools \
work on the draft of one translation, that the window of the program shows at the same time. \
`export_translation` makes the .sgpatch file that players open.

Start with `status`. It says what is translated, what comes next, and gives the notes of the \
translators. Read `guide` once before you write: it explains the tags, the room that the texts have on \
the screen, and the letters.

Then take one file at a time: the names of the characters first, in the file called names, then the story \
in the order of `list_files`.
1. `read_texts` gives the texts with who speaks.
2. `write_texts` saves their translations, and says what does not fit or has a broken tag. Fix it \
before you go on.
3. `show_texts` draws some of them as the game does. Look at the scene to know where the characters \
are, and at the line breaks.

Names, nicknames, catchphrases and technical words must be translated the same way in the whole game. \
`search` finds how they were translated. Add what you decide after the notes that exist, with `write_notes`: the next \
agent starts from there.

`list_videos` gives the videos, where a translation can add subtitles or cover words. Never choose yourself which ones \
get some: many need nothing. Ask the user, then read the `guide` about videos.

`install` and `restore_game` change the game of the user: only call them when the user asks. No tool \
starts the game or touches its saves. The texts and the pictures belong to the game: do not publish them \
apart from the translation.";

const ENGLISH: Language = Language::English;

/// What a tool gives back, or why it did not do its work.
type Answer = Result<Vec<Content>, Refusal>;

#[derive(Debug, PartialEq)]
enum Content {
    Text(String),
    Picture(Image),
}

fn said(text: impl Into<String>) -> Answer {
    Ok(vec![Content::Text(text.into())])
}

/// Why a tool did not do its work, for the agent.
#[derive(Debug, PartialEq)]
struct Refusal(String);

impl From<Error> for Refusal {
    fn from(error: Error) -> Self {
        match error {
            // An agent that has a terminal would stop the game, and what was not saved in it.
            Error::GameRunning => {
                "The game or its launcher is open. Ask the user to save and close it, then try again.".into()
            }
            Error::Io { path, source } if source.kind() == ErrorKind::PermissionDenied => Self(format!(
                "This file cannot be changed: {}. Ask the user to close the programs that use it, then try again.",
                path.display()
            )),
            error => Self(ENGLISH.error_in_the_studio(&error)),
        }
    }
}

impl From<String> for Refusal {
    fn from(reason: String) -> Self {
        Self(reason)
    }
}

impl From<&str> for Refusal {
    fn from(reason: &str) -> Self {
        Self(reason.into())
    }
}

/// Answers an agent until it leaves. `folder` is the translation to work on.
pub fn serve(folder: Option<PathBuf>) {
    let calls = Arc::new(Calls::default());
    let (sender, messages) = channel();
    let listener = calls.clone();
    // An agent can give up a request while it is being answered.
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().split(b'\n').map_while(Result::ok) {
            let message = serde_json::from_slice::<Value>(&line);
            if let Ok(message) = &message
                && message["method"] == "notifications/cancelled"
            {
                listener.give_up(&message["params"]["requestId"]);
            }
            let is_blank = line.iter().all(u8::is_ascii_whitespace);
            if !is_blank && sender.send(message).is_err() {
                return;
            }
        }
    });
    let mut server = Server::new(Config::load(), folder);
    for message in messages {
        let answer = match message {
            Ok(message) => server.answer(&message, &calls),
            Err(error) => Some(failure(&Value::Null, -32700, &format!("This line is not JSON: {error}"))),
        };
        let mut output = std::io::stdout().lock();
        if let Some(answer) = answer
            && writeln!(output, "{answer}").and_then(|()| output.flush()).is_err()
        {
            return;
        }
    }
}

/// What the agent still waits for.
#[derive(Default)]
struct Calls(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    current: Option<(Value, Arc<Progress>)>,
    /// Requests that the agent gave up before their turn.
    given_up: Vec<Value>,
}

impl Calls {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn give_up(&self, id: &Value) {
        let mut waiting = self.lock();
        match &waiting.current {
            Some((current, progress)) if current == id => progress.cancel(),
            _ => waiting.given_up.push(id.clone()),
        }
    }

    /// The progress of a request, unless the agent does not want it any more.
    fn start(&self, id: &Value) -> Option<Arc<Progress>> {
        let mut waiting = self.lock();
        if let Some(at) = waiting.given_up.iter().position(|given_up| given_up == id) {
            waiting.given_up.swap_remove(at);
            return None;
        }
        let progress = Arc::new(Progress::default());
        waiting.current = Some((id.clone(), progress.clone()));
        Some(progress)
    }
}

struct Server {
    config: Config,
    /// The translation to work on, opened when a tool needs it.
    folder: Option<PathBuf>,
    open: Option<Open>,
    /// The work of the current call.
    progress: Arc<Progress>,
}

/// The translation that the tools work on.
struct Open {
    project: Project,
    screen: Screen,
    turns: Turns,
    videos: videos::Known,
}

impl Server {
    fn new(config: Config, folder: Option<PathBuf>) -> Self {
        Self { config, folder, open: None, progress: Arc::default() }
    }

    /// Answers a message, unless it does not need an answer.
    fn answer(&mut self, message: &Value, calls: &Calls) -> Option<Value> {
        if let Value::Array(messages) = message {
            let answers: Vec<_> = messages.iter().filter_map(|message| self.answer(message, calls)).collect();
            return (!answers.is_empty()).then_some(Value::Array(answers));
        }
        let (method, id) = (message["method"].as_str()?, message.get("id")?);
        self.progress = calls.start(id)?;
        let given = &message["params"];
        let result = match method {
            "initialize" => introduction(given["protocolVersion"].as_str()),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": TOOLS.iter().map(Tool::describe).collect::<Vec<_>>() }),
            "tools/call" => {
                let name = given["name"].as_str().unwrap_or_default();
                match TOOLS.iter().find(|tool| tool.name == name) {
                    Some(tool) => self.call(tool, &given["arguments"]),
                    None => return Some(failure(id, -32602, &format!("Unknown tool: {name}"))),
                }
            }
            _ => return Some(failure(id, -32601, &format!("Unknown method: {method}"))),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn call(&mut self, tool: &Tool, given: &Value) -> Value {
        // The window may have changed the settings.
        self.config.renew();
        let work = AssertUnwindSafe(|| (tool.run)(self, &Arguments::read(tool, given)?));
        let answer = catch_unwind(work).unwrap_or_else(|_| {
            // Whatever is open may be in a bad state. The files are not.
            self.open = None;
            Err("SteinsGatePatcher ran into a bug and stopped this call.".into())
        });
        let is_error = answer.is_err();
        // The answer said that these texts are not written: they must not go to the disk later.
        self.open.take_if(|open| open.project.is_changed());
        let contents = answer.unwrap_or_else(|Refusal(reason)| vec![Content::Text(reason)]);
        let contents = contents.into_iter().map(|content| match content {
            Content::Text(text) => json!({ "type": "text", "text": text }),
            Content::Picture(picture) => {
                json!({ "type": "image", "data": BASE64_STANDARD.encode(jpeg(&picture)), "mimeType": "image/jpeg" })
            }
        });
        json!({ "content": contents.collect::<Vec<_>>(), "isError": is_error })
    }

    fn game(&self) -> Result<Game, Refusal> {
        let game = self.config.find_game();
        game.ok_or_else(|| {
            "STEINS;GATE is not in the Steam libraries of this computer. Ask the user where it is, then use set_game."
                .into()
        })
    }

    /// The translation as it is now: the window and the other programs may have changed it.
    fn open(&mut self) -> Result<&mut Open, Refusal> {
        if self.open.is_none() {
            let folder = self.folder.clone();
            self.load(&folder.ok_or("No translation is open. `status` lists those of this computer.")?)?;
        }
        let open = self.open.as_mut().expect("the translation was just opened");
        open.project.refresh().1?;
        Ok(open)
    }

    /// Opens the translation of a folder, or the only one below it. That of a file gets a draft.
    fn load(&mut self, path: &Path) -> Result<(), Refusal> {
        let mut found = find_translations(path)?;
        if found.len() > 1 {
            let list: String = found.iter().map(|(location, _)| format!("\n- {}", location.path.display())).collect();
            return Err(format!("There are several translations there. Open one of them:{list}").into());
        }
        let (location, info) = found.remove(0);
        let info = info?;
        let path = if location.is_folder() { location.path } else { self.draft_of(&location, &info)? };
        let (game, turns) = (self.game()?, self.config.turns());
        let project = {
            let _turn = turns.game(&self.progress)?;
            launcher::open(&game, &path, &self.progress)?
        };
        self.open = Some(Open { project, screen: Screen::new(&game), turns, videos: videos::Known::new() });
        // The user finds it in the window.
        self.config.add(&path);
        self.folder = Some(path);
        Ok(())
    }

    /// The draft that already has what a file has, or a new one.
    fn draft_of(&mut self, file: &Location, info: &Info) -> Result<PathBuf, Refusal> {
        let content = self.content_of(file)?;
        let listed = task::translations(&self.config).into_iter();
        let listed = listed.filter_map(|(location, theirs)| Some((location, theirs.ok()?)));
        // The user may have taken it out of the list.
        let mut drafts = listed.filter(|(location, _)| location.is_folder()).chain(task::drafts(&self.config));
        let has_it = |(draft, theirs): &(Location, Info)| {
            is_same_version(info, theirs) && !self.config.has_other_files(&draft.path, Some(&content))
        };
        if let Some((location, _)) = drafts.find(has_it) {
            return Ok(location.path);
        }
        let folder = self.config.new_draft(info);
        sgp_engine::unpack(file, &folder)?;
        self.config.forget_files(&folder);
        self.config.add_file(&folder, &content);
        Ok(folder)
    }

    /// What tells a translation from another state of it.
    fn content_of(&mut self, translation: &Location) -> Result<String, Refusal> {
        let game = self.game()?;
        let _turn = self.config.turns().game(&self.progress)?;
        Ok(sgp_engine::check(&game, translation, &self.progress)?.content)
    }
}

impl Open {
    /// The number of a file of texts.
    fn file(&self, name: &str) -> Result<usize, Refusal> {
        let file = self.project.file(name);
        file.ok_or_else(|| format!("No file of texts is named {name}. `list_files` has their names.").into())
    }

    /// The place of a text, from its number in its file.
    fn place(&self, file: usize, number: usize) -> Result<Place, Refusal> {
        let document = &self.project.documents()[file];
        let count = document.lines.len();
        if (1..=count).contains(&number) {
            Ok(Place { file, line: number - 1 })
        } else {
            Err(format!("{} has no text {number}: its texts go from 1 to {count}.", document.name).into())
        }
    }

    fn save(&mut self) -> Result<(), Refusal> {
        let _turn = self.turns.texts();
        Ok(self.project.save()?)
    }
}

/// A picture for the eyes of an agent. A conversation cannot hold many megabytes, and a scene in PNG weighs one.
fn jpeg(picture: &Image) -> Vec<u8> {
    let colors: Vec<u8> = picture.pixels.as_chunks::<4>().0.iter().flat_map(|pixel| &pixel[..3]).copied().collect();
    let mut file = Vec::new();
    let (width, height) = (picture.width as u32, picture.height as u32);
    let written = JpegEncoder::new_with_quality(&mut file, 85).encode(&colors, width, height, ExtendedColorType::Rgb8);
    written.expect("the pictures of the game are small enough for a JPEG");
    file
}

/// The answer to the first request.
fn introduction(wanted: Option<&str>) -> Value {
    let version = VERSIONS.into_iter().find(|&version| Some(version) == wanted).unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "steins-gate-patcher",
            "title": "SteinsGatePatcher",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": INSTRUCTIONS,
    })
}

fn failure(id: &Value, code: i32, reason: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": reason } })
}

/// A path as an agent writes it: from the folder it works in, or from the home of the user.
fn full_path(path: &str) -> PathBuf {
    let from_home = path.strip_prefix("~/").and_then(|rest| Some(std::env::home_dir()?.join(rest)));
    let path = from_home.unwrap_or_else(|| path.into());
    std::path::absolute(&path).unwrap_or(path)
}
