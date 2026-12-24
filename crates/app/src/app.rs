//! State of the window, and what its buttons do.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{Context, Event, Key, ViewportCommand};
use sgp_engine::{Error, Game, Info, Location, Report, State, find_translations};

use crate::config::Config;
use crate::language::Language;
use crate::meter::{Meter, Reading};
use crate::system::{self, Choice, Chooser};
use crate::task::{Found, Job, Outcome, Task};

/// What a button asks for.
#[derive(Debug, Clone)]
pub enum Action {
    Select(Location),
    Install,
    Restore,
    /// Stops the work in progress.
    Cancel,
    Choose(Choice),
    /// Opens or closes the list of problems.
    Review(bool),
    Forget(PathBuf),
    Open(PathBuf),
    Copy(String),
    Speak(Language),
    /// Closes the message.
    Dismiss,
}

/// A message about the last thing that was done.
#[derive(Debug)]
pub enum Notice {
    Installed,
    Failed(Error),
    Crashed,
}

pub struct App {
    pub config: Config,
    pub language: Language,
    pub meter: Meter,
    /// Nothing until the computer has been looked at.
    pub found: Option<Found>,
    pub selected: Option<Location>,
    pub notice: Option<Notice>,
    /// The list of problems is open.
    pub is_reviewing: bool,
    /// What the checks said.
    pub reports: HashMap<Location, Result<Report, Error>>,
    /// The translation whose report is up to date.
    checked: Option<Location>,
    /// Where the translation to select will come from.
    added: Option<PathBuf>,
    /// The files may have changed since the last look.
    stale: bool,
    task: Option<Task>,
    /// What the player asked for, if it has not started yet.
    pub asked: Option<Job>,
    chooser: Option<Chooser>,
    choice: Option<Choice>,
    /// The player closed the window during the work.
    closing: bool,
}

impl App {
    pub fn new(config: Config) -> Self {
        Self {
            language: config.language.unwrap_or_else(Language::of_the_system),
            config,
            meter: Meter::new(),
            found: None,
            selected: None,
            notice: None,
            is_reviewing: false,
            reports: HashMap::new(),
            checked: None,
            added: None,
            stale: true,
            task: None,
            asked: None,
            chooser: None,
            choice: None,
            closing: false,
        }
    }

    pub fn game(&self) -> Option<&Game> {
        self.found.as_ref()?.game.as_ref()
    }

    pub fn state(&self) -> &State {
        self.found.as_ref().map_or(&State::Original, |found| &found.state)
    }

    pub fn translations(&self) -> &[(Location, Result<Info, Error>)] {
        self.found.as_ref().map_or(&[], |found| &found.translations)
    }

    pub fn report(&self, translation: &Location) -> Option<&Result<Report, Error>> {
        self.reports.get(translation)
    }

    /// Whether the player added this translation, and can remove it from the list.
    pub fn is_added(&self, path: &Path) -> bool {
        self.config.translations.iter().any(|added| path.starts_with(added))
    }

    /// The work the player waits for, and how far it is.
    pub fn work(&self) -> Option<(&Job, f32)> {
        let is_asked = |job: &Job| !matches!(job, Job::Look | Job::Check(..));
        let running = self.task.as_ref().filter(|task| is_asked(&task.job)).map(|task| (&task.job, task.fraction()));
        running.or_else(|| self.asked.as_ref().map(|job| (job, 0.0)))
    }

    pub fn reading(&self) -> Reading {
        if self.game().is_none() {
            return Reading::Standby;
        }
        match (self.work(), self.state()) {
            (Some((Job::Install(..) | Job::Restore(_), _)), _) => Reading::Running,
            (_, State::Translated(installed) | State::Incomplete(Some(installed))) => {
                Reading::Value(installed.share.max(0.000_001))
            }
            (_, State::Original | State::Incomplete(None)) => Reading::Value(0.0),
        }
    }

    /// Follows the work and the desktop.
    pub fn update(&mut self, ctx: &Context) {
        if let Some(outcome) = self.task.as_ref().and_then(Task::outcome) {
            self.task = None;
            self.finish(outcome);
        }
        if let Some((choice, path)) =
            self.chooser.as_ref().and_then(|chooser| Some((chooser.choice, chooser.answer()?)))
        {
            self.chooser = None;
            if let Some(path) = path {
                self.chosen(choice, path);
            }
        }
        let (dropped, back, close) = ctx.input(|input| {
            let dropped: Vec<_> = input.raw.dropped_files.iter().map(|file| file.path().to_owned()).collect();
            let back = input.events.contains(&Event::WindowFocused(true)) || input.key_pressed(Key::F5);
            (dropped, back, input.viewport().close_requested())
        });
        self.stale |= back;
        for path in dropped {
            self.drop_file(path);
        }
        if close && self.work().is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = true;
            self.act(ctx, Action::Cancel);
        } else if self.closing && self.work().is_none() {
            self.closing = false;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.start_next(ctx);
    }

    /// Starts what comes next: first what the player asked for.
    pub fn start_next(&mut self, ctx: &Context) {
        if self.task.is_some() {
            return;
        }
        let job = if let Some(job) = self.asked.take() {
            job
        } else if std::mem::take(&mut self.stale) {
            Job::Look
        } else if let (Some(game), Some((translation, _))) = (self.game(), self.to_check()) {
            Job::Check(game.clone(), translation.clone())
        } else {
            return;
        };
        self.task = Some(Task::start(ctx, job, self.config.clone()));
    }

    /// The selected translation, if its report is out of date.
    fn to_check(&self) -> Option<(&Location, &Info)> {
        self.selection().filter(|(location, _)| self.checked.as_ref() != Some(location))
    }

    /// The selected translation, if it can be read.
    pub fn selection(&self) -> Option<(&Location, &Info)> {
        let selected = self.selected.as_ref()?;
        let (location, info) = self.translations().iter().find(|(location, _)| location == selected)?;
        Some((location, info.as_ref().ok()?))
    }

    fn finish(&mut self, Outcome { job, result, found }: Outcome) {
        if let Some(found) = found {
            self.show_found(found);
        }
        if let Job::Check(_, translation) = &job
            && !matches!(result, Some(Err(Error::Cancelled)))
        {
            self.checked = Some(translation.clone());
        }
        match (job, result) {
            (_, Some(Err(Error::Cancelled))) => {}
            (_, None) => self.notice = Some(Notice::Crashed),
            (Job::Check(_, translation), Some(result)) => {
                self.reports.insert(translation, result);
            }
            (_, Some(Err(error))) => self.notice = Some(Notice::Failed(error)),
            (Job::Install(_, translation, _), Some(Ok(report))) => {
                self.reports.insert(translation, Ok(report));
                self.notice = Some(Notice::Installed);
            }
            (Job::Look | Job::Restore(_), Some(Ok(_))) => {}
        }
    }

    /// Takes what the computer holds into account, and keeps something selected.
    fn show_found(&mut self, found: Found) {
        let is_listed = |location: &Location| found.translations.iter().any(|(listed, _)| listed == location);
        let installed = match &found.state {
            State::Translated(installed) | State::Incomplete(Some(installed)) => Some(&installed.translation),
            _ => None,
        };
        let first = |wanted: &dyn Fn(&Location, Option<&Info>) -> bool| {
            let mut list = found.translations.iter().map(|(location, info)| (location, info.as_ref().ok()));
            list.find(|(location, info)| wanted(location, *info)).map(|(location, _)| location.clone())
        };
        let added = self.added.take();
        self.selected = added
            .and_then(|path| first(&|location, _| location.path.starts_with(&path)))
            .or_else(|| self.selected.take().filter(is_listed))
            .or_else(|| first(&|_, info| info.zip(installed).is_some_and(|(info, installed)| is_same(info, installed))))
            .or_else(|| first(&|_, _| true));
        self.reports.retain(|location, _| is_listed(location));
        self.checked = None;
        self.found = Some(found);
    }

    fn chosen(&mut self, choice: Choice, path: PathBuf) {
        match choice {
            Choice::Game => match Game::open(&path) {
                Ok(game) => self.set_game(&game),
                Err(error) => self.notice = Some(Notice::Failed(error)),
            },
            Choice::TranslationZip | Choice::TranslationFolder => self.drop_file(path),
        }
    }

    /// A file or a folder dropped on the window: a translation, or the game.
    fn drop_file(&mut self, path: PathBuf) {
        match (find_translations(&path), Game::open(&path)) {
            (Ok(_), _) => self.add(path),
            (Err(_), Ok(game)) => self.set_game(&game),
            (Err(error), Err(_)) => self.notice = Some(Notice::Failed(error)),
        }
    }

    fn set_game(&mut self, game: &Game) {
        self.config.game = Some(game.root().to_owned());
        self.config.save();
        self.notice = None;
        self.stale = true;
    }

    fn add(&mut self, path: PathBuf) {
        if !self.config.translations.contains(&path) {
            self.config.translations.push(path.clone());
            self.config.save();
        }
        self.added = Some(path);
        self.notice = None;
        self.stale = true;
    }

    /// Whether nothing is running nor about to.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.task.is_none() && self.asked.is_none() && !self.stale && self.to_check().is_none()
    }

    pub fn act(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::Select(translation) => self.selected = Some(translation),
            Action::Install => {
                let selection = self.selection().map(|(location, info)| (location.clone(), info.clone()));
                if let (Some(game), Some((translation, info))) = (self.game().cloned(), selection) {
                    self.ask(Job::Install(game, translation, info));
                }
            }
            Action::Restore => {
                if let Some(game) = self.game().cloned() {
                    self.ask(Job::Restore(game));
                }
            }
            Action::Cancel => {
                self.asked = None;
                if let Some(task) = &self.task {
                    task.cancel();
                }
            }
            Action::Choose(choice) => self.choice = Some(choice),
            Action::Review(is_open) => self.is_reviewing = is_open,
            Action::Forget(path) => {
                self.config.translations.retain(|added| !path.starts_with(added));
                self.config.save();
                self.stale = true;
            }
            Action::Open(path) => system::open_folder(&path),
            Action::Copy(text) => ctx.copy_text(text),
            Action::Speak(language) => {
                self.language = language;
                self.config.language = Some(language);
                self.config.save();
            }
            Action::Dismiss => self.notice = None,
        }
    }

    /// Puts the player's request before the checks.
    fn ask(&mut self, job: Job) {
        if self.work().is_none() {
            if let Some(task) = &self.task {
                task.cancel();
            }
            self.notice = None;
            self.asked = Some(job);
        }
    }

    /// Opens the file chooser that a button asked for.
    pub fn open_chooser(&mut self, ctx: &Context, window: Option<&eframe::Frame>) {
        if let Some(choice) = self.choice.take()
            && self.chooser.is_none()
        {
            self.chooser = Some(Chooser::open(choice, self.language.choice(choice), ctx, window));
        }
    }
}

/// Whether two translations are two versions of the same one.
pub fn is_same(a: &Info, b: &Info) -> bool {
    (&a.name, &a.language) == (&b.name, &b.language)
}
