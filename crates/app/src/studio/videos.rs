//! The videos of the game, and the lines that the translation adds to them.

mod bar;
mod booth;
mod draw;
mod edit;
mod follow;
mod frame;
mod hearing;
mod keys;
mod line;
mod lines;
mod list;
mod options;
mod overlay;
mod page;
mod panel;
mod pick;
mod place;
mod reel;
mod scout;
mod screen;
mod sound;
mod strip;
mod style;
mod timeline;
mod worker;
mod zoom;

use std::ops::Range;

use eframe::egui::{Context, TextureOptions};
use sgp_engine::videos::Time;
use sgp_engine::{Movie, Project, Result};

pub use self::booth::Booth;
use self::draw::Drawing;
use self::follow::Following;
pub use self::hearing::{Chosen, Hearing};
use self::pick::Picking;
use self::reel::{Reel, Refreshed};
use self::scout::{Found, Wanted};
use self::screen::Held;
use self::timeline::Timeline;
use self::worker::Worker;
use self::zoom::Zoom;
use super::Progress;

/// The videos to list, or the lines of one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    WithLines,
    ToReview,
    Problems,
}

/// What the start and the end of the lines are counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Time,
    Images,
}

/// What happened to some lines without a word on the page about it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Told {
    /// So many of them have left.
    Removed(usize),
    /// The usual place of the lines of the video is another one.
    Place([f64; 2]),
}

/// What has the place of the line under the video, for the line that is open.
enum Mode {
    Drawing(Drawing),
    Following(Box<Following>),
}

impl Mode {
    /// The number of the line.
    fn line(&mut self) -> &mut usize {
        match self {
            Self::Drawing(drawing) => &mut drawing.line,
            Self::Following(following) => &mut following.line,
        }
    }

    fn is_something_held(&self) -> bool {
        match self {
            Self::Drawing(drawing) => drawing.is_something_held(),
            Self::Following(following) => following.is_something_held(),
        }
    }

    /// Lets go of what the mouse holds.
    fn let_go(&mut self) {
        match self {
            Self::Drawing(drawing) => drawing.let_go(),
            Self::Following(following) => following.let_go(),
        }
    }
}

pub struct Videos {
    reels: Vec<Reel>,
    /// What is looked for in their names.
    pub search: String,
    pub filter: Filter,
    /// The videos of the list.
    pub rows: Vec<usize>,
    pub current: usize,
    /// The videos are listed, and not the lines of one of them.
    pub is_choosing: bool,
    /// The lines to list.
    kept: Filter,
    unit: Unit,
    /// The keyboard goes to the text of the line.
    wants_text: bool,
    /// The video goes to the line that is open, as soon as it can.
    comes: bool,
    /// When the line that someone is marking starts, as long as they hold its key.
    marked: Option<Time>,
    /// What has just happened, and when.
    told: Option<(Told, f64)>,
    /// What the mouse moves on the picture.
    held: Option<Held>,
    zoom: Zoom,
    /// The lines that show are those of the next image, with 1, or of the one before, with -1.
    shift: i64,
    /// The tools that someone uses on the picture.
    mode: Option<Mode>,
    /// The next click on the picture takes a color.
    picking: Option<Picking>,
    /// Someone was writing in a field at the last picture of the window.
    was_writing: bool,
    /// The part of the text of a line that is chosen, with the number of the line.
    words: (usize, Range<usize>),
    /// Nothing until the videos are shown.
    scout: Option<Worker<Wanted, Found>>,
    /// The video that is open, as long as the page is there.
    booth: Option<Booth>,
    hearing: Hearing,
    timeline: Timeline,
    /// The panel of the settings lists what the keyboard does.
    has_shortcuts: bool,
    /// The lines show over the video.
    pub has_texts: bool,
    pub speed: f64,
}

impl Videos {
    pub fn new(project: &Project, hearing: Hearing) -> Self {
        let mut reels: Vec<_> = Movie::all(project.game()).into_iter().map(Reel::new).collect();
        for reel in &mut reels {
            // What cannot be read now is tried again with the other files.
            let _ = reel.refresh(project.folder());
            reel.check(project);
        }
        let current = reels.iter().position(|reel| !reel.video.is_empty()).unwrap_or(0);
        let mut videos = Self {
            reels,
            search: String::new(),
            filter: Filter::All,
            rows: Vec::new(),
            current,
            is_choosing: true,
            kept: Filter::All,
            unit: Unit::Time,
            wants_text: false,
            comes: false,
            marked: None,
            told: None,
            held: None,
            zoom: Zoom::default(),
            shift: 0,
            mode: None,
            picking: None,
            was_writing: false,
            words: (0, 0..0),
            scout: None,
            booth: None,
            hearing,
            timeline: Timeline::default(),
            has_shortcuts: false,
            has_texts: true,
            speed: 1.0,
        };
        videos.list();
        videos
    }

    pub fn reel(&self, number: usize) -> &Reel {
        &self.reels[number]
    }

    pub fn current(&self) -> &Reel {
        &self.reels[self.current]
    }

    /// Whether the game has a line to show.
    pub fn has_accepted_lines(&self) -> bool {
        self.reels.iter().any(|reel| reel.video.lines().any(|line| !line.review))
    }

    /// What is left to look at in all the videos.
    pub fn left(&self) -> Progress {
        self.reels.iter().map(Reel::left).fold(Progress::default(), |all, reel| Progress {
            to_review: all.to_review + reel.to_review,
            wrong: all.wrong + reel.wrong,
            ..all
        })
    }

    /// Lists the videos again.
    pub fn list(&mut self) {
        let words = self.search.trim().to_lowercase();
        let is_wanted = |reel: &Reel| {
            let left = reel.left();
            let is_kept = match self.filter {
                Filter::All => true,
                Filter::WithLines => !reel.video.is_empty(),
                Filter::ToReview => left.to_review > 0,
                Filter::Problems => left.wrong > 0,
            };
            is_kept && reel.movie.name.contains(&words)
        };
        self.rows = (0..self.reels.len()).filter(|&number| is_wanted(&self.reels[number])).collect();
    }

    /// Goes to the next video of the list, or to the previous one.
    pub fn step(&mut self, is_forward: bool) {
        let next = if is_forward {
            self.rows.iter().find(|&&row| row > self.current)
        } else {
            self.rows.iter().rfind(|&&row| row < self.current)
        };
        self.current = next.copied().unwrap_or(self.current);
    }

    /// Lists the lines of a video. From what is left to look at in all of them, it opens on the first line of this kind.
    pub fn open_lines(&mut self, number: usize) {
        (self.current, self.is_choosing, self.kept) = (number, false, Filter::All);
        // Nothing of another video goes on in this one.
        (self.mode, self.picking, self.marked) = (None, None, None);
        self.let_go();
        let reel = &mut self.reels[number];
        let is_wanted = |&line: &usize| match self.filter {
            Filter::All | Filter::WithLines => false,
            Filter::ToReview => reel.video.line(line).review,
            Filter::Problems => reel.problem_of(line).is_some(),
        };
        if let Some(line) = reel.order().into_iter().find(is_wanted) {
            reel.choose(Some(line));
            self.comes = true;
        }
    }

    /// Lists the lines of the video that is there: someone works on them.
    fn work_on_the_lines(&mut self) {
        if std::mem::take(&mut self.is_choosing) {
            self.kept = Filter::All;
        }
    }

    /// Opens the first line of a kind, among all the videos.
    pub fn open_first(&mut self, filter: Filter) {
        self.search.clear();
        self.filter = filter;
        self.list();
        if let Some(&first) = self.rows.first() {
            self.open_lines(first);
        }
    }

    /// Opens the chosen video, unless it is there or cannot be shown.
    fn open(&mut self, ctx: &Context) {
        let reel = &mut self.reels[self.current];
        if reel.current().is_none() {
            reel.choose(reel.order().first().copied());
        }
        self.bring(ctx);
        if std::mem::take(&mut self.comes) {
            self.come();
        }
    }

    fn bring(&mut self, ctx: &Context) {
        if self.booth.as_ref().is_some_and(|booth| booth.number == self.current) {
            return;
        }
        // The last one lets the sound card go first.
        self.leave();
        let reel = &mut self.reels[self.current];
        if reel.trouble.is_some() {
            return;
        }
        match Booth::open(ctx, self.current, &reel.movie, self.hearing.cards.clone()) {
            Ok(mut booth) => {
                reel.facts = Some(booth.facts);
                let first = reel.current_line().map(|line| line.from.first_image(booth.facts.rate));
                let place = reel.place.or(first).unwrap_or(0);
                booth.go_to(place);
                booth.player.set_speed(self.speed);
                self.hearing.set(&booth.player);
                self.booth = Some(booth);
                self.zoom = Zoom::default();
            }
            Err(error) => reel.trouble = Some(error),
        }
    }

    /// Closes the video, which stops and lets the sound card go. It opens again where it was.
    pub fn leave(&mut self) {
        self.marked = None;
        if let Some(mut booth) = self.booth.take() {
            self.reels[booth.number].place = Some(booth.image());
        }
    }

    /// Whether the mouse has taken something on the picture.
    fn is_something_held(&self) -> bool {
        self.held.is_some() || self.mode.as_ref().is_some_and(Mode::is_something_held)
    }

    /// Shows the line that is open, unless the image that is there does.
    fn come(&mut self) {
        let (Some(booth), Some(line)) = (&mut self.booth, self.reels[self.current].current_line()) else { return };
        let image = booth.image();
        if line.shows_at(booth.time_of(image)) {
            return;
        }
        // Once its words have come.
        let half = (line.to.seconds() - line.from.seconds()) / 2.0;
        let at = line.from.seconds() + line.fade[0].seconds().min(half);
        booth.player.pause();
        booth.go_to(Time::new(at).unwrap_or(line.from).first_image(booth.facts.rate));
    }

    /// The image of the screen, and when it starts.
    fn here(&mut self) -> Option<(u32, Time)> {
        let booth = self.booth.as_mut()?;
        let image = booth.image();
        Some((image, booth.time_of(image)))
    }

    /// Whether the video that is open has a sound.
    fn has_sound(&self) -> bool {
        self.booth.as_ref().is_some_and(|booth| booth.player.header().has_sound())
    }

    /// Stops at a moment, in seconds.
    fn seek(&mut self, seconds: f64) {
        let Some(booth) = &mut self.booth else { return };
        let image = Time::new(seconds.max(0.0)).unwrap_or_default().image(booth.facts.rate);
        booth.player.pause();
        if booth.image() != image.min(booth.last()) {
            booth.go_to(image);
        }
    }

    fn count_in(&mut self, unit: Unit) {
        self.unit = unit;
        if let Some((_, now)) = self.here()
            && let Some(facts) = self.current().facts
        {
            self.timeline.count_in(unit, facts, now.seconds());
        }
    }

    pub fn play_or_pause(&mut self) {
        let Some(booth) = &mut self.booth else { return };
        if booth.player.is_playing() { booth.player.pause() } else { booth.player.play() }
    }

    /// Stops so many images further, or before.
    fn step_images(&mut self, by: i32) {
        if let Some(booth) = &mut self.booth {
            booth.player.step(by as isize);
        }
    }

    /// Goes so many seconds further, or before, and plays on if it was playing.
    fn jump(&mut self, seconds: f64) {
        if let Some(booth) = &mut self.booth {
            let images = (seconds * booth.facts.rate).round() as i32;
            let image = booth.image().saturating_add_signed(images);
            booth.go_to(image);
        }
    }

    /// The volume or the output has changed.
    fn hear(&self) {
        if let Some(booth) = &self.booth {
            self.hearing.set(&booth.player);
        }
    }

    fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
        if let Some(booth) = &self.booth {
            booth.player.set_speed(speed);
        }
    }

    /// Asks for what the list shows of each video, once. `room` is that of a thumbnail, in pixels.
    fn look(&mut self, ctx: &Context, room: (usize, usize)) {
        if self.scout.is_none() {
            let scout = scout::start(ctx);
            scout.ask((self.reels.iter().map(|reel| reel.movie.clone()).collect(), room));
            self.scout = Some(scout);
        }
    }

    /// Takes what was found since the last picture of the window.
    pub fn follow(&mut self, ctx: &Context, project: &Project) {
        for found in self.scout.iter().flat_map(Worker::answers) {
            match found {
                Found::Facts(number, facts) => {
                    self.reels[number].facts = Some(facts);
                    self.reels[number].check(project);
                }
                Found::Thumbnail(number, image) => {
                    let name = format!("thumbnail of the video {number}");
                    self.reels[number].thumbnail = Some(ctx.load_texture(name, image, TextureOptions::LINEAR));
                }
                Found::Trouble(number, error) => self.reels[number].trouble = Some(error),
            }
        }
    }

    /// Reads again the files that another program changed. One that cannot be read stops nothing else.
    pub fn refresh(&mut self, project: &Project) -> Result<()> {
        let (mut read, mut result) = (Vec::new(), Ok(()));
        for (number, reel) in self.reels.iter_mut().enumerate() {
            match reel.refresh(project.folder()) {
                Ok(Refreshed::Nothing) => {}
                Ok(Refreshed::Read(open)) => {
                    read.push((number, open));
                    reel.check(project);
                }
                Err(error) => result = result.and(Err(error)),
            }
        }
        self.take_what_was_read(&read);
        result
    }

    /// Another program has changed these videos. Each comes with the number of the line that was open in it, unless the
    /// line has left.
    fn take_what_was_read(&mut self, read: &[(usize, Option<usize>)]) {
        if read.is_empty() {
            return;
        }
        let own: Vec<_> = read.iter().filter(|(number, _)| *number == self.current).map(|(_, open)| *open).collect();
        if let Some(&open) = own.last() {
            self.let_go();
            match (&mut self.mode, open.filter(|_| own.iter().all(Option::is_some))) {
                (Some(mode), Some(line)) => *mode.line() = line,
                (mode, _) => *mode = None,
            }
        }
        self.list();
    }

    /// The tools leave with the line that they are for.
    fn check_the_mode(&mut self) {
        let line = self.mode.as_mut().map(|mode| *mode.line());
        let is_there = !self.is_choosing && self.booth.is_some() && self.current().current() == line;
        if line.is_some() && !is_there {
            (self.mode, self.picking) = (None, None);
        }
        let count = self.current().current_line().map_or(0, |line| line.shapes.len());
        if let Some(Mode::Drawing(drawing)) = &mut self.mode {
            // It may have left with what was undone.
            drawing.shape = drawing.shape.filter(|&shape| shape < count);
        }
        self.picking = self.picking.filter(|_| self.current().current().is_some());
    }

    /// The lines have other numbers: what the mouse holds may be another one.
    fn let_go(&mut self) {
        self.held = None;
        self.mode.iter_mut().for_each(Mode::let_go);
        self.timeline.let_go();
    }

    /// How many videos have lines that are not on the disk.
    pub fn changes(&self) -> usize {
        self.reels.iter().filter(|reel| reel.video.is_changed()).count()
    }

    /// Writes the lines that have changed. What someone else wrote meanwhile stays.
    pub fn save(&mut self, project: &Project) -> Result<()> {
        /// Nobody writes a file more often than this in a row.
        const TRIES: usize = 4;
        let (mut result, mut read) = (Ok(()), Vec::new());
        for (number, reel) in self.reels.iter_mut().enumerate().filter(|(_, reel)| reel.video.is_changed()) {
            let mut write = || {
                for _ in 0..TRIES {
                    if reel.video.save(project.folder())? {
                        break;
                    }
                    if let Refreshed::Read(open) = reel.refresh(project.folder())? {
                        reel.check(project);
                        read.push((number, open));
                    }
                }
                Ok(())
            };
            result = result.and(write());
        }
        self.take_what_was_read(&read);
        result
    }

    /// The letters of the translation may have changed: looks for the problems of all the lines again.
    pub fn check(&mut self, project: &Project) {
        self.reels.iter_mut().for_each(|reel| reel.check(project));
        self.list();
    }

    /// Leaves what can be done again.
    pub fn rest(&mut self) {
        self.scout = None;
        self.reels.iter_mut().for_each(|reel| reel.thumbnail = None);
    }

    /// Whether something is still to be read or drawn.
    #[cfg(test)]
    pub fn is_busy(&mut self) -> bool {
        self.hearing.is_busy()
            || self.is_choosing && self.scout.as_ref().is_some_and(Worker::is_busy)
            || self.booth.as_mut().is_some_and(|booth| !booth.is_drawn())
    }

    /// The left, the top, the right and the bottom of what shows of the screen.
    #[cfg(test)]
    pub fn part(&self) -> [f64; 4] {
        self.zoom.part()
    }

    #[cfg(test)]
    pub fn booth(&mut self) -> Option<&mut Booth> {
        self.booth.as_mut()
    }
}
