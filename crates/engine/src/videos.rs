//! The lines that a translation adds to the videos of the game: what they say, how they look, and when they show.
//!
//! Each video has a file, `videos/<name>.toml`. It is the same for every version of the game and for both sizes of its
//! videos, so nothing in it is counted in images: their number changes from one version to another.
//!
//! - Times are in seconds, to the thousandth. A line shows for `from <= t < to`.
//! - Places are on a screen of 1920 × 1080, to the hundredth of a pixel.
//! - Angles are in degrees, clockwise.
//!
//! ```toml
//! # Middle of the bottom of the words that have no {pos}
//! place = [960, 1000]
//!
//! [[line]]
//! from = 4.07
//! to = 8.15
//! text = "{pos 960 200}{box #000000}At the top"
//! review = true                       # to read again: the game does not show it
//! only = ["japanese"]                 # the versions of the game that show it
//! draw = [                            # shapes, under the words
//!   { shape = "rect", at = [664, 470], size = [592, 84], color = "#ffffff" },
//!   { shape = "oval", at = [100, 100], size = [80, 80], color = "#ffffff80", turn = 30 },
//!   { shape = "pen", points = [[300, 600], [800, 700]], width = 14, color = "#ffd24a", opacity = 0.5 },
//!   { shape = "polygon", points = [[0, 0], [50, 0], [0, 50]], color = "#000000" },
//! ]
//! fade = [0.3, 0.5]                   # how long the words take to come and to go
//! fade_box = true                     # the box and the shapes fade too
//!
//! [line.track]                        # follows a point
//! start = 4.07                        # where the line was written is where it shows at this time
//! turn = true                         # turns with the point
//! path = [[4.07, 960, 540, 0]]        # time, x, y, and the angle, which can be left out
//!
//! [line.surface]                      # or follows a surface, never both
//! start = 4.07
//! path = [[4.07, 100, 100, 500, 100, 500, 300, 100, 300, 2.5, 0]]
//! fix = [[5.2, 0, 0, 3, -1.5, 0, 0, 0, 0]]
//! blur = false                        # the words stay sharp
//!
//! [[line.key]]                        # what changes at a time. Between two keys, it is completed
//! at = 5.2
//! opacity = 0.5                       # of the words
//! box = [664, 470, 1256, 554]         # left, top, right and bottom
//! pos = [960, 200]
//! size = 60
//! rot = 12
//! blur = [2, 0]                       # along x and y, or one number for both
//! draw = [{ number = 1, size = [592, 90] }]
//! hold = true                         # nothing is completed until the next key
//! ```
//!
//! A row of the `path` of a surface has a time, the place of its four corners (top left, top right, bottom right,
//! bottom left), then the blur of the video along x and y, which can be left out. The blur is the deviation of a
//! Gaussian, in pixels of the surface as it is at `start`. A row of `fix` has a time, and what someone added by hand to
//! the place of each corner. At `start`, nothing is added unless a row says so.
//!
//! In `draw`, a key only has what changes: `at`, `size`, `points`, `width`, `turn`, `opacity`, `color`. `number` says
//! which shape it is, from 1. Before the first key that has a value, this value is already there.
//!
//! The words have these tags: `{size 40}`, `{color #ffd24a}`, `{b}` and `{i}`, which end with `{/size}` and so on or
//! with the text, and for all of the line `{pos x y}`, `{rot angle}` or `{rot first last}`, `{box #000000}` and
//! `{edge #ffffff}` or `{edge none}`. `{{` is a brace.

mod block;
mod burn;
mod draw;
mod file;
mod game;
mod ink;
mod line;
mod merge;
mod plane;
mod setting;
mod show;
mod style;
mod track;
mod words;
mod write;

use std::fs;
use std::io;
use std::path::Path;

use crate::drawing::Fonts;
use crate::edition::Edition;
use crate::error::{At, Error, Result};
use crate::install::write_soon;
use crate::report::{Problem, ProblemKind};
use file::{Issue, Source};
use serde::{Deserialize, Serialize};

pub(crate) use burn::{Burn, Film, write as write_films};
pub use file::KEYS;
pub(crate) use game::{GameLines, SILENCE, silence};
pub use line::{
    Color, FAR, Form, Key, LARGEST_ANGLE, LARGEST_BLUR, Line, MOST_POINTS, Row, SIZES, Shape, ShapeKey, Surface, Track,
};
pub use setting::{Aspect, Setting};
pub use show::{Change, Layer, Part, Piece, SCREEN, Show, Spot, Step, What};
pub use style::Look;
pub use track::{End, Followed, Gray, Images, Refusal, Seen, Span, follow_point, follow_surface};
pub use words::{Edge, Style};

/// Folder of the files, in a translation.
const FOLDER: &str = "videos";
/// Where the words go when nothing tells it: the middle of the bottom of the screen.
const USUAL_PLACE: [f64; 2] = [960.0, 1000.0];
/// How far after the end of a video a line can end without a word: it is not the same in every version of the game.
const TOLERANCE: f64 = 0.02;

/// A moment of a video, or how long something takes, in thousandths of a second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(u32);

impl Time {
    /// Nothing if no video is that long.
    pub fn new(seconds: f64) -> Option<Self> {
        const DAY: f64 = 86_400_000.0;
        let thousandths = (seconds * 1000.0).round();
        (0.0..=DAY).contains(&thousandths).then_some(Self(thousandths as u32))
    }

    /// The moment just after it.
    fn after(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    pub fn seconds(self) -> f64 {
        f64::from(self.0) / 1000.0
    }

    /// When an image starts, in a video that has `rate` of them each second.
    pub fn of_image(number: u32, rate: f64) -> Self {
        Self((f64::from(number) * 1000.0 / rate).round() as u32)
    }

    /// The first image that does not start before this moment.
    pub fn first_image(self, rate: f64) -> u32 {
        ((f64::from(self.0) - 0.5) * rate / 1000.0).ceil().max(0.0) as u32
    }

    /// The image that shows at this moment.
    pub fn image(self, rate: f64) -> u32 {
        // An image can start up to half a thousandth after the time that it was given.
        ((f64::from(self.0) + 0.5) * rate / 1000.0) as u32
    }
}

/// How the lines get in the videos of the game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    /// They are in the pictures of the videos, which are written again.
    #[default]
    Burned,
    /// The game shows them above the videos, which stay as they are.
    Shown,
}

impl Way {
    /// The way that has this name in a file, in a command or for an agent.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "burned" => Some(Self::Burned),
            "shown" => Some(Self::Shown),
            _ => None,
        }
    }
}

/// What someone has to look at in the lines of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mistake {
    /// The file cannot be read there.
    Unreadable,
    /// The file is too large to be the lines of a video.
    TooLarge,
    /// Something that has to be there.
    Missing(&'static str),
    /// Something that has no meaning there.
    Unknown(String),
    /// A value of another kind, or out of its limits.
    BadValue(&'static str),
    BadColor(String),
    UnknownShape(String),
    /// There is no such version of the game.
    UnknownVersion(String),
    /// The line ends before it starts, or at the same time.
    Backwards,
    /// The line follows a point and a surface.
    TwoPaths,
    /// Times that do not go up.
    Disorder(&'static str),
    /// A key at a time when the line does not show.
    KeyOutside,
    /// The corners of a surface that is not one.
    BadSurface,
    /// A tag for all of the line, twice.
    TwoTags(String),
    /// The line shows nothing.
    Empty,
    /// The line goes on after the end of the video.
    AfterTheEnd,
    /// A part of the words is out of the screen.
    OffScreen,
    /// The game does not show lines above this video, because of the way it plays it. They can be in its pictures.
    NotShown,
    /// The game cannot play this video: its file is missing or damaged.
    NoVideo,
    /// The game would not have the time to load everything that shows above the video with this line. It can be in the
    /// pictures.
    TooMuch,
}

impl Mistake {
    /// Whether the line shows anyway, at least when it is in the pictures of the video.
    pub fn is_a_warning(&self) -> bool {
        matches!(self, Self::AfterTheEnd | Self::OffScreen | Self::NotShown | Self::TooMuch)
    }
}

/// The lines of a video, in the order of its file. The last ones show above the others.
#[derive(Debug, Clone)]
pub struct Video {
    name: String,
    /// The file as it was read.
    source: Source,
    /// What the file has, when it is not that: the lines are back to what they were at another time.
    there: Option<Vec<u8>>,
    /// What cannot be read outside of the lines.
    issues: Vec<Issue>,
    place: Option<[f64; 2]>,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    line: Line,
    /// Its place in the file, and what was read there. A new line has none.
    origin: Option<Origin>,
    /// What could not be read, and still is in the file.
    issues: Vec<Issue>,
}

#[derive(Debug, Clone)]
struct Origin {
    number: usize,
    /// What the file says, if someone changed the line.
    former: Option<Box<(Line, Vec<Issue>)>>,
}

impl Video {
    /// A video whose file does not exist.
    pub fn new(name: &str) -> Self {
        Self::read(name, &[])
    }

    /// Reads the file of a video. What cannot be read is a problem of the line where it is.
    pub fn read(name: &str, data: &[u8]) -> Self {
        file::read(name, data)
    }

    /// Path of the file of a video, from the folder of the translation.
    pub fn path_of(name: &str) -> String {
        format!("{FOLDER}/{}.toml", name.to_lowercase())
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The middle of the bottom of the words that have no `{pos}`.
    pub fn place(&self) -> [f64; 2] {
        self.place.unwrap_or(USUAL_PLACE)
    }

    pub fn set_place(&mut self, place: [f64; 2]) {
        self.place = Some(place.map(line::hundredth));
        self.issues.retain(|issue| issue.key != file::PLACE);
    }

    /// The row that stops the lines from being changed: the file has something else where they are.
    pub fn broken(&self) -> Option<usize> {
        self.source.broken
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn line(&self, number: usize) -> &Line {
        &self.entries[number].line
    }

    pub fn lines(&self) -> impl ExactSizeIterator<Item = &Line> {
        self.entries.iter().map(|entry| &entry.line)
    }

    /// Changes a line. What it says is rounded as in the file, and its rows and its keys are put in order.
    pub fn set(&mut self, number: usize, line: Line) {
        let (entry, line) = (&mut self.entries[number], line.tidy());
        if entry.line == line {
            return;
        }
        if let Some(origin) = &mut entry.origin {
            origin.former.get_or_insert_with(|| Box::new((entry.line.clone(), entry.issues.clone())));
        }
        let changed = write::changes(&entry.line, &line);
        entry.issues.retain(|issue| !changed.contains(&issue.key));
        entry.line = line;
    }

    /// Adds a line after those that start before it, and gives its number.
    pub fn add(&mut self, line: Line) -> usize {
        let number = self.entries.iter().rposition(|entry| entry.line.from <= line.from).map_or(0, |last| last + 1);
        self.insert(number, line);
        number
    }

    fn insert(&mut self, number: usize, line: Line) {
        self.entries.insert(number, Entry { line: line.tidy(), origin: None, issues: Vec::new() });
    }

    pub fn remove(&mut self, number: usize) -> Line {
        self.entries.remove(number).line
    }

    /// Gives a line another place in the file.
    pub fn shift(&mut self, from: usize, to: usize) {
        let entry = self.entries.remove(from);
        self.entries.insert(to, entry);
    }

    /// Cuts a line in two at a moment when it shows. The second one comes just after the first.
    pub fn cut(&mut self, number: usize, at: Time) -> bool {
        let Some([first, second]) = self.line(number).cut(at) else { return false };
        self.set(number, first);
        self.insert(number + 1, second);
        true
    }

    /// Everything that someone has to look at, with the number of the line where it is. `end` is the length of the
    /// video, when it is known. The rows are those of the file as it was read.
    pub fn problems(&self, end: Option<Time>, fonts: &Fonts) -> Vec<(Option<usize>, Problem)> {
        let all = self.issues.iter().map(|issue| (None, self.problem(issue.row, issue.kind.clone())));
        let lines = (0..self.len()).flat_map(|number| {
            self.problems_of(number, end, fonts).into_iter().map(move |found| (Some(number), found))
        });
        all.chain(lines).collect()
    }

    /// The same for one of the lines. They say nothing about each other.
    pub fn problems_of(&self, number: usize, end: Option<Time>, fonts: &Fonts) -> Vec<Problem> {
        let entry = &self.entries[number];
        let mut found: Vec<_> = entry.issues.iter().map(|issue| self.problem(issue.row, issue.kind.clone())).collect();
        let origin = entry.origin.as_ref().map(|origin| origin.number);
        let mut tell = |(key, at): (&'static str, usize), kind: ProblemKind| {
            // What cannot be read has no value to look at, or to compare the end with.
            let is_compared = kind == ProblemKind::Video(Mistake::Backwards);
            let is_unread = |issue: &Issue| issue.key == key || is_compared && issue.key == "from";
            if !entry.issues.iter().any(is_unread) {
                let row = origin.map_or(0, |origin| self.source.row_of(origin, key, at));
                found.push(self.problem(row, kind));
            }
        };
        entry.line.check(&mut tell);
        show::check(&entry.line, self.place(), fonts, &mut tell);
        if end.is_some_and(|end| entry.line.to.seconds() > end.seconds() + TOLERANCE) {
            tell(("to", 0), ProblemKind::Video(Mistake::AfterTheEnd));
        }
        found.sort_by_key(|problem| problem.line);
        found
    }

    fn problem(&self, line: usize, kind: ProblemKind) -> Problem {
        Problem { file: Self::path_of(&self.name), line, kind }
    }

    /// Where a line starts in the file as it was read, or 0.
    fn row_of(&self, number: usize) -> usize {
        self.entries[number].origin.as_ref().map_or(0, |origin| self.source.row_of(origin.number, "", 0))
    }

    /// The lines that a version of the game shows: those that are accepted, made for it, and without any problem.
    pub fn accepted(&self, edition: Edition) -> impl Iterator<Item = (usize, &Line)> {
        self.entries.iter().enumerate().filter_map(move |(number, entry)| {
            let line = &entry.line;
            let is_wanted = !line.review && line.is_for(edition) && entry.issues.is_empty();
            (is_wanted && line.is_right()).then_some((number, line))
        })
    }

    /// What a version of the game shows.
    pub fn in_game(&self, edition: Edition, fonts: &Fonts) -> Show {
        Show::new(self.place(), self.accepted(edition), fonts)
    }

    /// What someone who writes sees: the lines to review too, and those with a problem when they can be drawn.
    pub fn in_studio(&self, edition: Edition, fonts: &Fonts) -> Show {
        Show::new(self.place(), self.lines().enumerate().filter(|(_, line)| line.is_for(edition)), fonts)
    }

    /// Whether something is not as in the file.
    pub fn is_changed(&self) -> bool {
        self.there.is_some() || write::is_changed(self)
    }

    /// Goes back to what the lines were at another time. The file that is there is still the one that was read last.
    pub fn go_back(&mut self, former: &Self) -> Result<()> {
        let text = former.text()?.unwrap_or_default();
        let there = self.there.take().unwrap_or_else(|| std::mem::take(&mut self.source.data));
        let there = Some(there).filter(|there| there != text.as_bytes());
        // Where the words go is not in a file that has nothing else to say.
        *self = Self { there, place: former.place, ..Self::read(&self.name, text.as_bytes()) };
        Ok(())
    }

    /// The file with what changed since it was read, or nothing when it has no reason to be there any more: no line,
    /// and nothing that someone else wrote.
    pub fn text(&self) -> Result<Option<String>> {
        write::write(self)
    }

    /// Reads the file again if someone else changed it. What changed here stays: it wins over the file for the same line,
    /// and nothing is lost. `others` are the same lines at other times, to go back to: they get what changed in the
    /// file too. Says whether something was read.
    pub fn refresh<'v>(&mut self, folder: &Path, others: impl Iterator<Item = &'v mut Self>) -> Result<bool> {
        let data = self.file(folder)?;
        if self.is_there(&data) {
            return Ok(false);
        }
        let theirs = Self::read(&self.name, &data);
        let base = Self::read(&self.name, self.there());
        let ours = if self.is_changed() {
            let merged = merge::merge(&base, self, theirs.clone());
            // What cannot be written later is not taken.
            merged.text()?;
            merged
        } else {
            theirs.clone()
        };
        others.for_each(|other| *other = merge::merge(&base, other, theirs.clone()));
        *self = ours;
        Ok(true)
    }

    /// Writes the file, or takes it away. Says no when it is not the one that was read any more: someone else changed
    /// it, and nothing is written.
    pub fn save(&mut self, folder: &Path) -> Result<bool> {
        if !self.is_changed() {
            return Ok(true);
        }
        let there = self.file(folder)?;
        if !self.is_there(&there) {
            return Ok(false);
        }
        let path = folder.join(Self::path_of(&self.name));
        let Some(text) = self.text()? else {
            if !there.is_empty() {
                fs::remove_file(&path).at(&path)?;
            }
            // Where the words go is still known if someone adds a line.
            *self = Self { place: self.place, ..Self::new(&self.name) };
            return Ok(true);
        };
        if text.as_bytes() != there {
            let parent = path.parent().unwrap_or(folder);
            fs::create_dir_all(parent).at(parent)?;
            write_soon(text.as_bytes(), &path)?;
        }
        *self = Self::read(&self.name, text.as_bytes());
        Ok(true)
    }

    /// What the file has now.
    fn file(&self, folder: &Path) -> Result<Vec<u8>> {
        let path = folder.join(Self::path_of(&self.name));
        match fs::read(&path) {
            // Without its folder, the translation was moved or deleted: its lines are not, and must not come back.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::metadata(folder).map(|_| Vec::new()).at(folder)
            }
            data => data.at(&path),
        }
    }

    /// What the file had the last time that it was read or written.
    fn there(&self) -> &[u8] {
        self.there.as_ref().unwrap_or(&self.source.data)
    }

    fn is_there(&self, data: &[u8]) -> bool {
        self.there() == data
    }

    /// What stops the file from being written.
    fn unreadable(&self, row: usize) -> Error {
        Error::BadText { file: Self::path_of(&self.name), line: row }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    fn line(from: f64, to: f64, text: &str) -> Line {
        Line { from: seconds(from), to: seconds(to), text: text.into(), ..Line::default() }
    }

    #[test]
    fn images_have_a_time() {
        for rate in [24.0, 25.0, 30_000.0 / 1001.0, 30.0, 60_000.0 / 1001.0, 60.0] {
            for number in (0..200_000).step_by(37).chain(0..100) {
                let start = Time::of_image(number, rate);
                assert_eq!((start.image(rate), start.first_image(rate)), (number, number), "{rate}");
                assert_eq!(Time(start.0 + 1).first_image(rate), number + 1);
                assert_eq!(Time(start.0 + 10).image(rate), number);
            }
        }
        for wrong in [-0.01, f64::NAN, f64::INFINITY, 1e9] {
            assert_eq!(Time::new(wrong), None);
        }
        assert_eq!(seconds(4.0704), Time(4070));
    }

    #[test]
    fn only_lines_without_a_problem_are_in_the_game() {
        let text = "[[line]]\nfrom = 1\nto = 2\ntext = \"One\"\n\n\
                    [[line]]\nfrom = 1\nto = 2\ntext = \"Two\"\nreview = true\n\n\
                    [[line]]\nfrom = 1\nto = 2\ntext = \"Three\"\nonly = [\"japanese\"]\n\n\
                    [[line]]\nfrom = 2\nto = 2\ntext = \"Four\"\n\n\
                    [[line]]\nfrom = 1\nto = 2\nkey = [{ at = 1, size = 3 }]\ntext = \"{tag}Five\"\n\n\
                    [[line]]\nfrom = 1\nto = 2\nreview = 3\ntext = \"倫{pos 5 5}\"\n\n\
                    [[line]]\nfrom = \"1\"\nto = 90\ntext = \"Seven\"\n\n\
                    [[line]]\nfrom = 1\nto = 90\ntext = \"倫\"\n";
        let video = Video::read("Imv005", text.as_bytes());
        let numbers = |edition: Edition| video.accepted(edition).map(|(number, _)| number).collect::<Vec<_>>();
        assert_eq!((numbers(Edition::English), numbers(Edition::Japanese)), (vec![0, 7], vec![0, 2, 7]));
        let shown = |show: Show| {
            let mut lines: Vec<_> = show.spots(seconds(1.0)).iter().map(|spot| spot.line).collect();
            lines.dedup();
            lines
        };
        let fonts = Fonts::default();
        assert_eq!(shown(video.in_game(Edition::Japanese, &fonts)), [0, 2, 7]);
        assert_eq!(shown(video.in_studio(Edition::English, &fonts)), [0, 1, 5, 6, 7]);

        let found = video.problems(Some(seconds(60.0)), &fonts);
        assert!(found.iter().all(|(_, problem)| problem.file == "videos/imv005.toml"));
        let found: Vec<_> =
            found.into_iter().map(|(line, problem)| (line.unwrap(), problem.line, problem.kind)).collect();
        let video = |mistake: Mistake| ProblemKind::Video(mistake);
        assert_eq!(
            found,
            [
                (3, 20, video(Mistake::Backwards)),
                (4, 26, video(Mistake::BadValue("size"))),
                (4, 27, ProblemKind::UnknownTag("tag".into())),
                (5, 32, video(Mistake::BadValue("review"))),
                (5, 33, ProblemKind::MissingCharacter('倫')),
                (5, 33, video(Mistake::OffScreen)),
                (6, 36, video(Mistake::BadValue("from"))),
                (6, 37, video(Mistake::AfterTheEnd)),
                (7, 42, video(Mistake::AfterTheEnd)),
                (7, 43, ProblemKind::MissingCharacter('倫')),
            ]
        );
        assert_eq!(found.iter().filter(|(_, _, kind)| kind.is_ignored()).count(), 5);
    }

    #[test]
    fn a_line_goes_to_its_place() {
        let mut video = Video::new("a");
        for (from, number) in [(5.0, 0), (1.0, 0), (3.0, 1), (3.0, 2)] {
            assert_eq!(video.add(line(from, from + 2.0, "One two")), number);
        }
        assert!(video.cut(1, seconds(4.0)) && !video.cut(1, seconds(4.0)));
        let texts: Vec<_> = video.lines().map(|line| (line.from, line.text.as_str())).collect();
        let [one, three, four, five] = [1.0, 3.0, 4.0, 5.0].map(seconds);
        assert_eq!(texts, [(one, "One two"), (three, "One"), (four, "two"), (three, "One two"), (five, "One two")]);
    }

    #[test]
    fn a_file_is_only_written_over_what_was_read() {
        let folder = Folder::temporary();
        let path = folder.path.join("videos/imv005.toml");
        let read = || fs::read(&path).unwrap();
        let mut video = Video::new("IMV005");
        assert!(video.save(&folder.path).unwrap() && !path.exists(), "nothing to write");
        video.add(line(1.0, 2.0, "One"));
        assert!(video.save(&folder.path).unwrap());
        assert_eq!(read(), b"[[line]]\nfrom = 1\nto = 2\ntext = \"One\"\n");

        // Someone else writes in it.
        let other = [&read()[..], b"\n# mine\n"].concat();
        fs::write(&path, &other).unwrap();
        assert!(video.save(&folder.path).unwrap(), "there is nothing to save");
        video.set(0, line(1.0, 3.0, "One"));
        assert!(!video.save(&folder.path).unwrap());
        assert_eq!(read(), other);
        let mut video = Video::read("IMV005", &other);
        video.set_place([900.0, 1000.0]);
        assert!(video.save(&folder.path).unwrap());
        assert!(String::from_utf8(read()).unwrap().ends_with("# mine\n"));
        video.remove(0);
        assert!(video.save(&folder.path).unwrap());
        assert_eq!(read(), b"place = [900, 1000]\n\n# mine\n");

        // The last line takes its file with it, and not where the words go.
        let mut video = Video::read("a", b"place = [900, 1000]\n[[line]]\nfrom = 1\nto = 2\n");
        fs::write(folder.path.join("videos/a.toml"), &video.source.data).unwrap();
        video.remove(0);
        assert!(video.save(&folder.path).unwrap());
        assert!(!folder.path.join("videos/a.toml").exists());
        assert_eq!(video.place(), [900.0, 1000.0]);
        video.add(line(1.0, 2.0, "One"));
        assert!(video.save(&folder.path).unwrap());
        assert!(folder.path.join("videos/a.toml").exists());
        assert_eq!(fs::read_dir(folder.path.join("videos")).unwrap().count(), 2, "no draft is left");
    }

    #[test]
    fn goes_back_after_the_file_was_written() {
        let folder = Folder::temporary();
        let path = folder.path.join("videos/a.toml");
        let first = b"# top\n\n# about it\n[[line]] # one\nfrom = 1\nto = 2\ntext = \"One\"\n";
        fs::create_dir(folder.path.join("videos")).unwrap();
        fs::write(&path, first).unwrap();
        let mut video = Video::new("a");
        let refresh = |video: &mut Video| video.refresh(&folder.path, std::iter::empty());
        assert!(refresh(&mut video).unwrap() && !refresh(&mut video).unwrap());
        let former = video.clone();
        video.remove(0);
        video.add(line(5.0, 6.0, "Two"));
        let later = video.clone();
        assert!(video.save(&folder.path).unwrap() && !video.is_changed());

        video.go_back(&former).unwrap();
        assert!(video.is_changed() && video.line(0).text == "One");
        assert!(video.save(&folder.path).unwrap());
        assert_eq!(fs::read(&path).unwrap(), first, "with its comments");
        video.go_back(&later).unwrap();
        video.go_back(&former).unwrap();
        assert!(!video.is_changed(), "it is what the file says");

        // Someone else wrote meanwhile: both changes stay.
        video.go_back(&later).unwrap();
        fs::write(&path, [&first[..], b"[[line]]\nfrom = 8\nto = 9\ntext = \"Mine\"\n"].concat()).unwrap();
        assert!(!video.save(&folder.path).unwrap());
        let mut former = former;
        assert!(video.refresh(&folder.path, [&mut former].into_iter()).unwrap() && video.is_changed());
        let texts = |video: &Video| -> Vec<_> { video.lines().map(|line| line.text.clone()).collect() };
        assert_eq!(texts(&video), ["Two", "Mine"]);
        assert!(video.save(&folder.path).unwrap());
        video.go_back(&former).unwrap();
        assert_eq!(texts(&video), ["One", "Mine"], "what they wrote is not undone");
        video.go_back(&later).unwrap();
        assert!(video.save(&folder.path).unwrap());

        // A file that cannot be read any more does not take away what was not written.
        video.set(0, line(5.0, 7.0, "Two"));
        fs::write(&path, b"line = 3\n").unwrap();
        assert!(refresh(&mut video).is_err() && video.len() == 1 && video.is_changed());
        // Neither does a folder that went away, and nothing brings it back.
        fs::remove_dir_all(&folder.path).unwrap();
        assert!(refresh(&mut video).is_err() && video.save(&folder.path).is_err() && !folder.path.exists());
    }

    /// Files that someone damaged in all kinds of ways.
    #[test]
    fn nothing_stops_the_reading() {
        const PIECES: [&str; 20] = [
            "\"",
            "\"\"\"",
            "'",
            "[",
            "]]",
            "{",
            "}",
            "=",
            "\n",
            "#",
            ",",
            "-",
            "99999999999999999999",
            "1e308",
            "nan",
            "é",
            "[[line]]",
            "[line.track]",
            "true",
            "\u{0}",
        ];
        let fonts = Fonts::default();
        let mut seed = 7u64;
        let mut next = |most: usize| {
            // Always the same numbers.
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        for _ in 0..600 {
            let mut text = file::tests::FILE.to_owned();
            for _ in 0..1 + next(3) {
                let at = (0..).map(|_| next(text.len())).find(|&at| text.is_char_boundary(at)).unwrap();
                let end = (at + next(12)).min(text.len());
                let end = (end..=text.len()).find(|&end| text.is_char_boundary(end)).unwrap();
                text.replace_range(at..end, PIECES[next(PIECES.len())]);
            }
            let mut video = Video::read("a", text.as_bytes());
            if let Ok(same) = video.text() {
                assert_eq!(same.unwrap_or_default(), text);
            }
            video.problems(Some(seconds(20.0)), &fonts);
            let show = video.in_studio(Edition::Japanese, &fonts);
            show.pieces(2.0, seconds(30.0));
            for at in [5.0, 11.5, 13.0, 20.0] {
                show.draw(seconds(at), (96, 54));
                show.spots(seconds(at));
            }
            for number in 0..video.len() {
                let line =
                    Line { from: seconds(3.0), to: seconds(30.0), text: "New".into(), ..video.line(number).clone() };
                video.set(number, line);
            }
            if let Ok(Some(written)) = video.text() {
                let again = Video::read("a", written.as_bytes());
                assert_eq!(again.len(), video.len(), "{text}\n-----\n{written}");
                assert!(again.lines().zip(video.lines()).all(|(again, line)| again.text == line.text), "{text}");
            }
        }
    }
}
