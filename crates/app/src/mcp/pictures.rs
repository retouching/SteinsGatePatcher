//! The tools that show and replace the pictures.

use std::fmt::Write;

use sgp_engine::{Error, Picture};

use super::tools::Arguments;
use super::{Answer, Content, ENGLISH, Open, Refusal, Server, full_path, said};

pub const ARCHIVES: &[&str] = &["system", "manual", "bg", "chara", "mask"];

/// Pictures listed at once.
const MOST_PICTURES: usize = 200;
/// Pixels of a picture: enough to read most of its words.
const ROOM: (usize, usize) = (1536, 1536);

pub fn list_pictures(server: &mut Server, arguments: &Arguments) -> Answer {
    let (archive, name) = (arguments.text("archive"), arguments.text("name").map(str::to_lowercase));
    let open = server.open()?;
    let mut pictures = Vec::new();
    for known in ARCHIVES.iter().filter(|&&known| archive.is_none_or(|archive| archive == known)) {
        pictures.extend(open.project.pictures(known)?);
    }
    pictures.retain(|picture| match &name {
        Some(name) => picture.name.to_lowercase().contains(name),
        None => archive.is_some() || picture.screen.is_some() || picture.own.is_some(),
    });
    let from = arguments.number("from").unwrap_or(1);
    let mut out = format!("{} pictures.\n", pictures.len());
    for picture in pictures.iter().skip(from - 1).take(MOST_PICTURES) {
        describe(&mut out, open, picture)?;
    }
    if from - 1 + MOST_PICTURES < pictures.len() {
        let _ = writeln!(out, "Go on from {}.", from + MOST_PICTURES);
    }
    said(out)
}

/// Writes a line about a picture: its size, its words, and what takes its place.
fn describe(out: &mut String, open: &Open, picture: &Picture) -> Result<(), Refusal> {
    let (width, height) = open.project.size_of(&picture.name)?;
    let _ = write!(out, "{}: {width} × {height}", picture.name);
    if let Some(own) = &picture.own {
        let _ = write!(out, ", replaced by {}", own.display());
    } else if picture.screen.is_some() {
        let _ = write!(out, ", words in the file pictures: {}", numbers(open, &picture.name));
    }
    let _ = match &picture.problem {
        Some(problem) => writeln!(out, "\n  ! {}", ENGLISH.problem(problem)),
        None => writeln!(out),
    };
    Ok(())
}

/// The numbers of the texts that are words of a picture: `1-9, 12`.
fn numbers(open: &Open, picture: &str) -> String {
    let numbers: Vec<_> = open.project.words_in(picture).iter().map(|place| place.line + 1).collect();
    let ranges = numbers.chunk_by(|a, b| a + 1 == *b).map(|range| match range {
        [first, .., last] => format!("{first}-{last}"),
        _ => range[0].to_string(),
    });
    ranges.collect::<Vec<_>>().join(", ")
}

/// The picture that an agent names, with or without its capitals.
fn find(open: &Open, name: &str) -> Result<Picture, Refusal> {
    let archive = name.split_once('/').map_or("", |(archive, _)| archive).to_lowercase();
    let found = open.project.pictures(&archive)?.into_iter().find(|picture| picture.name.eq_ignore_ascii_case(name));
    found.ok_or_else(|| format!("The game has no picture named {name}. `list_pictures` has their names.").into())
}

pub fn show_picture(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let picture = find(open, arguments.needed("name"))?;
    let mut text = String::new();
    describe(&mut text, open, &picture)?;
    let preview = open.project.preview_of(&picture.name, !arguments.flag("original"));
    let drawn = open.screen.draw(&preview, ROOM);
    // Only its first bytes were known until then. The other tools tell it from now on.
    if let Err(Error::BadTranslation { file, .. }) = &drawn {
        open.project.leave_out(file)?;
    }
    Ok(vec![Content::Text(text), Content::Picture(drawn?)])
}

pub fn save_picture(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let picture = find(open, arguments.needed("name"))?;
    let path = open.project.export_picture(&picture.name, !arguments.flag("original"))?;
    let (width, height) = open.project.size_of(&picture.name)?;
    said(format!("Saved as {}. It is {width} × {height}.", path.display()))
}

pub fn replace_picture(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let picture = find(open, arguments.needed("name"))?;
    let turn = open.turns.texts();
    let replaced = open.project.import_picture(&picture.name, &full_path(arguments.needed("png")))?;
    drop(turn);
    replaced.map_err(|problem| ENGLISH.problem(&problem))?;
    let mut text = String::new();
    describe(&mut text, open, &find(open, &picture.name)?)?;
    said(text)
}

pub fn restore_picture(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let picture = find(open, arguments.needed("name"))?;
    let Some(own) = picture.own else {
        return said(format!("The translation does not replace {}.", picture.name));
    };
    let _turn = open.turns.texts();
    open.project.remove_picture(&picture.name)?;
    said(format!("{} is the one of the game again. {} was deleted.", picture.name, own.display()))
}
