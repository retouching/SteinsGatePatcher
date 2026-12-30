//! Puts the lines of the videos in their pictures.
//!
//! From a picture that needs nothing before it to the next one, a video is a passage: each one can be written apart, and
//! those without a line stay as they are.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use super::Time;
use super::show::{Scene, Show};
use crate::bink::{self, Above, Copy, Ink, Rewriter, Video};
use crate::captions::{Seal, fingerprint};
use crate::error::Result;
use crate::progress::Progress;

/// Another one when the same lines give something else, for the videos to be written again.
const WAY: &str = "1";
/// A picture with a line takes as long to write as this many pixels for each byte to copy, when all the threads work.
const EFFORT: u64 = 6;

/// A file of a video that gets lines.
pub(crate) struct Burn<'s> {
    /// The official file.
    pub from: PathBuf,
    /// The one to write.
    pub to: PathBuf,
    pub show: &'s Show,
    /// The one that has another state of the lines, and the seals of its passages.
    pub former: Option<(PathBuf, Vec<String>)>,
}

/// The same file, with what there is to do.
pub(crate) struct Film<'s> {
    burn: Burn<'s>,
    /// Images in a second.
    rate: f64,
    size: (usize, usize),
    /// What the official file takes.
    length: u64,
    passages: Vec<Passage>,
}

struct Passage {
    pictures: Range<usize>,
    /// The last picture with a line.
    last: Option<usize>,
    /// What tells the lines from others. Empty when there is none.
    seal: String,
    origin: Origin,
}

/// Where the pictures of a passage come from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Official,
    Former,
    New,
}

/// What is above a picture.
struct Drawing {
    scene: Scene,
    ink: Option<Ink>,
}

impl<'s> Film<'s> {
    pub fn plan(burn: Burn<'s>) -> Result<Self> {
        let mut video = bink::open(&burn.from)?;
        let head = video.head().and_then(|head| Ok(fingerprint(&head[..])?)).map_err(|fault| fault.of(&burn.from))?;
        let header = &video.header;
        let rate = f64::from(header.rate.0) / f64::from(header.rate.1);
        let time = |picture: usize| Time::of_image(picture as u32, rate);
        let passage = |(number, pictures): (usize, Range<usize>)| {
            let last = pictures.clone().rfind(|&picture| burn.show.has_a_line(time(picture)));
            let seal = last.map_or_else(String::new, |_| {
                let mut seal = Seal::default();
                seal.add([WAY, &head]);
                burn.show.mark(&mut seal, time(pictures.start)..time(pictures.end));
                seal.close()
            });
            let former = burn.former.as_ref().and_then(|(_, seals)| seals.get(number));
            let origin = match last {
                None => Origin::Official,
                Some(_) if former == Some(&seal) => Origin::Former,
                Some(_) => Origin::New,
            };
            Passage { pictures, last, seal, origin }
        };
        let passages = header.passages().into_iter().enumerate().map(passage).collect();
        let (size, length) = ((header.width(), header.height()), header.length());
        Ok(Self { rate, size, length, passages, burn })
    }

    /// What tells the lines of each passage from others.
    pub fn seals(&self) -> Vec<String> {
        self.passages.iter().map(|passage| passage.seal.clone()).collect()
    }

    /// Whether a line shows somewhere.
    pub fn has_lines(&self) -> bool {
        self.passages.iter().any(|passage| passage.last.is_some())
    }

    /// Whether the former file has these lines.
    pub fn is_former(&self) -> bool {
        self.burn.former.as_ref().is_some_and(|(_, seals)| *seals == self.seals())
    }

    /// What it takes on the disk, or a bit less than this.
    pub fn room(&self) -> u64 {
        self.length + self.length / 3
    }

    /// How many steps it counts in the progress.
    pub fn steps(&self) -> u64 {
        self.length + self.passages.iter().map(|passage| self.effort(passage)).sum::<u64>()
    }

    fn effort(&self, passage: &Passage) -> u64 {
        let last = passage.last.filter(|_| passage.origin == Origin::New);
        last.map_or(0, |last| (last + 1 - passage.pictures.start) as u64 * self.effort_of_a_picture())
    }

    fn effort_of_a_picture(&self) -> u64 {
        (self.size.0 * self.size.1) as u64 / EFFORT
    }

    /// Writes the pictures of a passage again.
    fn write(&self, passage: &Passage, desk: &Mutex<Desk>, progress: &Progress, is_over: &AtomicBool) -> Result<()> {
        let mut rewriter = Rewriter::open(&self.burn.from)?;
        rewriter.start(passage.pictures.start);
        let mut above = self.draw(self.scene(passage.pictures.start), passage.pictures.start, &rewriter);
        let mut is_still = false;
        for picture in passage.pictures.clone() {
            if is_over.load(Ordering::Relaxed) {
                break;
            }
            let is_before_the_end = Some(picture) <= passage.last;
            if !is_before_the_end && rewriter.is_official() {
                // Nothing changes any more.
                lock(desk).push((picture..passage.pictures.end).map(|picture| (picture, None)), progress)?;
                break;
            }
            let next = self.scene(picture + 1);
            let stays = next.is_like(&above.scene);
            let written = rewriter.advance(Above { ink: above.ink.as_ref(), is_still, stays })?;
            lock(desk).push([(picture, written)], progress)?;
            if is_before_the_end {
                progress.advance(self.effort_of_a_picture())?;
            }
            if !stays && picture + 1 < passage.pictures.end {
                above = self.draw(next, picture + 1, &rewriter);
            }
            is_still = stays;
        }
        Ok(())
    }

    fn time(&self, picture: usize) -> Time {
        Time::of_image(picture as u32, self.rate)
    }

    fn scene(&self, picture: usize) -> Scene {
        self.burn.show.scene(self.time(picture))
    }

    fn draw(&self, scene: Scene, picture: usize, rewriter: &Rewriter) -> Drawing {
        let drawn = if scene.is_empty() { None } else { self.burn.show.draw_all(self.time(picture), self.size) };
        Drawing { scene, ink: drawn.and_then(|(image, place)| rewriter.ink(&image, place)) }
    }
}

/// A file while it is written. Its pictures can be ready in any order.
struct Desk<'f> {
    film: &'f Film<'f>,
    /// Nothing once it is whole.
    copy: Option<Copy>,
    former: Option<Video>,
    /// The number of the passage where the next picture is.
    passage: usize,
    /// The new pictures that come after one that is not ready. Nothing for the official ones.
    waiting: BTreeMap<usize, Option<Vec<u8>>>,
}

impl<'f> Desk<'f> {
    fn new(film: &'f Film<'f>) -> Result<Self> {
        let Burn { from, to, former, .. } = &film.burn;
        let has_former = film.passages.iter().any(|passage| passage.origin == Origin::Former);
        let former = former.as_ref().filter(|_| has_former).map(|(path, _)| bink::open(path)).transpose()?;
        Ok(Self { film, copy: Some(Copy::create(from, to)?), former, passage: 0, waiting: BTreeMap::new() })
    }

    fn push(
        &mut self,
        pictures: impl IntoIterator<Item = (usize, Option<Vec<u8>>)>,
        progress: &Progress,
    ) -> Result<()> {
        self.waiting.extend(pictures);
        self.write(progress)
    }

    /// Writes the pictures that come next, until one that is not ready.
    fn write(&mut self, progress: &Progress) -> Result<()> {
        let mut former = Vec::new();
        while let Some(copy) = &mut self.copy {
            let next = copy.count();
            let Some(passage) = self.film.passages.get(self.passage) else {
                return self.copy.take().map_or(Ok(()), Copy::finish);
            };
            if next == passage.pictures.end {
                self.passage += 1;
                continue;
            }
            let size = match (passage.origin, &mut self.former) {
                (Origin::New, _) => {
                    let Some(picture) = self.waiting.remove(&next) else { break };
                    copy.push(picture.as_deref())?
                }
                (Origin::Former, Some(video)) => {
                    let (path, _) = self.film.burn.former.as_ref().expect("it is open");
                    video.picture(next, &mut former).map_err(|fault| fault.of(path))?;
                    copy.push(Some(&former))?
                }
                _ => copy.push(None)?,
            };
            progress.advance(size)?;
        }
        Ok(())
    }
}

fn lock<'d, 'f>(desk: &'d Mutex<Desk<'f>>) -> MutexGuard<'d, Desk<'f>> {
    desk.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes some files, with all the threads of the computer.
pub(crate) fn write(films: &[Film], progress: &Progress) -> Result<()> {
    let desks = films.iter().map(|film| Desk::new(film).map(Mutex::new)).collect::<Result<Vec<_>>>()?;
    // A passage has one thread: the longest ones come first, for the others to be done meanwhile. The passages of a
    // file stay in their order, since what is ready before its turn is kept in memory.
    let mut order: Vec<_> = (0..films.len()).collect();
    let longest = |film: &Film| film.passages.iter().map(|passage| film.effort(passage)).max();
    order.sort_by_key(|&film| Reverse(longest(&films[film])));
    let jobs = order.into_iter().flat_map(|film| {
        let passages = films[film].passages.iter().filter(|passage| passage.origin == Origin::New);
        [(film, None)].into_iter().chain(passages.map(move |passage| (film, Some(passage))))
    });
    let jobs: Vec<_> = jobs.collect();
    let (next, is_over) = (AtomicUsize::new(0), AtomicBool::new(false));
    let work = || {
        while let Some(&(film, passage)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
            let result = match passage {
                Some(passage) => films[film].write(passage, &desks[film], progress, &is_over),
                None => lock(&desks[film]).write(progress),
            };
            if result.is_err() || is_over.load(Ordering::Relaxed) {
                is_over.store(true, Ordering::Relaxed);
                return result;
            }
        }
        Ok(())
    };
    let count = thread::available_parallelism().map_or(1, usize::from).min(jobs.len());
    thread::scope(|scope| {
        let threads: Vec<_> = (0..count).map(|_| scope.spawn(work)).collect();
        let results = threads.into_iter().map(|thread| thread.join().expect("a picture can be written"));
        results.fold(Ok(()), Result::and)
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::line::{Color, Form, Line, Shape};
    use super::*;
    use crate::Error;
    use crate::bink::{Film as Reader, Sound};
    use crate::testing::{self, Folder, brightness_of_a_picture};

    /// It has 90 pictures, a sound, and its picture 60 needs nothing before it.
    const VIDEO: &str = "STEINS;GATE/USRDIR/movie/1920x1080/prologue01.bk2";

    /// A white square in the middle of the screen, from a picture to another one.
    fn square(from: u32, to: u32) -> Line {
        let time = |picture: u32| Time::of_image(picture, 30_000.0 / 1001.0);
        let form = Form::Rect { at: [800.0, 400.0], size: [320.0, 280.0] };
        let shapes = vec![Shape::new(form, Color::WHITE)];
        Line { from: time(from), to: time(to), shapes, ..Line::default() }
    }

    fn show(lines: &[Line]) -> Show {
        Show::new([960.0, 1000.0], lines.iter().enumerate(), &Default::default())
    }

    fn burn(folder: &Folder, name: &str, lines: &[Line], former: Option<(PathBuf, Vec<String>)>) -> Vec<String> {
        let (from, to, show) = (folder.path.join(VIDEO), folder.path.join(name), show(lines));
        let film = Film::plan(Burn { from, to, show: &show, former }).unwrap();
        let progress = Progress::default();
        progress.stage(0.0, 1.0, film.steps());
        write(std::slice::from_ref(&film), &progress).unwrap();
        assert!(progress.fraction() > 0.7, "{}", progress.fraction());
        film.seals()
    }

    /// The light in the middle of each picture, and in a corner.
    fn lights(path: &Path) -> Vec<[u8; 2]> {
        let mut film = Reader::open(path).unwrap();
        let light = |number: usize| {
            let image = film.image(number).unwrap();
            [(96, 54), (2, 2)].map(|(x, y)| image.row(y)[x][1])
        };
        (0..90).map(light).collect()
    }

    /// The packets of some pictures, with their sound.
    fn packets(path: &Path, pictures: Range<usize>) -> Vec<Vec<u8>> {
        let mut video = bink::open(path).unwrap();
        let packet = |picture: usize| {
            let mut packet = Vec::new();
            video.packet(picture, &mut packet).unwrap();
            packet
        };
        pictures.map(packet).collect()
    }

    #[test]
    fn a_line_is_in_its_pictures_and_nowhere_else() {
        let folder = Folder::temporary();
        testing::game_with_videos(&folder);
        let (official, own) = (folder.path.join(VIDEO), folder.path.join("a.bk2"));
        let seals = burn(&folder, "a.bk2", &[square(20, 50)], None);
        assert!(!seals[0].is_empty() && seals[1].is_empty(), "{seals:?}");
        for (number, ([middle, corner], [_, light])) in lights(&own).into_iter().zip(lights(&official)).enumerate() {
            assert!(corner.abs_diff(light) <= 1, "{number}: {corner} {light}");
            let wanted = if (20..50).contains(&number) { 255 } else { light };
            assert!(middle.abs_diff(wanted) <= 4, "{number}: {middle} {wanted}");
            assert!(light.abs_diff(brightness_of_a_picture(number)) < 16);
        }
        assert_eq!(packets(&own, 0..20), packets(&official, 0..20));
        assert_eq!(packets(&own, 60..90), packets(&official, 60..90));
        let sound = |path: &Path| Sound::read(path).unwrap().unwrap().mono(0..100_000).unwrap();
        assert!(sound(&own) == sound(&official));
    }

    #[test]
    fn a_video_without_a_line_is_the_same_file() {
        let folder = Folder::temporary();
        testing::game_with_videos(&folder);
        assert_eq!(burn(&folder, "a.bk2", &[], None), ["", ""]);
        assert!(folder.read("a.bk2") == folder.read(VIDEO));
    }

    #[test]
    fn only_writes_again_the_passages_that_changed() {
        let folder = Folder::temporary();
        testing::game_with_videos(&folder);
        let path = |name: &str| folder.path.join(name);
        let lines = [square(10, 30), square(65, 80)];
        let seals = burn(&folder, "a.bk2", &lines, None);
        // The passage that has the same line comes from the former file, whatever it has.
        let mut former = folder.read("a.bk2");
        let end = former.len();
        former[end - 8..].fill(9);
        folder.write("former.bk2", former);
        let changed =
            burn(&folder, "b.bk2", &[square(12, 30), square(65, 80)], Some((path("former.bk2"), seals.clone())));
        assert!(changed[0] != seals[0] && changed[1] == seals[1]);
        assert!(packets(&path("a.bk2"), 60..90) != packets(&path("former.bk2"), 60..90));
        assert_eq!(packets(&path("b.bk2"), 60..90), packets(&path("former.bk2"), 60..90));
        burn(&folder, "c.bk2", &[square(12, 30), square(65, 80)], None);
        assert_eq!(packets(&path("b.bk2"), 0..60), packets(&path("c.bk2"), 0..60));
        // A line that went away leaves the official pictures.
        assert_eq!(burn(&folder, "d.bk2", &lines[..1], Some((path("a.bk2"), seals.clone())))[0], seals[0]);
        assert_eq!(packets(&path("d.bk2"), 60..90), packets(&path(VIDEO), 60..90));

        let film = |lines: &[Line]| {
            let show = show(lines);
            let former = Some((path("a.bk2"), seals.clone()));
            Film::plan(Burn { from: path(VIDEO), to: path("e.bk2"), show: &show, former }).unwrap().is_former()
        };
        assert!(film(&lines) && !film(&lines[1..]));
        assert!(!path("e.bk2").exists());
    }

    #[test]
    fn stops_when_someone_gives_up() {
        let folder = Folder::temporary();
        testing::game_with_videos(&folder);
        let show = show(&[square(0, 90)]);
        let burn = Burn { from: folder.path.join(VIDEO), to: folder.path.join("a.bk2"), show: &show, former: None };
        let film = Film::plan(burn).unwrap();
        let progress = Progress::default();
        progress.cancel();
        assert!(matches!(write(&[film], &progress), Err(Error::Cancelled)));
    }

    /// The game keeps the picture before, and the lines that it has.
    #[test]
    fn a_damaged_picture_stays_as_it_is() {
        let folder = Folder::temporary();
        testing::game_with_videos(&folder);
        let start = folder.read(VIDEO).len() - packets(&folder.path.join(VIDEO), 70..90).concat().len();
        let mut video = folder.read(VIDEO);
        let sound = 4 + u32::from_le_bytes(video[start..start + 4].try_into().unwrap()) as usize;
        video[start + sound..start + sound + 4].fill(0);
        folder.write(VIDEO, video);
        burn(&folder, "a.bk2", &[square(62, 85)], None);
        let lights = lights(&folder.path.join("a.bk2"));
        assert!(lights[62..85].iter().all(|[middle, _]| *middle > 250), "{lights:?}");
        assert!(lights[85..].iter().all(|[middle, corner]| middle.abs_diff(*corner) <= 4), "{lights:?}");
    }
}
