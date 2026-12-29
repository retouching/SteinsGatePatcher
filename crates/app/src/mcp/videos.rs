//! The tools about the videos of the game: the lines that the translation adds to them, how they look, what they
//! follow, and what is heard.

mod hearing;
mod lines;
mod sheet;
mod track;

pub use hearing::show_sound;
pub use lines::{TIMES, read_lines, write_lines};
pub use sheet::{LINES, show_video};
pub use track::{SIDES, track_video};

use std::collections::BTreeMap;
use std::fmt::{self, Display, Write};
use std::io::ErrorKind;

use sgp_engine::bink::{Film, Header};
use sgp_engine::videos::{Line, Time, Video};
use sgp_engine::{Error, Movie, Problem, Project, Quality};

use super::tools::Arguments;
use super::{Answer, ENGLISH, Open, Refusal, Server, said};
use crate::language::place;

/// The lines of the videos, as the agent knows them.
pub type Known = BTreeMap<&'static str, Video>;

/// How the images of a video are counted: from 0, as in the studio.
#[derive(Debug, Clone, Copy)]
struct Reel {
    count: u32,
    /// Images each second.
    rate: f64,
    end: Time,
}

impl Reel {
    fn of(header: &Header) -> Self {
        let (images, seconds) = header.rate;
        Self {
            count: header.count() as u32,
            rate: f64::from(images) / f64::from(seconds),
            end: Time::new(header.duration().as_secs_f64()).unwrap_or_default(),
        }
    }

    fn time(self, image: u32) -> Time {
        Time::of_image(image, self.rate)
    }

    /// An image with its time.
    fn tell(self, image: u32) -> String {
        format!("{image} ({} s)", self.time(image).seconds())
    }

    /// The first and the last image where a line shows, if there is one.
    fn of_line(self, line: &Line) -> Option<(u32, u32)> {
        let [first, after] = [line.from, line.to].map(|time| time.first_image(self.rate));
        (first < after).then(|| (first, after - 1))
    }

    /// Refuses an image that the video does not have.
    fn check(self, image: u32) -> Result<(), String> {
        let last = self.count - 1;
        if image <= last { Ok(()) } else { Err(format!("there is no image {image}: they go from 0 to {last}")) }
    }
}

impl Display for Reel {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rate = (self.rate * 100.0).round() / 100.0;
        write!(out, "{} s, {} images, {rate} each second", self.end.seconds(), self.count)
    }
}

impl Open {
    /// A video of the game, from its name or its number.
    fn movie(&self, name: &str) -> Result<Movie, Refusal> {
        let wanted = name.trim().to_lowercase();
        let wanted = wanted.strip_suffix(".bk2").unwrap_or(&wanted);
        let is_it = |movie: &Movie| movie.name == wanted || number(movie).to_string() == wanted;
        let found = Movie::all(self.project.game()).into_iter().find(is_it);
        found.ok_or_else(|| format!("The game has no video named {name}. `list_videos` has their names.").into())
    }

    /// The lines of a video as they are now, which the agent is about to read.
    fn read_lines(&mut self, movie: &Movie) -> Result<Video, Refusal> {
        let video = read(&self.project, movie.name)?;
        self.videos.insert(movie.name, video.clone());
        Ok(video)
    }

    /// The lines that the agent has in mind when it gives their numbers.
    fn known_lines(&mut self, movie: &Movie) -> Result<Video, Refusal> {
        self.videos.get(movie.name).cloned().map_or_else(|| self.read_lines(movie), Ok)
    }

    /// Writes the lines that an agent changed, unless someone else changed them since it read them.
    fn save_lines(&mut self, movie: &Movie, reel: Reel, mut video: Video) -> Result<Video, Refusal> {
        let is_saved = {
            let _turn = self.turns.texts();
            video.save(self.project.folder())?
        };
        if is_saved {
            self.videos.insert(movie.name, video.clone());
            return Ok(video);
        }
        let video = self.read_lines(movie)?;
        let mut out = format!(
            "Someone else changed {} after you read it: nothing was written. Do your change again on what it has now.\n",
            Video::path_of(movie.name)
        );
        lines::write_briefly(&mut out, reel, &video, 0..video.len());
        Err(out.into())
    }
}

/// What the tools call a video, besides its name.
fn number(movie: &Movie) -> usize {
    movie.number + 1
}

fn read(project: &Project, name: &str) -> Result<Video, Refusal> {
    let path = project.folder().join(Video::path_of(name));
    match std::fs::read(&path) {
        Ok(data) => Ok(Video::read(name, &data)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Video::new(name)),
        Err(source) => Err(Error::Io { path, source }.into()),
    }
}

/// The same images as in the studio: between its two files, a video can be ahead by one.
fn film(movie: &Movie) -> Result<Film, Refusal> {
    if movie.path(Quality::Standard).is_err() {
        return Err(format!(
            "{}.bk2 is missing in the game. Steam brings it back when it verifies the integrity of the game files.",
            movie.name
        )
        .into());
    }
    Ok(movie.film(Quality::Standard)?.in_a_hurry())
}

/// Writes what is wrong with some lines, on a row for each problem.
fn write_problems<'p>(out: &mut String, problems: impl IntoIterator<Item = &'p (Option<usize>, Problem)>) {
    for (number, problem) in problems {
        let line = number.map_or(String::new(), |number| format!("line {}, ", number + 1));
        let _ = writeln!(out, "! {line}{}: {}", place(problem), ENGLISH.problem(&problem.kind));
    }
}

/// What the lines of some videos are.
#[derive(Debug, Default)]
struct Count {
    videos: usize,
    lines: usize,
    to_review: usize,
    problems: usize,
}

impl Count {
    fn add(&mut self, project: &Project, video: &Video, end: Option<Time>) {
        self.videos += usize::from(!video.is_empty());
        self.lines += video.len();
        self.to_review += video.lines().filter(|line| line.review).count();
        self.problems += video.problems(end, project.fonts()).len();
    }
}

impl Display for Count {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", counted(self.lines, "line"))?;
        if self.to_review > 0 {
            write!(out, ", {} to review", self.to_review)?;
        }
        if self.problems > 0 {
            write!(out, ", {}", counted(self.problems, "problem"))?;
        }
        Ok(())
    }
}

fn counted(count: usize, name: &str) -> String {
    format!("{count} {name}{}", if count == 1 { "" } else { "s" })
}

pub fn list_videos(server: &mut Server, _: &Arguments) -> Answer {
    let project = &server.open()?.project;
    let mut out = String::new();
    for movie in Movie::all(project.game()) {
        let reel = film(&movie).map(|film| Reel::of(film.header()));
        let mut count = Count::default();
        count.add(project, &read(project, movie.name)?, reel.as_ref().ok().map(|reel| reel.end));
        let _ = write!(out, "{} {}: ", number(&movie), movie.name);
        let _ = match reel {
            Ok(reel) => writeln!(out, "{reel}; {count}"),
            Err(Refusal(reason)) => writeln!(out, "{count}\n  ! {reason}"),
        };
        if !movie.has_room_for_lines() {
            out += "  ! the game does not show the lines of this video: they stay in the translation\n";
        }
    }
    said(out)
}

/// Whether a video has a line that the game can show.
pub fn has_lines(project: &Project) -> bool {
    let mut videos = Movie::all(project.game()).into_iter().filter_map(|movie| read(project, movie.name).ok());
    videos.any(|video| video.lines().any(|line| !line.review))
}

/// Writes how many videos have lines.
pub fn write_status(out: &mut String, project: &Project) {
    let mut count = Count::default();
    for movie in Movie::all(project.game()) {
        // The check says what is wrong with a file that cannot be read.
        let Ok(video) = read(project, movie.name) else { continue };
        let is_known = !video.is_empty();
        let end = is_known.then(|| film(&movie).ok()).flatten();
        count.add(project, &video, end.map(|film| Reel::of(film.header()).end));
    }
    let _ = match (count.videos, count.problems) {
        (0, 0) => {
            writeln!(out, "Videos: none has lines. Ask the user which ones need some: many have nothing to read.")
        }
        (videos, _) => writeln!(out, "Videos: {videos} with lines ({count}). `list_videos` says which ones."),
    };
}
