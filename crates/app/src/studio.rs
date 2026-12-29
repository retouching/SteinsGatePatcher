//! The studio: a translation open to be written, and what the game makes of it.

mod activity;
mod cards;
mod gallery;
mod menus;
mod parts;
mod pictures;
mod sets;
mod texts;
mod videos;
mod view;
mod viewer;
mod watch;

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{Color32, Context, Rect, TextureHandle, TextureOptions};
use sgp_engine::{
    Coverage, EXTENSION, Error, Game, Info, Kept, Line, Place, Preview, ProblemKind, Project, Result, Section,
};

use self::gallery::{Gallery, Wanted as WantedPictures};
use self::menus::Thumbnails;
#[cfg(test)]
pub use self::videos::Booth;
pub use self::videos::{Chosen, Hearing};
use self::videos::{Filter as Kind, Videos};
pub use self::view::{BAR, GLASS, View, state};
use self::viewer::{Drawn, Lit, Subject, Viewer};
use self::watch::Watch;
use crate::config::Turns;
use crate::task::is_a_translation;

/// Time without a change before the texts are saved, in seconds.
const PAUSE: f64 = 1.5;
/// Time before what could not be done is tried again.
const PATIENCE: f64 = 1.5;
/// Time behind the translations before the studio leaves what it can draw again.
const REST: f64 = 10.0;

/// What the studio works on: the texts of a section of the game, its pictures, or its videos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Texts(Section),
    Pictures,
    Videos,
}

/// Texts that are listed together: a file of the story, or a menu of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    File(usize),
    Menu(usize),
}

/// Where someone is among the texts of a section.
#[derive(Debug, Clone, Copy)]
struct Stop {
    set: Set,
    current: Place,
    screen: usize,
    is_choosing: bool,
}

/// The texts of a section.
struct Shelf {
    section: Section,
    /// Its files or its menus, in the order that they are listed.
    sets: Vec<Set>,
    progress: Progress,
    /// Where someone was, the last time that it was open.
    stop: Stop,
}

/// The texts to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    ToDo,
    ToReview,
    Problems,
}

/// How far some texts are, and what is left to look at among them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
    /// The translation could not go in a file for the players.
    NotExported(Error),
    /// A file cannot take the place of this picture of the game.
    Refused {
        picture: String,
        problem: ProblemKind,
    },
    /// Several pictures cannot take the place of one.
    TooManyPictures,
    /// This desktop has no file chooser.
    NoChooser,
    /// A file was written.
    Written(PathBuf),
    /// The picture of the translation could not come back. `Studio::refusal_of` tells why.
    NotPutBack(String),
}

/// A picture of the translation that has left its place. It is nowhere else.
struct Former {
    kept: Kept,
    /// Why it could not come back, once someone asked for it.
    refusal: Option<Error>,
}

/// What is written in a dialog, while it is on the screen or not saved yet.
struct Written<T> {
    now: T,
    /// What the file had the last time.
    known: T,
}

impl<T: Clone + PartialEq> Written<T> {
    fn of(known: T) -> Self {
        Self { now: known.clone(), known }
    }

    fn is_saved(&self) -> bool {
        self.now == self.known
    }
}

pub struct Studio {
    pub project: Project,
    pub part: Part,
    shelves: Vec<Shelf>,
    /// The files or the menus are listed, and not the texts of one of them.
    pub is_choosing: bool,
    /// It was open when someone started to search: it comes back once the search is cleared.
    was_choosing: bool,
    pub chapters: Vec<Chapter>,
    /// The chapter whose files are listed.
    pub open_chapter: Option<usize>,
    /// The texts that are listed, unless something is looked for.
    pub set: Set,
    /// Place of each of them in the set.
    ranks: HashMap<Place, usize>,
    pub filter: Filter,
    /// What is looked for in the whole game.
    pub words: String,
    /// The texts of the list.
    pub rows: Vec<Place>,
    /// How many texts the filter keeps outside of the set that is listed, once someone asked.
    elsewhere: OnceCell<usize>,
    /// The text being translated.
    pub current: Place,
    /// Which screen of the menu shows it.
    pub screen: usize,
    /// The list has to show what is current.
    pub is_away: bool,
    /// The keyboard goes to the translation, or to the list of pictures.
    pub takes_focus: bool,
    /// The keyboard goes to the list of files or of menus.
    pub is_list_waiting: bool,
    pub gallery: Gallery,
    pub videos: Videos,
    thumbnails: Thumbnails,
    /// The picture that waits for the file being chosen.
    pub replacing: Option<String>,
    /// The last one that left the place of each picture, as long as the studio is open.
    former: BTreeMap<String, Former>,
    /// The screen shows the translation, and not the official text.
    pub is_translated: bool,
    /// The screen takes the whole window.
    pub is_large: bool,
    pub stage: Stage,
    pub message: Option<Message>,
    /// Why the texts, the details or the notes could not be saved the last time.
    pub unsaved: Option<Error>,
    /// How many times someone was told that the last action failed: the same words are said again.
    pub told: u32,
    /// The last picture that took a place or left it: what is said next to it is new.
    pub placed: Option<String>,
    /// The folder could not be read the last time.
    is_unread: bool,
    /// What `patch.toml` says about the translation.
    details: Option<Written<Info>>,
    /// What the translators write for themselves.
    notes: Option<Written<String>>,
    turns: Turns,
    files: Vec<Progress>,
    menus: Vec<Progress>,
    /// Goes up with each change of the texts.
    revision: u64,
    now: f64,
    /// When the last change that is not saved was made.
    changed: Option<f64>,
    /// The text that was written last.
    pub typed: Option<Place>,
    /// When the files were last read.
    looked: f64,
    /// Nothing while the studio rests behind the translations.
    watch: Option<Watch>,
}

impl Studio {
    pub fn new(ctx: &Context, game: &Game, project: Project, turns: Turns, hearing: Hearing) -> Self {
        let now = ctx.input(|input| input.time);
        let shelves = shelves(&project);
        let part = shelves.first().map_or(Part::Pictures, |shelf| Part::Texts(shelf.section));
        let mut studio = Self {
            part,
            shelves,
            is_choosing: false,
            was_choosing: false,
            chapters: chapters(&project),
            open_chapter: None,
            set: Set::File(0),
            ranks: HashMap::new(),
            filter: Filter::All,
            words: String::new(),
            rows: Vec::new(),
            elsewhere: OnceCell::new(),
            current: Place { file: 0, line: 0 },
            screen: 0,
            is_away: true,
            takes_focus: true,
            is_list_waiting: false,
            gallery: Gallery::default(),
            videos: Videos::new(&project, hearing),
            thumbnails: Thumbnails::new(project.menus().len()),
            replacing: None,
            former: BTreeMap::new(),
            is_translated: true,
            is_large: false,
            stage: Stage::new(ctx, game),
            message: None,
            unsaved: None,
            told: 0,
            placed: None,
            is_unread: false,
            details: None,
            notes: None,
            turns,
            files: Vec::new(),
            menus: Vec::new(),
            project,
            revision: 0,
            now,
            changed: None,
            typed: None,
            looked: now,
            watch: None,
        };
        studio.count();
        // The first text without a translation, or the first of all.
        let is_to_do = |shelf: &&Shelf| studio.is_to_do(shelf.stop.current);
        if let Some(shelf) = studio.shelves.iter().find(is_to_do).or(studio.shelves.first()) {
            studio.stand_at(shelf.section, shelf.stop);
        }
        studio
    }

    /// Whether a text has no translation, and can have one.
    fn is_to_do(&self, place: Place) -> bool {
        is_to_do(&self.project, place)
    }

    /// The parts of the game that have something to translate.
    pub fn parts(&self) -> Vec<Part> {
        self.shelves.iter().map(|shelf| Part::Texts(shelf.section)).chain([Part::Pictures, Part::Videos]).collect()
    }

    /// The files or the menus of the part that is open.
    pub fn sets(&self) -> &[Set] {
        let is_open = |shelf: &&Shelf| self.part == Part::Texts(shelf.section);
        self.shelves.iter().find(is_open).map_or(&[], |shelf| &shelf.sets)
    }

    fn section_of(&self, set: Set) -> Section {
        match set {
            Set::File(_) => Section::Story,
            Set::Menu(menu) => self.project.menus()[menu].section,
        }
    }

    /// The set of a text: the one that is open if it has it.
    pub fn set_of(&self, place: Place) -> Set {
        if self.ranks.contains_key(&place) {
            return self.set;
        }
        self.project.menu_of(place).map_or(Set::File(place.file), Set::Menu)
    }

    /// Where the current text is in its set, from 1, and how many texts there are.
    pub fn number(&self, place: Place) -> (usize, usize) {
        (self.ranks.get(&place).map_or(0, |rank| rank + 1), self.ranks.len())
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
            self.is_choosing = false;
        }
    }

    /// Translated part of the game, from 0 to 1.
    pub fn share(&self) -> f64 {
        sum(self.files.iter().copied()).coverage.share()
    }

    /// Whether there is something to install.
    pub fn has_content(&self) -> bool {
        self.share() > 0.0 || self.project.has_pictures() || self.videos.has_accepted_lines()
    }

    /// How many texts someone accepted, even with a problem.
    pub fn accepted(&self) -> usize {
        self.project.documents().iter().flat_map(|document| &document.lines).filter(|line| line.is_done()).count()
    }

    /// How many texts and lines wait for someone to accept them.
    pub fn to_review(&self) -> usize {
        sum(self.files.iter().copied()).to_review + self.videos.left().to_review
    }

    /// How far a part is. Nothing for the pictures and the videos, where nobody has to change anything.
    pub fn progress_of_part(&self, part: Part) -> Option<Progress> {
        self.shelves.iter().find(|shelf| part == Part::Texts(shelf.section)).map(|shelf| shelf.progress)
    }

    /// How far a file or a menu is.
    pub fn progress_of(&self, set: Set) -> Progress {
        match set {
            Set::File(file) => self.files[file],
            Set::Menu(menu) => self.menus[menu],
        }
    }

    /// The same for a chapter.
    pub fn progress_of_chapter(&self, chapter: &Chapter) -> Progress {
        sum(chapter.files.iter().map(|&file| self.files[file]))
    }

    /// Counts everything again.
    fn count(&mut self) {
        let project = &self.project;
        self.files = (0..project.documents().len()).map(|file| progress(project, places(project, file))).collect();
        self.menus = project.menus().iter().map(|menu| progress(project, menu.texts.iter().copied())).collect();
        for shelf in &mut self.shelves {
            shelf.progress = progress_of_section(project, &self.files, shelf.section);
        }
    }

    /// Counts a text that has changed, from how far it was.
    fn count_again(&mut self, place: Place, before: Progress) {
        let project = &self.project;
        let now = progress(project, std::iter::once(place));
        self.files[place.file].replace(before, now);
        for (number, _) in project.menus().iter().enumerate().filter(|(_, menu)| menu.texts.contains(&place)) {
            self.menus[number].replace(before, now);
            self.thumbnails.renew(number);
        }
        let section = project.section_of(place);
        if let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.section == section) {
            shelf.progress.replace(before, now);
        }
    }

    /// Follows the files and the drawings.
    pub fn update(&mut self, ctx: &Context) {
        self.now = ctx.input(|input| input.time);
        let mut unreadable = Vec::new();
        for Drawn { subject, result } in self.stage.receive() {
            if let Err(Error::BadTranslation { file, .. }) = &result {
                unreadable.push(file.clone());
            }
            match subject {
                Subject::Picture(name) => self.gallery.keep(ctx, name, result),
                Subject::Menu(menu, version) => self.thumbnails.keep(ctx, menu, version, result),
                Subject::Screen(_) => {}
            }
        }
        let is_unreadable = |error: &mut Error| matches!(error, Error::BadTranslation { .. });
        if let Some(Error::BadTranslation { file, .. }) = self.stage.failure.take_if(is_unreadable) {
            unreadable.push(file);
        }
        self.leave_out(&unreadable);
        self.videos.follow(ctx, &self.project);
        if self.part != Part::Videos {
            self.videos.leave();
        }
        // What a picture has to be leaves with it.
        let shown = self.gallery.current().filter(|_| self.part == Part::Pictures).map(|picture| &picture.name);
        self.message.take_if(|message| match message {
            Message::Refused { picture, .. } => shown != Some(&*picture),
            Message::TooManyPictures => shown.is_none(),
            _ => false,
        });
        // Someone who left for another window has stopped typing. The time stops too while this one is hidden.
        let is_left = !ctx.input(|input| input.raw.focused);
        if self.changed.is_some_and(|changed| is_left || self.now >= changed + PAUSE) {
            self.save();
        }
        let folder = self.project.folder();
        let watch = self.watch.get_or_insert_with(|| Watch::start(ctx, folder.to_owned()));
        let has_changed = watch.has_seen_a_change();
        if has_changed || self.can_try_again() && self.now >= self.looked + PATIENCE {
            self.look();
        }
        // Nothing else has to wake the window up.
        let next = [self.changed.map(|at| at + PAUSE), self.can_try_again().then_some(self.looked + PATIENCE)];
        if let Some(next) = next.into_iter().flatten().reduce(f64::min) {
            ctx.request_repaint_after(Duration::from_secs_f64((next - self.now).max(0.01)));
        }
    }

    /// Some pictures of the translation turned out to be unreadable once they were drawn. Those of the game come back.
    fn leave_out(&mut self, files: &[String]) {
        let mut has_changed = false;
        for file in files {
            match self.project.leave_out(file) {
                Ok(is_one) => has_changed |= is_one,
                Err(error) => self.tell(Message::Failed(error)),
            }
        }
        if has_changed {
            self.renew();
        }
    }

    /// The same behind the translations: after a while, what can be drawn again leaves the memory.
    pub fn wait(&mut self, ctx: &Context) {
        self.videos.leave();
        if self.watch.is_none() {
            return;
        }
        let left = self.now + REST - ctx.input(|input| input.time);
        if left > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
            return;
        }
        self.watch = None;
        self.stage = Stage::new(ctx, &self.stage.game);
        self.thumbnails = Thumbnails::new(self.menus.len());
        self.gallery.forget_thumbnails();
        self.videos.rest();
    }

    /// Whether something could not be done, and may be a little later.
    fn can_try_again(&self) -> bool {
        self.is_unread
            || self.unsaved.is_some()
            || self.stage.failure.as_ref().is_some_and(can_come_back)
            || self.gallery.can_try_again()
            || self.thumbnails.can_try_again()
    }

    /// Reads what another program wrote, and tries again what could not be done.
    fn look(&mut self) {
        self.looked = self.now;
        let (has_changed, texts) = self.project.refresh();
        let result = texts.and(self.videos.refresh(&self.project));
        let was_unread = std::mem::replace(&mut self.is_unread, result.is_err());
        if has_changed {
            self.renew();
        }
        // Told once, and never in the place of what could not be saved.
        if let Err(error) = result
            && !was_unread
            && self.unsaved.is_none()
        {
            self.tell(Message::Unread(error));
        }
        if !self.is_unread {
            let is_over = |message: &mut Message| {
                matches!(message, Message::Unread(_) | Message::Failed(Error::BadTranslation { .. }))
            };
            self.message.take_if(is_over);
        }
        // What the game could not give is tried again. The files of the translation tell when they change.
        self.stage.is_stale = self.stage.failure.as_ref().is_some_and(can_come_back);
        self.gallery.try_again();
        self.thumbnails.try_again();
        // What could not be saved is tried again, and the notes of an agent show.
        if self.changed.is_none() {
            self.save();
        }
    }

    /// Everything may have changed.
    fn renew(&mut self) {
        self.count();
        (0..self.menus.len()).for_each(|menu| self.thumbnails.renew(menu));
        self.revision += 1;
        self.list();
        self.videos.check(&self.project);
        if let Err(error) = self.gallery.renew(&self.project) {
            self.tell(Message::Failed(error));
        }
        // Someone can have put a file back by hand.
        self.former.retain(|_, former| !former.kept.is_there());
        let is_over =
            |message: &mut Message| matches!(message, Message::NotPutBack(name) if !self.former.contains_key(name));
        self.message.take_if(is_over);
    }

    pub fn tell(&mut self, message: Message) {
        self.message = Some(message);
    }

    /// The message leaves. What could not be saved comes after it, if the message was about something else.
    pub fn close_message(&mut self) {
        let Some(message) = self.message.take() else {
            self.stage.is_told = true;
            return;
        };
        let was_told = matches!(message, Message::NotSaved);
        if !was_told && self.unsaved.is_some() {
            self.message = Some(Message::NotSaved);
        }
    }

    /// Why nothing is on the screen, unless someone has closed the message that says it.
    pub fn failure(&self) -> Option<&Error> {
        self.stage.failure.as_ref().filter(|_| !self.stage.is_told)
    }

    /// Whether something is written over the screen.
    pub fn is_telling(&self) -> bool {
        self.message.is_some() || self.failure().is_some()
    }

    /// Whether the picture that has left this place can come back.
    pub fn has_former(&self, name: &str) -> bool {
        self.former.contains_key(name)
    }

    /// Why the picture that someone wants back in this place could not come.
    pub fn refusal_of(&self, name: &str) -> Option<&Error> {
        self.former.get(name)?.refusal.as_ref()
    }

    /// The same for the first one of them.
    pub fn refusal(&self) -> Option<&Error> {
        self.former.values().find_map(|former| former.refusal.as_ref())
    }

    /// Whether a picture that someone wants back could not come, and is nowhere else.
    pub fn holds_a_picture(&self) -> bool {
        self.refusal().is_some()
    }

    /// Whether someone was writing an instant ago.
    pub fn is_typing(&self) -> bool {
        self.changed.is_some()
    }

    pub fn is_saved(&self) -> bool {
        !self.project.is_changed()
            && self.videos.changes() == 0
            && !self.has_unsaved_details()
            && !self.has_unsaved_notes()
    }

    pub fn has_unsaved_details(&self) -> bool {
        self.details.as_ref().is_some_and(|details| !details.is_saved())
    }

    pub fn has_unsaved_notes(&self) -> bool {
        self.notes.as_ref().is_some_and(|notes| !notes.is_saved())
    }

    pub fn save(&mut self) {
        self.changed = None;
        if self.is_saved() && self.notes.is_none() {
            // What could not be saved may have been typed back as it was.
            if self.unsaved.take().is_some() {
                self.message.take_if(|message| matches!(message, Message::NotSaved));
            }
            return;
        }
        let _turn = self.turns.texts();
        let (details, notes) = (self.save_details(), self.save_notes());
        let was_told = self.unsaved.is_some();
        let videos = self.videos.save(&self.project);
        self.unsaved = self.project.save().and(videos).and(details).and(notes).err();
        // The message comes with the first failure only, and leaves once everything is saved.
        match (&self.unsaved, was_told) {
            (Some(_), false) => self.tell(Message::NotSaved),
            (None, true) => _ = self.message.take_if(|message| matches!(message, Message::NotSaved)),
            _ => {}
        }
    }

    /// The same for someone who waits for it: the message comes again.
    pub fn save_and_tell(&mut self) {
        self.unsaved = None;
        self.message.take_if(|message| matches!(message, Message::NotSaved));
        self.told += 1;
        self.save();
    }

    /// What the translation says about itself, with what could not be saved yet.
    pub fn details(&self) -> &Info {
        self.details.as_ref().map_or(self.project.info(), |details| &details.now)
    }

    /// Someone is about to change the details, and sees these ones.
    pub fn open_details(&mut self, shown: Info) {
        self.details.get_or_insert_with(|| Written::of(shown));
    }

    pub fn write_details(&mut self, info: Info) {
        if let Some(details) = self.details.as_mut().filter(|details| details.now != info) {
            details.now = info;
            self.changed = Some(self.now);
        }
    }

    /// The details leave the screen. They stay here if they cannot be saved.
    pub fn close_details(&mut self) {
        self.save();
        self.details.take_if(|details| details.is_saved());
    }

    /// Saves what was changed in the details. The rest stays as another program wrote it.
    fn save_details(&mut self) -> Result<()> {
        if let Some(details) = self.details.as_mut().filter(|details| !details.is_saved()) {
            self.project.set_info(&details.known, &details.now)?;
            details.known.clone_from(&details.now);
        }
        Ok(())
    }

    /// Reads the notes, unless some are still to be saved.
    pub fn open_notes(&mut self) -> Result<()> {
        if self.notes.is_none() {
            self.notes = Some(Written::of(self.project.notes()?));
        }
        Ok(())
    }

    pub fn notes(&self) -> &str {
        self.notes.as_ref().map_or("", |notes| &notes.now)
    }

    pub fn write_notes(&mut self, text: String) {
        if let Some(notes) = &mut self.notes {
            notes.now = text;
            self.changed = Some(self.now);
        }
    }

    /// The notes leave the screen. They stay here if they cannot be saved.
    pub fn close_notes(&mut self) {
        self.save();
        self.notes.take_if(|notes| notes.is_saved());
    }

    /// Takes what an agent wrote in the notes, and saves what was typed here.
    fn save_notes(&mut self) -> Result<()> {
        let Some(notes) = &mut self.notes else { return Ok(()) };
        let found = self.project.notes()?;
        if notes.is_saved() {
            notes.now.clone_from(&found);
        } else if let Some(added) = found.strip_prefix(notes.known.trim_end()).filter(|_| found != notes.known) {
            let gap = if added.starts_with(['\r', '\n']) || notes.now.trim().is_empty() { "" } else { "\n\n" };
            notes.now = format!("{}{gap}{added}", notes.now.trim_end());
        } else if found != notes.known {
            // Both wrote at the same time: nothing is lost, and the translator sorts it out.
            notes.now = format!("{}\n\n{found}", notes.now.trim_end());
        }
        // What was taken from there is not taken again when this one cannot be written.
        notes.known.clone_from(&found);
        if notes.now != found {
            self.project.set_notes(&notes.now)?;
            notes.known.clone_from(&notes.now);
        }
        Ok(())
    }

    /// Goes to a part, where it was left. The part that is open goes back to its list.
    pub fn open(&mut self, part: Part) {
        self.words.clear();
        if part == self.part && part == Part::Videos {
            self.videos.is_choosing = true;
        }
        if part == self.part && matches!(part, Part::Texts(_)) {
            self.list();
            self.choose();
            return;
        }
        self.save();
        self.remember();
        self.part = part;
        self.is_away = true;
        self.takes_focus = true;
        match self.shelves.iter().find(|shelf| part == Part::Texts(shelf.section)) {
            Some(shelf) => self.stand_at(shelf.section, shelf.stop),
            None if part == Part::Videos => {}
            None => {
                if let Err(error) = self.gallery.open(&self.project) {
                    self.tell(Message::Failed(error));
                }
            }
        }
    }

    /// Goes to a place in a section.
    fn stand_at(&mut self, section: Section, stop: Stop) {
        self.part = Part::Texts(section);
        (self.set, self.current, self.screen) = (stop.set, stop.current, stop.screen);
        (self.is_choosing, self.was_choosing) = (stop.is_choosing, false);
        self.take_the_keyboard();
        self.open_chapter = self.chapter();
        self.list();
    }

    /// The keyboard goes to the translation, or to the list if it is open.
    pub fn take_the_keyboard(&mut self) {
        self.takes_focus = !self.is_choosing;
        self.is_list_waiting = self.is_choosing;
    }

    /// The next part, or the previous one.
    pub fn step_part(&mut self, is_forward: bool) {
        let parts = self.parts();
        let at = parts.iter().position(|&part| part == self.part).unwrap_or(0);
        self.open(parts[(at + if is_forward { 1 } else { parts.len() - 1 }) % parts.len()]);
    }

    /// Keeps the place where someone is, for the next time that this part is open.
    fn remember(&mut self) {
        let section = self.section_of(self.set);
        let is_choosing = self.is_choosing || self.was_choosing;
        let stop = Stop { set: self.set, current: self.current, screen: self.screen, is_choosing };
        if let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.section == section) {
            shelf.stop = stop;
        }
    }

    /// Lists the files or the menus of the part.
    pub fn choose(&mut self) {
        (self.is_choosing, self.was_choosing) = (true, false);
        self.is_away = true;
        self.is_list_waiting = true;
        self.open_chapter = self.chapter();
    }

    /// Leaves this list for the texts that were there before.
    pub fn stop_choosing(&mut self) {
        self.is_choosing = false;
        self.is_away = true;
    }

    /// The chapter of the file that is open.
    pub fn chapter(&self) -> Option<usize> {
        let Set::File(file) = self.set else { return None };
        self.chapters.iter().position(|chapter| chapter.files.contains(&file))
    }

    /// Lists the texts again.
    fn list(&mut self) {
        self.rank();
        let rows = if self.is_searching() {
            self.project.search(&self.words)
        } else {
            texts_of(&self.project, self.set).collect()
        };
        self.rows = rows.into_iter().filter(|&place| self.is_wanted(self.set_of(place), place)).collect();
    }

    fn rank(&mut self) {
        self.elsewhere = OnceCell::new();
        self.ranks = texts_of(&self.project, self.set).enumerate().map(|(rank, place)| (place, rank)).collect();
    }

    /// Whether the filter keeps a text of a set.
    fn is_wanted(&self, set: Set, place: Place) -> bool {
        let line = self.project.line(place);
        match self.filter {
            Filter::All => true,
            Filter::ToDo => self.is_to_do(place),
            Filter::ToReview => line.is_to_review(),
            // The first text of an unreadable file stands for all of it.
            Filter::Problems => {
                let is_first = || texts_of(&self.project, set).find(|text| text.file == place.file) == Some(place);
                line.problem.is_some() || self.is_unreadable(place.file) && is_first()
            }
        }
    }

    /// How many texts the filter keeps outside of the set that is listed.
    pub fn wanted_elsewhere(&self) -> usize {
        let count = || {
            let all = (0..self.files.len()).flat_map(|file| places(&self.project, file));
            let is_elsewhere = |place: &Place| !self.ranks.contains_key(place);
            all.filter(|&place| is_elsewhere(&place) && self.is_wanted(self.set_of(place), place)).count()
        };
        *self.elsewhere.get_or_init(count)
    }

    /// How many lines of the videos are what the filter looks for. They are listed with the videos.
    pub fn wanted_in_the_videos(&self) -> usize {
        match self.filter {
            Filter::All | Filter::ToDo => 0,
            Filter::ToReview => self.videos.left().to_review,
            Filter::Problems => self.videos.left().wrong,
        }
    }

    pub fn is_searching(&self) -> bool {
        !self.words.trim().is_empty()
    }

    /// Looks for the words written in the search field.
    pub fn search(&mut self) {
        if self.is_searching() {
            self.was_choosing |= std::mem::take(&mut self.is_choosing);
        } else {
            self.is_choosing |= std::mem::take(&mut self.was_choosing);
        }
        self.is_away = true;
        self.list();
    }

    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.is_away = true;
        self.list();
    }

    /// Lists the texts of a file or of a menu. Starts with the first one to translate, or goes on from the current
    /// one. If the filter hides it, starts with the first text that the filter keeps.
    pub fn open_set(&mut self, set: Set) {
        self.is_choosing = false;
        self.words.clear();
        let usual = if set == self.set { self.current } else { start_of(&self.project, set) };
        let kept = [usual].into_iter().chain(texts_of(&self.project, set)).find(|&place| self.is_wanted(set, place));
        self.go(set, kept.unwrap_or(usual));
        self.list();
    }

    /// Shows a file or a menu from the list of them, which stays there.
    pub fn browse_set(&mut self, set: Set) {
        self.go(set, start_of(&self.project, set));
        self.takes_focus = false;
    }

    pub fn select(&mut self, place: Place) {
        self.go(self.set_of(place), place);
    }

    fn go(&mut self, set: Set, place: Place) {
        let is_elsewhere = set != self.set;
        if is_elsewhere {
            self.save();
            self.remember();
            self.screen = 0;
        }
        self.part = Part::Texts(self.section_of(set));
        (self.set, self.current) = (set, place);
        self.was_choosing = false;
        if let Set::Menu(menu) = set {
            self.screen = self.project.menus()[menu].screen_with(place, self.screen).unwrap_or(0);
        }
        self.is_away = true;
        self.takes_focus = true;
        if is_elsewhere {
            if self.is_searching() { self.rank() } else { self.list() }
        }
    }

    /// The same for the arrows, which stay in the list.
    pub fn browse(&mut self, place: Place) {
        self.select(place);
        self.takes_focus = false;
    }

    /// Goes to the next text of the list, or to the previous one.
    pub fn step(&mut self, is_forward: bool) {
        if let Some((set, place)) = self.next(is_forward) {
            self.go(set, place);
        }
    }

    /// The next text of the list, and its set. After the last one come the other sets, up to a text that the filter
    /// keeps.
    pub fn next(&self, is_forward: bool) -> Option<(Set, Place)> {
        // The current text may have left the list.
        let is_next = |place: &&Place| {
            let [place, current] = match self.is_searching() {
                true => [**place, self.current].map(|place| (place.file, place.line)),
                false => [**place, self.current].map(|place| (0, self.ranks.get(&place).copied().unwrap_or(0))),
            };
            if is_forward { place > current } else { place < current }
        };
        let next = if is_forward { self.rows.iter().find(is_next) } else { self.rows.iter().rfind(is_next) };
        if next.is_some() || self.is_searching() {
            return next.map(|&place| (self.set_of(place), place));
        }
        let sets: Vec<_> = self.shelves.iter().flat_map(|shelf| &shelf.sets).copied().collect();
        let at = sets.iter().position(|&set| set == self.set)?;
        let first_of = |&set: &Set| {
            let mut wanted = texts_of(&self.project, set).filter(|&place| self.is_wanted(set, place));
            Some((set, if is_forward { wanted.next() } else { wanted.next_back() }?))
        };
        if is_forward { sets[at + 1..].iter().find_map(first_of) } else { sets[..at].iter().rev().find_map(first_of) }
    }

    /// Goes to the first text that the filter keeps, wherever it is in the game. After all of them come the lines of the
    /// videos.
    pub fn go_to_wanted(&mut self) {
        let mut sets = self.shelves.iter().flat_map(|shelf| &shelf.sets);
        let first = |&set: &Set| Some((set, texts_of(&self.project, set).find(|&place| self.is_wanted(set, place))?));
        if let Some((set, place)) = sets.find_map(first) {
            self.go(set, place);
        } else if self.wanted_in_the_videos() > 0 {
            self.open(Part::Videos);
            self.videos.open_first(if self.filter == Filter::Problems { Kind::Problems } else { Kind::ToReview });
        }
    }

    /// Number of screens of the menu that is open.
    pub fn screens(&self) -> usize {
        if let Set::Menu(menu) = self.set { self.project.menus()[menu].screens() } else { 0 }
    }

    /// Shows the next screen of the menu, or the previous one. The first one comes after the last one.
    pub fn turn(&mut self, is_forward: bool) {
        let count = self.screens();
        let Set::Menu(menu) = self.set else { return };
        if count == 0 {
            return;
        }
        self.screen = (self.screen + if is_forward { 1 } else { count - 1 }) % count;
        let texts = self.project.menus()[menu].texts_of(self.screen);
        if !texts.contains(&self.current) {
            let to_do = texts.iter().find(|&&text| self.is_to_do(text));
            self.current = to_do.or(texts.first()).copied().unwrap_or(self.current);
            self.is_away = true;
        }
    }

    /// Changes a translation.
    pub fn write(&mut self, place: Place, translation: &str, is_draft: bool) {
        let before = progress(&self.project, std::iter::once(place));
        if let Err(error) = self.project.write(place, translation, is_draft) {
            self.tell(Message::Failed(error));
        }
        for (picture, _) in self.project.pictures_with(place) {
            self.gallery.has_changed(picture);
        }
        self.count_again(place, before);
        self.elsewhere = OnceCell::new();
        self.revision += 1;
        (self.changed, self.typed) = (Some(self.now), Some(place));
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
        let subject = match (self.part, self.set, self.gallery.current()) {
            (Part::Texts(_), Set::Menu(menu), _) if self.screens() > 0 => Shown::Menu(menu, self.screen),
            (Part::Texts(_), ..) => Shown::Text(self.current),
            (Part::Pictures, _, Some(picture)) => Shown::Picture(picture.name.clone()),
            (Part::Pictures, _, None) | (Part::Videos, ..) => return,
        };
        let (is_translated, revision) = (self.is_translated, self.revision);
        let is_replaced = self.gallery.current().is_some_and(sgp_engine::Picture::is_replaced);
        let project = &mut self.project;
        self.stage.show(&Wanted { subject, is_translated, revision, room }, |subject| match subject {
            Shown::Text(place) => project.preview(*place, is_translated),
            Shown::Menu(menu, screen) => project.preview_of_menu(*menu, *screen, is_translated),
            // The words of a picture that is replaced have no field to go to.
            Shown::Picture(name) if is_replaced => Ok(project.preview_of(name, is_translated)),
            Shown::Picture(name) => Ok(project.preview_to_point_at(name, is_translated)),
        });
    }

    /// Goes to a text that someone clicked on the screen.
    fn go_to(&mut self, text: Place) {
        match self.part {
            Part::Texts(_) => self.select(text),
            Part::Pictures => (self.gallery.word, self.gallery.is_word_waiting) = (Some(text), true),
            Part::Videos => {}
        }
    }

    /// Whether what the game shows is known. Otherwise, there is only a text.
    pub fn has_screen(&mut self) -> bool {
        self.part == Part::Pictures || self.screens() > 0 || self.project.has_screen(self.current)
    }

    /// Asks for the thumbnail of a picture, once.
    fn ask_for_thumbnail(&mut self, name: &str, room: (usize, usize)) {
        let subject = Subject::Picture(name.to_owned());
        if !self.stage.viewer.is_waiting_for(&subject) {
            self.gallery.is_asked_for(name);
            self.stage.viewer.draw(subject, self.project.preview_of(name, true), room);
        }
    }

    /// The same for a menu: its first screen, with the translation as it is now.
    fn ask_for_menu(&mut self, menu: usize, room: (usize, usize)) {
        let has_screens = self.project.menus()[menu].screens() > 0;
        let Some(version) = self.thumbnails.wanted(menu).filter(|_| has_screens) else { return };
        let subject = Subject::Menu(menu, version);
        if self.stage.viewer.is_waiting_for(&subject) {
            return;
        }
        if let Ok(preview) = self.project.preview_of_menu(menu, 0, true) {
            self.stage.viewer.draw(subject, preview, room);
        }
    }

    /// Tries again to put back the pictures that could not be, before the studio leaves. Whether one is still nowhere
    /// else.
    pub fn is_holding(&mut self) -> bool {
        let is_wanted = |former: &Former| former.refusal.is_some();
        let wanted = self.former.iter().filter(|(_, former)| is_wanted(former)).map(|(name, _)| name.clone());
        wanted.collect::<Vec<_>>().iter().for_each(|name| self.put_back(name));
        // The last one that came back took the message of the others away.
        let left = self.former.iter().find(|(_, former)| former.refusal.is_some()).map(|(name, _)| name.clone());
        if let Some(name) = left {
            self.tell(Message::NotPutBack(name));
        }
        self.holds_a_picture()
    }

    /// Puts the chosen file in the place of the picture whose button was clicked: another one may be
    /// selected since.
    pub fn replace_chosen(&mut self, file: &Path) {
        if self.part != Part::Pictures {
            self.open(Part::Pictures);
        }
        if let Some(name) = self.replacing.take() {
            self.gallery.select_named(&name);
        }
        self.replace_picture(file);
    }

    /// Puts a PNG file in the place of the selected picture.
    pub fn replace_picture(&mut self, file: &Path) {
        let Some(name) = self.selected_picture() else { return };
        self.save();
        if self.is_still_refused(&name) {
            return;
        }
        let message = match self.change(&name, |project| project.import_picture(&name, file)) {
            Ok(Ok(())) => None,
            Ok(Err(problem)) => Some(Message::Refused { picture: name.clone(), problem }),
            Err(error) => Some(Message::Failed(error)),
        };
        self.tell_about(&name, message);
    }

    /// The same for what was dropped on the window.
    pub fn drop_pictures(&mut self, files: &[PathBuf]) {
        match files {
            [] => {}
            [file] => self.replace_picture(file),
            _ => self.tell(Message::TooManyPictures),
        }
    }

    /// Goes back to the picture of the game.
    pub fn remove_picture(&mut self) {
        let Some(name) = self.selected_picture() else { return };
        if self.is_still_refused(&name) {
            return;
        }
        let result = self.change(&name, |project| project.remove_picture(&name));
        self.tell_about(&name, result.err().map(Message::Failed));
    }

    /// Puts back the picture that has left this place. The one that is there leaves in its turn.
    pub fn put_back(&mut self, name: &str) {
        let Some(mut former) = self.former.remove(name) else { return };
        let message = match self.change(name, |project| project.put_back(&former.kept)) {
            Ok(()) => None,
            Err(error) if former.kept.is_there() => Some(Message::Failed(error)),
            Err(error) => {
                former.refusal = Some(error);
                self.former.insert(name.to_owned(), former);
                Some(Message::NotPutBack(name.to_owned()))
            }
        };
        self.tell_about(name, message);
        self.gallery.select_named(name);
    }

    /// Whether the picture that someone wants back here still cannot come. It is nowhere else: nothing takes its place
    /// before.
    fn is_still_refused(&mut self, name: &str) -> bool {
        if self.refusal_of(name).is_some() {
            self.put_back(name);
        }
        self.refusal_of(name).is_some()
    }

    fn selected_picture(&self) -> Option<String> {
        self.gallery.current().map(|picture| picture.name.clone())
    }

    /// Changes what takes the place of a picture, and keeps what leaves it.
    fn change<T>(&mut self, name: &str, change: impl FnOnce(&mut Project) -> Result<T>) -> Result<T> {
        let _turn = self.turns.texts();
        let kept = self.project.keep_picture(name)?;
        let result = change(&mut self.project);
        let left = kept.filter(|kept| !kept.is_there());
        self.former.extend(left.map(|kept| (name.to_owned(), Former { kept, refusal: None })));
        result
    }

    /// Says why a picture could not change. Texts that are not saved keep their message when it did.
    fn tell_about(&mut self, name: &str, message: Option<Message>) {
        self.placed = message.is_none().then(|| name.to_owned());
        self.message = message.or_else(|| self.unsaved.is_some().then_some(Message::NotSaved));
        self.gallery.has_changed(name);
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

    /// Puts the translation in a file for the players, and returns this file.
    pub fn export(&mut self, chosen: &Path) -> Option<PathBuf> {
        self.save_and_tell();
        if !self.is_saved() || self.is_holding() {
            return None;
        }
        let file = with_its_extension(chosen);
        // The chooser asked before it gave the name of a file that exists, but not for the name with its extension.
        let is_taken = file != chosen && file.exists() && !self.project.is_in(&file);
        let result = if is_taken {
            Err(Error::Io { path: file.clone(), source: ErrorKind::AlreadyExists.into() })
        } else {
            self.project.pack(&file)
        };
        let (message, file) = match result {
            Ok(()) => (Message::Written(file.clone()), Some(file)),
            Err(error) => (Message::NotExported(error), None),
        };
        self.message = Some(message);
        file
    }

    pub fn folder(&self) -> &Path {
        self.project.folder()
    }

    /// The texts that can be pointed at on the screen, and the part of it that each one takes.
    #[cfg(test)]
    pub fn spots(&self) -> &[(Place, Rect)] {
        self.stage.picture.as_ref().map_or(&[], |picture| &picture.spots)
    }

    /// Whether everything that was asked for is on the screen.
    #[cfg(test)]
    pub fn is_drawn(&mut self) -> bool {
        if self.part == Part::Videos {
            return !self.videos.is_busy();
        }
        self.stage.drawn == self.stage.asked && self.stage.asked > 0 && !self.stage.viewer.is_busy()
    }

    /// The picture on the card of the menu that is open.
    #[cfg(test)]
    pub fn card(&self) -> Option<&eframe::egui::ColorImage> {
        if let Set::Menu(menu) = self.set { self.thumbnails.image(menu) } else { None }
    }

    /// How many times the files were looked at, unless the studio rests.
    #[cfg(test)]
    pub fn looks(&self) -> Option<u64> {
        self.watch.as_ref().map(Watch::looks)
    }
}

/// What the screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Shown {
    Text(Place),
    /// A menu, and one of its screens.
    Menu(usize, usize),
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
    /// What is wanted has to be drawn again.
    is_stale: bool,
    /// Number of the last request, then of the last picture.
    asked: u64,
    drawn: u64,
    picture: Option<Picture>,
    failure: Option<Error>,
    /// The failure was read.
    is_told: bool,
}

/// What is on the screen.
struct Picture {
    texture: TextureHandle,
    /// Color of the light that it gives.
    light: Color32,
    /// A text alone, without the screen around it.
    is_page: bool,
    /// The texts that can be pointed at, and the part of the picture that each one takes.
    spots: Vec<(Place, Rect)>,
}

impl Stage {
    fn new(ctx: &Context, game: &Game) -> Self {
        Self {
            ctx: ctx.clone(),
            game: game.clone(),
            viewer: Viewer::start(ctx, game),
            wanted: None,
            is_stale: false,
            asked: 0,
            drawn: 0,
            picture: None,
            failure: None,
            is_told: false,
        }
    }

    /// Asks for a picture, unless it is the one that was asked for last.
    fn show(&mut self, wanted: &Wanted, preview: impl FnOnce(&Shown) -> Result<Preview>) {
        let last = self.wanted.as_ref();
        if last == Some(wanted) && !self.is_stale {
            return;
        }
        self.is_told &= last.is_some_and(|last| last.subject == wanted.subject);
        self.is_stale = false;
        self.wanted = Some(wanted.clone());
        self.asked += 1;
        match preview(&wanted.subject) {
            Ok(preview) => {
                let page = preview.size().filter(|_| preview.is_page());
                let room = page.map_or(wanted.room, |page| self.room_of_a_page(page, wanted.room.0));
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
    fn receive(&mut self) -> Vec<Drawn> {
        let Some(drawn) = self.viewer.drawn() else {
            self.viewer = Viewer::start(&self.ctx, &self.game);
            self.drawn = self.asked;
            return Vec::new();
        };
        let mut thumbnails = Vec::new();
        for Drawn { subject, result } in drawn {
            let Subject::Screen(number) = subject else {
                thumbnails.push(Drawn { subject, result });
                continue;
            };
            self.drawn = number;
            match result {
                Ok(Lit { image, light, is_page, spots }) => {
                    (self.failure, self.is_told) = (None, false);
                    if let Some(picture) = &mut self.picture {
                        picture.texture.set(image, TextureOptions::LINEAR);
                        (picture.light, picture.is_page, picture.spots) = (light, is_page, spots);
                    } else {
                        let texture = self.ctx.load_texture("screen", image, TextureOptions::LINEAR);
                        self.picture = Some(Picture { texture, light, is_page, spots });
                    }
                }
                Err(error) => self.failure = Some(error),
            }
        }
        thumbnails
    }
}

impl Progress {
    /// Counts one of the texts again, which was at `before`.
    fn replace(&mut self, before: Self, now: Self) {
        self.coverage.translated = self.coverage.translated + now.coverage.translated - before.coverage.translated;
        self.to_review = self.to_review + now.to_review - before.to_review;
        self.wrong = self.wrong + now.wrong - before.wrong;
    }
}

/// Whether what could not be drawn may be, a little later, without a change in the translation.
fn can_come_back(error: &Error) -> bool {
    !matches!(error, Error::BadTranslation { .. })
}

/// How far some texts are.
fn progress(project: &Project, texts: impl Iterator<Item = Place> + Clone) -> Progress {
    let count = |is_counted: fn(&Line) -> bool| texts.clone().filter(|&text| is_counted(project.line(text))).count();
    let files: HashSet<_> = texts.clone().map(|text| text.file).collect();
    let unreadable = files.into_iter().filter(|&file| project.documents()[file].error.is_some()).count();
    Progress {
        to_review: count(Line::is_to_review),
        wrong: count(|line| line.problem.is_some()) + unreadable,
        coverage: project.coverage_of(texts),
    }
}

/// How far a section is. The words of the pictures and the texts of the interface are in several of them.
fn progress_of_section(project: &Project, files: &[Progress], section: Section) -> Progress {
    let documents = project.documents().iter().enumerate();
    if section == Section::Story {
        return sum(documents.filter(|(_, document)| document.section == section).map(|(file, _)| files[file]));
    }
    let others = documents.filter(|(_, document)| document.section != Section::Story).map(|(file, _)| file);
    let texts = others.flat_map(|file| places(project, file)).filter(|&place| project.section_of(place) == section);
    progress(project, texts.collect::<Vec<_>>().into_iter())
}

fn sum(parts: impl Iterator<Item = Progress>) -> Progress {
    parts.fold(Progress::default(), |sum, part| Progress {
        coverage: Coverage {
            translated: sum.coverage.translated + part.coverage.translated,
            total: sum.coverage.total + part.coverage.total,
        },
        to_review: sum.to_review + part.to_review,
        wrong: sum.wrong + part.wrong,
    })
}

/// Whether a text has no translation, and can have one.
fn is_to_do(project: &Project, place: Place) -> bool {
    project.line(place).translation.is_empty() && project.documents()[place.file].error.is_none()
}

/// The sections that have texts, open on the first one to translate.
fn shelves(project: &Project) -> Vec<Shelf> {
    const SECTIONS: [Section; 6] =
        [Section::Story, Section::Interface, Section::Phone, Section::Tips, Section::Boards, Section::Launcher];
    let shelf = |section| {
        let files = project.documents().iter().enumerate();
        let files = files.filter(|(_, document)| section == Section::Story && document.section == section);
        let menus = project.menus().iter().enumerate().filter(|(_, menu)| menu.section == section);
        let files = files.filter(|(_, document)| !document.lines.is_empty()).map(|(file, _)| Set::File(file));
        let sets: Vec<_> = files.chain(menus.map(|(menu, _)| Set::Menu(menu))).collect();
        let is_left = |set: &&Set| texts_of(project, **set).any(|place| is_to_do(project, place));
        let set = *sets.iter().find(is_left).or(sets.first())?;
        let current = start_of(project, set);
        let screen = match set {
            Set::File(_) => 0,
            Set::Menu(menu) => project.menus()[menu].screen_with(current, 0).unwrap_or(0),
        };
        // The scenes follow each other. The menus are chosen from their pictures.
        let stop = Stop { set, current, screen, is_choosing: section != Section::Story };
        Some(Shelf { section, sets, progress: Progress::default(), stop })
    };
    SECTIONS.into_iter().filter_map(shelf).collect()
}

/// The texts of a file or of a menu, in the order that they are read.
fn texts_of(project: &Project, set: Set) -> Box<dyn DoubleEndedIterator<Item = Place> + '_> {
    match set {
        Set::File(file) => Box::new(places(project, file)),
        Set::Menu(menu) => Box::new(project.menus()[menu].texts.iter().copied()),
    }
}

/// The first text to translate of a set, or its first one.
fn start_of(project: &Project, set: Set) -> Place {
    let first = texts_of(project, set).find(|&place| is_to_do(project, place));
    first.or_else(|| texts_of(project, set).next()).unwrap_or(Place { file: 0, line: 0 })
}

/// Some choosers leave the extension out of a name that was typed.
fn with_its_extension(file: &Path) -> PathBuf {
    if is_a_translation(file) {
        return file.to_owned();
    }
    let mut path = file.as_os_str().to_owned();
    path.push(".");
    path.push(EXTENSION);
    path.into()
}

/// The texts of a file.
fn places(project: &Project, file: usize) -> impl DoubleEndedIterator<Item = Place> + Clone + use<> {
    (0..project.documents()[file].lines.len()).map(move |line| Place { file, line })
}

/// Groups the files of the story the way they are listed.
fn chapters(project: &Project) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = Vec::new();
    let documents = project.documents().iter().enumerate();
    for (file, document) in documents.filter(|(_, document)| document.section == Section::Story) {
        let folder =
            document.name.strip_prefix("story/").and_then(|path| path.split_once('/')).map(|(folder, _)| folder);
        match chapters.last_mut() {
            Some(chapter) if folder.is_some() && chapter.folder.as_deref() == folder => chapter.files.push(file),
            _ => chapters.push(Chapter { folder: folder.map(str::to_owned), files: vec![file] }),
        }
    }
    chapters
}
