//! A video of the game, with the lines that the translation adds to it, and what someone does with them.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui::{Id, TextureHandle};
use sgp_engine::videos::{Line, Time, Video};
use sgp_engine::{Error, Movie, Problem, Project, Result};

use super::keys::set_times;
use super::scout::Facts;
use crate::studio::Progress;

/// How many changes can be undone.
const MOST: usize = 200;
/// Someone who stops this long starts another change, in seconds.
const PAUSE: f64 = 1.0;
/// How long a new line shows when nothing says it.
const USUAL: f64 = 2.0;
/// The end of a video that could not be read, in seconds.
const LONGEST: f64 = 3600.0;

/// What a change is about. Those that follow each other about the same thing are undone together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Alone,
    /// Until someone stops for a moment.
    Typing(Id),
    /// As long as the mouse holds something.
    Held(&'static str),
}

impl About {
    /// What someone types, or changes with the arrows.
    pub fn typing(what: &'static str) -> Self {
        Self::Typing(Id::unique(what))
    }
}

/// What a change has done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    Nothing,
    /// These lines are not the same, and the others still have their numbers.
    Lines(Vec<usize>),
    All,
}

/// What the file of the video had for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    Nothing,
    /// Another program changed it. The line that was open is this one now, unless it has left.
    Read(Option<usize>),
}

pub struct Reel {
    pub movie: Movie,
    pub video: Video,
    /// Nothing until the file of the video is read.
    pub facts: Option<Facts>,
    /// Why the video cannot be shown.
    pub trouble: Option<Error>,
    pub thumbnail: Option<TextureHandle>,
    /// What someone has to look at, with the number of the line where it is.
    pub problems: Vec<(Option<usize>, Problem)>,
    /// Goes up with each change of the lines, or of their letters.
    pub revision: u64,
    /// The image where the video was left, once it was open.
    pub place: Option<u32>,
    /// The line that is open, and those that change with it. It is one of them.
    current: Option<usize>,
    chosen: BTreeSet<usize>,
    undo: Vec<Moment>,
    redo: Vec<Moment>,
    /// The last change, and when it was made.
    last: Option<(About, f64)>,
}

/// The lines as they were.
struct Moment {
    video: Video,
    current: Option<usize>,
    chosen: BTreeSet<usize>,
}

impl Reel {
    pub fn new(movie: Movie) -> Self {
        let video = Video::new(movie.name);
        Self {
            movie,
            video,
            facts: None,
            trouble: None,
            thumbnail: None,
            problems: Vec::new(),
            revision: 0,
            place: None,
            current: None,
            chosen: BTreeSet::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            last: None,
        }
    }

    /// Looks for the problems again: the lines have changed, or the length of the video is known.
    pub fn check(&mut self, project: &Project) {
        self.revision += 1;
        self.problems = self.video.problems(self.length(), project.fonts());
    }

    /// The same after a change of the lines. Those that have not changed still have the same problems.
    pub fn check_again(&mut self, project: &Project, changed: &Changed) {
        let lines = match changed {
            Changed::Nothing => return,
            Changed::Lines(lines) => lines,
            Changed::All => return self.check(project),
        };
        self.revision += 1;
        self.problems.retain(|(line, _)| line.is_none_or(|line| !lines.contains(&line)));
        for &line in lines {
            let found = self.video.problems_of(line, self.length(), project.fonts());
            self.problems.extend(found.into_iter().map(|problem| (Some(line), problem)));
        }
        self.problems.sort_by_key(|(line, _)| *line);
    }

    pub fn length(&self) -> Option<Time> {
        self.facts.map(|facts| facts.length)
    }

    /// What is left to look at.
    pub fn left(&self) -> Progress {
        let to_review = self.video.lines().filter(|line| line.review).count();
        let mut lines: Vec<_> = self.problems.iter().map(|(line, _)| *line).collect();
        lines.dedup();
        Progress { to_review, wrong: lines.len(), ..Progress::default() }
    }

    /// What is wrong with a line.
    pub fn problem_of(&self, line: usize) -> Option<&Problem> {
        self.problems.iter().find(|(place, _)| *place == Some(line)).map(|(_, problem)| problem)
    }

    /// The lines as they come in the video. In the file, they can be in any order.
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.video.len()).collect();
        order.sort_by_key(|&line| self.video.line(line).from);
        order
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn current_line(&self) -> Option<&Line> {
        self.current.map(|line| self.video.line(line))
    }

    /// The lines that change together.
    pub fn chosen(&self) -> &BTreeSet<usize> {
        &self.chosen
    }

    /// Opens a line, alone.
    pub fn choose(&mut self, line: Option<usize>) {
        self.current = line;
        self.chosen = line.into_iter().collect();
        self.last = None;
    }

    /// Opens one of the lines that change together.
    pub fn open(&mut self, line: usize) {
        self.current = Some(line);
        self.last = None;
    }

    /// Adds a line to those that change together, or takes it away. One of them is always open.
    pub fn choose_too(&mut self, line: usize) {
        if self.chosen.len() > 1 && self.chosen.remove(&line) {
            self.current = self.current.filter(|&current| current != line).or(self.chosen.first().copied());
        } else {
            self.chosen.insert(line);
            self.current = Some(line);
        }
        self.last = None;
    }

    /// Chooses all the lines from the one that is open to another one, which is open then.
    pub fn choose_up_to(&mut self, line: usize) {
        let order = self.order();
        let place = |wanted: usize| order.iter().position(|&line| line == wanted);
        let (Some(from), Some(to)) = (self.current.and_then(place), place(line)) else {
            return self.choose(Some(line));
        };
        self.chosen = order[from.min(to)..=from.max(to)].iter().copied().collect();
        self.current = Some(line);
        self.last = None;
    }

    /// The line that comes after the one that is open, or before it.
    pub fn next(&self, is_forward: bool) -> Option<usize> {
        let current = self.current?;
        if !is_forward {
            return self.before(current);
        }
        let order = self.order();
        let at = order.iter().position(|&line| line == current)?;
        order.get(at + 1).copied()
    }

    /// The line that comes before another one.
    pub fn before(&self, line: usize) -> Option<usize> {
        let order = self.order();
        let at = order.iter().position(|&other| other == line)?;
        order.get(at.checked_sub(1)?).copied()
    }

    /// What changes now is not undone with what changed until now.
    pub fn settle(&mut self) {
        self.last = None;
    }

    /// Changes the lines, and keeps what they were to go back to it. Tells what is not the same.
    pub fn change(&mut self, about: About, now: f64, change: impl FnOnce(&mut Self)) -> Changed {
        let (former, last) = (self.moment(), self.last);
        change(self);
        let was = &former.video;
        let changed = if was.place() != self.video.place() || was.len() != self.video.len() {
            Changed::All
        } else {
            let pairs = was.lines().zip(self.video.lines()).enumerate();
            let lines: Vec<_> = pairs.filter(|(_, (was, is))| was != is).map(|(number, _)| number).collect();
            if lines.is_empty() { Changed::Nothing } else { Changed::Lines(lines) }
        };
        if changed == Changed::Nothing {
            return changed;
        }
        let is_the_same = match (about, last) {
            (About::Typing(_), Some((last, at))) => last == about && now < at + PAUSE,
            (About::Held(_), Some((last, _))) => last == about,
            _ => false,
        };
        if !is_the_same {
            self.undo.push(former);
            if self.undo.len() > MOST {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = Some((about, now));
        changed
    }

    fn moment(&self) -> Moment {
        Moment { video: self.video.clone(), current: self.current, chosen: self.chosen.clone() }
    }

    pub fn can_go(&self, is_back: bool) -> bool {
        !if is_back { &self.undo } else { &self.redo }.is_empty()
    }

    /// Undoes the last change, or does it again. Returns whether there was one.
    pub fn go(&mut self, is_back: bool) -> Result<bool> {
        let now = self.moment();
        let (from, to) = if is_back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(moment) = from.last() else { return Ok(false) };
        self.video.go_back(&moment.video)?;
        to.push(now);
        self.stand_at_the_end_of(is_back);
        Ok(true)
    }

    /// Takes the last moment of a side, once the lines are those that it has.
    fn stand_at_the_end_of(&mut self, is_back: bool) {
        let side = if is_back { &mut self.undo } else { &mut self.redo };
        if let Some(moment) = side.pop() {
            (self.current, self.chosen) = (moment.current, moment.chosen);
        }
        self.last = None;
    }

    /// Puts back what the mouse has changed since it took something, as if it had not. Says whether it had.
    pub fn take_back(&mut self) -> Result<bool> {
        let is_held = matches!(self.last, Some((About::Held(_), _)));
        let Some(moment) = self.undo.last().filter(|_| is_held) else { return Ok(false) };
        self.video.go_back(&moment.video)?;
        self.stand_at_the_end_of(true);
        Ok(true)
    }

    /// Reads the file again if another program changed it. The same line stays open.
    pub fn refresh(&mut self, folder: &Path) -> Result<Refreshed> {
        let former: Vec<_> = self.chosen.iter().map(|&line| (line, self.video.line(line).clone())).collect();
        let count = self.video.len();
        let others = self.undo.iter_mut().chain(&mut self.redo).map(|moment| &mut moment.video);
        if !self.video.refresh(folder, others)? {
            return Ok(Refreshed::Nothing);
        }
        let video = &self.video;
        let found = |number: usize, line: &Line| {
            let close = |is_it: &dyn Fn(&Line) -> bool| {
                let same = video.lines().enumerate().filter(|(_, other)| is_it(other));
                same.map(|(place, _)| place).min_by_key(|place| place.abs_diff(number))
            };
            let is_rewritten = |other: &Line| other.from == line.from && video.len() == count;
            let has_its_words = |other: &Line| other.text == line.text && !line.text.is_empty();
            close(&|other| other == line).or_else(|| close(&is_rewritten)).or_else(|| close(&has_its_words))
        };
        let places: Vec<_> = former.iter().map(|(number, line)| (*number, found(*number, line))).collect();
        let open = places.iter().find(|(number, _)| Some(*number) == self.current).and_then(|(_, place)| *place);
        // Another one is open when it has left: the one that starts then, or that has its place.
        let next = |(number, line): &(usize, Line)| {
            let starts = video.lines().position(|other| other.from == line.from);
            starts.or_else(|| (*number).min(video.len().checked_sub(1)?).into())
        };
        let was_open = former.iter().find(|(number, _)| Some(*number) == self.current);
        self.current = open.or_else(|| was_open.and_then(next));
        self.chosen = places.into_iter().filter_map(|(_, place)| place).chain(self.current).collect();
        // The former ones can say another number of a line that is not there any more.
        for moment in self.undo.iter_mut().chain(&mut self.redo) {
            let count = moment.video.len();
            moment.chosen.retain(|&line| line < count);
            moment.current = moment.current.filter(|&line| line < count).or(moment.chosen.first().copied());
        }
        self.last = None;
        Ok(Refreshed::Read(open))
    }

    pub fn end(&self) -> Time {
        self.length().or(Time::new(LONGEST)).unwrap_or_default()
    }

    /// The start of the image that is the closest to a moment, in the video or at its end.
    pub fn on_an_image(&self, at: Time) -> Time {
        let Some(facts) = self.facts else { return at };
        let image = (at.seconds() * facts.rate).round() as u32;
        Time::of_image(image.min(facts.count), facts.rate)
    }

    /// When the image that shows at a moment starts.
    pub fn start_of_the_image(&self, at: Time) -> Time {
        self.facts.map_or(at, |facts| Time::of_image(at.image(facts.rate), facts.rate))
    }

    /// How long the shortest line shows, in seconds: an image.
    pub fn least(&self) -> f64 {
        self.facts.map_or(0.1, |facts| 1.0 / facts.rate)
    }

    /// Changes each of the lines that are chosen.
    pub fn each(&mut self, mut change: impl FnMut(&mut Line)) {
        for number in self.chosen.clone() {
            let mut line = self.video.line(number).clone();
            change(&mut line);
            self.video.set(number, line);
        }
    }

    /// Changes the line that is open.
    pub fn edit(&mut self, change: impl FnOnce(&mut Line)) {
        if let Some(number) = self.current {
            let mut line = self.video.line(number).clone();
            change(&mut line);
            self.video.set(number, line);
        }
    }

    /// A new line, open. Without an end, it stops where the next one starts, or after a while.
    pub fn add(&mut self, from: Time, to: Option<Time>) {
        let least = Time::new(from.seconds() + self.least()).unwrap_or(from);
        let next =
            self.video.lines().map(|line| line.from).filter(|start| start.seconds() > from.seconds() + 0.05).min();
        let usual = Time::new(from.seconds() + USUAL).unwrap_or(from);
        let to = to.unwrap_or_else(|| next.map_or(usual, |next| next.min(usual)));
        let to = self.on_an_image(to.min(self.end())).max(least);
        let number = self.video.add(Line { from, to, ..Line::default() });
        self.choose(Some(number));
    }

    /// The same line again, just after the one that is open.
    pub fn duplicate(&mut self) {
        let Some(line) = self.current_line().cloned() else { return };
        let (end, least) = (self.end().seconds(), self.least());
        let time = |seconds: f64| self.on_an_image(Time::new(seconds.min(end)).unwrap_or_default());
        let from = time(line.to.seconds().min(end - least.max(0.1)).max(0.0));
        let length = line.to.seconds() - line.from.seconds();
        let to = time(from.seconds() + length.max(least));
        let number = self.video.add(self.moved(line, from, to));
        self.choose(Some(number));
    }

    /// Cuts the line that is open: at this moment if it shows then, or in its middle.
    pub fn cut(&mut self, at: Time) {
        let Some(number) = self.current else { return };
        let line = self.video.line(number);
        let middle = Time::new((line.from.seconds() + line.to.seconds()) / 2.0).unwrap_or(at);
        let middle = self.on_an_image(middle);
        if self.video.cut(number, at) || self.video.cut(number, middle) {
            self.choose(Some(number));
        }
    }

    /// Takes the chosen lines away. The next one is open then. Returns how many there were.
    pub fn remove(&mut self) -> usize {
        let order = self.order();
        let chosen = std::mem::take(&mut self.chosen);
        let first = order.iter().position(|line| chosen.contains(line)).unwrap_or(0);
        let left: Vec<_> = order.into_iter().filter(|line| !chosen.contains(line)).collect();
        let next = left.get(first).or(left.last()).copied();
        chosen.iter().rev().for_each(|&line| _ = self.video.remove(line));
        self.choose(next.map(|line| line - chosen.range(..line).count()));
        chosen.len()
    }

    /// Changes when the line starts, or when it ends. The other one stays on its side, and an image shows at least.
    pub fn set_side(&mut self, side: Side, at: Time) {
        let (end, least) = (self.end().seconds(), self.least());
        let on_an_image =
            |at: f64, from: f64, to: f64| self.on_an_image(Time::new(at.min(to).max(from)).unwrap_or_default());
        let (last, asked) = (end - least, at.seconds());
        let (at, other) = match side {
            Side::Start => (on_an_image(asked, 0.0, last), on_an_image(asked.min(last) + 1.0, 0.0, end)),
            Side::End => (on_an_image(asked, least, end), on_an_image(asked.min(end) - 1.0, 0.0, last)),
        };
        let is_before = |from: Time, to: Time| to.seconds() - from.seconds() > least / 2.0;
        self.edit(|line| {
            let (from, to) = match side {
                Side::Start => (at, if is_before(at, line.to) { line.to } else { other }),
                Side::End => (if is_before(line.from, at) { line.from } else { other }, at),
            };
            set_times(line, from, to);
        });
    }

    /// A line at another moment, with all that it does. What it follows in the video stays where it is.
    pub fn moved(&self, mut line: Line, from: Time, to: Time) -> Line {
        let (start, by) = (line.from, from.seconds() - line.from.seconds());
        let last = self.start_of_the_image(Time::new(to.seconds() - 0.0015).unwrap_or(from)).max(from);
        for key in &mut line.keys {
            let at = Time::new((key.at.seconds() + by).max(0.0)).unwrap_or_default();
            key.at = match key.at {
                was if was == start => from,
                // Rounded, it could be on the image before.
                was if was == self.start_of_the_image(was) => self.on_an_image(at),
                _ => at,
            };
            // It could also be on the image that comes after the line.
            if key.at == to {
                key.at = last;
            }
        }
        // Two of them can be on the same image then.
        if !line.keys.is_sorted_by(|key, next| key.at < next.at) {
            std::mem::take(&mut line.keys).into_iter().for_each(|key| line.put_key(key));
        }
        line.set_times(from, to);
        line
    }
}

/// Where a line starts, and where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Start,
    End,
}
