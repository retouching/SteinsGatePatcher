//! What Discord shows of a translator at work in the studio. The program talks to the Discord that is open on this
//! computer, through its local socket, and never to the network.
//!
//! Each message is a number that says what it is, the length of what follows, then JSON. Discord answers each of them.

use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::update::VERSION;

/// The number of the application on discord.com/developers/applications. Everyone can read it.
pub const APPLICATION: &str = "1586314769919516684";
/// The name of this application, which Discord shows above the rest.
pub const TITLE: &str = "SteinsGatePatcher - Studio";

/// Time between two changes: Discord takes five of them in 20 seconds.
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 40 } else { 4000 });
/// Time before the same thing is said again: Discord may have been closed or opened meanwhile.
const REST: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 30_000 });
/// The longest line that Discord takes, counted as JavaScript does.
const LONGEST: usize = 128;

/// What a translator is doing, for the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    /// What is open in the studio, and how far it is.
    pub place: String,
    /// How far the whole translation is.
    pub progress: String,
    /// The words of the buttons, and the pages that they open. Discord takes two of them.
    pub buttons: [(&'static str, &'static str); 2],
}

impl Activity {
    /// The same as Discord wants it. `since` is when the studio opened, in seconds since 1970.
    fn describe(&self, since: u64) -> Value {
        json!({
            "details": cut(&self.place, LONGEST),
            "state": cut(&self.progress, LONGEST),
            "timestamps": { "start": since },
            "assets": {
                "large_image": format!(
                    "https://raw.githubusercontent.com/retouching/SteinsGatePatcher/v{VERSION}/crates/app/assets/icon/icon-1024.png"
                ),
            },
            "buttons": self.buttons.map(|(label, page)| json!({ "label": label, "url": page })),
        })
    }
}

/// The start of a text that would be too long.
fn cut(text: &str, most: usize) -> String {
    if text.encode_utf16().count() <= most {
        return text.to_owned();
    }
    let mut length = 1;
    let fits = |letter: &char| {
        length += letter.len_utf16();
        length <= most
    };
    text.chars().take_while(fits).collect::<String>().trim_end().to_owned() + "…"
}

/// What the program says to Discord, as long as the studio is in front.
pub struct Presence {
    /// Where Discord can be listening.
    places: Vec<PathBuf>,
    open: Option<Open>,
}

struct Open {
    since: u64,
    said: Option<Activity>,
    /// To a thread that stops with it. Discord then shows nothing more.
    sender: Sender<Value>,
}

impl Presence {
    /// The tests never speak to the Discord of who runs them.
    pub fn new() -> Self {
        Self::with(if cfg!(test) { Vec::new() } else { places() })
    }

    pub fn with(places: Vec<PathBuf>) -> Self {
        Self { places, open: None }
    }

    pub fn show(&mut self, activity: Activity) {
        let open = self.open.get_or_insert_with(|| {
            let (sender, activities) = channel();
            let places = self.places.clone();
            std::thread::spawn(move || follow(&places, &activities));
            let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
            Open { since, said: None, sender }
        });
        if open.said.as_ref() != Some(&activity) {
            let _ = open.sender.send(activity.describe(open.since));
            open.said = Some(activity);
        }
    }

    pub fn leave(&mut self) {
        self.open = None;
    }
}

/// Where Discord listens on this system. Several of them can be open.
fn places() -> Vec<PathBuf> {
    /// In the folder of the session: nowhere special, or where Flatpak and Snap put it.
    const INSIDE: [&str; 6] = [
        "",
        "app/com.discordapp.Discord",
        ".flatpak/com.discordapp.Discord/xdg-run",
        "app/dev.vencord.Vesktop",
        ".flatpak/dev.vencord.Vesktop/xdg-run",
        "snap.discord",
    ];
    let names = (0..10).map(|number| format!("discord-ipc-{number}"));
    if cfg!(windows) {
        return names.map(|name| format!(r"\\.\pipe\{name}").into()).collect();
    }
    let folder = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os);
    let folder = folder.map_or_else(|| "/tmp".into(), PathBuf::from);
    names.flat_map(|name| INSIDE.map(|inside| folder.join(inside).join(&name))).collect()
}

/// Says each activity to Discord, or only the last one when they come too fast. Discord can come and go meanwhile.
fn follow(places: &[PathBuf], activities: &Receiver<Value>) {
    let Ok(mut activity) = activities.recv() else { return };
    let mut line = None;
    loop {
        if line.is_none() {
            line = places.iter().find_map(|place| Line::open(connect(place).ok()?).ok());
        }
        line.take_if(|line| line.say(&activity).is_err());
        let (said, mut has_changed) = (Instant::now(), false);
        loop {
            let end = said + if has_changed { PAUSE } else { REST };
            match activities.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(newer) => (activity, has_changed) = (newer, true),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

#[cfg(unix)]
fn connect(place: &Path) -> io::Result<std::os::unix::net::UnixStream> {
    /// Discord answers at once, or not at all.
    const PATIENCE: Option<Duration> = Some(Duration::from_secs(5));
    let stream = std::os::unix::net::UnixStream::connect(place)?;
    stream.set_read_timeout(PATIENCE)?;
    stream.set_write_timeout(PATIENCE)?;
    Ok(stream)
}

#[cfg(windows)]
fn connect(place: &Path) -> io::Result<std::fs::File> {
    std::fs::File::options().read(true).write(true).open(place)
}

/// What a message is.
const HELLO: u32 = 0;
const COMMAND: u32 = 1;
const PING: u32 = 3;
const PONG: u32 = 4;

/// An open conversation with Discord.
struct Line<S> {
    stream: S,
    /// Number of the last command.
    number: u64,
}

impl<S: Read + Write> Line<S> {
    fn open(stream: S) -> io::Result<Self> {
        let mut line = Self { stream, number: 0 };
        line.send(HELLO, json!({ "v": 1, "client_id": APPLICATION }).to_string().as_bytes())?;
        line.listen()?;
        Ok(line)
    }

    fn say(&mut self, activity: &Value) -> io::Result<()> {
        self.number += 1;
        let command = json!({
            "cmd": "SET_ACTIVITY",
            "nonce": self.number.to_string(),
            "args": { "pid": std::process::id(), "activity": activity },
        });
        self.send(COMMAND, command.to_string().as_bytes())?;
        self.listen()
    }

    fn send(&mut self, kind: u32, words: &[u8]) -> io::Result<()> {
        // All at once: Discord reads each message of a Windows pipe on its own.
        self.stream.write_all(&[&kind.to_le_bytes()[..], &(words.len() as u32).to_le_bytes(), words].concat())
    }

    /// Waits for the answer to the last message. What it says does not matter, unless Discord hangs up.
    fn listen(&mut self) -> io::Result<()> {
        /// More than any answer: something else is at the other end.
        const MOST: u32 = 1 << 20;
        loop {
            let mut head = [[0; 4]; 2];
            self.stream.read_exact(head.as_flattened_mut())?;
            let [kind, length] = head.map(u32::from_le_bytes);
            if length > MOST {
                return Err(ErrorKind::InvalidData.into());
            }
            let mut words = vec![0; length as usize];
            self.stream.read_exact(&mut words)?;
            match kind {
                COMMAND => return Ok(()),
                PING => self.send(PONG, &words)?,
                PONG => {}
                _ => return Err(ErrorKind::ConnectionAborted.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Discord refuses everything when one of the lines is too long.
    #[test]
    fn long_lines_are_cut() {
        assert_eq!(cut("Esperanto", 9), "Esperanto");
        assert_eq!(cut("Esperanto", 8), "Esperan…");
        assert_eq!(cut("El Psy Kongroo", 8), "El Psy…");
        // Such a letter counts for two.
        assert_eq!(cut("🍌🍌🍌", 5), "🍌🍌…");
        let long = "é".repeat(1000);
        let said = Activity { place: long.clone(), progress: long, buttons: [("", ""); 2] }.describe(0);
        for line in [&said["details"], &said["state"]] {
            assert_eq!(line.as_str().unwrap().chars().count(), LONGEST);
        }
    }
}
