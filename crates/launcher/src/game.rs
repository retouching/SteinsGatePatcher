//! The game: how it starts, and what becomes of it.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Still open after this time, the game has started.
const START: Duration = Duration::from_secs(3);

/// `Game.exe mages_sgate` in the folder of the game, like the official launcher.
fn command(folder: &Path) -> Command {
    let mut command = Command::new(folder.join("Game.exe"));
    command.arg("mages_sgate").current_dir(folder);
    command
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Waiting,
    Starting,
    Started,
    /// It stopped right after it started.
    Closed,
}

pub struct Play {
    pub folder: PathBuf,
    /// What happens goes in it, to understand what went wrong on the computer of someone else.
    log: Option<File>,
    running: Option<(Child, Instant)>,
}

impl Play {
    pub fn new(folder: PathBuf) -> Self {
        let log = fs::File::create(folder.join(sgp_engine::LAUNCHER_LOG)).ok();
        Self { folder, log, running: None }
    }

    pub fn note(&mut self, line: &str) {
        if let Some(log) = &mut self.log {
            let _ = writeln!(log, "{line}");
        }
    }

    pub fn start(&mut self) -> io::Result<()> {
        let child = command(&self.folder).spawn().inspect_err(|error| self.note(&format!("not started: {error}")))?;
        self.note("started");
        self.running = Some((child, Instant::now()));
        Ok(())
    }

    pub fn step(&mut self) -> Step {
        let Some((child, since)) = &mut self.running else { return Step::Waiting };
        let time = since.elapsed();
        if time >= START {
            return Step::Started;
        }
        let Ok(Some(status)) = child.try_wait() else { return Step::Starting };
        self.running = None;
        self.note(&format!("closed after {:.1} s, {status}", time.as_secs_f32()));
        Step::Closed
    }

    /// Waits for the end of the game: Steam counts the time while this program runs.
    pub fn wait(&mut self) {
        if let Some((mut child, since)) = self.running.take() {
            let status = child.wait().map_or_else(|error| error.to_string(), |status| status.to_string());
            self.note(&format!("finished after {:.0} s, {status}", since.elapsed().as_secs_f32()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_like_the_official_launcher() {
        let command = command(Path::new("/game"));
        assert_eq!(Path::new(command.get_program()), Path::new("/game/Game.exe"));
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["mages_sgate"]);
        assert_eq!(command.get_current_dir(), Some(Path::new("/game")));
    }

    /// Missing, then closed at once, then open for a while.
    #[cfg(unix)]
    #[test]
    fn follows_a_game() {
        use sgp_engine::testing::Folder;
        let folder = Folder::temporary();
        folder.write(sgp_engine::LAUNCHER_LOG, "from the last time");
        let mut play = Play::new(folder.path.clone());
        assert!(play.start().is_err() && play.step() == Step::Waiting);
        crate::tests::write_game(&folder, "echo \"$1 $PWD\" > seen.txt\nexit 3");
        play.start().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(play.step(), Step::Closed);
        assert_eq!(folder.read("seen.txt"), format!("mages_sgate {}\n", folder.path.display()).into_bytes());
        crate::tests::write_game(&folder, "sleep 4");
        play.start().unwrap();
        assert_eq!(play.step(), Step::Starting);
        std::thread::sleep(START);
        assert_eq!(play.step(), Step::Started);
        play.wait();
        let log = String::from_utf8(folder.read(sgp_engine::LAUNCHER_LOG)).unwrap();
        assert!(log.starts_with("not started") && log.contains("finished after 4 s"), "{log}");
    }
}
