//! State of the window, and what its buttons do.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::text_edit::TextEditState;
use eframe::egui::util::IdTypeMap;
use eframe::egui::{Context, Event, Id, Key, Memory, OpenUrl, ViewportCommand};
use sgp_engine::{
    Edition, Error, Game, Info, Installed, Location, Project, Report, Snapshot, State, Way, find_translations,
};

use crate::card::{Cards, Computer};
use crate::config::{Config, USUAL_ZOOM, WindowSize};
use crate::dialogs::{Dialog, Form};
use crate::discord::Presence;
use crate::language::Language;
use crate::launcher;
use crate::meter::{Meter, Reading};
use crate::studio::{Chosen, Hearing, Message, Part, Studio};
use crate::system::{self, Answer, Choice, Chooser};
use crate::task::{self, Found, Job, Outcome, Task};
use crate::update::{self, Failure, Update};

/// What a button asks for.
#[derive(Debug, Clone)]
pub enum Action {
    Select(Location),
    Install,
    /// Installs a translation that was made from another language than the one of the game.
    InstallAnyway(Location, Info),
    /// The player chose how the lines get in the videos. Without a translation, it is the one of the studio.
    InstallThisWay(Option<(Location, Info)>, Way),
    Restore,
    /// Stops the work in progress.
    Cancel,
    Choose(Choice),
    /// Opens the list of problems.
    Review,
    Forget(PathBuf),
    /// Puts back in the list what has just left it.
    Remember(Vec<PathBuf>),
    Open(PathBuf),
    Speak(Language),
    /// Closes the message.
    Dismiss,
    /// Opens a translation in the studio. One that is in a file needs a draft.
    Edit(Location),
    /// Opens a draft in the place of a file that is not one of its own.
    GoOn(Location, Location),
    /// Makes a draft of the translation of a file, and opens it.
    Unpack(Location, Info),
    /// Asks what a new translation is.
    New,
    Create(Info),
    /// Goes from the studio back to the translations.
    Leave,
    /// Installs the translation of the studio.
    InstallProject,
    /// Opens the details of the translation of the studio, its notes, or how an agent can use it.
    Details,
    Notes,
    Agent,
    /// Opens what Discord shows of the studio, and shows it there or not any more.
    Discord,
    ShowOnDiscord(bool),
    /// How loud the videos are, in percent, and where their sound goes.
    Hear(u32),
    HearOn(Option<Chosen>),
    /// Says what the program is, and whether there is a newer one.
    About,
    /// Looks for the next version of the program.
    Look,
    /// Looks for it each time that the program opens, or not any more.
    Follow(bool),
    /// Puts the next version in the place of this one, then starts it.
    Update,
    Restart,
    /// Opens a page of the web.
    Browse(String),
    /// Tries again to save the texts, then closes the window.
    SaveAndQuit,
    /// Closes the window. What could not be saved is lost.
    Quit,
}

/// A message about the last thing that was done.
#[derive(Debug)]
pub enum Notice {
    Installed,
    Failed(Error),
    /// The game could not be looked at. This leaves by itself once it can.
    Unread(Error),
    Crashed,
    /// This desktop has no file chooser.
    NoChooser,
    /// The next version of the program did not take its place.
    NotUpdated(Failure),
    /// Some translations left the list. They are still in these places.
    Forgotten {
        places: Vec<PathBuf>,
        count: usize,
    },
}

pub struct App {
    pub config: Config,
    pub language: Language,
    pub meter: Meter,
    /// Nothing until the computer has been looked at.
    pub found: Option<Found>,
    /// The translation that was opened last.
    pub studio: Option<Studio>,
    /// The studio is in front of the translations.
    pub is_in_studio: bool,
    pub selected: Option<Location>,
    pub notice: Option<Notice>,
    pub dialog: Option<Dialog>,
    /// What is known of the next version of the program.
    pub update: Update,
    /// What Discord shows of the studio.
    pub presence: Presence,
    /// The file of this program.
    pub program: Option<PathBuf>,
    /// The program to start once this one is closed.
    pub next: Option<PathBuf>,
    /// What had the keyboard before the dialog.
    opener: Option<Id>,
    /// What had the keyboard last.
    last_on: Option<Id>,
    /// Something had the keyboard in the last picture.
    had_the_keyboard: bool,
    /// What had the keyboard left the window, and nothing has it yet.
    is_keyboard_lost: bool,
    /// A new translation that was not created: what was written comes back the next time.
    pub form: Option<Form>,
    /// What the checks said.
    pub reports: HashMap<Location, Result<Report, Error>>,
    /// The translations whose reports are up to date, and what each check read, if it could be looked at.
    checked: HashMap<Location, Option<Snapshot>>,
    /// Where the translation to select will come from.
    added: Option<PathBuf>,
    /// A draft, and the file that was made from it, until what it has is known.
    exported: Option<(PathBuf, Location)>,
    /// The files may have changed since the last look.
    stale: bool,
    task: Option<Task>,
    /// Where the sound of the videos goes.
    pub cards: Arc<dyn Cards>,
    /// What the player asked for, if it has not started yet.
    pub asked: Option<Job>,
    chooser: Option<Chooser>,
    choice: Option<Choice>,
    /// The player closed the window during the work.
    closing: bool,
    /// The window closes even if something cannot be saved.
    gives_up: bool,
    /// How large everything was in the last picture, in percent.
    zoom: u32,
    window: WindowSize,
}

impl App {
    pub fn new(config: Config) -> Self {
        Self {
            language: config.language.unwrap_or_else(Language::of_the_system),
            window: config.window(),
            config,
            meter: Meter::new(),
            found: None,
            studio: None,
            is_in_studio: false,
            selected: None,
            notice: None,
            dialog: None,
            update: Update::default(),
            presence: Presence::new(),
            program: std::env::current_exe().ok(),
            next: None,
            opener: None,
            last_on: None,
            had_the_keyboard: false,
            is_keyboard_lost: false,
            form: None,
            reports: HashMap::new(),
            checked: HashMap::new(),
            added: None,
            exported: None,
            stale: true,
            task: None,
            cards: Arc::new(Computer),
            asked: None,
            chooser: None,
            choice: None,
            closing: false,
            gives_up: false,
            zoom: USUAL_ZOOM,
        }
    }

    /// Ends the last update, and looks for the next one unless the player does not want it. The program of a
    /// developer does not look by itself.
    pub fn follow_the_updates(&mut self, ctx: &Context) {
        /// The former version closes first, and this one opens.
        const MOMENT: Duration = Duration::from_secs(2);
        if let Some(program) = &self.program {
            update::clean(program, MOMENT);
        }
        if !self.config.ignores_updates && !cfg!(debug_assertions) {
            self.update = Update::look(ctx, MOMENT);
        }
    }

    pub fn game(&self) -> Option<&Game> {
        self.found.as_ref()?.game.as_ref()
    }

    /// The language of the game itself.
    pub fn edition(&self) -> Option<Edition> {
        self.found.as_ref()?.edition
    }

    /// The language of the game, when a translation was made from another one. Whoever has this translation in the game
    /// knows it already.
    pub fn other_language(&self, info: &Info) -> Option<Edition> {
        let is_known = matches!(self.state(), State::Translated(installed) if is_same(info, &installed.translation));
        self.edition().filter(|&game| !is_known && game != info.edition)
    }

    pub fn state(&self) -> &State {
        self.found.as_ref().map_or(&State::Original, |found| &found.state)
    }

    /// What the game has, even if a part of it is missing.
    pub fn installed(&self) -> Option<&Installed> {
        installed(self.state())
    }

    /// Whether the game has a translation as it is now. Until a check says more, its version is enough.
    pub fn is_in_the_game(&self, location: &Location, info: &Info) -> bool {
        let State::Translated(installed) = self.state() else { return false };
        let has_changed = |known: &str| self.content_of(location).is_some_and(|content| content != known);
        is_same_version(info, &installed.translation)
            && !installed.content.as_deref().is_some_and(has_changed)
            && !launcher::is_out_of_date(installed)
    }

    pub fn translations(&self) -> &[(Location, Result<Info, Error>)] {
        self.found.as_ref().map_or(&[], |found| &found.translations)
    }

    pub fn report(&self, translation: &Location) -> Option<&Result<Report, Error>> {
        self.reports.get(translation)
    }

    /// What tells a translation from another state of it, once it is checked.
    fn content_of(&self, translation: &Location) -> Option<&str> {
        Some(&self.report(translation)?.as_ref().ok()?.content)
    }

    /// How many translations leave the list if the player removes this one: a folder or a file can have several.
    /// None of them does if the player did not add it.
    pub fn leaving_with(&self, path: &Path) -> usize {
        let places: Vec<_> = self.config.translations.iter().filter(|added| path.starts_with(added)).collect();
        let is_leaving = |location: &Location| places.iter().any(|place| location.path.starts_with(place));
        self.translations().iter().filter(|(location, _)| is_leaving(location)).count()
    }

    /// The work the player waits for, and how far it is.
    pub fn work(&self) -> Option<(&Job, f32)> {
        let is_asked = |job: &Job| !matches!(job, Job::Look | Job::Check(..));
        let running = self.task.as_ref().filter(|task| is_asked(&task.job)).map(|task| (&task.job, task.fraction()));
        running.or_else(|| self.asked.as_ref().map(|job| (job, 0.0)))
    }

    /// The studio, when it is in front.
    pub fn open_studio(&mut self) -> Option<&mut Studio> {
        self.studio.as_mut().filter(|_| self.is_in_studio)
    }

    pub fn reading(&self) -> Reading {
        if let Some(studio) = self.studio.as_ref().filter(|_| self.is_in_studio) {
            return Reading::Value(studio.share());
        }
        if self.game().is_none() {
            return Reading::Standby;
        }
        match (self.work(), self.state()) {
            (Some((Job::Install(..) | Job::Restore(_) | Job::Update(..), _)), _) => Reading::Running,
            (_, State::Translated(installed) | State::Incomplete(Some(installed))) => {
                Reading::Value(installed.share.max(0.000_001))
            }
            (_, State::Original | State::Incomplete(None)) => Reading::Value(0.0),
        }
    }

    /// Whether a part of the installation is missing.
    pub fn is_incomplete(&self) -> bool {
        self.work().is_none() && matches!(self.state(), State::Incomplete(_))
    }

    /// Follows the work and the desktop.
    pub fn update(&mut self, ctx: &Context) {
        if let Some(outcome) = self.task.as_ref().and_then(Task::outcome) {
            self.task = None;
            self.finish(ctx, outcome);
        }
        self.update.follow();
        self.remember_the_zoom(ctx);
        self.follow_the_window(ctx);
        if let Some(studio) = &mut self.studio {
            if self.is_in_studio { studio.update(ctx) } else { studio.wait(ctx) }
        }
        self.tell_discord();
        if let Some((choice, answer)) =
            self.chooser.as_ref().and_then(|chooser| Some((chooser.choice, chooser.answer()?)))
        {
            self.chooser = None;
            match answer {
                Answer::Path(path) => self.chosen(choice, path),
                Answer::Nothing => {}
                Answer::NoChooser => match self.open_studio() {
                    Some(studio) => studio.tell(Message::NoChooser),
                    None => self.notice = Some(Notice::NoChooser),
                },
            }
        }
        let (dropped, is_back, is_renewed, close) = ctx.input(|input| {
            let dropped: Vec<_> = input.raw.dropped_files.iter().map(|file| file.path().to_owned()).collect();
            let is_back = input.events.contains(&Event::WindowFocused(true));
            (dropped, is_back, input.key_pressed(Key::F5), input.viewport().close_requested())
        });
        self.stale |= is_back || is_renewed;
        if is_renewed {
            self.checked.clear();
        }
        let is_closed = || !self.game().is_some_and(Game::is_running);
        if is_renewed || is_back && matches!(self.notice, Some(Notice::Failed(Error::GameRunning))) && is_closed() {
            self.notice = None;
        }
        self.receive(dropped);
        if close && !self.saves_everything(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            // Closing it later is no longer to start again.
            self.next = None;
        } else if close && self.work().is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = true;
            self.act(ctx, Action::Cancel);
        } else if close {
            self.remember_place();
            self.config.set_window(self.window);
        } else if self.closing && self.work().is_none() {
            self.closing = false;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.start_next(ctx);
    }

    /// Discord shows the studio as long as it is in front, unless the translator does not want it.
    fn tell_discord(&mut self) {
        let is_shown = self.is_in_studio && !self.config.hides_from_discord;
        match self.studio.as_ref().filter(|_| is_shown) {
            Some(studio) => self.presence.show(studio.activity(self.language)),
            None => self.presence.leave(),
        }
    }

    /// What someone enlarged is still large the next time.
    fn remember_the_zoom(&mut self, ctx: &Context) {
        let zoom = (ctx.zoom_factor() * 100.0).round() as u32;
        if std::mem::replace(&mut self.zoom, zoom) != zoom && zoom != self.config.zoom() {
            self.config.change(|config| config.zoom = Some(zoom).filter(|&zoom| zoom != USUAL_ZOOM));
        }
    }

    /// The window opens the next time as it is left. A computer that shuts down does not close it.
    fn follow_the_window(&mut self, ctx: &Context) {
        let (is_shown, is_maximized, is_left) = ctx.input(|input| {
            let window = input.viewport();
            let is_shown = window.minimized != Some(true) && window.fullscreen != Some(true);
            (is_shown, window.maximized == Some(true), input.events.contains(&Event::WindowFocused(false)))
        });
        if is_shown && !is_maximized {
            self.window = WindowSize::new(ctx.content_rect().size() * ctx.zoom_factor());
        } else if is_shown {
            self.window.is_maximized = true;
        }
        if is_left {
            self.config.set_window(self.window);
        }
    }

    /// Saves what was written before the window closes, or asks what to do if it cannot be.
    fn saves_everything(&mut self, ctx: &Context) -> bool {
        let Some(studio) = self.studio.as_mut().filter(|_| !self.gives_up) else { return true };
        studio.save();
        if !studio.is_holding() && studio.is_saved() {
            return true;
        }
        // The dialog says it, and more.
        studio.message.take_if(|message| matches!(message, Message::NotSaved));
        self.is_in_studio = true;
        self.open_dialog(ctx, Dialog::Unsaved);
        false
    }

    /// Starts what comes next: first what the player asked for.
    pub fn start_next(&mut self, ctx: &Context) {
        if self.task.is_some() {
            return;
        }
        let job = if let Some(job) = self.asked.take() {
            job
        } else if let (Some(game), Some((_, file))) = (self.game(), &self.exported) {
            Job::Check(game.clone(), file.clone())
        } else if self.is_in_studio {
            return;
        } else if self.stale {
            self.config.renew();
            // The file manager may have opened something with the program.
            let given = self.config.take_given();
            self.receive(given);
            self.stale = false;
            Job::Look
        } else if let (Some(game), Some((translation, _))) = (self.game(), self.to_check()) {
            Job::Check(game.clone(), translation.clone())
        } else {
            return;
        };
        self.task = Some(Task::start(ctx, job, self.config.clone()));
    }

    /// The selected translation if its report is out of date, or another one that may be in the game.
    fn to_check(&self) -> Option<(&Location, &Info)> {
        let listed = self.translations().iter().filter_map(|(location, info)| Some((location, info.as_ref().ok()?)));
        let may_be_there = |info| self.installed().is_some_and(|other| is_same_version(info, &other.translation));
        let others = listed.filter(|(_, info)| may_be_there(info));
        let is_late = |(location, _): &(&Location, _)| self.checked.get(*location) != Some(&self.seen(location));
        self.selection().into_iter().chain(others).find(is_late)
    }

    /// What a check of a translation would read, as it was at the last look.
    fn seen(&self, translation: &Location) -> Option<Snapshot> {
        self.found.as_ref()?.seen.get(translation).copied()
    }

    /// The selected translation, if it can be read.
    pub fn selection(&self) -> Option<(&Location, &Info)> {
        let selected = self.selected.as_ref()?;
        let (location, info) = self.translations().iter().find(|(location, _)| location == selected)?;
        Some((location, info.as_ref().ok()?))
    }

    fn finish(&mut self, ctx: &Context, Outcome { job, result, found, project, update }: Outcome) {
        // The files may have changed since the work began. The next look tells.
        let checked = match (&job, &result) {
            (Job::Check(..), Some(Err(Error::Cancelled))) => None,
            (Job::Check(_, translation), _) | (Job::Install(_, translation, ..), Some(Ok(_))) => {
                Some((translation.clone(), self.seen(translation)))
            }
            _ => None,
        };
        if let Some(found) = found {
            self.show_found(found);
        }
        let is_exported = |(_, file): &mut (_, _)| matches!(&job, Job::Check(_, checked) if checked == file);
        if !matches!(result, Some(Err(Error::Cancelled)))
            && let Some((draft, _)) = self.exported.take_if(is_exported)
            && let Some(Ok(report)) = &result
        {
            self.config.add_file(&draft, &report.content);
        }
        if let (Some(project), Job::Create(game, ..) | Job::Unpack(game, ..) | Job::Edit(game, _)) = (project, &job) {
            self.open_project(ctx, game, project);
        }
        self.checked.extend(checked);
        match (&job, update) {
            (Job::Update(release, _), Some(Ok(program))) => {
                self.update = Update::InPlace { version: release.version.clone(), program };
                // Someone who closed the window meanwhile does not want another one.
                if !self.closing {
                    self.act(ctx, Action::Restart);
                }
            }
            (_, None | Some(Ok(_) | Err(Failure::Cancelled))) => {}
            (_, Some(Err(failure))) => self.notice = Some(Notice::NotUpdated(failure)),
        }
        match (job, result) {
            (_, Some(Err(Error::Cancelled))) => {}
            (_, None) => self.notice = Some(Notice::Crashed),
            (Job::Check(_, translation), Some(result)) => {
                self.reports.insert(translation, result);
            }
            (Job::Look, Some(Err(error))) => self.notice = Some(Notice::Unread(error)),
            (_, Some(Err(error))) => self.notice = Some(Notice::Failed(error)),
            (Job::Install(_, translation, ..), Some(Ok(report))) => {
                self.reports.insert(translation, Ok(report));
                // A file can have been refused meanwhile.
                self.notice.get_or_insert(Notice::Installed);
            }
            (Job::Create(_, folder, _), Some(Ok(_))) => {
                self.form = None;
                self.add(folder);
            }
            (Job::Unpack(_, _, folder), Some(Ok(_))) => self.add(folder),
            (Job::Look, Some(Ok(_))) => _ = self.notice.take_if(|notice| matches!(notice, Notice::Unread(_))),
            (Job::Restore(_) | Job::Edit(..) | Job::Update(..), Some(Ok(_))) => {}
        }
    }

    fn open_project(&mut self, ctx: &Context, game: &Game, project: Project) {
        // The fields have the same names in all the translations: what can be undone belongs to the one that leaves.
        ctx.data_mut(IdTypeMap::remove_by_type::<TextEditState>);
        let hearing = Hearing::new(self.cards.clone(), self.config.volume(), self.config.output.clone());
        let mut studio = Studio::new(ctx, game, project, self.config.turns(), hearing);
        if let Some((file, line)) = self.config.last(studio.folder()) {
            studio.go_back_to(file, line);
        }
        self.studio = Some(studio);
        self.is_in_studio = true;
    }

    /// The studio opens again on the same text the next time.
    fn remember_place(&mut self) {
        if let Some(studio) = &self.studio {
            let (file, line) = studio.bookmark();
            self.config.set_last(studio.folder(), file, line);
        }
    }

    /// Takes what the computer holds into account, and keeps something selected.
    fn show_found(&mut self, found: Found) {
        let is_listed = |location: &Location| found.translations.iter().any(|(listed, _)| listed == location);
        let list = || found.translations.iter();
        // What is in the game, then another state of it, another version of it, or something that can be read.
        let distance = |(location, info): &&(Location, Result<Info, Error>)| {
            let Ok(info) = info else { return 4 };
            match installed(&found.state) {
                Some(other) if other.translation == *info && other.source.as_ref() == Some(&location.path) => 0,
                Some(other) if is_same_version(info, &other.translation) => 1,
                Some(other) if is_same(info, &other.translation) => 2,
                _ => 3,
            }
        };
        // What came after this look began is for the next one.
        let is_late = self.stale;
        let added = self.added.take_if(|_| !is_late);
        self.selected = added
            .and_then(|path| {
                list().map(|(location, _)| location).find(|location| location.path.starts_with(&path)).cloned()
            })
            .or_else(|| self.selected.take().filter(is_listed))
            .or_else(|| list().min_by_key(distance).map(|(location, _)| location.clone()));
        self.reports.retain(|location, _| is_listed(location));
        // What kept a check from ending may be gone.
        let is_done = |location: &Location| matches!(self.reports.get(location), Some(Ok(_)));
        self.checked.retain(|location, seen| seen.is_some() && is_done(location));
        self.found = Some(found);
    }

    /// Uses what the player chose.
    pub fn chosen(&mut self, choice: Choice, path: PathBuf) {
        match choice {
            Choice::Game => match Game::open(&path) {
                Ok(game) => self.set_game(&game),
                Err(error) => self.notice = Some(Notice::Failed(error)),
            },
            Choice::Translation | Choice::Folder => {
                if let Err(error) = self.take(path) {
                    self.notice = Some(Notice::Failed(error));
                }
            }
            Choice::Export | Choice::Picture => {
                let Some(studio) = &mut self.studio else { return };
                if choice == Choice::Picture {
                    studio.replace_chosen(&path);
                } else if let Some(file) = studio.export(&path) {
                    self.exported = Some((studio.folder().to_owned(), Location::of_a_file(file)));
                }
            }
        }
    }

    /// What was dropped on the window, or opened with the program.
    pub fn receive(&mut self, dropped: Vec<PathBuf>) {
        if dropped.is_empty() {
            return;
        }
        let is_behind = self.dialog.is_some();
        match self.open_studio() {
            None => {
                // A dialog would hide where they go.
                if let Some(dialog) = self.dialog.take() {
                    self.keep_what_was_written(dialog);
                }
                let mut failure = None;
                for path in dropped {
                    if let Err(error) = self.take(path.clone()) {
                        // Without a game, the page asks for its folder.
                        let is_for_the_game = self.game().is_none() && path.is_dir();
                        let about_the_game = is_for_the_game.then(|| Game::open(&path).err()).flatten();
                        failure.get_or_insert(about_the_game.unwrap_or(error));
                    }
                }
                // What is said last is what shows.
                if let Some(error) = failure {
                    self.notice = Some(Notice::Failed(error));
                }
            }
            Some(studio) if studio.part == Part::Pictures && !is_behind => studio.drop_pictures(&dropped),
            Some(_) => {}
        }
    }

    /// A new translation that was not created comes back the next time as it was left.
    pub fn keep_what_was_written(&mut self, closed: Dialog) {
        if let Dialog::New(form) = closed {
            self.form = Some(form);
        }
    }

    /// A file or a folder that someone chose or dropped: a translation, or the game.
    fn take(&mut self, path: PathBuf) -> Result<(), Error> {
        let (found, game) = (find_translations(&path), Game::open(&path));
        // A translation can be inside the folder of a game: only this folder itself chooses the game.
        if let Ok(game) = &game
            && (found.is_err() || game.root().starts_with(&path))
        {
            self.set_game(game);
        }
        match (found, game) {
            (Ok(_), _) => self.add(path),
            (Err(_), Ok(_)) => {}
            (Err(error), Err(_)) => return Err(error),
        }
        Ok(())
    }

    fn set_game(&mut self, game: &Game) {
        self.config.change(|config| config.game = Some(game.root().to_owned()));
        self.notice = None;
        self.stale = true;
    }

    fn add(&mut self, path: PathBuf) {
        self.config.add(&path);
        self.added = Some(path);
        self.notice = None;
        self.stale = true;
    }

    /// Whether nothing is running nor about to.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        let is_waiting = self.task.is_some() || self.asked.is_some() || self.exported.is_some();
        !is_waiting && !self.stale && self.to_check().is_none()
    }

    /// Installs a translation, once the player knows what it does to the videos.
    fn install(&mut self, ctx: &Context, translation: Location, info: Info) {
        if self.report(&translation).is_some_and(|report| report.as_ref().is_ok_and(Report::has_lines)) {
            self.open_dialog(ctx, Dialog::Videos { translation: Some((translation, info)), way: self.config.way });
        } else {
            self.install_this_way(translation, info);
        }
    }

    fn install_this_way(&mut self, translation: Location, info: Info) {
        if let Some(game) = self.game().cloned() {
            self.ask(Job::Install(game, translation, info, self.config.way));
        }
    }

    /// Leaves the studio, and installs what was written there.
    fn install_the_project(&mut self) {
        self.leave();
        let is_whole = |studio: &&Studio| studio.is_saved() && !studio.holds_a_picture();
        if let Some(project) = self.studio.as_ref().filter(is_whole).map(|studio| &studio.project) {
            let (location, info) = (Location::new(project.folder().to_owned()), project.info().clone());
            self.selected = Some(location.clone());
            self.install_this_way(location, info);
        }
    }

    pub fn act(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::Select(translation) => {
                self.selected = Some(translation);
                self.notice.take_if(|notice| matches!(notice, Notice::Forgotten { .. }));
                // The arrows go on from there.
                if let Some(list) = ctx.data(|data| data.get_temp::<Id>(list_of_translations())) {
                    ctx.memory_mut(|memory| memory.request_focus(list));
                }
            }
            Action::Install => {
                let selection = self.selection().map(|(location, info)| (location.clone(), info.clone()));
                let Some((translation, info)) = selection else { return };
                match self.other_language(&info) {
                    Some(game) => {
                        self.open_dialog(ctx, Dialog::OtherLanguage { translation: (translation, info), game });
                    }
                    None => self.install(ctx, translation, info),
                }
            }
            Action::InstallAnyway(translation, info) => self.install(ctx, translation, info),
            Action::InstallThisWay(translation, way) => {
                if way != self.config.way {
                    self.config.change(|config| config.way = way);
                }
                match translation {
                    Some((translation, info)) => self.install_this_way(translation, info),
                    None => self.install_the_project(),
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
                self.task.take_if(|task| task.is_a_download());
            }
            Action::Choose(choice) => self.choice = Some(choice),
            Action::Review => self.open_dialog(ctx, Dialog::Problems),
            Action::Forget(path) => {
                let (mut places, mut count) = match self.notice.take() {
                    Some(Notice::Forgotten { places, count }) => (places, count),
                    _ => (Vec::new(), 0),
                };
                count += self.leaving_with(&path);
                self.config.change(|config| {
                    places.extend(config.translations.extract_if(.., |added| path.starts_with(added)));
                });
                self.notice = Some(Notice::Forgotten { places, count });
                self.stale = true;
            }
            Action::Remember(places) => places.into_iter().for_each(|place| self.add(place)),
            Action::Open(path) => system::open_folder(&path),
            Action::Speak(language) => {
                self.language = language;
                self.config.change(|config| config.language = Some(language));
            }
            Action::Dismiss => self.notice = None,
            Action::New => {
                let form = self.form.take().unwrap_or_else(Form::blank);
                self.open_dialog(ctx, Dialog::New(form));
            }
            Action::Create(info) => {
                if let Some(game) = self.game().cloned() {
                    let draft = self.config.new_draft(&info);
                    self.config.forget_files(&draft);
                    self.ask(Job::Create(game, draft, info));
                }
            }
            Action::Unpack(file, info) => {
                if let Some(game) = self.game().cloned() {
                    // The dialog said that the other draft stays in the list.
                    if let Some((draft, _)) = self.draft_of(&file, &info) {
                        self.config.add(&draft.path);
                    }
                    let draft = self.config.new_draft(&info);
                    self.config.forget_files(&draft);
                    self.add_file(&draft, &file);
                    self.ask(Job::Unpack(game, file, draft));
                }
            }
            Action::Edit(file) if !file.is_folder() => {
                let known = self.translations().iter().find(|(location, _)| *location == file);
                let Some(info) = known.and_then(|(_, info)| info.as_ref().ok()).cloned() else { return };
                let Some((draft, theirs)) = self.draft_of(&file, &info) else {
                    return self.act(ctx, Action::Unpack(file, info));
                };
                // The draft has what the file has, and maybe more.
                let order = if theirs.version == info.version {
                    Some(Ordering::Equal)
                } else {
                    compare(&theirs.version, &info.version)
                };
                let has_it_all = match order {
                    Some(Ordering::Greater) => true,
                    Some(Ordering::Equal) => !self.config.has_other_files(&draft.path, self.content_of(&file)),
                    Some(Ordering::Less) | None => false,
                };
                if has_it_all {
                    self.act(ctx, Action::Edit(draft));
                } else {
                    self.open_dialog(ctx, Dialog::OtherDraft { draft: (draft, theirs), file: (file, info) });
                }
            }
            Action::GoOn(draft, file) => {
                // The same version of the same file does not ask again.
                self.add_file(&draft.path, &file);
                self.act(ctx, Action::Edit(draft));
            }
            Action::Edit(draft) => {
                if !self.translations().iter().any(|(location, _)| *location == draft) {
                    self.add(draft.path.clone());
                }
                // The texts come from the game: the ones of another game are to be read.
                let is_same_game = |project: &Project| self.game().is_none_or(|game| game == project.game());
                let is_open = |studio: &Studio| studio.folder() == draft.path && is_same_game(&studio.project);
                if self.studio.as_ref().is_some_and(is_open) {
                    self.is_in_studio = true;
                } else if let Some(game) = self.game().cloned() {
                    self.ask(Job::Edit(game, draft.path.clone()));
                }
                // On the way back, what can be installed is what was written, and not the file that it comes from.
                self.selected = Some(draft);
                self.notice.take_if(|notice| matches!(notice, Notice::Installed));
            }
            Action::Leave => self.leave(),
            Action::InstallProject => {
                if self.studio.as_ref().is_some_and(|studio| studio.videos.has_accepted_lines()) {
                    self.open_dialog(ctx, Dialog::Videos { translation: None, way: self.config.way });
                } else {
                    self.install_the_project();
                }
            }
            Action::Details | Action::Notes | Action::Agent | Action::Discord => self.act_in_studio(ctx, &action),
            Action::ShowOnDiscord(is_wanted) => self.config.change(|config| config.hides_from_discord = !is_wanted),
            Action::About => self.open_dialog(ctx, Dialog::About(None)),
            Action::Look => self.update = Update::look(ctx, Duration::ZERO),
            Action::Hear(volume) => self.config.change(|config| config.set_volume(volume)),
            Action::HearOn(output) => self.config.change(|config| config.output = output),
            Action::Follow(is_wanted) => self.config.change(|config| config.ignores_updates = !is_wanted),
            Action::Update => {
                if let (Update::Out(release), Some(program)) = (&self.update, &self.program) {
                    self.ask(Job::Update(release.clone(), program.clone()));
                }
            }
            Action::Restart => {
                if let Update::InPlace { program, .. } = &self.update {
                    self.next = Some(program.clone());
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Action::Browse(page) => ctx.open_url(OpenUrl::new_tab(page)),
            Action::SaveAndQuit | Action::Quit => {
                self.gives_up = matches!(action, Action::Quit);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// The draft of the translation of a file: the one of the same version, or made from this file, if there are
    /// several. It may have left the list.
    fn draft_of(&self, file: &Location, info: &Info) -> Option<(Location, Info)> {
        let content = self.content_of(file);
        let distance = |(draft, theirs): &(Location, Info)| {
            (theirs.version != info.version, self.config.has_other_files(&draft.path, content))
        };
        let listed = self.translations().iter().filter(|(location, _)| location.is_folder());
        let listed = listed.filter_map(|(location, theirs)| Some((location.clone(), theirs.as_ref().ok()?.clone())));
        let listed = listed.filter(|(_, theirs)| is_same(info, theirs)).min_by_key(distance);
        let forgotten = || task::drafts(&self.config).filter(|(_, theirs)| is_same(info, theirs)).min_by_key(distance);
        listed.or_else(forgotten)
    }

    /// Remembers that a draft has what a file has.
    fn add_file(&mut self, draft: &Path, file: &Location) {
        if let Some(content) = self.content_of(file).map(str::to_owned) {
            self.config.add_file(draft, &content);
        }
    }

    fn act_in_studio(&mut self, ctx: &Context, action: &Action) {
        let Some(studio) = &mut self.studio else { return };
        match action {
            Action::Details => {
                let form = Form::of(studio.details());
                studio.open_details(form.written());
                self.open_dialog(ctx, Dialog::Details(form));
            }
            Action::Notes => match studio.open_notes() {
                Ok(()) => self.open_dialog(ctx, Dialog::Notes),
                Err(error) => studio.tell(Message::Failed(error)),
            },
            Action::Agent => self.open_dialog(ctx, Dialog::Agent),
            Action::Discord => self.open_dialog(ctx, Dialog::Discord),
            _ => {}
        }
    }

    fn open_dialog(&mut self, ctx: &Context, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.opener = ctx.memory(Memory::focused);
    }

    /// After a dialog, the translator goes on writing, and the others are back on the button that opened it.
    pub fn give_back_the_keyboard(&mut self, ctx: &Context) {
        let Some(opener) = self.opener.take() else { return };
        match self.open_studio() {
            Some(studio) if matches!(studio.part, Part::Texts(_)) => studio.take_the_keyboard(),
            _ => ctx.memory_mut(|memory| memory.request_focus(opener)),
        }
    }

    /// The keyboard never stays on something that left the window: the list takes it, where Enter does nothing.
    pub fn catch_the_keyboard(&mut self, ctx: &Context) {
        let now_on = ctx.memory(Memory::focused);
        let has_it = now_on.is_some();
        // egui takes it away when the mouse is released. In the studio, whoever clicks next to the text goes on writing.
        let is_a_click = !self.is_in_studio && ctx.input(|input| input.pointer.any_click());
        let is_left = is_a_click || ctx.input(|input| input.pointer.any_pressed() || input.key_pressed(Key::Tab));
        self.is_keyboard_lost = !has_it && !is_left && (self.is_keyboard_lost || self.had_the_keyboard);
        self.had_the_keyboard = has_it;
        let last_on = self.last_on;
        self.last_on = now_on.or(last_on);
        if !self.is_keyboard_lost || self.dialog.is_some() {
            return;
        }
        if let Some(studio) = self.open_studio() {
            studio.takes_focus = true;
            return;
        }
        let (button, list) =
            ctx.data(|data| (data.get_temp::<(Id, bool)>(main_button()), data.get_temp::<Id>(list_of_translations())));
        // The main button only takes back what it had, or what no list can take.
        let place = match (button, list) {
            (Some((button, is_ready)), _) if last_on == Some(button) => is_ready.then_some(button),
            (_, Some(list)) => Some(list),
            (Some((button, is_ready)), None) => is_ready.then_some(button),
            (None, None) => None,
        };
        if let Some(place) = place {
            ctx.memory_mut(|memory| memory.request_focus(place));
        }
    }

    /// Goes back to the translations, unless a text or a picture could not be saved: the studio says why.
    fn leave(&mut self) {
        if let Some(studio) = self.open_studio() {
            studio.save_and_tell();
            self.is_in_studio = studio.is_holding() || !studio.is_saved();
            self.stale = true;
            self.remember_place();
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
            let file = self.studio.as_ref().map_or_default(|studio| studio.project.file_name());
            self.chooser = Some(Chooser::open(choice, self.language.choice(choice), &file, ctx, window));
        }
    }
}

/// Where the main button of the page leaves its id.
pub fn main_button() -> Id {
    Id::unique("main button")
}

/// Where the list of the translations leaves its id.
pub fn list_of_translations() -> Id {
    Id::unique("list of the translations")
}

fn installed(state: &State) -> Option<&Installed> {
    match state {
        State::Translated(installed) | State::Incomplete(Some(installed)) => Some(installed),
        State::Original | State::Incomplete(None) => None,
    }
}

/// Whether two translations are two versions of the same one. The texts of one that starts from another language of the
/// game are not the same.
pub fn is_same(a: &Info, b: &Info) -> bool {
    (&a.name, &a.language, a.edition) == (&b.name, &b.language, b.edition)
}

pub fn is_same_version(a: &Info, b: &Info) -> bool {
    is_same(a, b) && a.version == b.version
}

/// Compares two versions number by number: `0.10` comes after `0.9`. Some versions are made of words.
pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let numbers = |version: &str| {
        let parts = version.trim_start_matches('v').split('.').map(|part| part.parse::<u32>().ok());
        let mut numbers = parts.collect::<Option<Vec<_>>>()?;
        numbers.truncate(numbers.iter().rposition(|&number| number > 0).map_or(0, |last| last + 1));
        Some(numbers)
    };
    Some(numbers(a)?.cmp(&numbers(b)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert_eq!(compare("0.10", "0.9"), Some(Ordering::Greater));
        assert_eq!(compare("v1.0", "1"), Some(Ordering::Equal));
        assert_eq!(compare("0.7", "1.0-beta"), None);
    }

    #[test]
    fn a_translation_starts_from_one_version_of_the_game() {
        let info = Info { name: "Esperanto".into(), language: "eo".into(), version: "1".into(), ..Info::default() };
        let next = Info { version: "2".into(), ..info.clone() };
        assert!(is_same(&info, &next) && !is_same_version(&info, &next));
        let japanese = Info { edition: Edition::Japanese, ..info.clone() };
        assert!(!is_same(&info, &japanese));
    }
}
