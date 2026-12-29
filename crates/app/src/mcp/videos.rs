//! The tools about the videos of the game: the lines that the translation adds to them.

use std::fmt::{self, Display, Write};
use std::io::ErrorKind;

use sgp_engine::bink::{Film, Header};
use sgp_engine::videos::{Time, Video};
use sgp_engine::{Error, Movie, Project, Quality};

use super::tools::Arguments;
use super::{Answer, Refusal, Server, said};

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
}

impl Display for Reel {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rate = (self.rate * 100.0).round() / 100.0;
        write!(out, "{} s, {} images, {rate} each second", self.end.seconds(), self.count)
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
    }
    said(out)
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
