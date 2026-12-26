//! What a command writes in a terminal while it works: its steps, and what comes out of each of them.
//!
//! ```text
//! 12:04:31 [I] pack : Reading the translation
//! 12:04:31 [I] pack :   [+] Esperanto, version 1
//! 12:04:32 [W] pack :   [!] text/story/SG00_01.po:12: this tag does not exist
//! ```

use std::io::{IsTerminal, Write, stderr, stdout};
use std::panic::resume_unwind;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sgp_engine::Progress;

/// The colors that every terminal has.
const RED: u8 = 31;
const GREEN: u8 = 32;
const YELLOW: u8 = 33;
const CYAN: u8 = 36;
const GRAY: u8 = 90;

/// How much a line matters: its letter and its color.
type Level = (char, u8);
const INFO: Level = ('I', CYAN);
const WARNING: Level = ('W', YELLOW);
const ERROR: Level = ('E', RED);

/// What came out of a step: its sign and its color.
type Mark = (char, u8);
const DONE: Mark = ('+', GREEN);
const LEFT_OUT: Mark = ('-', GRAY);

pub struct Console {
    /// Who speaks: the name of the command.
    column: &'static str,
    /// Someone looks at what it writes, and can see something move there.
    is_watched: bool,
    /// The same for the errors.
    are_errors_watched: bool,
    /// Nobody asked for a terminal without colors.
    has_colors: bool,
}

impl Console {
    pub fn new(column: &'static str) -> Self {
        Self {
            column,
            is_watched: stdout().is_terminal(),
            are_errors_watched: stderr().is_terminal(),
            has_colors: std::env::var_os("NO_COLOR").is_none_or(|wish| wish.is_empty()),
        }
    }

    /// What the command does now. What comes out of it follows.
    pub fn step(&self, words: &str) {
        self.write(INFO, None, words);
    }

    pub fn done(&self, words: &str) {
        self.write(INFO, Some(DONE), words);
    }

    /// Something was not done, and nothing is wrong.
    pub fn left_out(&self, words: &str) {
        self.write(INFO, Some(LEFT_OUT), words);
    }

    pub fn warn(&self, words: &str) {
        self.write(WARNING, Some(('!', YELLOW)), words);
    }

    /// Why the command stops.
    pub fn fail(&self, words: &str) {
        self.write(ERROR, Some(('!', RED)), words);
    }

    fn write(&self, level: Level, mark: Option<Mark>, words: &str) {
        // The tests that start the program itself read what it writes.
        if cfg!(test) {
            return;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let is_an_error = level == ERROR;
        let is_watched = if is_an_error { self.are_errors_watched } else { self.is_watched };
        let lines = lines(self.column, now, level, mark, words, is_watched && self.has_colors);
        // Whoever only wants the first lines closes the other end.
        let _ = if is_an_error { stderr().write_all(lines.as_bytes()) } else { stdout().write_all(lines.as_bytes()) };
    }

    /// Shows how far a work is, if someone looks at it.
    pub fn follow<T: Send>(&self, work: impl FnOnce(&Progress) -> T + Send) -> T {
        let progress = Progress::default();
        if cfg!(test) || !self.is_watched {
            return work(&progress);
        }
        let start = Instant::now();
        let end = std::thread::scope(|scope| {
            let work = scope.spawn(|| work(&progress));
            while !work.is_finished() {
                let bar = bar(self.column, progress.fraction(), start.elapsed());
                let _ = write!(stdout(), "\r{bar}").and_then(|()| stdout().flush());
                std::thread::sleep(Duration::from_millis(100));
            }
            work.join()
        });
        let _ = write!(stdout(), "\r\x1b[K");
        end.unwrap_or_else(|panic| resume_unwind(panic))
    }
}

/// Some words as the terminal gets them. Each of their lines has the time and the level: it can be searched alone.
fn lines(column: &str, now: u64, level: Level, mark: Option<Mark>, words: &str, has_colors: bool) -> String {
    let paint = |sign: char, color: u8| {
        if has_colors { format!("\x1b[{color}m[{sign}]\x1b[0m") } else { format!("[{sign}]") }
    };
    let (hours, minutes, seconds) = (now / 3600 % 24, now / 60 % 60, now % 60);
    let start = format!("{hours:02}:{minutes:02}:{seconds:02} {} {column} : ", paint(level.0, level.1));
    let mut mark = mark.map(|(sign, color)| format!("  {} ", paint(sign, color)));
    let mut write = |line: &str| {
        // The mark is only in front of the first line, and the others stay under its words.
        let before = mark.as_mut().map_or_default(|mark| std::mem::replace(mark, " ".repeat(6)));
        format!("{start}{before}{line}\n")
    };
    words.lines().map(&mut write).collect()
}

/// A bar under the lines, where their words are.
fn bar(column: &str, share: f32, time: Duration) -> String {
    const WIDTH: usize = 16;
    const MARGIN: usize = "00:00:00 [I] ".len();
    let share = share.clamp(0.0, 1.0);
    let full = (share * WIDTH as f32) as usize;
    let (minutes, seconds) = (time.as_secs() / 60, time.as_secs() % 60);
    format!(
        "{:MARGIN$}{column} : [{}{}] {:3.0}%  {minutes}:{seconds:02}",
        "",
        "#".repeat(full),
        "-".repeat(WIDTH - full),
        share * 100.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_can_be_read_alone() {
        let now = 20_000 * 86_400 + 12 * 3600 + 4 * 60 + 31;
        assert_eq!(lines("pack", now, INFO, None, "Reading", false), "12:04:31 [I] pack : Reading\n");
        assert_eq!(
            lines("install", now, ERROR, Some(('!', RED)), "Choose one:\n- Esperanto", false),
            "12:04:31 [E] install :   [!] Choose one:\n12:04:31 [E] install :       - Esperanto\n"
        );
        assert_eq!(
            lines("pack", now, INFO, Some(DONE), "Done", true),
            "12:04:31 \x1b[36m[I]\x1b[0m pack :   \x1b[32m[+]\x1b[0m Done\n"
        );
    }

    #[test]
    fn the_bar_is_under_the_words() {
        let line = lines("install", 0, INFO, None, "Installing", false);
        let [start, middle, end] = [(0.0, 0), (0.58, 65), (1.0, 600)]
            .map(|(share, seconds)| bar("install", share, Duration::from_secs(seconds)));
        assert_eq!(start, "             install : [----------------]   0%  0:00");
        assert_eq!(middle, "             install : [#########-------]  58%  1:05");
        assert_eq!(end, "             install : [################] 100%  10:00");
        assert_eq!(line.find("Installing"), start.find('['));
    }
}
