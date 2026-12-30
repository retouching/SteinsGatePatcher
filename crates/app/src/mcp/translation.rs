//! The tools about the translation as a whole, and about the game.

use std::fmt::Write;

use sgp_engine::{
    self as engine, Coverage, Info, Location, Place, Problem, ProblemKind, Project, Report, Section, State, Way,
};

use super::texts::{Count, readable};
use super::tools::Arguments;
use super::{Answer, ENGLISH, Refusal, Server, full_path, said, videos};
use crate::dialogs::Form;
use crate::launcher::LAUNCHER;
use crate::task;

/// What the texts look like and what limits them, for the translators and for the agents.
const GUIDE: &str = include_str!("../../../../docs/texts.md");

/// The lines of the videos, for the agents: the translators have the studio.
const GUIDE_OF_THE_VIDEOS: &str = include_str!("videos.md");
/// What a guide is about.
pub const GUIDES: &[&str] = &["texts", "videos"];

/// Problems listed by a check. The rest can wait for these ones.
const MOST_PROBLEMS: usize = 100;

/// How the lines get in the videos, as `Way::named` reads it.
pub const WAYS: &[&str] = &["burned", "shown"];

const SECTIONS: [Section; 6] =
    [Section::Story, Section::Interface, Section::Phone, Section::Tips, Section::Boards, Section::Launcher];

pub fn guide(_: &mut Server, arguments: &Arguments) -> Answer {
    said(if arguments.text("about") == Some("videos") { GUIDE_OF_THE_VIDEOS } else { GUIDE })
}

pub fn status(server: &mut Server, _: &Arguments) -> Answer {
    let game = server.game()?;
    let mut out = format!("Game: {}\n", game.root().display());
    let (state, edition) = {
        let _turn = server.config.turns().game(&server.progress)?;
        (engine::state(&game)?, game.edition()?)
    };
    let _ =
        writeln!(out, "Language of the game: {}. The original texts are in this language.", ENGLISH.edition(edition));
    let _ = match state {
        State::Original => writeln!(out, "Installed: nothing. The game is in its original version."),
        State::Translated(installed) => {
            let (Info { name, version, .. }, share) = (&installed.translation, ENGLISH.percent(installed.share));
            let videos = match installed.way {
                Some(Way::Burned) => " Its lines are burned into the videos.",
                Some(Way::Shown) => " The game shows its lines over the videos.",
                None => "",
            };
            writeln!(out, "Installed: {name}, version {version}, {share} translated.{videos}")
        }
        State::Incomplete(_) => writeln!(
            out,
            "Installed: a part of a translation. Steam replaced some of the files, or an installation was cut short. \
             Tell the user, who can ask you to install again or to restore the original."
        ),
    };
    if server.open.is_none() && server.folder.is_none() {
        write_translations(&mut out, server);
        return said(out);
    }
    let project = &server.open()?.project;
    write_progress(&mut out, project);
    let _ = match project.notes()?.trim() {
        "" => writeln!(out, "\nThere are no notes yet. `write_notes` keeps what you decide: names, tone, vocabulary."),
        notes => writeln!(out, "\nNotes of the translators:\n\n{notes}"),
    };
    said(out)
}

/// Writes the translations that the user has, to open one of them.
fn write_translations(out: &mut String, server: &Server) {
    *out += "No translation is open. `open_translation` opens one, and `create_translation` makes a new one.\n";
    for (location, info) in task::translations(&server.config) {
        let _ = match info {
            Ok(info) => {
                write!(out, "- {} ({}, {}, {})", info.name, info.language, ENGLISH.from(info.edition), info.version)
            }
            Err(_) => write!(out, "- {}", location.name()),
        };
        let _ = writeln!(out, ": {}", location.path.display());
    }
}

fn write_progress(out: &mut String, project: &Project) {
    let info = project.info();
    let from = ENGLISH.from(info.edition);
    let _ = write!(out, "Translation: {} ({}, {from}), version {}", info.name, info.language, info.version);
    let _ = if info.authors.is_empty() { writeln!(out) } else { writeln!(out, ", {}", ENGLISH.by(&info.authors)) };
    let _ = writeln!(out, "Folder: {}", project.folder().display());
    let texts = || {
        let files = project.documents().iter().enumerate();
        files.flat_map(|(file, document)| (0..document.lines.len()).map(move |line| Place { file, line }))
    };
    let coverage = |section| project.coverage_of(texts().filter(|&text| project.section_of(text) == section));
    let _ = writeln!(out, "Translated: {}", shares(&SECTIONS.map(|section| (section, coverage(section)))));
    let count = Count::of(project.documents().iter().flat_map(|document| &document.lines));
    let _ = writeln!(out, "Texts: {count}.");
    for (state, count) in [("to_review", count.to_review), ("problem", count.wrong)] {
        if count > 0 {
            let _ = writeln!(out, "`list_files` with the state {state} says where these {count} are.");
        }
    }
    videos::write_status(out, project);
    for document in project.documents() {
        if let Err(Refusal(reason)) = readable(document) {
            let _ = writeln!(out, "! {reason}");
        }
    }
    // The names come first: they are in every scene.
    let names = project.file("names").map(|file| &project.documents()[file]);
    let documents = names.into_iter().chain(project.documents());
    let next = documents.filter(|document| document.error.is_none()).find_map(|document| {
        let line = document.lines.iter().position(|line| line.translation.is_empty())?;
        Some((&document.name, line + 1))
    });
    let _ = match next {
        Some((file, line)) => writeln!(out, "Next to translate: {file}, from {line}."),
        None => writeln!(out, "Every text has a translation."),
    };
}

fn sum(parts: impl Iterator<Item = Coverage>) -> Coverage {
    parts.fold(Coverage::default(), |sum, part| Coverage {
        translated: sum.translated + part.translated,
        total: sum.total + part.total,
    })
}

/// The share of the game that is translated, then the share of each of its sections.
fn shares(sections: &[(Section, Coverage)]) -> String {
    let whole = ENGLISH.percent(sum(sections.iter().map(|(_, part)| *part)).share());
    let part = |(section, part): &(Section, Coverage)| {
        format!("{} {}", ENGLISH.section(*section).to_lowercase(), ENGLISH.percent(part.share()))
    };
    format!("{whole} of the game ({}).", sections.iter().map(part).collect::<Vec<_>>().join(", "))
}

pub fn open_translation(server: &mut Server, arguments: &Arguments) -> Answer {
    server.load(&full_path(arguments.needed("path")))?;
    status(server, arguments)
}

pub fn create_translation(server: &mut Server, arguments: &Arguments) -> Answer {
    let form = Form::blank();
    let info = edited(form, arguments)?;
    let folder = arguments.text("folder").map_or_else(|| server.config.new_draft(&info), full_path);
    let game = server.game()?;
    {
        let _turn = server.config.turns().game(&server.progress)?;
        engine::create(&game, &folder, &info)?;
    }
    server.config.forget_files(&folder);
    server.load(&folder)?;
    status(server, arguments)
}

pub fn edit_details(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let opened = open.project.info().clone();
    let info = edited(Form::of(&opened), arguments)?;
    let _turn = open.turns.texts();
    open.project.set_info(&opened, &info)?;
    said(format!("patch.toml now has:\n\n{}", open.project.info().to_toml()))
}

/// Some details, once an agent changed them.
fn edited(mut form: Form, arguments: &Arguments) -> Result<Info, Refusal> {
    let fields = [
        ("name", &mut form.name),
        ("language", &mut form.language),
        ("version", &mut form.version),
        ("authors", &mut form.authors),
        ("description", &mut form.description),
        ("website", &mut form.website),
    ];
    for (name, field) in fields {
        if let Some(text) = arguments.text(name) {
            text.clone_into(field);
        }
    }
    form.info().ok_or_else(|| "A translation needs a name, a version, and a language code such as fr or pt-BR.".into())
}

pub fn write_notes(server: &mut Server, arguments: &Arguments) -> Answer {
    let open = server.open()?;
    let _turn = open.turns.texts();
    let mut notes = if arguments.flag("add") { open.project.notes()?.trim_end().to_owned() } else { String::new() };
    if !notes.is_empty() {
        notes += "\n\n";
    }
    notes += arguments.needed("notes").trim();
    notes.push('\n');
    open.project.set_notes(&notes)?;
    said(format!("The notes now have {} characters.", notes.chars().count()))
}

pub fn check(server: &mut Server, _: &Arguments) -> Answer {
    let game = server.game()?;
    let location = Location::new(server.open()?.project.folder().to_owned());
    let report = {
        let _turn = server.config.turns().game(&server.progress)?;
        engine::check_whole(&game, &location, &server.progress)?
    };
    said(summary(&server.open()?.project, &report))
}

/// What a translation covers, and what is wrong with it.
fn summary(project: &Project, report: &Report) -> String {
    let mut out = format!("Translated: {}\n", shares(&report.sections));
    if report.pictures > 0 {
        let _ = writeln!(out, "Pictures replaced: {}.", report.pictures);
    }
    if report.lines > 0 {
        let _ = writeln!(out, "Lines that the videos show: {}.", report.lines);
    }
    let problems = problems(project, report);
    if problems.is_empty() {
        out += "Nothing is wrong.\n";
    }
    let (ignored, installed): (Vec<_>, Vec<_>) = problems.iter().partition(|(_, kind)| kind.is_ignored());
    for (title, group) in [(ENGLISH.ignored(), ignored), (ENGLISH.to_check(), installed)] {
        if group.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n{title} ({}):", group.len());
        for (place, kind) in group.iter().take(MOST_PROBLEMS) {
            let _ = writeln!(out, "- {place}: {}", ENGLISH.problem(kind));
        }
        if group.len() > MOST_PROBLEMS {
            let _ = writeln!(out, "- and {} more.", group.len() - MOST_PROBLEMS);
        }
    }
    out
}

/// The problems of the texts, with the numbers that the other tools use, then those of the files.
fn problems<'a>(project: &'a Project, report: &'a Report) -> Vec<(String, &'a ProblemKind)> {
    let documents = project.documents();
    let texts = documents.iter().flat_map(|document| {
        let lines = document.lines.iter().enumerate();
        lines.filter_map(|(line, text)| Some((format!("{} {}", document.name, line + 1), text.problem.as_deref()?)))
    });
    let is_about_a_file = |problem: &&Problem| {
        matches!(problem.kind, ProblemKind::NotUtf8 | ProblemKind::Syntax(_) | ProblemKind::UnknownText)
            || documents.iter().all(|document| document.path != problem.file)
    };
    let files = report.problems.iter().filter(is_about_a_file);
    texts.chain(files.map(|problem| (crate::language::place(problem), &problem.kind))).collect()
}

pub fn export_translation(server: &mut Server, arguments: &Arguments) -> Answer {
    let project = &server.open()?.project;
    let path = full_path(arguments.needed("path"));
    let file = if path.is_dir() { path.join(project.file_name()) } else { path };
    if !task::is_a_translation(&file) {
        return Err("The name of the file must end with .sgpatch.".into());
    }
    if file.exists() && !project.is_in(&file) {
        return Err(format!("{} exists, and is not this translation. Choose another name.", file.display()).into());
    }
    project.pack(&file)?;
    let draft = project.folder().to_owned();
    let content = server.content_of(&Location::of_a_file(file.clone()))?;
    server.config.add_file(&draft, &content);
    said(format!("The players can install {}.", file.display()))
}

pub fn install(server: &mut Server, arguments: &Arguments) -> Answer {
    let game = server.game()?;
    let project = &server.open()?.project;
    let (location, info) = (Location::new(project.folder().to_owned()), project.info().clone());
    let is_empty = (0..project.documents().len()).all(|file| project.coverage(file).translated == 0);
    if is_empty && !project.has_pictures() && !videos::has_lines(project) {
        let count = Count::of(project.documents().iter().flat_map(|document| &document.lines));
        return Err(ENGLISH.nothing_to_install(count.translated, count.to_review).into());
    }
    let way = arguments.text("videos").and_then(Way::named).unwrap_or(server.config.way);
    let report = {
        let _turn = server.config.turns().game(&server.progress)?;
        engine::install(&game, &location, &info, LAUNCHER, way, &server.progress)?
    };
    let summary = summary(&server.open()?.project, &report);
    said(format!("{} is installed. The user can start the game.\n{summary}", info.name))
}

pub fn restore_game(server: &mut Server, _: &Arguments) -> Answer {
    let game = server.game()?;
    let _turn = server.config.turns().game(&server.progress)?;
    engine::restore(&game)?;
    said("The game is in its original version.")
}

pub fn set_game(server: &mut Server, arguments: &Arguments) -> Answer {
    let game = engine::Game::open(&full_path(arguments.needed("folder")))?;
    server.config.change(|config| config.game = Some(game.root().to_owned()));
    // The texts of the translation come from the game.
    server.open = None;
    status(server, arguments)
}
