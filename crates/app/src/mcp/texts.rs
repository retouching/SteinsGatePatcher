//! The tools that read, write and show the texts.

use std::fmt::{self, Display, Write};
use std::str::FromStr;

use sgp_engine::{Document, Line, Place, Project, Section};

use super::tools::Arguments;
use super::{Answer, Content, ENGLISH, Refusal, Server, said};

/// Texts that an agent can ask for.
pub const STATES: &[&str] = &["to_translate", "to_review", "problem"];

/// Texts read at once, unless the agent asks for another number of them.
const USUAL_TEXTS: usize = 100;
const USUAL_RESULTS: usize = 40;
const MOST_TEXTS: usize = 300;
/// Length of an answer, in bytes. The agents cut those that are much longer.
pub const LENGTH: usize = 32_000;
/// Texts shown on the screen at once.
const MOST_SCENES: usize = 6;
/// Pixels of a scene: enough to read its texts.
const ROOM: (usize, usize) = (1024, 576);

pub fn list_files(server: &mut Server, arguments: &Arguments) -> Answer {
    let state = arguments.text("state");
    let project = &server.open()?.project;
    let mut out = String::new();
    for document in project.documents().iter().filter(|document| document.lines.iter().any(|line| is_in(line, state))) {
        let _ = writeln!(out, "{}: {}", document.name, Count::of(&document.lines));
        if let Err(Refusal(reason)) = readable(document) {
            let _ = writeln!(out, "  ! {reason}");
        }
    }
    said(if out.is_empty() { "No file has such texts.".into() } else { out })
}

pub fn read_texts(server: &mut Server, arguments: &Arguments) -> Answer {
    let (from, state) = (arguments.number("from").unwrap_or(1), arguments.text("state"));
    let open = server.open()?;
    let file = open.file(arguments.needed("file"))?;
    let document = &open.project.documents()[file];
    let mut out = format!("{}: {}\n", document.name, Count::of(&document.lines));
    if let Err(Refusal(reason)) = readable(document) {
        let _ = writeln!(out, "! {reason}");
    }
    let lines = document.lines.iter().enumerate().skip(from - 1).filter(|(_, line)| is_in(line, state));
    let places: Vec<_> = lines.map(|(line, _)| Place { file, line }).collect();
    let given = write_list(&mut out, &open.project, &places, arguments.number("count").unwrap_or(USUAL_TEXTS));
    if let Some(next) = places.get(given) {
        let _ = writeln!(out, "Go on from {}.", next.line + 1);
    } else if places.is_empty() {
        let _ = writeln!(out, "There are no such texts from {from} on.");
    }
    said(out)
}

/// Writes some texts, as many as an answer can hold, and returns how many.
fn write_list(out: &mut String, project: &Project, places: &[Place], most: usize) -> usize {
    let mut given = 0;
    for &place in places.iter().take(most.min(MOST_TEXTS)) {
        if out.len() > LENGTH {
            break;
        }
        write_text(out, project, place);
        given += 1;
    }
    given
}

/// Writes a text: its number, who speaks or what it is, and its translation.
fn write_text(out: &mut String, project: &Project, place: Place) {
    let (original, line) = (project.original(place), project.line(place));
    let _ = write!(out, "{}", place.line + 1);
    if let Some(speaker) = original.speaker {
        let _ = write!(out, " {speaker}");
    }
    // Nothing else tells where a text of the interface is.
    let section = project.documents()[place.file].section;
    let is_of_the_interface = matches!(section, Section::Interface | Section::Launcher);
    let menu = project.menu_of(place).filter(|_| is_of_the_interface);
    let menu = menu.map(|menu| ENGLISH.menu(project.menus()[menu].kind));
    // The contexts of the scenes are numbers, which say nothing.
    let context = original.context.filter(|context| context.parse::<u32>().is_err());
    let context = context.filter(|&context| menu.as_deref() != Some(context));
    let about: Vec<_> = menu.as_deref().into_iter().chain(context).chain(original.notes.lines()).collect();
    if !about.is_empty() {
        let _ = write!(out, " [{}]", about.join("; "));
    }
    let _ = writeln!(out, ": {}", on_a_line(original.text));
    if !line.translation.is_empty() {
        let mark = if line.is_draft { '~' } else { '=' };
        let _ = writeln!(out, "  {mark} {}", on_a_line(&line.translation));
    }
    if let Some(former) = line.former() {
        let _ = writeln!(out, "  < {}", on_a_line(former));
    }
    if let Some(problem) = &line.problem {
        let _ = writeln!(out, "  ! {}", ENGLISH.problem(problem));
    }
}

/// No text of the game has a `\`.
fn on_a_line(text: &str) -> String {
    text.replace('\n', "\\n")
}

pub fn write_texts(server: &mut Server, arguments: &Arguments) -> Answer {
    let is_draft = arguments.flag("to_review");
    let open = server.open()?;
    let file = open.file(arguments.needed("file"))?;
    readable(&open.project.documents()[file])?;
    // Nothing is written if one of the numbers is wrong: the others may be wrong too.
    let texts = arguments.texts("texts").map(|(number, text)| Ok((open.place(file, number)?, text)));
    let texts = texts.collect::<Result<Vec<_>, Refusal>>()?;
    for (place, text) in &texts {
        open.project.write(*place, &text.replace("\\n", "\n"), is_draft)?;
    }
    open.save()?;
    let places: Vec<_> = texts.iter().map(|(place, _)| *place).collect();
    said(outcome(&open.project, file, &places))
}

pub fn review_texts(server: &mut Server, arguments: &Arguments) -> Answer {
    let is_draft = arguments.flag("to_review");
    let open = server.open()?;
    let file = open.file(arguments.needed("file"))?;
    let document = &open.project.documents()[file];
    readable(document)?;
    let numbers = match arguments.text("texts") {
        Some(numbers) => ranges(numbers).ok_or("`texts` must be numbers and ranges of numbers, such as 1-40, 52.")?,
        None => vec![(1, document.lines.len())],
    };
    let mut places = Vec::new();
    for (first, last) in numbers {
        let (first, last) = (open.place(file, first)?, open.place(file, last)?);
        places.extend((first.line..=last.line).map(|line| Place { file, line }));
    }
    places.retain(|&place| {
        let line = open.project.line(place);
        !line.translation.is_empty() && line.is_draft != is_draft
    });
    for &place in &places {
        let translation = open.project.line(place).translation.clone();
        open.project.write(place, &translation, is_draft)?;
    }
    open.save()?;
    said(outcome(&open.project, file, &places))
}

/// How many texts were changed, what is wrong with them, and what comes next.
fn outcome(project: &Project, file: usize, places: &[Place]) -> String {
    let document = &project.documents()[file];
    let mut out = format!("{} changed. {}: {}\n", texts(places.len()), document.name, Count::of(&document.lines));
    let wrong: Vec<_> = places.iter().copied().filter(|&place| project.line(place).problem.is_some()).collect();
    if !wrong.is_empty() {
        out += "These have a problem:\n";
        write_list(&mut out, project, &wrong, MOST_TEXTS);
    }
    let next = document.lines.iter().position(|line| line.translation.is_empty());
    let _ = match next {
        Some(next) => writeln!(out, "The next text to translate here is {}.", next + 1),
        None => writeln!(out, "This file has no text left to translate."),
    };
    out
}

pub fn search(server: &mut Server, arguments: &Arguments) -> Answer {
    let (words, speaker) = (arguments.text("words"), arguments.text("speaker"));
    if words.is_none() && speaker.is_none() {
        return Err("search needs `words`, `speaker`, or both.".into());
    }
    let project = &server.open()?.project;
    let mut found = words.map_or_else(|| every_place(project), |words| project.search(words));
    if let Some(speaker) = speaker {
        let speaker = speaker.to_lowercase();
        found.retain(|&place| project.original(place).speaker.is_some_and(|name| name.to_lowercase() == speaker));
    }
    let (from, most) = (arguments.number("from").unwrap_or(1), arguments.number("count").unwrap_or(USUAL_RESULTS));
    let mut out = format!("{} found.\n", texts(found.len()));
    let results = found.get(from - 1..).unwrap_or_default();
    let mut given = 0;
    for group in results.chunk_by(|a, b| a.file == b.file) {
        if given < most.min(MOST_TEXTS) && out.len() <= LENGTH {
            let _ = writeln!(out, "{}", project.documents()[group[0].file].name);
            given += write_list(&mut out, project, group, most - given);
        }
    }
    if given < results.len() {
        let _ = writeln!(out, "Go on from {}.", from + given);
    }
    said(out)
}

fn every_place(project: &Project) -> Vec<Place> {
    let files = project.documents().iter().enumerate();
    files.flat_map(|(file, document)| (0..document.lines.len()).map(move |line| Place { file, line })).collect()
}

pub fn show_texts(server: &mut Server, arguments: &Arguments) -> Answer {
    let is_translated = !arguments.flag("original");
    let open = server.open()?;
    let file = open.file(arguments.needed("file"))?;
    let first = open.place(file, arguments.number("line").unwrap_or(1))?;
    let count = arguments.number("count").unwrap_or(1).min(MOST_SCENES);
    let last = (first.line + count).min(open.project.documents()[file].lines.len());
    let places: Vec<_> = (first.line..last).map(|line| Place { file, line }).collect();
    let mut contents = Vec::new();
    // The texts that a menu shows together have the same picture.
    let is_together = |a: &Place, b: &Place| {
        let screen = open.project.screen_of(*a);
        screen.is_some() && screen == open.project.screen_of(*b)
    };
    let groups: Vec<_> = places.chunk_by(is_together).map(<[Place]>::to_vec).collect();
    for group in groups {
        let mut texts = String::new();
        group.iter().for_each(|&place| write_text(&mut texts, &open.project, place));
        let preview = match open.project.screen_of(group[0]) {
            Some((menu, screen)) => {
                let preview = open.project.preview_of_menu(menu, screen, is_translated)?;
                group.iter().fold(preview, |preview, &place| preview.pointing_at(place))
            }
            None => open.project.preview(group[0], is_translated)?,
        };
        contents.push(Content::Text(texts));
        contents.push(Content::Picture(open.screen.draw(&preview, ROOM)?));
    }
    Ok(contents)
}

/// Whether the file of a document can be read. Otherwise, nothing can be written in it.
pub fn readable(document: &Document) -> Result<(), Refusal> {
    let Some((line, problem)) = &document.error else { return Ok(()) };
    // The whole file is wrong when there is no line.
    let place = if *line == 0 { document.path.clone() } else { format!("{}, line {line}", document.path) };
    Err(format!("{place}: {} Repair it first.", ENGLISH.problem(problem)).into())
}

fn is_in(line: &Line, state: Option<&str>) -> bool {
    match state {
        Some("to_translate") => line.translation.is_empty(),
        Some("to_review") => line.is_to_review(),
        Some("problem") => line.problem.is_some(),
        _ => true,
    }
}

/// How far some texts are.
#[derive(Debug, Default)]
pub struct Count {
    total: usize,
    pub translated: usize,
    pub to_review: usize,
    pub wrong: usize,
}

impl Count {
    pub fn of<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Self {
        lines.into_iter().fold(Self::default(), |sum, line| Self {
            total: sum.total + 1,
            translated: sum.translated + usize::from(line.is_done()),
            to_review: sum.to_review + usize::from(line.is_to_review()),
            wrong: sum.wrong + usize::from(line.problem.is_some()),
        })
    }
}

impl Display for Count {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{} of {} translated", self.translated, self.total)?;
        if self.to_review > 0 {
            write!(out, ", {} to review", self.to_review)?;
        }
        if self.wrong > 0 {
            write!(out, ", {} with a problem", self.wrong)?;
        }
        Ok(())
    }
}

fn texts(count: usize) -> String {
    if count == 1 { "1 text".into() } else { format!("{count} texts") }
}

/// Reads numbers such as `1-40, 52`.
pub fn ranges<N: FromStr + PartialOrd>(text: &str) -> Option<Vec<(N, N)>> {
    let range = |part: &str| {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let (first, last): (N, N) = (first.trim().parse().ok()?, last.trim().parse().ok()?);
        (first <= last).then_some((first, last))
    };
    text.split(',').map(range).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ranges_of_numbers() {
        assert_eq!(ranges("1-40, 52"), Some(vec![(1, 40), (52, 52)]));
        assert_eq!(ranges(" 7 "), Some(vec![(7, 7)]));
        assert_eq!(ranges("0.5 - 2"), Some(vec![(0.5, 2.0)]));
        assert_eq!(["", "a", "5-2", "1-"].map(ranges::<usize>), [None, None, None, None]);
    }
}
