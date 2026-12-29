//! The videos of the game, and the lines that the translation adds to them.

mod list;
mod page;
mod reel;
mod scout;
mod worker;

use eframe::egui::{Context, TextureOptions};
use sgp_engine::{Movie, Project, Result};

use self::reel::Reel;
use self::scout::{Found, Wanted};
use self::worker::Worker;
use super::Progress;

/// The videos to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    WithLines,
    ToReview,
    Problems,
}

pub struct Videos {
    reels: Vec<Reel>,
    /// What is looked for in their names.
    pub search: String,
    pub filter: Filter,
    /// The videos of the list.
    pub rows: Vec<usize>,
    pub current: usize,
    /// Nothing until the videos are shown.
    scout: Option<Worker<Wanted, Found>>,
}

impl Videos {
    pub fn new(project: &Project) -> Self {
        let mut reels: Vec<_> = Movie::all(project.game()).into_iter().map(Reel::new).collect();
        for reel in &mut reels {
            // What cannot be read now is tried again with the other files.
            let _ = reel.video.refresh(project.folder(), std::iter::empty());
            reel.check(project);
        }
        let current = reels.iter().position(|reel| !reel.video.is_empty()).unwrap_or(0);
        let mut videos =
            Self { reels, search: String::new(), filter: Filter::All, rows: Vec::new(), current, scout: None };
        videos.list();
        videos
    }

    pub fn reel(&self, number: usize) -> &Reel {
        &self.reels[number]
    }

    pub fn current(&self) -> &Reel {
        &self.reels[self.current]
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
        let (mut has_changed, mut result) = (false, Ok(()));
        for reel in &mut self.reels {
            match reel.video.refresh(project.folder(), std::iter::empty()) {
                Ok(false) => {}
                Ok(true) => {
                    has_changed = true;
                    reel.check(project);
                }
                Err(error) => result = result.and(Err(error)),
            }
        }
        if has_changed {
            self.list();
        }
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

    /// Whether some videos are still to be looked at.
    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.scout.as_ref().is_some_and(Worker::is_busy)
    }
}
