//! Checks against the installed game, which cannot be shipped with the tests.
//! Run them with `cargo test -p sgp-engine -- --ignored`. `STEINSGATE_DIR` overrides the folder.
//! They never write to the game folder.

use std::path::PathBuf;

use crate::catalog::{self, Catalog, Target};
use crate::charset::{self, Style};
use crate::drawing::{CELL, Cell, Composer, Drawn, Sheet};
use crate::markup;
use crate::mpk::Archive;
use crate::testing::{Folder, strings};
use crate::{Game, Info, Progress, State};

fn game_folder() -> PathBuf {
    let folder = std::env::var_os("STEINSGATE_DIR").map(PathBuf::from);
    folder.unwrap_or_else(|| Game::find().expect("the game is not installed").root().to_owned())
}

fn archive(name: &str) -> Archive {
    Archive::open(&game_folder().join("USRDIR").join(name)).unwrap()
}

#[test]
#[ignore = "needs the game"]
fn scripts_and_archives_survive_a_round_trip() {
    let mut archive = archive("script.mpk");
    for index in 0..archive.entries().len() {
        let data = archive.read(index).unwrap();
        let script = crate::sc3::Script::parse(&archive.entries()[index].name.clone(), data.clone()).unwrap();
        assert!(script.with_strings(&Default::default()) == data, "{}", script.name);
    }
}

#[test]
#[ignore = "needs the game"]
fn texts_survive_a_round_trip() {
    let catalog = Catalog::read(&mut archive("script.mpk")).unwrap();
    let (mut total, mut different) = (0, Vec::new());
    for script in &catalog.scripts {
        for index in 0..script.len() {
            let message = catalog::message(script, index).unwrap();
            assert!(message.write(None, None, |_| 0) == script.string(index), "{} {index}", script.name);
            if message.glyphs().any(charset::is_japanese) {
                continue;
            }
            total += 1;
            let text = message.text();
            let pieces = markup::parse(&text, message.style).unwrap();
            let glyph_of =
                |c| charset::glyph(c, message.style).unwrap_or_else(|| panic!("{} {index}: {c}", script.name));
            if message.write(None, Some(&pieces), glyph_of) != script.string(index) {
                different.push(format!("{} {index}: {text}", script.name));
            }
        }
    }
    println!("{} of {total} strings are written differently", different.len());
    different.iter().for_each(|text| println!("  {text}"));
    assert!(different.len() * 100 < total);
}

#[test]
#[ignore = "needs the game"]
fn catalog_covers_the_game() {
    let catalog = Catalog::read(&mut archive("script.mpk")).unwrap();
    let units = |stem: &str| catalog.files.iter().find(|file| file.stem() == stem).unwrap().units.as_slice();
    for file in &catalog.files {
        if file.units.len() > 250 || !file.path.starts_with("story") {
            println!("{}: {} units", file.path, file.units.len());
        }
    }
    println!(
        "{} files, {} units",
        catalog.files.len(),
        catalog.files.iter().map(|file| file.units.len()).sum::<usize>()
    );
    for stem in ["names", "tips", "mails", "boards", "interface", "SG00_01"] {
        println!("== {stem}");
        for unit in units(stem).iter().take(12) {
            println!("{:?} {:?} {:?}", unit.context, unit.notes, unit.source);
        }
    }
    assert_eq!(units("names").len(), 68);
    assert_eq!(units("tips").iter().filter(|unit| matches!(unit.target, Target::Title { .. })).count(), 189);
}

/// Writes a picture of the drawn letters next to those of the game, to judge them by eye.
#[test]
#[ignore = "needs the game"]
fn preview_of_the_drawn_letters() {
    const LINES: [&str; 12] = [
        "Où êtes-vous allé ? L’été dernier, à Noël…",
        "« Ça m’étonne, naïf Œdipe » ‹œuvre› à côté",
        "ÉÈÊËÀÂÄÇÎÏÔÖÙÛÜŸŒ éèêëàâäçîïôöùûüÿœ",
        "¿Dónde está el niño? ¡Aquí! ÁÍÓÚÑ áíóúñü",
        "Größe „Straße“ äöüß ÄÖÜ Þór, það, æØøå Å",
        "Zażółć gęślą jaźń ĄĆĘŁŃÓŚŹŻ",
        "Příliš žluťoučký kůň ďábelské ČŘŠŽĎŤŇŮ ľĺŕ",
        "Türkçe ığdır İĞŞ ğış Română ăâîșț",
        "Đường Việt Nam ế ề ể ễ ộ ở ữ ự ẳ ẵ ỷ Ố",
        "Ħamrun ġħ āēīōū ģķļņ €50 đŧ",
        "Ação não põe ÃÕ ãõ avó avô",
        "Őszi tűző ŐŰ őű",
    ];
    let sheet = Sheet::decode("FONT.PNG", &archive("system.mpk").read_named("FONT.PNG").unwrap()).unwrap();
    let width = 1500;
    let mut pixels = vec![0; width * LINES.len() * 2 * 60 * 4];
    for (row, (line, style)) in
        LINES.iter().flat_map(|line| [(line, Style::Proportional), (line, Style::Fixed)]).enumerate()
    {
        let composer = Composer { sheet: &sheet, style };
        let mut x = 8.0;
        for c in line.chars() {
            let (cell, advance) = match charset::glyph(c, style) {
                Some(glyph) => (sheet.cell(glyph), charset::width(glyph) as f32 * 1.5),
                None => {
                    let drawn: Drawn = composer.draw(c).unwrap_or_else(|| panic!("{c} is not drawn"));
                    (drawn.natural(), drawn.width() * 1.5)
                }
            };
            paste(&mut pixels, width, (x as usize, row * 60 + 6), &cell);
            x += advance;
        }
    }
    save_preview("sgp-letters.png", width, pixels);
}

fn paste(pixels: &mut [u8], width: usize, (left, top): (usize, usize), cell: &Cell) {
    for (index, &alpha) in cell.alpha().iter().enumerate() {
        let (x, y) = (left + index % CELL, top + index / CELL);
        if x < width {
            let at = (y * width + x) * 4;
            pixels[at..at + 3].iter_mut().for_each(|channel| *channel = (*channel).max(alpha));
        }
    }
}

/// Goes through a whole installation on a copy of the game, with accents everywhere.
#[test]
#[ignore = "needs the game"]
fn a_full_translation_installs_and_restores() {
    let folder = Folder::temporary();
    let root = folder.path.join("STEINS;GATE");
    std::fs::create_dir_all(root.join("USRDIR")).unwrap();
    for name in ["script", "system", "manual"] {
        let file = format!("USRDIR/{name}.mpk");
        std::fs::copy(game_folder().join(&file), root.join(&file)).unwrap();
    }
    let game = Game::open(&root).unwrap();
    let official = |name: &str| std::fs::read(game_folder().join("USRDIR").join(name)).unwrap();
    let current = |name: &str| std::fs::read(root.join("USRDIR").join(name)).unwrap();
    let timer = |name: &str, start: std::time::Instant| println!("{name}: {:?}", start.elapsed());

    let info = Info { name: "Accents".into(), language: "fr".into(), version: "1".into(), ..Info::default() };
    let translation = folder.path.join("fr");
    let start = std::time::Instant::now();
    crate::create(&game, &translation, &info, false, &Progress::default()).unwrap();
    timer("create", start);

    let mut files = vec![translation.join("text")];
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let mut entries = crate::po::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        entries.iter_mut().for_each(|entry| entry.translation = accented(&entry.source));
        std::fs::write(&path, crate::po::write("fr", &entries)).unwrap();
    }
    let picture = "system/TITLE_CHIP.png";
    let mut title =
        crate::image::decode_png(&std::fs::read(translation.join("originals").join(picture)).unwrap()).unwrap();
    title.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    std::fs::create_dir_all(translation.join("images/system")).unwrap();
    std::fs::write(
        translation.join("images").join(picture),
        crate::image::encode_png(title.width, title.height, &title.pixels),
    )
    .unwrap();

    let (location, found) = crate::find_translations(&translation).unwrap().remove(0);
    let start = std::time::Instant::now();
    let report = crate::check(&game, &location, &Progress::default()).unwrap();
    timer("check", start);
    println!("{:?}\n{} pictures, {} problems", report.sections, report.pictures, report.problems.len());
    let mut kinds = std::collections::BTreeMap::<String, (usize, String)>::new();
    for problem in &report.problems {
        let kind = format!("{:?}", problem.kind);
        let kind = kind.split([' ', '(']).next().unwrap().to_owned();
        let example = format!("{}:{} {:?}", problem.file, problem.line, problem.kind);
        kinds.entry(kind).or_insert((0, example)).0 += 1;
    }
    kinds.iter().for_each(|(kind, (count, example))| println!("  {kind}: {count}, as in {example}"));

    let start = std::time::Instant::now();
    crate::install(&game, &location, found.as_ref().unwrap(), &Progress::default()).unwrap();
    timer("install", start);
    let State::Translated(installed) = crate::state(&game).unwrap() else { panic!("not installed") };
    assert_eq!(installed.translation, info);
    assert!(current("script.mpk") != official("script.mpk") && current("system.mpk") != official("system.mpk"));
    println!("script.mpk: {} bytes", current("script.mpk").len());
    compare_strings(&mut archive("script.mpk"), &mut Archive::open(&root.join("USRDIR/script.mpk")).unwrap());
    draw_dialogues(&root.join("USRDIR"));

    let start = std::time::Instant::now();
    crate::install(&game, &location, found.as_ref().unwrap(), &Progress::default()).unwrap();
    timer("install again", start);
    let start = std::time::Instant::now();
    crate::restore(&game).unwrap();
    timer("restore", start);
    assert_eq!(crate::state(&game).unwrap(), State::Original);
    for name in ["script.mpk", "system.mpk", "manual.mpk"] {
        assert!(current(name) == official(name), "{name}");
    }
    assert!(!root.join("SteinsGatePatcher").exists());
}

#[test]
#[ignore = "needs the game"]
fn the_example_fits_the_game() {
    let game = Game::open(&game_folder()).unwrap();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/example");
    let (location, _) = crate::find_translations(&folder).unwrap().remove(0);
    let report = crate::check(&game, &location, &Progress::default()).unwrap();
    assert_eq!(report.problems, []);
    assert_eq!(report.pictures, 1);
    assert!(report.sections.iter().all(|(_, coverage)| coverage.translated > 0));
}

/// The accents replace one letter by another, so every string keeps its length.
fn compare_strings(official: &mut Archive, translated: &mut Archive) {
    let mut largest = (0, String::new());
    for index in 0..official.entries().len() {
        let name = official.entries()[index].name.clone();
        let (before, after) = (official.read(index).unwrap(), translated.read(index).unwrap());
        let (before, after) = (strings(&before), strings(&after));
        assert_eq!(before.len(), after.len(), "{name}");
        largest = largest.max((translated.entries()[index].size, name.clone()));
        if name.starts_with("SG") {
            for (number, (before, after)) in before.iter().zip(&after).enumerate() {
                let count = |string| markup::glyphs(&crate::sc3::tokens(string).unwrap()).count();
                assert_eq!(count(before), count(after), "{name} {number}");
            }
        }
    }
    println!("largest script: {largest:?}");
}

/// Writes a picture of the first dialogues, with the font and the strings of the patched game.
fn draw_dialogues(archives: &std::path::Path) {
    let sheet = Archive::open(&archives.join("system.mpk")).unwrap().read_named("FONT.PNG").unwrap();
    let sheet = Sheet::decode("FONT.PNG", &sheet).unwrap();
    let mut scripts = Archive::open(&archives.join("script.mpk")).unwrap();
    let scene = scripts.read_named("SG00_01.SCX").unwrap();
    let mails = scripts.read_named("_MAIL.SCX").unwrap();
    let boards = scripts.read_named("_ATCH.SCX").unwrap();
    let (scene, mails, boards) = (strings(&scene), strings(&mails), strings(&boards));
    let shown = scene[20..34].iter().chain(&mails[111..123]).chain(&boards[2..16]);
    let (width, height) = (1900, 60);
    let mut pixels = Vec::new();
    for string in shown {
        let mut line = vec![0; width * height * 4];
        let mut x = 8.0;
        for glyph in markup::glyphs(&crate::sc3::tokens(string).unwrap()) {
            paste(&mut line, width, (x as usize, 6), &sheet.cell(glyph));
            x += charset::width(glyph) as f32 * 1.5;
        }
        pixels.extend(line);
    }
    save_preview("sgp-dialogues.png", width, pixels);
}

fn save_preview(name: &str, width: usize, mut pixels: Vec<u8>) {
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| {
        pixel[3] = 255;
        pixel[2] = pixel[2].max(24);
    });
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, crate::image::encode_png(width, pixels.len() / width / 4, &pixels)).unwrap();
    println!("{}", path.display());
}

/// The same text with accents on its letters, outside of the tags.
fn accented(text: &str) -> String {
    let mut in_tag = false;
    let accent = |c: char| {
        in_tag = c == '{' || in_tag && c != '}';
        match c {
            _ if in_tag => c,
            'a' => 'à',
            'e' => 'é',
            'i' => 'î',
            'o' => 'ô',
            'u' => 'ù',
            'c' => 'ç',
            'E' => 'É',
            'A' => 'À',
            'I' => 'Ï',
            'n' => 'ñ',
            '“' => '«',
            '”' => '»',
            _ => c,
        }
    };
    text.chars().map(accent).collect()
}
