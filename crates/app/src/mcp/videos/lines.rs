//! The lines of a video as an agent reads and writes them: the settings of `videos/<name>.toml`, in JSON. The engine
//! reads and writes this file, so a setting that it learns is here too.

use std::fmt::Write;

use serde_json::{Map, Value};
use sgp_engine::videos::{KEYS, Line, Time, Video};
use sgp_engine::{ProblemKind, Project};

use super::{Reel, counted, film, write_problems};
use crate::mcp::texts::{LENGTH, ranges};
use crate::mcp::tools::Arguments;
use crate::mcp::{Answer, ENGLISH, Refusal, Server, said};

type Settings = Map<String, Value>;

/// How the times are counted.
pub const TIMES: &[&str] = &["seconds", "images"];

/// Settings that are lists of tables.
const LISTS: [&str; 2] = ["draw", "key"];
/// Settings that are tables, whose parts can change alone.
const TABLES: [&str; 2] = ["track", "surface"];
/// Rows of a path that are worth being read without being asked for.
const SHORT_PATH: usize = 2;

/// How an agent counts the times.
#[derive(Debug, Clone, Copy)]
enum Times {
    Seconds,
    Images(Reel),
}

impl Times {
    fn of(name: Option<&str>, reel: Reel) -> Self {
        if name == Some("images") { Self::Images(reel) } else { Self::Seconds }
    }

    /// Some settings of a file, as an agent reads them. The end of a line is the last image where it shows.
    fn tell(self, mut settings: Settings) -> Settings {
        let Self::Images(reel) = self else { return settings };
        let told = each_time(&mut settings, &mut |name, value| {
            if let Some(time) = value.as_f64().and_then(Time::new) {
                *value = time.first_image(reel.rate).saturating_sub(u32::from(name == "to")).into();
            }
            Ok(())
        });
        debug_assert_eq!(told, Ok(()));
        settings
    }

    /// Some settings that an agent gives, as the file has them.
    fn read(self, settings: &mut Settings) -> Result<(), String> {
        let Self::Images(reel) = self else { return Ok(()) };
        each_time(settings, &mut |name, value| {
            let image = value.as_f64().filter(|image| image.fract() == 0.0 && (0.0..1e9).contains(image));
            let image = image.ok_or_else(|| format!("{name}: {value} is not the number of an image"))? as u32;
            reel.check(image).map_err(|reason| format!("{name}: {reason}"))?;
            *value = reel.time(image + u32::from(name == "to")).seconds().into();
            Ok(())
        })
    }
}

/// Goes through the times of a line, or of some of its settings, with the names of what they are.
fn each_time(
    settings: &mut Settings,
    change: &mut impl FnMut(&str, &mut Value) -> Result<(), String>,
) -> Result<(), String> {
    for name in ["from", "to"] {
        settings.get_mut(name).map_or(Ok(()), |time| change(name, time))?;
    }
    for key in list(settings, "key") {
        key.get_mut("at").map_or(Ok(()), |time| change("key", time))?;
    }
    for name in TABLES {
        let Some(table) = settings.get_mut(name).and_then(Value::as_object_mut) else { continue };
        table.get_mut("start").map_or(Ok(()), |time| change("start", time))?;
        for rows in ["path", "fix"] {
            for row in list(table, rows) {
                row.get_mut(0).map_or(Ok(()), |time| change(rows, time))?;
            }
        }
    }
    Ok(())
}

fn list<'s>(settings: &'s mut Settings, name: &str) -> impl Iterator<Item = &'s mut Value> {
    settings.get_mut(name).and_then(Value::as_array_mut).into_iter().flatten()
}

/// What the file says of a line.
fn settings(line: &Line) -> Settings {
    let file: toml::Table = line.written().parse().expect("the engine reads what it writes");
    let mut file = serde_json::to_value(file).expect("these tables are like those of JSON");
    match file["line"][0].take() {
        Value::Object(settings) => settings,
        _ => Settings::new(),
    }
}

/// A line once an agent gave some of its settings, or a new one. Says what is wrong with them.
fn changed(line: Option<&Line>, given: &Settings, times: Times) -> Result<Line, String> {
    let mut settings = line.map_or_default(settings);
    let (told, mut given) = (times.tell(settings.clone()), given.clone());
    // Several times have the same image: what the agent gives back as it read it keeps its own.
    keep_changes(&mut given, &told);
    for name in TABLES {
        if let (Some(Value::Object(given)), Some(Value::Object(told))) = (given.get_mut(name), told.get(name)) {
            keep_changes(given, told);
        }
    }
    times.read(&mut given)?;
    for (name, value) in given {
        match (settings.get_mut(&name), value) {
            (Some(Value::Object(table)), Value::Object(given)) => {
                given.into_iter().for_each(|(name, value)| put(table, name, value));
            }
            (_, value) => put(&mut settings, name, value),
        }
    }
    read(&settings)
}

fn keep_changes(given: &mut Settings, told: &Settings) {
    given.retain(|name, value| told.get(name) != Some(value));
}

fn put(settings: &mut Settings, name: String, value: Value) {
    if value.is_null() {
        settings.remove(&name);
    } else {
        settings.insert(name, value);
    }
}

/// Reads a line, and tells the setting that is wrong when there is one.
fn read(settings: &Settings) -> Result<Line, String> {
    let mut text = "[[line]]\n".to_owned();
    // What each row of the text is about.
    let mut rows = vec![String::new()];
    for (name, value) in settings {
        let key = toml(&Value::from(name.as_str()));
        match value {
            Value::Array(values) if LISTS.contains(&name.as_str()) => {
                let _ = writeln!(text, "{key} = [");
                rows.push(format!("{name}: "));
                for (number, value) in values.iter().enumerate() {
                    let _ = writeln!(text, "{},", toml(value));
                    rows.push(format!("{name} {}: ", number + 1));
                }
                text += "]\n";
                rows.push(format!("{name}: "));
            }
            value => {
                let _ = writeln!(text, "{key} = {}", toml(value));
                rows.push(format!("{name}: "));
            }
        }
    }
    Line::read(&text).map_err(|issues| {
        let tell = |(row, kind): &(usize, ProblemKind)| {
            let about = row.checked_sub(1).and_then(|row| rows.get(row)).map_or("", String::as_str);
            format!("{about}{}", ENGLISH.problem(kind))
        };
        issues.iter().map(tell).collect::<Vec<_>>().join(" ")
    })
}

/// A value on one row of TOML.
fn toml(value: &Value) -> String {
    let all = |values: Vec<String>| values.join(", ");
    match value {
        Value::Array(values) => format!("[{}]", all(values.iter().map(toml).collect())),
        Value::Object(settings) => {
            let given = settings.iter().filter(|(_, value)| !value.is_null());
            let pair = |(name, value): (&String, &Value)| format!("{} = {}", toml(&name.as_str().into()), toml(value));
            format!("{{ {} }}", all(given.map(pair).collect()))
        }
        // It has the same escapes, and one more character that needs them.
        Value::String(_) => value.to_string().replace('\u{7f}', "\\u007f"),
        // A value of the wrong kind wherever it is.
        Value::Null => "\"\"".into(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
    }
}

/// Writes a line with all its settings, in the order of the file. The long paths are only told, unless they are wanted.
fn write_line(out: &mut String, number: usize, line: &Line, times: Times, has_paths: bool) {
    let mut settings = times.tell(settings(line));
    let mut left_out = Vec::new();
    for name in TABLES {
        let Some(table) = settings.get_mut(name).and_then(Value::as_object_mut) else { continue };
        let Some(rows) = table.get("path").and_then(Value::as_array).filter(|rows| rows.len() > SHORT_PATH) else {
            continue;
        };
        if !has_paths {
            let [first, last] = [&rows[0], &rows[rows.len() - 1]].map(|row| row[0].to_string());
            left_out.push(format!("  the path of its {name} is left out: {} rows, from {first} to {last}", rows.len()));
            table.remove("path");
        }
    }
    let _ = write!(out, "{{\"number\":{}", number + 1);
    for name in KEYS {
        if let Some(value) = settings.get(name) {
            let _ = write!(out, ",\"{name}\":{value}");
        }
    }
    *out += "}\n";
    for row in left_out {
        let _ = writeln!(out, "{row}");
    }
}

/// Writes when some lines show and what they say, on a row for each of them.
pub fn write_briefly(out: &mut String, reel: Reel, video: &Video, numbers: impl IntoIterator<Item = usize>) {
    /// Letters of a text that are enough to know it.
    const LETTERS: usize = 80;
    for number in numbers {
        let line = video.line(number);
        let _ = write!(out, "{}: {} to {} s", number + 1, line.from.seconds(), line.to.seconds());
        if let Some((first, last)) = reel.of_line(line) {
            let _ = write!(out, ", images {first} to {last}");
        }
        let marks = [
            (line.review, "to review".to_owned()),
            (!line.shapes.is_empty(), counted(line.shapes.len(), "shape")),
            (line.track.is_some(), "follows a point".to_owned()),
            (line.surface.is_some(), "follows a surface".to_owned()),
        ];
        marks.iter().filter(|(is_so, _)| *is_so).for_each(|(_, mark)| *out += &format!(", {mark}"));
        let text = line.text.replace('\n', "\\n");
        let end = text.char_indices().nth(LETTERS).map_or(text.len(), |(end, _)| end);
        let _ = writeln!(out, ": {}{}", &text[..end], if end < text.len() { "…" } else { "" });
    }
}

pub fn read_lines(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let movie = open.movie(arguments.needed("video"))?;
    // Without its file, the video has no image, and its lines are still there.
    let reel = film(&movie).map(|film| Reel::of(film.header()));
    let video = open.read_lines(&movie)?;
    let times = match (&reel, arguments.text("times")) {
        (Ok(reel), name) => Times::of(name, *reel),
        (Err(Refusal(reason)), Some("images")) => return Err(reason.as_str().into()),
        (Err(_), _) => Times::Seconds,
    };
    let numbers = match arguments.text("lines") {
        Some(numbers) => numbers_of(&video, "lines", numbers)?,
        None => (0..video.len()).collect(),
    };

    let mut out = format!("{}: ", movie.name);
    let _ = match &reel {
        Ok(reel) => write!(out, "{reel}, from 0 to {}.", reel.count - 1),
        Err(Refusal(reason)) => write!(out, "{reason}"),
    };
    let unit = if matches!(times, Times::Images(_)) { "images" } else { "seconds" };
    let [x, y] = video.place();
    let _ = writeln!(out, " The times are in {unit}. The words without {{pos}} are at [{x}, {y}].");
    let problems = video.problems(reel.as_ref().ok().map(|reel| reel.end), open.project.fonts());
    write_problems(&mut out, problems.iter().filter(|(number, _)| number.is_none()));
    if video.is_empty() {
        out += "It has no line.\n";
    }
    for (given, &number) in numbers.iter().enumerate() {
        if given > 0 && out.len() > LENGTH {
            let _ = writeln!(out, "Go on from line {}.", number + 1);
            break;
        }
        let line = video.line(number);
        write_line(&mut out, number, line, times, arguments.flag("paths"));
        if let Some((first, last)) = reel.as_ref().ok().and_then(|reel| reel.of_line(line))
            && matches!(times, Times::Seconds)
        {
            let _ = writeln!(out, "  shows on the images {first} to {last}");
        }
        write_problems(&mut out, problems.iter().filter(|(other, _)| *other == Some(number)));
    }
    said(out)
}

/// The lines of a video that some text gives, such as `2, 5-7`, from 0.
fn numbers_of(video: &Video, argument: &str, text: &str) -> Result<Vec<usize>, Refusal> {
    let wrong = || format!("`{argument}` must be numbers and ranges of numbers, such as 2, 5-7.");
    let mut numbers = Vec::new();
    for (first, last) in ranges::<usize>(text).ok_or_else(wrong)? {
        for number in [first, last] {
            place_of(video, number)?;
        }
        numbers.extend(first - 1..last);
    }
    Ok(numbers)
}

/// The place of a line in its video, from its number.
pub fn place_of(video: &Video, number: usize) -> Result<usize, String> {
    let count = video.len();
    if (1..=count).contains(&number) {
        return Ok(number - 1);
    }
    let known = if count == 0 { "it has none".into() } else { format!("they go from 1 to {count}") };
    Err(format!("{} has no line {number}: {known}.", video.name()))
}

/// A line that a call writes.
pub struct Written {
    /// What the agent calls it.
    pub name: String,
    /// Its place now, and the one that it had before.
    pub place: usize,
    pub former: Option<usize>,
}

/// Refuses a change that stops a line from being shown. What was already wrong with it does not come from the change.
pub fn check(former: &Video, video: &Video, written: &[Written], reel: Reel, project: &Project) -> Result<(), Refusal> {
    let [old, new] = [former, video].map(|video| video.problems(Some(reel.end), project.fonts()));
    let mut wrong = String::new();
    for Written { name, place, former } in written {
        let was_there = |kind: &ProblemKind| {
            former.is_some() && old.iter().any(|(number, problem)| number == former && problem.kind == *kind)
        };
        let kinds = new.iter().filter(|(number, _)| *number == Some(*place)).map(|(_, problem)| &problem.kind);
        for kind in kinds.filter(|kind| kind.is_ignored() && !was_there(kind)) {
            let _ = write!(wrong, "\n{name}: {}", ENGLISH.problem(kind));
        }
    }
    if wrong.is_empty() { Ok(()) } else { Err(format!("Nothing was written.{wrong}").into()) }
}

pub fn write_lines(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let movie = open.movie(arguments.needed("video"))?;
    let reel = Reel::of(film(&movie)?.header());
    let times = Times::of(arguments.text("times"), reel);
    let former = open.known_lines(&movie)?;
    let numbers = |name: &str| arguments.text(name).map(|text| numbers_of(&former, name, text)).transpose();
    let (given, removed, order) = (arguments.lines("lines"), numbers("remove")?, numbers("order")?);
    let place = arguments.numbers("place");
    if given.is_empty() && removed.is_none() && order.is_none() && place.is_none() {
        return Err("write_lines needs `lines`, `remove`, `order` or `place`.".into());
    }

    let mut video = former.clone();
    if let Some(&[x, y]) = place {
        video.set_place([x, y]);
    }
    let (mut written, mut added, mut wrong): (Vec<Written>, _, _) = (Vec::new(), Vec::new(), String::new());
    let mut count = 0;
    for settings in given {
        let mut settings = settings.clone();
        let number = settings.remove("number").filter(|number| !number.is_null());
        let (name, line) = if let Some(number) = number {
            let place = number.as_u64().ok_or_else(|| format!("{number} is not the number of a line."))?;
            let place = place_of(&former, place as usize)?;
            let name = format!("line {}", place + 1);
            if written.iter().any(|other| other.place == place) || removed.iter().flatten().any(|&other| other == place)
            {
                return Err(format!("Nothing was written: {name} is there twice.").into());
            }
            written.push(Written { name: name.clone(), place, former: Some(place) });
            (name, changed(Some(former.line(place)), &settings, times).map(|line| video.set(place, line)))
        } else {
            count += 1;
            (format!("new line {count}"), changed(None, &settings, times).map(|line| added.push(line)))
        };
        if let Err(reason) = line {
            let _ = write!(wrong, "\n{name}, {reason}");
        }
    }
    if !wrong.is_empty() {
        return Err(format!("Nothing was written.{wrong}").into());
    }
    if let Some(order) = &order {
        if !given.is_empty() || removed.is_some() {
            return Err("`order` goes without `lines` and `remove`: the numbers would not be the same.".into());
        }
        put_in_order(&mut video, order)?;
    }
    let mut removed = removed.unwrap_or_default();
    removed.sort_unstable();
    removed.dedup();
    for &place in removed.iter().rev() {
        video.remove(place);
        written.iter_mut().filter(|line| line.place > place).for_each(|line| line.place -= 1);
    }
    for (number, line) in added.into_iter().enumerate() {
        let place = video.add(line);
        written.iter_mut().filter(|line| line.place >= place).for_each(|line| line.place += 1);
        written.push(Written { name: format!("new line {}", number + 1), place, former: None });
    }
    check(&former, &video, &written, reel, &open.project)?;

    let video = open.save_lines(&movie, reel, video)?;
    let mut out = format!("{} has {}.\n", Video::path_of(movie.name), counted(video.len(), "line"));
    if order.is_some() || !removed.is_empty() {
        // Their numbers changed.
        write_briefly(&mut out, reel, &video, 0..video.len());
    } else {
        let mut places: Vec<_> = written.iter().map(|line| line.place).collect();
        places.sort_unstable();
        write_briefly(&mut out, reel, &video, places);
    }
    write_problems(&mut out, &video.problems(Some(reel.end), open.project.fonts()));
    said(out)
}

/// Gives the lines another order, which has each of them once.
fn put_in_order(video: &mut Video, order: &[usize]) -> Result<(), Refusal> {
    let mut there: Vec<_> = (0..video.len()).collect();
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    if sorted != there {
        return Err(format!("`order` must have each line once, from 1 to {}.", video.len()).into());
    }
    for (to, line) in order.iter().enumerate() {
        let from = there.iter().position(|other| other == line).expect("each line is there");
        video.shift(from, to);
        let moved = there.remove(from);
        there.insert(to, moved);
    }
    Ok(())
}
