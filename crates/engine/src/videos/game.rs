//! Shows the lines of the videos in the game.
//!
//! The lines are drawn on plates, which are backgrounds for the game. The scripts that play the videos show them at the
//! right times, with a silent sound as their clock.

mod code;
mod follower;
#[cfg(test)]
mod machine;
mod plates;
mod sites;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};
use std::sync::{Mutex, PoisonError};
use std::thread;

use zip::ZipArchive;

use super::{FOLDER, Mistake, Show, Time, Video, Way};
use crate::drawing::Fonts;
use crate::edition::Edition;
use crate::error::{Error, Result};
use crate::game::Game;
use crate::install::open_official;
use crate::movies::{Movie, Quality};
use crate::patch::BACKGROUNDS;
use crate::report::{ProblemKind, Report};
use crate::sc3::Script;
use crate::translation::Files;
use follower::{Action, Reel};
use plates::{FREE, Film, Plan};
use sites::{Failure, Reels};

/// The entry of `se.mpk` that gets the silent sound.
pub const SILENCE: usize = follower::SOUND as usize;
/// The videos that start again and again behind a scene or the title. The one of the phone lasts one second.
const LOOPS: [&str; 4] = ["imv001", "imv004", "imv038", "title"];
/// Twice what the file of a plate takes, unless it is full of large blurred words.
const PLATE_SIZE: u64 = 1 << 20;

/// What the lines of the videos change in the archives of the game.
#[derive(Default)]
pub struct GameLines {
    films: Vec<Film>,
    plan: Plan,
    /// The scripts that change, by their entries.
    scripts: BTreeMap<usize, Script>,
    /// How many entries `bg.mpk` has.
    backgrounds: usize,
    /// The lines that show, as text, with their files.
    content: Vec<(String, String)>,
    /// The files of the plates that were drawn with another one, by their numbers.
    ready: Mutex<BTreeMap<usize, Vec<u8>>>,
    /// The videos that get their lines in their pictures, instead of all that.
    burned: Vec<(Movie, Show)>,
}

impl GameLines {
    /// Reads the lines of a translation, and tells what is wrong in them. Without a way to show them, it tells what
    /// depends on it too.
    pub fn read(
        game: &Game,
        files: &Files,
        (edition, scripts): (Edition, &[Script]),
        (fonts, way): (&Fonts, Option<Way>),
        report: &mut Report,
    ) -> Result<Self> {
        let movies = Movie::all(game);
        let mut films = Vec::new();
        let mut videos: BTreeMap<usize, (&str, Video)> = BTreeMap::new();
        for path in files.list(FOLDER, &["toml"]) {
            let name = path[FOLDER.len() + 1..].rsplit_once('.').map_or("", |(name, _)| name);
            let Some(movie) = movies.iter().find(|movie| movie.name.eq_ignore_ascii_case(name)) else {
                report.add(path, 0, ProblemKind::UnknownFile);
                continue;
            };
            if let Some((other, _)) = videos.get(&movie.number) {
                report.add(path, 0, ProblemKind::SameTexts((*other).to_owned()));
                continue;
            }
            let video = Video::read(movie.name, &files.read(path)?);
            let measures = measures(movie);
            for (_, problem) in video.problems(measures.map(|(_, end)| end), fonts) {
                report.add(path, problem.line, problem.kind);
            }
            report.to_review += video.lines().filter(|line| line.review && line.is_for(edition)).count();
            match measures {
                _ if video.accepted(edition).next().is_none() => {}
                None => report.add(path, 0, ProblemKind::Video(Mistake::NoVideo)),
                Some((rate, end)) => {
                    let loops = LOOPS.contains(&movie.name);
                    films.push(Film { number: movie.number, show: video.in_game(edition, fonts), rate, end, loops });
                }
            }
            videos.insert(movie.number, (path, video));
        }
        let mut content = Vec::new();
        for (path, video) in films.iter().map(|film| &videos[&film.number]) {
            let lines: Vec<_> = video.accepted(edition).map(|(_, line)| line.written()).collect();
            report.lines += lines.len();
            content.push(((*path).to_owned(), format!("{:?}\n{}", video.place(), lines.concat())));
        }
        if films.is_empty() || way == Some(Way::Burned) {
            let shows = films.into_iter().filter_map(|film| {
                let movie = movies.iter().find(|movie| movie.number == film.number)?;
                Some((movie.clone(), film.show))
            });
            return Ok(Self { burned: shows.collect(), content, ..Self::default() });
        }
        // The first plates take entries that the game without a translation has too: a save that has their numbers can
        // still be loaded there.
        films.sort_by_key(|film| !sites::is_in_the_saves(film.number));
        let backgrounds = open_official(game, BACKGROUNDS)?.entries().len();
        loop {
            let plan = plates::plan(&films);
            match changed(scripts, &plan, backgrounds)? {
                Ok(scripts) => {
                    for &(number, line) in &plan.left_out {
                        let (path, video) = &videos[&number];
                        report.add(path, video.row_of(line), ProblemKind::Video(Mistake::TooMuch));
                    }
                    if way.is_some() {
                        let shown = films.iter().map(|film| videos[&film.number].1.accepted(edition).count());
                        report.lines = shown.sum::<usize>() - plan.left_out.len();
                    }
                    return Ok(Self { films, plan, scripts, backgrounds, content, ..Self::default() });
                }
                // A version of the game that nobody knew.
                Err(number) => {
                    films.retain(|film| film.number != number);
                    report.add(videos[&number].0, 0, ProblemKind::Video(Mistake::NotShown));
                }
            }
        }
    }

    /// The videos that get their lines in their pictures.
    pub fn burned(&self) -> &[(Movie, Show)] {
        &self.burned
    }

    /// What tells these lines from others: their files, and what the game shows of them.
    pub fn content(&self) -> impl Iterator<Item = [&str; 2]> {
        self.content.iter().map(|(path, lines)| [&**path, &**lines])
    }

    /// Whether the archives stay as they are.
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    /// A script of the game with what shows the lines, if it has a part in it.
    pub fn script(&self, entry: usize) -> Option<&Script> {
        self.scripts.get(&entry)
    }

    /// The entries of `bg.mpk` that get a plate, with the number of their plates. The last ones come after those of the
    /// game.
    pub fn plates(&self) -> impl Iterator<Item = (usize, usize)> {
        (0..self.plan.plates.len()).map(|plate| (entry_of(plate, self.backgrounds), plate))
    }

    /// Draws a plate, and makes its file. It is long: the plates that come next are drawn at the same time, and wait for
    /// their turn.
    pub fn draw(&self, plate: usize) -> Vec<u8> {
        /// Each one takes up to a hundred megabytes while it is drawn.
        const MOST: usize = 4;
        let mut ready = self.ready.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = ready.remove(&plate) {
            return file;
        }
        let count = thread::available_parallelism().map_or(1, |count| count.get().div_ceil(2).min(MOST));
        let last = self.plan.plates.len().min(plate + count);
        let make = |plate: usize| self.plan.plates[plate].draw(&self.films).to_fast_png();
        thread::scope(|scope| {
            let next: Vec<_> = (plate + 1..last).map(|plate| (plate, scope.spawn(move || make(plate)))).collect();
            let file = make(plate);
            ready.extend(next.into_iter().map(|(plate, file)| (plate, file.join().expect("a plate can be drawn"))));
            file
        })
    }

    /// What the archives take on the disk in more, or a bit less than this.
    pub fn size(&self) -> u64 {
        self.plan.plates.len() as u64 * PLATE_SIZE
    }
}

/// The images of a video each second, and its length.
fn measures(movie: &Movie) -> Option<(f64, Time)> {
    let film = movie.film(Quality::Standard).ok()?;
    let (pictures, seconds) = film.header().rate;
    Some((f64::from(pictures) / f64::from(seconds), Time::new(film.header().duration().as_secs_f64())?))
}

/// Where a plate goes in `bg.mpk`: in the place of a picture that nothing shows, then after the last one.
fn entry_of(plate: usize, backgrounds: usize) -> usize {
    let free = if FREE.iter().all(|&entry| entry < backgrounds) { &FREE[..] } else { &[] };
    free.get(plate).copied().unwrap_or_else(|| backgrounds + plate - free.len())
}

/// The scripts that show the plates, or the number of a video that they do not play as they should.
fn changed(scripts: &[Script], plan: &Plan, backgrounds: usize) -> Result<Result<BTreeMap<usize, Script>, usize>> {
    let mut changed = BTreeMap::new();
    if plan.reels.is_empty() {
        return Ok(Ok(changed));
    }
    let with_entries = |(number, reel): &(usize, Reel)| {
        let mut reel = reel.clone();
        for row in &mut reel.rows {
            if let Action::Load(plate) = &mut row.action {
                *plate = entry_of(*plate as usize, backgrounds) as i32;
            }
        }
        (*number, reel)
    };
    let common = scripts.iter().find(|script| script.name.eq_ignore_ascii_case(sites::COMMON));
    let common = common.ok_or_else(|| Error::game_file(sites::COMMON, "missing"))?;
    let mut unplayed: BTreeSet<_> = plan.reels.iter().map(|(number, _)| *number).collect();
    let reels = Reels::new(plan.reels.iter().map(with_entries).collect(), common.labels());
    for (entry, script) in scripts.iter().enumerate() {
        let mut parts = script.parts()?;
        match reels.as_ref().map_err(|&reason| Failure::Other(reason)).and_then(|it| it.put(&script.name, &mut parts)) {
            Ok(None) => {}
            Ok(Some(played)) => {
                played.iter().for_each(|number| _ = unplayed.remove(number));
                changed.insert(entry, Script::from_parts(&script.name, &parts)?);
            }
            Err(Failure::Missing(number)) => return Ok(Err(number)),
            Err(Failure::Other(reason)) => return Err(Error::game_file(&script.name, reason)),
        }
    }
    Ok(unplayed.first().map_or(Ok(changed), |&number| Err(number)))
}

/// The silent sound: 300 seconds of Ogg Vorbis, which always has the same number of bytes each second.
pub fn silence() -> Vec<u8> {
    const ZIP: &[u8] = include_bytes!("../../assets/silence.zip");
    let mut sound = Vec::new();
    let mut zip = ZipArchive::new(Cursor::new(ZIP)).expect("the program has it");
    zip.by_index(0).expect("the only file").read_to_end(&mut sound).expect("the sound is whole");
    sound
}
