//! The studio: a translation open to be written, and what the game makes of it.

mod gallery;
mod pictures;
mod texts;
mod view;
mod viewer;

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{Color32, Context, TextureHandle, TextureOptions};
use sgp_engine::{Coverage, Error, Game, Info, Kept, Line, Place, Preview, ProblemKind, Project, Result};

use self::gallery::{Gallery, Wanted as WantedPictures};
pub use self::view::{BAR, GLASS, View, state};
use self::viewer::{Drawn, Lit, Subject, Viewer};
use crate::config::Turns;

/// Time without a change before the texts are saved, in seconds.
const PAUSE: f64 = 1.5;
/// Time between two looks at the files: an agent or another editor may be writing in them.
const LOOK: f64 = 1.5;

/// What the studio works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Texts,
    Pictures,
}

/// The texts to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    ToDo,
    ToReview,
    Problems,
}

/// How far a file is, and what is left to look at in it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub coverage: Coverage,
    pub to_review: usize,
    pub wrong: usize,
}

/// Files of the same chapter, or a file on its own.
#[derive(Debug, PartialEq, Eq)]
pub struct Chapter {
    /// Folder of the files, for the chapters of the story.
    pub folder: Option<String>,
    pub files: Vec<usize>,
}

/// How the last action went, when it does not show elsewhere.
#[derive(Debug)]
pub enum Message {
    Failed(Error),
    /// The folder cannot be read. This leaves by itself once it can.
    Unread(Error),
    /// Something that was typed is not on the disk. `Studio::unsaved` tells why.
    NotSaved,
    /// The translation could not go in a `.zip` file.
    NotExported(Error),
    /// A picture cannot take the place of the one of the game.
    Refused(ProblemKind),
    /// Several pictures cannot take the place of one.
    TooManyPictures,
    /// A file was written.
    Written(PathBuf),
    /// The picture of the game is back, or another one came, in the place of this one.
    Removed(Kept),
    Replaced(Kept),
    /// This one could not come back. It is nowhere else.
    NotPutBack(Kept, Error),
}

/// What the translators write for themselves, while it is on the screen or not saved yet.
struct Notes {
    text: String,
    /// What the file had the last time.
    known: String,
}

pub struct Studio {
    pub project: Project,
    pub tab: Tab,
    pub chapters: Vec<Chapter>,
    /// The chapter whose files are listed.
    pub open_chapter: Option<usize>,
    /// The list of files is open.
    pub is_choosing: bool,
    pub filter: Filter,
    /// What is looked for in the whole game.
    pub words: String,
    /// The texts of the list.
    pub rows: Vec<Place>,
    /// The text being translated.
    pub current: Place,
    /// The list has to show the current text.
    pub is_away: bool,
    /// The keyboard goes to the translation, or to the list of pictures.
    pub takes_focus: bool,
    pub gallery: Gallery,
    /// The screen shows the translation, and not the official text.
    pub is_translated: bool,
    /// The screen takes the whole window.
    pub is_large: bool,
    pub stage: Stage,
    pub message: Option<Message>,
    /// Why the texts or the notes could not be saved the last time.
    pub unsaved: Option<Error>,
    /// The folder could not be read the last time.
    is_unread: bool,
    notes: Option<Notes>,
    turns: Turns,
    files: Vec<Progress>,
    /// Goes up with each change of the texts.
    revision: u64,
    now: f64,
    /// When the last change that is not saved was made.
    changed: Option<f64>,
    looked: f64,
}

impl Studio {
    pub fn new(ctx: &Context, game: &Game, project: Project, turns: Turns) -> Self {
        let now = ctx.input(|input| input.time);
        let mut studio = Self {
            tab: Tab::Texts,
            chapters: chapters(&project),
            open_chapter: None,
            is_choosing: false,
            filter: Filter::All,
            words: String::new(),
            rows: Vec::new(),
            current: Place { file: 0, line: 0 },
            is_away: true,
            takes_focus: true,
            gallery: Gallery::default(),
            is_translated: true,
            is_large: false,
            stage: Stage::new(ctx, game),
            message: None,
            unsaved: None,
            is_unread: false,
            notes: None,
            turns,
            files: (0..project.documents().len()).map(|file| progress(&project, file)).collect(),
            project,
            revision: 0,
            now,
            changed: None,
            looked: now,
        };
        studio.current = studio.first_to_do();
        studio.list();
        studio
    }

    /// The first text without a translation, or the first of all.
    fn first_to_do(&self) -> Place {
        let mut places = (0..self.files.len()).flat_map(|file| places(&self.project, file));
        places.find(|&place| self.is_to_do(place)).unwrap_or(Place { file: 0, line: 0 })
    }

    /// Whether a text has no translation, and can have one.
    fn is_to_do(&self, place: Place) -> bool {
        self.project.line(place).translation.is_empty() && !self.is_unreadable(place.file)
    }

    /// Whether someone has to repair a file before anything can be written in it.
    pub fn is_unreadable(&self, file: usize) -> bool {
        self.project.documents()[file].error.is_some()
    }

    /// What tells the current text the next time that the translation is open: its file and its number.
    pub fn bookmark(&self) -> (&str, usize) {
        (&self.project.documents()[self.current.file].name, self.current.line)
    }

    pub fn go_back_to(&mut self, file: &str, line: usize) {
        if let Some(file) = self.project.file(file).filter(|&file| line < self.project.documents()[file].lines.len()) {
            self.select(Place { file, line });
        }
    }

    /// Translated part of the game, from 0 to 1.
    pub fn share(&self) -> f64 {
        self.sum(0..self.files.len()).coverage.share()
    }

    /// Whether there is something to install.
    pub fn has_content(&self) -> bool {
        self.share() > 0.0 || self.project.has_pictures()
    }

    /// How far some files are together.
    pub fn sum(&self, files: impl IntoIterator<Item = usize>) -> Progress {
        files.into_iter().map(|file| self.files[file]).fold(Progress::default(), |sum, file| Progress {
            coverage: Coverage {
                translated: sum.coverage.translated + file.coverage.translated,
                total: sum.coverage.total + file.coverage.total,
            },
            to_review: sum.to_review + file.to_review,
            wrong: sum.wrong + file.wrong,
        })
    }

    /// Follows the files and the drawings.
    pub fn update(&mut self, ctx: &Context) {
        self.now = ctx.input(|input| input.time);
        for (name, result) in self.stage.receive() {
            self.gallery.keep(ctx, name, result);
        }
        if self.changed.is_some_and(|changed| self.now >= changed + PAUSE) {
            self.save();
        }
        if self.now >= self.looked + LOOK {
            self.look();
        }
        let next = self.changed.map_or(f64::MAX, |changed| changed + PAUSE).min(self.looked + LOOK);
        ctx.request_repaint_after(Duration::from_secs_f64((next - self.now).max(0.01)));
    }

    /// Reads what another program wrote.
    fn look(&mut self) {
        self.looked = self.now;
        let found = self.project.refresh();
        let was_unread = std::mem::replace(&mut self.is_unread, found.is_err());
        match found {
            Ok(true) => self.renew(),
            Ok(false) => {}
            // Told once, and never in the place of what could not be saved.
            Err(error) if !was_unread && self.unsaved.is_none() => self.message = Some(Message::Unread(error)),
            Err(_) => {}
        }
        if !self.is_unread {
            self.message.take_if(|message| matches!(message, Message::Unread(_)));
        }
        // What could not be saved is tried again, and the notes of an agent show.
        if self.changed.is_none() {
            self.save();
        }
    }

    /// Everything may have changed.
    fn renew(&mut self) {
        self.files = (0..self.files.len()).map(|file| progress(&self.project, file)).collect();
        self.revision += 1;
        self.list();
        if let Err(error) = self.gallery.renew(&self.project) {
            self.message = Some(Message::Failed(error));
        }
    }

    pub fn is_saved(&self) -> bool {
        !self.project.is_changed() && self.notes.as_ref().is_none_or(|notes| notes.text == notes.known)
    }

    pub fn save(&mut self) {
        self.changed = None;
        if self.is_saved() && self.notes.is_none() {
            return;
        }
        let _turn = self.turns.texts();
        let notes = self.save_notes();
        let was_told = self.unsaved.is_some();
        self.unsaved = self.project.save().and(notes).err();
        // The message comes with the first failure only, and leaves once everything is saved.
        match (&self.unsaved, was_told) {
            (Some(_), false) => self.message = Some(Message::NotSaved),
            (None, true) => _ = self.message.take_if(|message| matches!(message, Message::NotSaved)),
            _ => {}
        }
    }

    /// The same for someone who waits for it: the message comes again.
    pub fn save_and_tell(&mut self) {
        self.unsaved = None;
        self.save();
    }

    /// Reads the notes, unless some are still to be saved.
    pub fn open_notes(&mut self) -> Result<()> {
        if self.notes.is_none() {
            let known = self.project.notes()?;
            self.notes = Some(Notes { text: known.clone(), known });
        }
        Ok(())
    }

    pub fn notes(&self) -> &str {
        self.notes.as_ref().map_or("", |notes| &notes.text)
    }

    pub fn write_notes(&mut self, text: String) {
        if let Some(notes) = &mut self.notes {
            notes.text = text;
            self.changed = Some(self.now);
        }
    }

    /// The notes leave the screen. They stay here if they cannot be saved.
    pub fn close_notes(&mut self) {
        self.save();
        self.notes.take_if(|notes| notes.text == notes.known);
    }

    /// Takes what an agent wrote in the notes, and saves what was typed here.
    fn save_notes(&mut self) -> Result<()> {
        let Some(notes) = &mut self.notes else { return Ok(()) };
        let found = self.project.notes()?;
        if notes.text == notes.known {
            notes.text.clone_from(&found);
        } else if let Some(added) = found.strip_prefix(notes.known.trim_end()).filter(|_| found != notes.known) {
            notes.text = format!("{}{added}", notes.text.trim_end());
        }
        if notes.text != found {
            self.project.set_notes(&notes.text)?;
        }
        notes.known.clone_from(&notes.text);
        Ok(())
    }

    pub fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.is_away = true;
        self.takes_focus = true;
        if tab == Tab::Pictures
            && let Err(error) = self.gallery.open(&self.project)
        {
            self.message = Some(Message::Failed(error));
        }
    }

    /// Lists the texts again.
    fn list(&mut self) {
        let rows = if self.is_searching() {
            self.project.search(&self.words)
        } else {
            places(&self.project, self.current.file).collect()
        };
        self.rows = rows.into_iter().filter(|&place| self.is_wanted(place)).collect();
    }

    /// Whether the filter keeps a text.
    fn is_wanted(&self, place: Place) -> bool {
        let line = self.project.line(place);
        match self.filter {
            Filter::All => true,
            Filter::ToDo => self.is_to_do(place),
            Filter::ToReview => line.is_draft,
            // The first text of an unreadable file stands for all of it.
            Filter::Problems => line.problem.is_some() || place.line == 0 && self.is_unreadable(place.file),
        }
    }

    /// The texts that the filter keeps in the other files: how many there are, and in how many files.
    pub fn wanted_elsewhere(&self) -> (usize, usize) {
        let files = (0..self.files.len()).filter(|&file| file != self.current.file);
        let counts = files.map(|file| places(&self.project, file).filter(|&place| self.is_wanted(place)).count());
        counts.filter(|&count| count > 0).fold((0, 0), |(texts, files), count| (texts + count, files + 1))
    }

    pub fn is_searching(&self) -> bool {
        !self.words.trim().is_empty()
    }

    /// Looks for the words written in the search field.
    pub fn search(&mut self) {
        self.is_choosing = false;
        self.is_away = true;
        self.list();
    }

    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.is_away = true;
        self.list();
    }

    /// Lists the texts of a file, and starts with the first one to translate.
    pub fn open_file(&mut self, file: usize) {
        self.is_choosing = false;
        self.words.clear();
        let lines = &self.project.documents()[file].lines;
        let line = lines.iter().position(|line| line.translation.is_empty()).unwrap_or(0);
        self.select(Place { file, line });
        self.list();
    }

    pub fn select(&mut self, place: Place) {
        let is_elsewhere = place.file != self.current.file;
        if is_elsewhere {
            self.save();
        }
        self.current = place;
        self.is_away = true;
        self.takes_focus = true;
        if is_elsewhere && !self.is_searching() {
            self.list();
        }
    }

    /// The same for the arrows, which stay in the list.
    pub fn browse(&mut self, place: Place) {
        self.select(place);
        self.takes_focus = false;
    }

    /// Goes to the next text of the list, or to the previous one.
    pub fn step(&mut self, is_forward: bool) {
        if let Some(next) = self.next(is_forward) {
            self.select(next);
        }
    }

    /// The next text of the list. After the last one come the other files, up to a text that the filter keeps.
    pub fn next(&self, is_forward: bool) -> Option<Place> {
        let is_next = |place: &&Place| if is_forward { **place > self.current } else { **place < self.current };
        let next = if is_forward { self.rows.iter().find(is_next) } else { self.rows.iter().rfind(is_next) };
        if next.is_some() || self.is_searching() {
            return next.copied();
        }
        let is_wanted = |place: &Place| self.is_wanted(*place);
        if is_forward {
            let files = self.current.file + 1..self.files.len();
            files.flat_map(|file| places(&self.project, file)).find(is_wanted)
        } else {
            let files = (0..self.current.file).rev();
            files.flat_map(|file| places(&self.project, file).rev()).find(is_wanted)
        }
    }

    /// Goes to the first text that the filter keeps, wherever it is in the game.
    pub fn go_to_wanted(&mut self) {
        let next = self.next(true).or_else(|| {
            let mut places = (0..self.files.len()).flat_map(|file| places(&self.project, file));
            places.find(|&place| self.is_wanted(place))
        });
        if let Some(next) = next {
            self.select(next);
        }
    }

    /// Changes a translation.
    pub fn write(&mut self, place: Place, translation: &str, is_draft: bool) {
        if let Err(error) = self.project.write(place, translation, is_draft) {
            self.message = Some(Message::Failed(error));
        }
        self.files[place.file] = progress(&self.project, place.file);
        self.revision += 1;
        self.changed = Some(self.now);
    }

    /// The current text is good, even if it was to be reviewed: on to the next one.
    pub fn accept(&mut self) {
        let line = self.project.line(self.current);
        if line.is_draft {
            let translation = line.translation.clone();
            self.write(self.current, &translation, false);
        }
        self.step(true);
    }

    /// Asks for what the screen has to show, as large as its place on the window.
    fn show_on_screen(&mut self, room: (usize, usize)) {
        let subject = match (self.tab, self.gallery.current()) {
            (Tab::Texts, _) => Shown::Text(self.current),
            (Tab::Pictures, Some(picture)) => Shown::Picture(picture.name.clone()),
            (Tab::Pictures, None) => return,
        };
        let (is_translated, revision) = (self.is_translated, self.revision);
        let project = &mut self.project;
        self.stage.show(&Wanted { subject, is_translated, revision, room }, |subject| match subject {
            Shown::Text(place) => project.preview(*place, is_translated),
            Shown::Picture(name) => Ok(project.preview_of(name, is_translated)),
        });
    }

    /// Asks for the thumbnail of a picture, once.
    fn ask_for_thumbnail(&self, name: &str, room: (usize, usize)) {
        if !self.stage.viewer.is_waiting_for(name) {
            self.stage.viewer.draw(Subject::Thumbnail(name.to_owned()), self.project.preview_of(name, true), room);
        }
    }

    /// Puts a PNG file in the place of the selected picture.
    pub fn replace_picture(&mut self, file: &Path) {
        self.save();
        self.change_picture(|project, name| {
            let kept = project.keep_picture(name)?;
            Ok(match project.import_picture(name, file)? {
                Ok(()) => kept.map(Message::Replaced),
                Err(problem) => Some(Message::Refused(problem)),
            })
        });
    }

    /// The same for what was dropped on the window.
    pub fn drop_pictures(&mut self, files: &[PathBuf]) {
        match files {
            [] => {}
            [file] => self.replace_picture(file),
            _ => self.message = Some(Message::TooManyPictures),
        }
    }

    /// Goes back to the picture of the game.
    pub fn remove_picture(&mut self) {
        self.change_picture(|project, name| {
            let kept = project.keep_picture(name)?;
            project.remove_picture(name)?;
            Ok(kept.map(Message::Removed))
        });
    }

    /// Puts back the picture that has just left.
    pub fn put_back(&mut self) {
        let Some(Message::Removed(kept) | Message::Replaced(kept) | Message::NotPutBack(kept, _)) = self.message.take()
        else {
            return;
        };
        self.gallery.select_named(&kept.picture);
        self.change_picture(|project, _| {
            let result = project.put_back(&kept);
            Ok(result.err().map(|error| Message::NotPutBack(kept, error)))
        });
    }

    /// Changes what takes the place of the selected picture, then says how it went.
    fn change_picture(&mut self, change: impl FnOnce(&mut Project, &str) -> Result<Option<Message>>) {
        let Some(name) = self.gallery.current().map(|picture| picture.name.clone()) else { return };
        let turn = self.turns.texts();
        self.message = change(&mut self.project, &name).unwrap_or_else(|error| Some(Message::Failed(error)));
        drop(turn);
        self.gallery.forget(&name);
        self.renew();
    }

    /// Saves the selected picture as a model to draw another one from.
    pub fn export_picture(&mut self) {
        let Some(picture) = self.gallery.current() else { return };
        self.message = Some(match self.project.export_picture(&picture.name, self.is_translated) {
            Ok(path) => Message::Written(path),
            Err(error) => Message::Failed(error),
        });
    }

    /// Puts the translation in a `.zip` file for the players.
    pub fn export(&mut self, file: &Path) {
        self.save();
        if self.is_saved() {
            self.message = Some(match self.project.pack(file) {
                Ok(()) => Message::Written(file.to_owned()),
                Err(error) => Message::NotExported(error),
            });
        }
    }

    pub fn set_info(&mut self, info: Info) -> Result<()> {
        let _turn = self.turns.texts();
        self.project.set_info(info)
    }

    pub fn folder(&self) -> &Path {
        self.project.folder()
    }

    /// Whether everything that was asked for is on the screen.
    #[cfg(test)]
    pub fn is_drawn(&self) -> bool {
        self.stage.drawn == self.stage.asked && self.stage.asked > 0 && !self.stage.viewer.is_busy()
    }
}

/// What the screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Shown {
    Text(Place),
    Picture(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    subject: Shown,
    is_translated: bool,
    /// The state of the texts.
    revision: u64,
    room: (usize, usize),
}

/// The simulated screen of the game.
pub struct Stage {
    ctx: Context,
    game: Game,
    viewer: Viewer,
    wanted: Option<Wanted>,
    /// Number of the last request, then of the last picture.
    asked: u64,
    drawn: u64,
    picture: Option<Picture>,
    failure: Option<Error>,
}

/// What is on the screen.
struct Picture {
    texture: TextureHandle,
    /// Color of the light that it gives.
    light: Color32,
    /// A text alone, without the screen around it.
    is_page: bool,
}

impl Stage {
    fn new(ctx: &Context, game: &Game) -> Self {
        Self {
            ctx: ctx.clone(),
            game: game.clone(),
            viewer: Viewer::start(ctx, game),
            wanted: None,
            asked: 0,
            drawn: 0,
            picture: None,
            failure: None,
        }
    }

    /// Asks for a picture, unless it is the one that was asked for last.
    fn show(&mut self, wanted: &Wanted, preview: impl FnOnce(&Shown) -> Result<Preview>) {
        if self.wanted.as_ref() == Some(wanted) {
            return;
        }
        self.wanted = Some(wanted.clone());
        self.asked += 1;
        match preview(&wanted.subject) {
            Ok(preview) => {
                let room = preview.page().map_or(wanted.room, |page| self.room_of_a_page(page, wanted.room.0));
                self.viewer.draw(Subject::Screen(self.asked), preview, room);
            }
            Err(error) => {
                self.failure = Some(error);
                self.drawn = self.asked;
            }
        }
    }

    /// A text alone has the letters of a screen 960 points wide, or smaller ones if its lines are too long.
    fn room_of_a_page(&self, (width, height): (usize, usize), room: usize) -> (usize, usize) {
        let scale = (0.5 * self.ctx.pixels_per_point()).min(room as f32 / width as f32);
        ((width as f32 * scale).round() as usize, (height as f32 * scale).ceil() as usize)
    }

    /// Takes what was drawn. The thumbnails are for someone else.
    fn receive(&mut self) -> Vec<(String, Result<Lit>)> {
        let Some(drawn) = self.viewer.drawn() else {
            self.viewer = Viewer::start(&self.ctx, &self.game);
            self.drawn = self.asked;
            return Vec::new();
        };
        let mut thumbnails = Vec::new();
        for Drawn { subject, result } in drawn {
            let number = match subject {
                Subject::Screen(number) => number,
                Subject::Thumbnail(name) => {
                    thumbnails.push((name, result));
                    continue;
                }
            };
            self.drawn = number;
            match result {
                Ok(Lit { image, light, is_page }) => {
                    self.failure = None;
                    if let Some(picture) = &mut self.picture {
                        picture.texture.set(image, TextureOptions::LINEAR);
                        (picture.light, picture.is_page) = (light, is_page);
                    } else {
                        let texture = self.ctx.load_texture("screen", image, TextureOptions::LINEAR);
                        self.picture = Some(Picture { texture, light, is_page });
                    }
                }
                Err(error) => self.failure = Some(error),
            }
        }
        thumbnails
    }
}

fn progress(project: &Project, file: usize) -> Progress {
    let count =
        |is_counted: fn(&Line) -> bool| project.documents()[file].lines.iter().filter(|line| is_counted(line)).count();
    Progress {
        coverage: project.coverage(file),
        to_review: count(|line| line.is_draft),
        wrong: count(|line| line.problem.is_some()) + usize::from(project.documents()[file].error.is_some()),
    }
}

/// The texts of a file.
fn places(project: &Project, file: usize) -> impl DoubleEndedIterator<Item = Place> + use<> {
    (0..project.documents()[file].lines.len()).map(move |line| Place { file, line })
}

/// Groups the files the way they are listed.
fn chapters(project: &Project) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = Vec::new();
    for (file, document) in project.documents().iter().enumerate() {
        let folder =
            document.name.strip_prefix("story/").and_then(|path| path.split_once('/')).map(|(folder, _)| folder);
        match chapters.last_mut() {
            Some(chapter) if folder.is_some() && chapter.folder.as_deref() == folder => chapter.files.push(file),
            _ => chapters.push(Chapter { folder: folder.map(str::to_owned), files: vec![file] }),
        }
    }
    chapters
}
