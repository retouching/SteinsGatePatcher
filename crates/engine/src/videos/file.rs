//! Reads the file of a video. It is cut in regions, one for each line, so that a mistake in a line does not hide the
//! others.

use std::borrow::Cow;
use std::ops::Range;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::line::{Color, Form, Key, Line, Row, Shape, ShapeKey, Surface, Track};
use super::{Entry, Mistake, Origin, Time, Video};
use crate::edition::Edition;
use crate::report::ProblemKind;

pub const PLACE: &str = "place";
/// The array of the lines.
pub const LINE: &str = "line";
/// Each image of a long video can have a row, so there is room for many. This is far more.
pub const LARGEST: usize = 16 << 20;
pub const BOM: &str = "\u{FEFF}";

/// Something that cannot be read.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    /// The key of the line, or of the file, where it is.
    pub key: &'static str,
    pub row: usize,
    pub kind: ProblemKind,
}

/// A file, as it was read.
#[derive(Debug, Clone, Default)]
pub struct Source {
    pub data: Vec<u8>,
    /// Without what some programs put at the start of a file in UTF-8.
    pub text: String,
    pub regions: Vec<Region>,
    /// What `place` says, and where it is written.
    pub place: (Option<[f64; 2]>, Option<Range<usize>>),
    /// The row of what stops the file from being changed.
    pub broken: Option<usize>,
}

/// The part of a file that has a line.
#[derive(Debug, Clone, Default)]
pub struct Region {
    pub at: Range<usize>,
    /// The row of each key. When there are several, they are numbered.
    rows: Vec<(&'static str, usize, usize)>,
    /// Where the shapes that could be read are among those of the file.
    pub shapes: Vec<usize>,
    /// The same for the keys.
    pub keys: Vec<usize>,
}

impl Source {
    /// Whether a file is still as it was read.
    pub fn is(&self, data: &[u8]) -> bool {
        self.data == data
    }

    /// The row of a key of a line.
    pub fn row_of(&self, region: usize, key: &str, at: usize) -> usize {
        let rows = &self.regions[region].rows;
        let find = |key: &str, at: usize| rows.iter().find(|row| row.0 == key && row.1 == at).map(|row| row.2);
        find(key, at).or_else(|| find(LINE, 0)).unwrap_or(0)
    }

    /// What is before the lines.
    pub fn head(&self) -> &str {
        &self.text[..self.regions.first().map_or(self.text.len(), |region| region.at.start)]
    }
}

struct Rows(Vec<usize>);

impl Rows {
    fn new(text: &str) -> Self {
        Self(text.match_indices('\n').map(|(end, _)| end).collect())
    }

    fn at(&self, offset: usize) -> usize {
        1 + self.0.partition_point(|&end| end < offset)
    }
}

pub fn read(name: &str, data: &[u8]) -> Video {
    read_as(name, data, false)
}

impl Line {
    /// Reads a line that is alone in a text, as [`Line::written`] gives it. What has no meaning in a line is a problem
    /// too: in a file it belongs to someone else and stays there, and here it would be lost. The problems have their
    /// rows.
    pub fn read(text: &str) -> Result<Self, Vec<(usize, ProblemKind)>> {
        let mut video = read_as("", text.as_bytes(), true);
        let issues = video.issues.into_iter().chain(video.entries.iter_mut().flat_map(|entry| entry.issues.drain(..)));
        let issues: Vec<_> = issues.map(|issue| (issue.row, issue.kind)).collect();
        match video.entries.pop() {
            Some(entry) if issues.is_empty() => Ok(entry.line.tidy()),
            _ => Err(issues),
        }
    }
}

fn read_as(name: &str, data: &[u8], is_strict: bool) -> Video {
    let mut video = Video {
        name: name.to_lowercase(),
        source: Source { data: data.to_vec(), ..Source::default() },
        issues: Vec::new(),
        place: None,
        entries: Vec::new(),
    };
    let text = if data.len() > LARGEST {
        Err(ProblemKind::Video(Mistake::TooLarge))
    } else {
        std::str::from_utf8(data).map_err(|_| ProblemKind::NotUtf8)
    };
    match text {
        Ok(text) => read_text(&mut video, text.strip_prefix(BOM).unwrap_or(text), is_strict),
        Err(kind) => {
            video.source.broken = Some(0);
            video.issues.push(Issue { key: "", row: 0, kind });
        }
    }
    video
}

fn read_text(video: &mut Video, text: &str, is_strict: bool) {
    video.source.text = text.to_owned();
    let rows = Rows::new(text);
    let reader = |base: usize| Reader { rows: &rows, base, is_strict, key: "", issues: Vec::new() };
    let mut whole = reader(0);
    match DeTable::parse(text) {
        Ok(table) => {
            let table = table.get_ref();
            read_place(video, &mut whole, table);
            let Some(lines) = table.get(LINE) else {
                video.issues = whole.issues;
                return;
            };
            let is_a_header = |line: &Known| text[line.span().start..].starts_with("[[");
            let Some(lines) = lines.get_ref().as_array().filter(|lines| lines.first().is_some_and(is_a_header)) else {
                whole.wrong(lines.span(), Mistake::BadValue(LINE));
                video.source.broken = Some(rows.at(lines.span().start));
                video.issues = whole.issues;
                return;
            };
            let mut strings = Vec::new();
            table.iter().for_each(|(_, value)| ends_of_strings(value, &mut strings));
            strings.sort_unstable();
            let starts: Vec<_> = lines
                .iter()
                .map(|line| {
                    let header = line.span().start;
                    let last = strings.partition_point(|&end| end <= header).checked_sub(1);
                    start_of_region(text, header, last.map_or(0, |last| strings[last]))
                })
                .collect();
            for (at, line) in regions(&starts, text.len()).zip(lines.iter()) {
                add_line(video, reader(0), at, line);
            }
        }
        Err(error) => {
            // Each line is read by itself. A header inside of a text is taken for one, but the text cannot be told from
            // what is around it here.
            let headers = headers(text);
            let starts: Vec<_> = headers.iter().map(|&header| start_of_region(text, header, 0)).collect();
            let head = &text[..starts.first().copied().unwrap_or(text.len())];
            let (table, errors) = DeTable::parse_recoverable(head);
            whole.unreadable(head, &errors);
            read_place(video, &mut whole, table.get_ref());
            let mut is_found = !errors.is_empty();
            for at in regions(&starts, text.len()) {
                let part = &text[at.clone()];
                let (table, errors) = DeTable::parse_recoverable(part);
                let mut reader = reader(at.start);
                reader.unreadable(part, &errors);
                is_found |= !errors.is_empty();
                let line = table.get_ref().get(LINE).and_then(|lines| lines.get_ref().as_array()?.first());
                if let Some(line) = line {
                    add_line(video, reader, at, line);
                } else {
                    whole.issues.append(&mut reader.issues);
                    video.source.broken = Some(rows.at(at.start));
                }
            }
            if !is_found {
                // Each part is right, but not all of them together.
                whole.unreadable(text, &[error]);
            }
        }
    }
    video.issues = whole.issues;
}

fn read_place(video: &mut Video, reader: &mut Reader, table: &DeTable) {
    let Some((key, value)) = table.iter().find(|(key, _)| key.get_ref() == PLACE) else { return };
    reader.key = PLACE;
    video.place = reader.numbers(value, PLACE);
    if video.place.is_some_and(|place| !super::line::is_a_place(place)) {
        reader.wrong(value.span(), Mistake::BadValue(PLACE));
        video.place = None;
    }
    video.source.place = (video.place, Some(key.span().start..value.span().end));
}

fn add_line(video: &mut Video, mut reader: Reader, at: Range<usize>, value: &Known) {
    let mut region = Region { at, ..Region::default() };
    let line = reader.line(value, &mut region);
    let origin = Some(Origin { number: video.source.regions.len(), former: None });
    video.source.regions.push(region);
    video.entries.push(Entry { line, origin, issues: reader.issues });
}

/// The rows that start a line.
fn headers(text: &str) -> Vec<usize> {
    let mut start = 0;
    let mut found = Vec::new();
    for row in text.split_inclusive('\n') {
        let header = row.trim_start();
        let name = header.strip_prefix("[[").and_then(|rest| rest.split_once("]]")).map(|(name, _)| name.trim());
        if name.is_some_and(|name| name.trim_matches(['"', '\'']) == LINE) {
            found.push(start + row.len() - header.len());
        }
        start += row.len();
    }
    found
}

/// A line has the comments that are just above it, except those at the top of the file. `floor` is the end of what is
/// surely not a comment.
fn start_of_region(text: &str, header: usize, floor: usize) -> usize {
    let mut start = text[..header].rfind('\n').map_or(0, |end| end + 1);
    let mut first = start;
    while start > 0 {
        let above = text[..start - 1].rfind('\n').map_or(0, |end| end + 1);
        if above < floor || !text[above..start].trim_start().starts_with('#') {
            return first;
        }
        (start, first) = (above, above);
    }
    // All the rows above are comments: they are about the file.
    text[..header].rfind('\n').map_or(0, |end| end + 1)
}

fn regions(starts: &[usize], end: usize) -> impl Iterator<Item = Range<usize>> {
    let ends = starts.iter().skip(1).copied().chain([end]);
    starts.iter().copied().zip(ends).map(|(start, end)| start..end)
}

fn ends_of_strings(value: &Known, ends: &mut Vec<usize>) {
    match value.get_ref() {
        DeValue::String(_) => ends.push(value.span().end),
        DeValue::Array(values) => values.iter().for_each(|value| ends_of_strings(value, ends)),
        DeValue::Table(table) => table.iter().for_each(|(_, value)| ends_of_strings(value, ends)),
        _ => {}
    }
}

type Known<'v> = Spanned<DeValue<'v>>;
type Name<'v> = Spanned<Cow<'v, str>>;

struct Reader<'r> {
    rows: &'r Rows,
    /// Where the text that is read starts in the file.
    base: usize,
    /// Whether what has no meaning is a problem.
    is_strict: bool,
    /// The key of the line that is read.
    key: &'static str,
    issues: Vec<Issue>,
}

impl Reader<'_> {
    fn tell(&mut self, at: usize, kind: ProblemKind) {
        self.issues.push(Issue { key: self.key, row: self.rows.at(self.base + at), kind });
    }

    fn wrong(&mut self, at: Range<usize>, mistake: Mistake) {
        self.tell(at.start, ProblemKind::Video(mistake));
    }

    fn unknown(&mut self, key: &Name) {
        if self.is_strict {
            self.wrong(key.span(), Mistake::Unknown(key.get_ref().to_string()));
        }
    }

    fn only_has(&mut self, table: &DeTable, names: &[&str]) {
        table.keys().filter(|key| !names.contains(&key.get_ref().as_ref())).for_each(|key| self.unknown(key));
    }

    /// One mistake can make the rows after it look wrong: only the first is told.
    fn unreadable(&mut self, text: &str, errors: &[toml::de::Error]) {
        if let Some(error) = errors.first() {
            // What is never closed is only known at the end of the text.
            let at = error.span().map_or(0, |span| span.start).min(text.trim_end().len());
            self.wrong(at..at, Mistake::Unreadable);
        }
    }

    /// What was read, or a problem when it could not be.
    fn known<T>(&mut self, read: Option<T>, value: &Known, name: &'static str) -> Option<T> {
        if read.is_none() {
            self.wrong(value.span(), Mistake::BadValue(name));
        }
        read
    }

    fn number(&mut self, value: &Known, name: &'static str) -> Option<f64> {
        self.known(number(value), value, name)
    }

    fn time(&mut self, value: &Known, name: &'static str) -> Option<Time> {
        self.known(number(value).and_then(Time::new), value, name)
    }

    fn flag(&mut self, value: &Known, name: &'static str) -> Option<bool> {
        self.known(value.get_ref().as_bool(), value, name)
    }

    fn numbers<const N: usize>(&mut self, value: &Known, name: &'static str) -> Option<[f64; N]> {
        self.known(numbers(value).and_then(|numbers| numbers.try_into().ok()), value, name)
    }

    fn points(&mut self, value: &Known, name: &'static str) -> Option<Vec<[f64; 2]>> {
        let points = value.get_ref().as_array();
        let points = points.and_then(|points| points.iter().map(|point| numbers(point)?.try_into().ok()).collect());
        self.known(points, value, name)
    }

    fn color(&mut self, value: &Known, name: &'static str) -> Option<Color> {
        let text = self.known(value.get_ref().as_str(), value, name)?;
        let color = Color::read(text);
        if color.is_none() {
            self.wrong(value.span(), Mistake::BadColor(text.to_owned()));
        }
        color
    }

    fn list<'v>(&mut self, value: &'v Known, name: &'static str) -> &'v [Known<'v>] {
        self.known(value.get_ref().as_array(), value, name).map_or(&[], |list| list)
    }

    fn table<'v>(&mut self, value: &'v Known, name: &'static str) -> Option<&'v DeTable<'v>> {
        self.known(value.get_ref().as_table(), value, name)
    }

    /// A value that has to be in a table.
    fn needed<'v>(&mut self, table: &'v DeTable, at: &Known, name: &'static str) -> Option<&'v Known<'v>> {
        let value = table.get(name);
        if value.is_none() {
            self.wrong(at.span(), Mistake::Missing(name));
        }
        value
    }

    /// The rows of a path. The first number is a time, and the last ones can be left out.
    fn path<const N: usize>(&mut self, value: &Known, name: &'static str, least: usize) -> Vec<Row<N>> {
        let list = self.list(value, name);
        let row = |value: &Known| -> Option<Row<N>> {
            let numbers = numbers(value)?;
            let (&at, given) = numbers.split_first()?;
            let mut values = [0.0; N];
            values.get_mut(..given.len()).filter(|_| given.len() == least || given.len() == N)?.copy_from_slice(given);
            Some(Row { at: Time::new(at)?, values })
        };
        let rows: Vec<_> = list.iter().map(row).collect();
        // A program that writes a row badly does it for all of them.
        if let Some(wrong) = rows.iter().position(Option::is_none) {
            self.wrong(list[wrong].span(), Mistake::BadValue(name));
        }
        rows.into_iter().flatten().collect()
    }

    fn line(&mut self, value: &Known, region: &mut Region) -> Line {
        let row = |reader: &Self, at: Range<usize>| reader.rows.at(reader.base + at.start);
        let mut line = Line::default();
        region.rows.push((LINE, 0, row(self, value.span())));
        let Some(table) = self.table(value, LINE) else { return line };
        for (key, name) in [("from", "from"), ("to", "to")] {
            self.key = key;
            self.needed(table, value, name);
        }
        for (key, value) in table {
            let Some(&name) = KEYS.iter().find(|name| *name == key.get_ref()) else {
                self.unknown(key);
                continue;
            };
            self.key = name;
            let repeated = value.get_ref().as_array().filter(|_| matches!(name, "draw" | "key"));
            region.rows.extend(
                repeated
                    .into_iter()
                    .flat_map(|list| list.iter().enumerate())
                    .map(|(number, value)| (name, number, row(self, value.span()))),
            );
            if repeated.is_none() {
                region.rows.push((name, 0, row(self, key.span())));
            }
            match name {
                "from" => line.from = self.time(value, name).unwrap_or_default(),
                "to" => line.to = self.time(value, name).unwrap_or_default(),
                "text" => {
                    let text = self.known(value.get_ref().as_str(), value, name).unwrap_or_default();
                    // The file may have been written on Windows.
                    line.text = text.replace('\r', "");
                }
                "review" => line.review = self.flag(value, name).unwrap_or_default(),
                "only" => line.only = self.only(value),
                "draw" => {
                    let shapes = self.list(value, name).iter().map(|value| self.shape(value)).collect();
                    (region.shapes, line.shapes) = readable(shapes);
                }
                "fade" => {
                    let times = self.numbers(value, name).map(|times: [f64; 2]| times.map(Time::new));
                    line.fade = match times {
                        Some([Some(first), Some(last)]) => [first, last],
                        Some(_) => self.known(None, value, name).unwrap_or_default(),
                        None => Default::default(),
                    };
                }
                "fade_box" => line.fade_box = self.flag(value, name).unwrap_or_default(),
                "track" => line.track = self.track(value),
                "surface" => line.surface = self.surface(value),
                _ => {
                    let keys = self.list(value, name).iter().map(|value| self.line_key(value)).collect();
                    (region.keys, line.keys) = readable(keys);
                }
            }
        }
        line
    }

    fn only(&mut self, value: &Known) -> Vec<Edition> {
        let list = self.list(value, "only");
        if list.is_empty() && value.get_ref().is_array() {
            // It may mean all the versions as well as none.
            self.wrong(value.span(), Mistake::BadValue("only"));
        }
        let mut only = Vec::new();
        for value in list {
            let Some(name) = self.known(value.get_ref().as_str(), value, "only") else { continue };
            match Edition::ALL.into_iter().find(|edition| edition.name() == name) {
                Some(edition) => only.push(edition),
                None => self.wrong(value.span(), Mistake::UnknownVersion(name.to_owned())),
            }
        }
        only
    }

    fn shape(&mut self, value: &Known) -> Option<Shape> {
        let table = self.table(value, "draw")?;
        let name = self.needed(table, value, "shape")?;
        let kind = self.known(name.get_ref().as_str(), name, "shape")?;
        let form = match kind {
            "rect" | "oval" => {
                let (at, size) = (self.needed(table, value, "at")?, self.needed(table, value, "size")?);
                let (at, size) = (self.numbers(at, "at")?, self.numbers(size, "size")?);
                self.only_has(table, &["shape", "at", "size", "color", "opacity", "turn"]);
                if kind == "rect" { Form::Rect { at, size } } else { Form::Oval { at, size } }
            }
            "pen" | "polygon" => {
                let points = self.needed(table, value, "points")?;
                let points = self.points(points, "points")?;
                let width = if kind == "pen" { "width" } else { "points" };
                self.only_has(table, &["shape", "points", width, "color", "opacity", "turn"]);
                if kind == "pen" {
                    let width = self.needed(table, value, "width")?;
                    Form::Pen { points, width: self.number(width, "width")? }
                } else {
                    Form::Polygon { points }
                }
            }
            _ => {
                self.wrong(name.span(), Mistake::UnknownShape(kind.to_owned()));
                return None;
            }
        };
        let color = self.needed(table, value, "color")?;
        let mut shape = Shape::new(form, self.color(color, "color")?);
        if let Some(opacity) = table.get("opacity") {
            shape.opacity = self.number(opacity, "opacity")?;
        }
        if let Some(turn) = table.get("turn") {
            shape.turn = self.number(turn, "turn")?;
        }
        Some(shape)
    }

    fn track(&mut self, value: &Known) -> Option<Track> {
        let table = self.table(value, "track")?;
        self.only_has(table, &["start", "turn", "path"]);
        let start = self.needed(table, value, "start")?;
        let path = self.needed(table, value, "path")?;
        Some(Track {
            start: self.time(start, "start").unwrap_or_default(),
            turn: table.get("turn").and_then(|turn| self.flag(turn, "turn")).unwrap_or_default(),
            path: self.path(path, "path", 2),
        })
    }

    fn surface(&mut self, value: &Known) -> Option<Surface> {
        let table = self.table(value, "surface")?;
        self.only_has(table, &["start", "path", "fix", "blur"]);
        let start = self.needed(table, value, "start")?;
        let path = self.needed(table, value, "path")?;
        Some(Surface {
            start: self.time(start, "start").unwrap_or_default(),
            path: self.path(path, "path", 8),
            fix: table.get("fix").map_or_default(|fix| self.path(fix, "fix", 8)),
            blur: table.get("blur").and_then(|blur| self.flag(blur, "blur")).unwrap_or(true),
        })
    }

    /// A key of the line. What cannot be read in it is left out.
    fn line_key(&mut self, value: &Known) -> Option<Key> {
        let table = self.table(value, "key")?;
        let at = self.needed(table, value, "at")?;
        let mut key = Key { at: self.time(at, "at")?, ..Key::default() };
        for (name, value) in table {
            match name.get_ref().as_ref() {
                "at" => {}
                "hold" => key.hold = self.flag(value, "hold").unwrap_or_default(),
                "opacity" => key.opacity = self.number(value, "opacity"),
                "box" => key.bounds = self.numbers(value, "box"),
                "pos" => key.pos = self.numbers(value, "pos"),
                "size" => key.size = self.number(value, "size"),
                "rot" => key.turn = self.number(value, "rot"),
                "blur" => {
                    let both = number(value).map(|blur| [blur; 2]);
                    key.blur = both.or_else(|| self.numbers(value, "blur"));
                }
                "draw" => {
                    let list = self.list(value, "draw");
                    key.shapes = list.iter().filter_map(|value| self.shape_key(value)).collect();
                }
                _ => self.unknown(name),
            }
        }
        Some(key)
    }

    fn shape_key(&mut self, value: &Known) -> Option<ShapeKey> {
        let table = self.table(value, "draw")?;
        let place = self.needed(table, value, "number")?;
        let number = number(place).filter(|number| number.fract() == 0.0 && (1.0..1e9).contains(number));
        let mut key = ShapeKey { number: self.known(number, place, "number")? as usize - 1, ..ShapeKey::default() };
        for (name, value) in table {
            match name.get_ref().as_ref() {
                "number" => {}
                "at" => key.at = self.numbers(value, "at"),
                "size" => key.size = self.numbers(value, "size"),
                "points" => key.points = self.points(value, "points"),
                "width" => key.width = self.number(value, "width"),
                "turn" => key.turn = self.number(value, "turn"),
                "opacity" => key.opacity = self.number(value, "opacity"),
                "color" => key.color = self.color(value, "color"),
                _ => self.unknown(name),
            }
        }
        Some(key)
    }
}

/// What has a meaning in a line.
pub const KEYS: [&str; 11] =
    ["from", "to", "text", "review", "only", "draw", "fade", "fade_box", "track", "surface", "key"];

/// What could be read, and where it is among the rest.
fn readable<T>(values: Vec<Option<T>>) -> (Vec<usize>, Vec<T>) {
    values.into_iter().enumerate().filter_map(|(at, value)| Some((at, value?))).unzip()
}

fn number(value: &Known) -> Option<f64> {
    let number: Option<f64> = match value.get_ref() {
        DeValue::Float(float) => float.as_str().parse().ok(),
        DeValue::Integer(integer) if integer.radix() == 10 => integer.as_str().parse().ok(),
        DeValue::Integer(integer) => {
            i64::from_str_radix(integer.as_str(), integer.radix()).ok().map(|integer| integer as f64)
        }
        _ => None,
    };
    number.filter(|number| number.is_finite())
}

fn numbers(value: &Known) -> Option<Vec<f64>> {
    value.get_ref().as_array()?.iter().map(number).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Something of everything, with comments and keys that are not ours.
    pub const FILE: &str = r##"# The intro
# by someone
place = [960, 950.5]   # a bit higher

# --- first part ---

# Okabe
[[line]]
from = 4.07 # here
to = 8.150
text = 'First line'
mood = "calm"   # a key of someone else
review = true   # is it right?

# On the screen of the phone
[[line]]
from = 10
to = 14
text = "{box #fff}Sending…"
only = ["japanese"]
draw = [
  # the paper
  { shape = "rect", at = [664, 470], size = [592, 84], color = "#ffffff" }, # white
  { shape = "pen", points = [[300, 600], [800, 700.25]], width = 14, color = "#ffd24a", opacity = 0.5, nib = 2 },
]
fade = [0.3, 0]
[line.surface]
start = 10
path = [
  [10, 100, 100, 500, 100, 500, 300, 100, 300],
  [12, 110, 100, 510, 100, 510, 300, 110, 300, 2.5, 0],
]

# it goes away
[[line.key]]
at = 11
opacity = 0.5
[[line.key]]
at = 12.5
box = [1, 2, 3, 4]
draw = [{ number = 2, width = 20 }]
hold = true

[[line]]
from = 20
to = 21
text = """
Two
rows"""

[studio]
zoom = 2
"##;

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    #[test]
    fn reads_everything() {
        let video = read("IMV005", FILE.as_bytes());
        assert_eq!((video.name(), video.place(), video.len()), ("imv005", [960.0, 950.5], 3));
        assert!(video.issues.is_empty() && video.entries.iter().all(|entry| entry.issues.is_empty()));
        let first = video.line(0);
        assert_eq!((first.from, first.to, first.review), (seconds(4.07), seconds(8.15), true));
        let second = video.line(1);
        assert_eq!((&second.only[..], second.fade), (&[Edition::Japanese][..], [seconds(0.3), Time::default()]));
        assert!(matches!(&second.shapes[1].form, Form::Pen { points, width: 14.0 } if points[1] == [800.0, 700.25]));
        let surface = second.surface.as_ref().unwrap();
        assert_eq!(surface.path[1].values[7..], [300.0, 2.5, 0.0]);
        assert!(surface.blur && surface.fix.is_empty());
        assert_eq!((second.keys[0].opacity, second.keys[1].bounds), (Some(0.5), Some([1.0, 2.0, 3.0, 4.0])));
        assert_eq!((second.keys[1].shapes[0].number, second.keys[1].shapes[0].width), (1, Some(20.0)));
        assert_eq!(video.line(2).text, "Two\nrows");
    }

    #[test]
    fn values_that_cannot_be_read() {
        let issues = |keys: &str| {
            let video = read("a", format!("[[line]]\nfrom = 1\nto = 2\ntext = \"a\"\n{keys}\n").as_bytes());
            let kinds = video.entries[0].issues.iter().map(|issue| match &issue.kind {
                ProblemKind::Video(mistake) => (issue.row, mistake.clone()),
                other => panic!("{other:?}"),
            });
            kinds.collect::<Vec<_>>()
        };
        let bad = |keys: &str, name: &'static str| {
            assert_eq!(issues(keys), [(5, Mistake::BadValue(name))], "{keys}");
        };
        for keys in ["review = 1", "review = \"yes\""] {
            bad(keys, "review");
        }
        for keys in ["only = []", "only = \"english\"", "only = [1]"] {
            bad(keys, "only");
        }
        assert_eq!(issues("only = [\"english\", \"klingon\"]"), [(5, Mistake::UnknownVersion("klingon".into()))]);
        for keys in ["fade = 1", "fade = [1]", "fade = [1, -1]", "fade = [nan, 0]", "fade = [0, 99999999999999999999]"]
        {
            bad(keys, "fade");
        }
        for (shape, mistake) in [
            ("3", Mistake::BadValue("draw")),
            ("{ at = [1, 2] }", Mistake::Missing("shape")),
            ("{ shape = \"star\" }", Mistake::UnknownShape("star".into())),
            ("{ shape = \"rect\", at = [1, 2] }", Mistake::Missing("size")),
            ("{ shape = \"rect\", at = [1, inf], size = [1, 2], color = \"#fff\" }", Mistake::BadValue("at")),
            ("{ shape = \"oval\", at = [1, 2], size = [1, 2, 3], color = \"#fff\" }", Mistake::BadValue("size")),
            ("{ shape = \"oval\", at = [1, 2], size = [1, 2], color = \"red\" }", Mistake::BadColor("red".into())),
            ("{ shape = \"oval\", at = [1, 2], size = [1, 2] }", Mistake::Missing("color")),
            ("{ shape = \"pen\", points = [[1, 2], [3]], width = 2, color = \"#fff\" }", Mistake::BadValue("points")),
            ("{ shape = \"pen\", points = [[1, 2]], color = \"#fff\" }", Mistake::Missing("width")),
        ] {
            assert_eq!(issues(&format!("draw = [{shape}]")), [(5, mistake)], "{shape}");
        }
        assert_eq!(issues("[line.track]\nstart = 1"), [(5, Mistake::Missing("path"))]);
        assert_eq!(issues("[line.track]\nstart = 1\npath = [[1, 2, 3], [2, 1]]"), [(7, Mistake::BadValue("path"))]);
        assert_eq!(issues("[line.surface]\npath = []"), [(5, Mistake::Missing("start"))]);
        assert_eq!(issues("[[line.key]]\nopacity = 1"), [(5, Mistake::Missing("at"))]);
        assert_eq!(issues("[[line.key]]\nat = 1\ndraw = [{ number = 0 }]"), [(7, Mistake::BadValue("number"))]);
        let video = read("a", b"[[line]]\nto = \"x\"\n");
        let kinds: Vec<_> = video.entries[0].issues.iter().map(|issue| (issue.key, issue.row)).collect();
        assert_eq!(kinds, [("from", 1), ("to", 2)]);
    }
    #[test]
    fn a_line_alone_has_nothing_else() {
        let line = |text: &str| Line::read(&format!("[[line]]\nfrom = 1\nto = 2\ntext = \"a\"\n{text}\n"));
        let unknown = |text: &str, row: usize, name: &str| {
            let expected = (row, ProblemKind::Video(Mistake::Unknown(name.into())));
            assert_eq!(line(text), Err(vec![expected]), "{text}");
        };
        unknown("mood = 1", 5, "mood");
        unknown("draw = [\n{ shape = \"rect\", at = [1, 2], size = [1, 2], color = \"#fff\", width = 2 }]", 6, "width");
        unknown("draw = [{ shape = \"polygon\", points = [], color = \"#fff\", width = 2 }]", 5, "width");
        unknown("[line.track]\nstart = 1\npath = []\nangle = 1", 8, "angle");
        unknown("[line.surface]\nstart = 1\npath = []\nturn = true", 8, "turn");
        unknown("[[line.key]]\nat = 1\nturn = 3", 7, "turn");
        unknown("[[line.key]]\nat = 1\ndraw = [{ number = 1, shape = \"rect\" }]", 7, "shape");
        let wrong = |row: usize, mistake: Mistake| Err(vec![(row, ProblemKind::Video(mistake))]);
        assert_eq!(line("review = 1"), wrong(5, Mistake::BadValue("review")));
        assert_eq!(line("= 1").map_err(|issues| issues[0].clone()), Err((5, ProblemKind::Video(Mistake::Unreadable))));
        assert_eq!(Line::read("[[line]]\nfrom = 1\n"), wrong(1, Mistake::Missing("to")));
        assert_eq!(line("fade_box = true").map(|line| line.fade_box), Ok(true));
        // What is written is read back.
        let video = read("a", FILE.as_bytes());
        for line in video.lines() {
            assert_eq!(Line::read(&line.written()).as_ref(), Ok(line));
        }
    }
}
