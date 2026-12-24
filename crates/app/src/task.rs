//! Work done away from the window, one piece at a time.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::Context;
use sgp_engine::{self as engine, Error, Game, Info, Location, Progress, Report, State};

use crate::config::Config;

#[derive(Debug, Clone)]
pub enum Job {
    /// Looks at the game and at the translations.
    Look,
    Check(Game, Location),
    Install(Game, Location, Info),
    Restore(Game),
}

/// What the computer holds.
#[derive(Debug)]
pub struct Found {
    pub game: Option<Game>,
    /// What is installed. It means nothing without a game.
    pub state: State,
    pub translations: Vec<(Location, Result<Info, Error>)>,
}

pub struct Outcome {
    pub job: Job,
    /// Nothing if the work crashed.
    pub result: Option<Result<Report, Error>>,
    /// What the computer holds after the work, if it may have changed.
    pub found: Option<Found>,
}

type Answer = (Result<Report, Error>, Option<Found>);

pub struct Task {
    pub job: Job,
    progress: Arc<Progress>,
    answer: Receiver<Answer>,
}

impl Task {
    pub fn start(ctx: &Context, job: Job, config: Config) -> Self {
        let progress = Arc::new(Progress::default());
        let (sender, answer) = channel();
        let (ctx, work, shared) = (ctx.clone(), job.clone(), progress.clone());
        std::thread::spawn(move || {
            // Wakes the window up even if the work crashes.
            let _wake = Wake(ctx);
            let _ = sender.send(run(&work, &config, &shared));
        });
        Self { job, progress, answer }
    }

    /// From 0 to 1.
    pub fn fraction(&self) -> f32 {
        self.progress.fraction()
    }

    pub fn cancel(&self) {
        self.progress.cancel();
    }

    pub fn outcome(&self) -> Option<Outcome> {
        let (result, found) = match self.answer.try_recv() {
            Ok((result, found)) => (Some(result), found),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => (None, None),
        };
        Some(Outcome { job: self.job.clone(), result, found })
    }
}

struct Wake(Context);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

fn run(job: &Job, config: &Config, progress: &Progress) -> Answer {
    let result = match job {
        Job::Look => Ok(Report::default()),
        Job::Check(game, translation) => return (engine::check(game, translation, progress), None),
        Job::Install(game, translation, info) => engine::install(game, translation, info, progress),
        Job::Restore(game) => engine::restore(game).map(|()| Report::default()),
    };
    let game = config.game.as_deref().and_then(|folder| Game::open(folder).ok()).or_else(Game::find);
    let state = game.as_ref().map_or(Ok(State::Original), engine::state);
    let (state, result) = match state {
        Ok(state) => (state, result),
        Err(error) => (State::Incomplete(None), result.and(Err(error))),
    };
    (result, Some(Found { game, state, translations: translations(config) }))
}

/// The translations added by the player, then those delivered next to the program.
fn translations(config: &Config) -> Vec<(Location, Result<Info, Error>)> {
    let program = std::env::current_exe().ok();
    let delivered = program.as_deref().and_then(Path::parent).map(|folder| folder.join("translations"));
    let mut delivered: Vec<_> = delivered
        .and_then(|folder| folder.read_dir().ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.is_dir() || path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("zip")))
        .collect();
    delivered.sort();

    let mut list: Vec<(Location, _)> = Vec::new();
    for path in config.translations.iter().chain(&delivered) {
        let found =
            engine::find_translations(path).unwrap_or_else(|error| vec![(Location::new(path.clone()), Err(error))]);
        for (location, info) in found {
            if list.iter().all(|(known, _)| *known != location) {
                list.push((location, info));
            }
        }
    }
    list
}
