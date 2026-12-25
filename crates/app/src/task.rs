//! Work done away from the window, one piece at a time.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::Context;
use sgp_engine::{self as engine, Error, Game, Info, Location, Progress, Project, Report, Snapshot, State};

use crate::config::Config;

#[derive(Debug, Clone)]
pub enum Job {
    /// Looks at the game and at the translations.
    Look,
    Check(Game, Location),
    Install(Game, Location, Info),
    Restore(Game),
    /// Creates a translation in a new folder, then opens it.
    Create(Game, PathBuf, Info),
    /// Puts the translation of a file in a new folder, then opens it.
    Unpack(Game, Location, PathBuf),
    /// Opens the translation of a folder.
    Edit(Game, PathBuf),
}

/// What the computer holds.
#[derive(Debug)]
pub struct Found {
    pub game: Option<Game>,
    /// What is installed. It means nothing without a game.
    pub state: State,
    pub translations: Vec<(Location, Result<Info, Error>)>,
    /// What a check of each of them would read, if it can be looked at.
    pub seen: HashMap<Location, Snapshot>,
}

pub struct Outcome {
    pub job: Job,
    /// Nothing if the work crashed.
    pub result: Option<Result<Report, Error>>,
    /// What the computer holds after the work, if it may have changed.
    pub found: Option<Found>,
    /// The translation that was opened.
    pub project: Option<Project>,
}

struct Answer {
    result: Result<Report, Error>,
    found: Option<Found>,
    project: Option<Project>,
}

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
        let job = self.job.clone();
        Some(match self.answer.try_recv() {
            Ok(Answer { result, found, project }) => Outcome { job, result: Some(result), found, project },
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Outcome { job, result: None, found: None, project: None },
        })
    }
}

struct Wake(Context);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

fn run(job: &Job, config: &Config, progress: &Progress) -> Answer {
    let alone = |result| Answer { result, found: None, project: None };
    let opened = |project: Result<Project, Error>| match project {
        Ok(project) => Answer { result: Ok(Report::default()), found: None, project: Some(project) },
        Err(error) => alone(Err(error)),
    };
    // An agent can be at work in the same folder.
    let _turn = match config.turns().game(progress) {
        Ok(turn) => turn,
        Err(error) => return alone(Err(error)),
    };
    let result = match job {
        Job::Look => Ok(Report::default()),
        Job::Check(game, translation) => return alone(engine::check(game, translation, progress)),
        Job::Create(game, folder, info) => {
            let created = engine::create(game, folder, info);
            return opened(created.and_then(|()| Project::open(game, folder, progress)));
        }
        Job::Unpack(game, translation, folder) => {
            let unpacked = engine::unpack(translation, folder);
            return opened(unpacked.and_then(|()| Project::open(game, folder, progress)));
        }
        Job::Edit(game, folder) => return opened(Project::open(game, folder, progress)),
        Job::Install(game, translation, info) => engine::install(game, translation, info, progress),
        Job::Restore(game) => engine::restore(game).map(|()| Report::default()),
    };
    let game = config.find_game();
    let state = game.as_ref().map_or(Ok(State::Original), engine::state);
    let (state, result) = match state {
        Ok(state) => (state, result),
        Err(error) => (State::Incomplete(None), result.and(Err(error))),
    };
    let translations = translations(config);
    let look = |game| {
        let locations = translations.iter().filter(|(_, info)| info.is_ok()).map(|(location, _)| location);
        locations.filter_map(|location| Some((location.clone(), Snapshot::of_a_check(game, location).ok()?))).collect()
    };
    let seen = game.as_ref().map_or_default(look);
    Answer { result, found: Some(Found { game, state, translations, seen }), project: None }
}

/// Whether the name of a file is that of a translation.
pub fn is_a_translation(file: &Path) -> bool {
    file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(engine::EXTENSION))
}

/// The translations added by the player, then those delivered next to the program.
pub fn translations(config: &Config) -> Vec<(Location, Result<Info, Error>)> {
    let program = std::env::current_exe().ok();
    let delivered = program.as_deref().and_then(Path::parent).map(|folder| folder.join("translations"));
    let mut delivered: Vec<_> = delivered
        .and_then(|folder| folder.read_dir().ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.is_dir() || is_a_translation(path))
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
