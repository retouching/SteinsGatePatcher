//! A video of the game, with the lines that the translation adds to it.

use eframe::egui::TextureHandle;
use sgp_engine::videos::{Time, Video};
use sgp_engine::{Error, Movie, Problem, Project};

use super::scout::Facts;
use crate::studio::Progress;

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
}

impl Reel {
    pub fn new(movie: Movie) -> Self {
        let video = Video::new(movie.name);
        Self { movie, video, facts: None, trouble: None, thumbnail: None, problems: Vec::new() }
    }

    /// Looks for the problems again: the lines have changed, or the length of the video is known.
    pub fn check(&mut self, project: &Project) {
        self.problems = self.video.problems(self.length(), project.fonts());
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
}
