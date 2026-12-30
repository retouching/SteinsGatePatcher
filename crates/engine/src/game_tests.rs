//! Checks against the installed game, which cannot be shipped with the tests.
//! Run them with `cargo test -p sgp-engine -- --ignored`. `STEINSGATE_DIR` overrides the folder: the game can be in any
//! of its languages.
//! They never write to the game folder, and read the official files even when a translation is installed.

use std::io::Cursor;
use std::path::PathBuf;

use crate::bridge::Bridge;
use crate::captions;
use crate::catalog::{Catalog, StringId, Target, TextFile, glossary};
use crate::charset::Style;
use crate::drawing::{CELL, Cell, Composer, Drawn, Fonts, Sheet};
use crate::edition::Edition;
use crate::format;
use crate::glyphs::Glyphs;
use crate::image::Image;
use crate::install::{official, open_official};
use crate::letters::{BOX_PICTURE, Letters};
use crate::markup::{self, Piece};
use crate::mpk::Archive;
use crate::project::Project;
use crate::sc3::Tokens;
use crate::scene::{self, Layer};
use crate::screen::{Preview, Screen, Shown};
use crate::testing::{Folder, strings, translation};
use crate::translation::Files;
use crate::{Game, Info, Progress, State};

pub(crate) fn the_game() -> Game {
    match std::env::var_os("STEINSGATE_DIR") {
        Some(folder) => Game::open(folder.as_ref()).unwrap(),
        None => Game::find().expect("the game is not installed"),
    }
}

fn official_file(name: &str) -> PathBuf {
    official(&the_game(), name).unwrap()
}

fn archive(name: &str) -> Archive {
    open_official(&the_game(), name).unwrap()
}

/// All the letters of a font.
fn sheet(system: &mut Archive) -> Sheet {
    Sheet::whole("FONT.PNG", Cursor::new(system.read_named("FONT.PNG").unwrap())).unwrap()
}

fn catalog_of_the_game() -> crate::Result<Catalog> {
    Catalog::read(&the_game())
}

/// The pictures with words of the installed version of the game.
fn pictures_of_the_table() -> impl Iterator<Item = &'static captions::Picture> {
    let edition = catalog_of_the_game().unwrap().edition;
    let is_its_own = move |&(number, picture): &(usize, &captions::Picture)| {
        captions::numbered(&picture.name, edition).is_some_and(|(found, _)| found == number)
    };
    captions::TABLE.pictures.iter().enumerate().filter(is_its_own).map(|(_, picture)| picture)
}

#[test]
#[ignore = "needs the game"]
fn scripts_and_archives_survive_a_round_trip() {
    let mut archive = archive("script");
    for index in 0..archive.entries().len() {
        let data = archive.read(index).unwrap();
        let script = crate::sc3::Script::parse(&archive.entries()[index].name.clone(), data.clone()).unwrap();
        assert!(script.with_strings(&Default::default()) == data, "{}", script.name);
    }
}

#[test]
#[ignore = "needs the game"]
fn texts_survive_a_round_trip() {
    let catalog = catalog_of_the_game().unwrap();
    let (mut total, mut different) = (0, Vec::new());
    for (number, script) in catalog.scripts.iter().enumerate() {
        for index in 0..script.len() {
            let message = catalog.message(StringId::new(number, index)).unwrap();
            assert!(message.write(None, None, |_| 0) == script.string(index), "{} {index}", script.name);
            if catalog.is_never_shown(StringId::new(number, index), &message) {
                continue;
            }
            total += 1;
            let text = message.text();
            let pieces = markup::parse(&text, message.alphabet).unwrap();
            let glyph_of = |c| message.alphabet.glyph(c).unwrap_or_else(|| panic!("{} {index}: {c}", script.name));
            if message.write(None, Some(&pieces), glyph_of) != script.string(index) {
                different.push(format!("{} {index}: {text}", script.name));
            }
        }
    }
    println!("{} of {total} strings are written differently", different.len());
    different.iter().for_each(|text| println!("  {text}"));
    // The other versions mix the two kinds of letters in their mails.
    assert!(different.len() * if catalog.edition.is_english() { 100 } else { 50 } < total);
}

#[test]
#[ignore = "needs the game"]
fn catalog_covers_the_game() {
    let catalog = catalog_of_the_game().unwrap();
    let file = |stem: &str| catalog.files.iter().find(|file| file.stem() == stem).unwrap();
    for file in &catalog.files {
        if file.len() > 250 || !file.path.starts_with("story") {
            println!("{}: {} units", file.path, file.len());
        }
    }
    println!("{} files, {} units", catalog.files.len(), catalog.files.iter().map(TextFile::len).sum::<usize>());
    for stem in ["names", "tips", "mails", "boards", "interface", "SG00_01"] {
        println!("== {stem}");
        for unit in file(stem).units().take(12) {
            println!("{:?} {:?} {:?}", unit.context, unit.notes, unit.source);
        }
    }
    if catalog.edition.is_english() {
        assert_eq!(file("names").len(), 68);
    }
    let words = file("tips").units().filter(|unit| matches!(unit.target, Target::Title { .. })).count();
    assert_eq!(words, if catalog.edition.is_english() { 189 } else { 224 });
    // Every character has a name, except a few drawings.
    let units = catalog.files.iter().flat_map(TextFile::units);
    let nameless: Vec<_> = units.map(|unit| unit.source).filter(|source| source.contains("{glyph")).collect();
    println!("== {} texts with a drawing\n{nameless:#?}", nameless.len());
    assert!(nameless.len() < 20);
}

/// The installed version with all the texts of each other one. This says which of them have no place.
#[test]
#[ignore = "needs the game"]
fn takes_the_translations_of_the_other_versions() {
    let edition = catalog_of_the_game().unwrap().edition;
    for from in Edition::ALL.into_iter().filter(|&from| from != edition) {
        let bridge = Bridge::between(from, &catalog_of_the_game().unwrap()).unwrap().expect("another version");
        let folder = Folder::temporary();
        let location = translation(&folder, "all", "");
        let cross = || bridge.cross(catalog_of_the_game().unwrap(), &Files::open(&location).unwrap()).unwrap();
        // Without any translated text, the scenes stay as they are.
        let same = cross().scripts.iter().zip(&catalog_of_the_game().unwrap().scripts).all(|(new, official)| {
            !official.name.starts_with("SG") || new.parts().unwrap() == official.parts().unwrap()
        });
        assert!(same, "{from:?}");

        for file in &cross().files {
            let contexts = file.units().filter_map(|unit| unit.context);
            let entries = contexts.map(|context| format!("msgctxt \"{context}\"\nmsgid \"-\"\nmsgstr \"x\"\n\n"));
            folder.write(&format!("all/text/{}.po", file.path), entries.collect::<String>());
        }
        let catalog = cross();
        for file in &catalog.files {
            let lost = file.units().filter(|unit| *unit.target == Target::Nowhere).count();
            println!("{from:?} {}: {lost} of {} texts have no place", file.stem(), file.len());
            assert!(lost == 0 || ["names", "tips", "interface", "mails"].contains(&file.stem()));
            // Only the words that the installed version does not have.
            let words = if from == Edition::English { 17 } else { 52 };
            let most = if from == Edition::English || edition == Edition::English { 4 * words } else { 0 };
            assert!(file.stem() != "tips" || lost <= most, "{lost}");
        }
        for (script, official) in catalog.scripts.iter().zip(&catalog_of_the_game().unwrap().scripts) {
            if script.name.starts_with("SG") {
                let shown = scene::read(script);
                let hidden = (official.len()..script.len()).find(|text| !shown.contains_key(text));
                assert_eq!(hidden, None, "{}", script.name);
            }
        }
        let tips = catalog.script("_TIPS").unwrap();
        assert_eq!(glossary(&catalog.scripts[tips]).unwrap().len(), catalog.words.len());
    }
}

#[test]
#[ignore = "needs the game"]
fn every_text_of_a_scene_has_its_picture() {
    let catalog = catalog_of_the_game().unwrap();
    let pictures = [archive("bg"), archive("chara")].map(|archive| archive.entries().len());
    let (mut total, mut empty, mut characters) = (0, 0, 0);
    for script in catalog.scripts.iter().filter(|script| script.name.starts_with("SG")) {
        let shots = scene::read(script);
        assert!(shots.keys().copied().eq(0..script.len()), "{}", script.name);
        total += shots.len();
        for (text, shot) in &shots {
            empty += usize::from(shot.layers.is_empty());
            for layer in &shot.layers {
                let (entry, count) = match layer {
                    Layer::Background { entry, .. } => (*entry, pictures[0]),
                    Layer::Character(character) => {
                        characters += 1;
                        assert!(character.entry % 2 == 0 && (1..=9).contains(&character.expression));
                        (character.entry, pictures[1])
                    }
                };
                assert!(entry < count || entry >= 0xFF00_0000, "{} {text}: {layer:?}", script.name);
            }
        }
    }
    println!("{total} texts, {empty} on an empty screen, {characters} characters");
    assert!(empty * 20 < total);
}

#[test]
#[ignore = "needs the game"]
fn the_table_is_about_the_pictures_of_the_game() {
    for picture in pictures_of_the_table() {
        let mut archive = archive(picture.archive());
        // The picture of the other tests is there too.
        let Some(entry) = picture.find_in(&archive) else { continue };
        assert!(picture.is(&mut archive, entry).unwrap(), "{} is another picture", picture.name);
        assert_eq!(crate::pictures::size(&mut archive, entry).unwrap(), picture.size, "{}", picture.name);
    }
}

/// Writes the pictures of some scenes in `$SGP_PICTURES`. `$SGP_ONLY` names them: `SG01_13:10,SG05_03:120`.
#[test]
#[ignore = "pictures to look at"]
fn pictures_of_the_scenes() {
    let catalog = catalog_of_the_game().unwrap();
    let mut screen = Screen::new(&the_game());
    let letters = Letters::new(sheet(&mut archive("system")), None, Glyphs::default());
    let dialogue_box = Shown { name: BOX_PICTURE.into(), ..Shown::default() };
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let wanted = std::env::var("SGP_ONLY").unwrap_or_else(|_| "SG01_13:10".into());
    for place in wanted.split(',') {
        let (name, text) = place.split_once(':').unwrap();
        let script = catalog.scripts.iter().position(|script| script.name.starts_with(name)).unwrap();
        let index = text.parse().unwrap();
        let shot = &scene::read(&catalog.scripts[script])[&index];
        let message = catalog.message(StringId::new(script, index)).unwrap();
        let speaker = message.speaker.map(|name| markup::glyphs(name).map(Piece::Glyph).collect::<Vec<_>>());
        let pieces = markup::parse(&message.text(), message.alphabet).unwrap();
        let overlay = letters.scene(&message, speaker.as_deref(), &pieces, &dialogue_box);
        let start = std::time::Instant::now();
        let picture = screen.draw(&Preview::of_scene(shot.clone(), overlay), (1920, 1080)).unwrap();
        println!("{place}: {:?}, {:?}\n  {:?}", start.elapsed(), shot.layers, message.text());
        std::fs::write(folder.join(format!("{name}-{text}.png")), picture.to_png()).unwrap();
    }
}

/// A translation without any text, or a copy of the one in `$SGP_TRANSLATION`, opened with the game.
fn project(folder: &Folder) -> Project {
    let edition = catalog_of_the_game().unwrap().edition;
    let info = Info { name: "Test".into(), language: "fr".into(), version: "1".into(), edition, ..Default::default() };
    folder.write("patch.toml", info.to_toml());
    let source = std::env::var_os("SGP_TRANSLATION").map(PathBuf::from);
    let folder = source.unwrap_or_else(|| folder.path.clone());
    Project::open(&the_game(), &folder, &Progress::default()).unwrap()
}

#[test]
#[ignore = "needs the game"]
fn every_text_of_the_menus_is_on_a_screen() {
    let folder = Folder::temporary();
    let project = project(&folder);
    let others = project.menus().iter().filter(|menu| menu.screens() == 0).flat_map(|menu| &menu.texts);
    let others: Vec<_> =
        others.map(|&place| (project.documents()[place.file].name.as_str(), project.original(place).text)).collect();
    assert!(others.is_empty(), "{others:#?}");
}

/// Writes the pictures of the menus in `$SGP_PICTURES`, with a frame around their texts. `$SGP_ONLY` names some
/// menus.
#[test]
#[ignore = "pictures to look at"]
fn pictures_of_the_menus() {
    /// The mails and the words of the glossary all look the same.
    const ENOUGH: usize = 24;
    let temporary = Folder::temporary();
    let mut project = project(&temporary);
    let mut screen = Screen::new(&the_game());
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let wanted = std::env::var("SGP_ONLY").unwrap_or_default();
    let is_translated = std::env::var_os("SGP_TRANSLATION").is_some();
    for number in 0..project.menus().len() {
        let menu = &project.menus()[number];
        let name = format!("{:?}", menu.kind).to_lowercase().replace(['(', ')'], "");
        if !wanted.is_empty() && !wanted.split(',').any(|wanted| name.starts_with(wanted)) {
            continue;
        }
        let screens = menu.screens();
        println!("{name}: {screens} screens, {} texts", menu.texts.len());
        for shown in (0..screens).step_by(screens.div_ceil(ENOUGH).max(1)) {
            let mut preview = project.preview_of_menu(number, shown, is_translated).unwrap();
            for spot in preview.spots().to_vec() {
                preview = preview.pointing_at(spot.place);
            }
            let picture = screen.draw(&preview, (4000, 4000)).unwrap();
            std::fs::write(folder.join(format!("{name}-{shown}.png")), picture.to_png()).unwrap();
        }
    }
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
    let sheet = sheet(&mut archive("system"));
    let width = 1500;
    let mut pixels = vec![0; width * LINES.len() * 2 * 60 * 4];
    for (row, (line, style)) in
        LINES.iter().flat_map(|line| [(line, Style::Proportional), (line, Style::Fixed)]).enumerate()
    {
        let alphabet = Edition::English.alphabet(style);
        let composer = Composer { sheet: &sheet, alphabet };
        let mut x = 8.0;
        for c in line.chars() {
            let (cell, advance) = match alphabet.glyph(c) {
                Some(glyph) => (sheet.cell(glyph), Edition::English.width(glyph) as f32 * 1.5),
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
    for name in ["script", "system", "manual", "bg"] {
        std::fs::copy(official_file(name), root.join(format!("USRDIR/{name}.mpk"))).unwrap();
    }
    let game = Game::open(&root).unwrap();
    // This one is too large for the memory. The installed game can have a translation at its end.
    let backgrounds =
        || crate::captions::fingerprint(std::fs::File::open(root.join("USRDIR/bg.mpk")).unwrap()).unwrap();
    crate::restore(&game).unwrap();
    let official_backgrounds = backgrounds();
    let official = |name: &str| std::fs::read(official_file(name)).unwrap();
    let current = |name: &str| std::fs::read(root.join(format!("USRDIR/{name}.mpk"))).unwrap();
    let timer = |name: &str, start: std::time::Instant| println!("{name}: {:?}", start.elapsed());

    let info = Info { name: "Accents".into(), language: "fr".into(), version: "1".into(), ..Info::default() };
    let translation = folder.path.join("fr");
    let start = std::time::Instant::now();
    crate::create(&game, &translation, &info).unwrap();
    timer("create", start);

    let mut files = vec![translation.join("text")];
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let mut entries = crate::po::parse(&text).unwrap();
        entries.iter_mut().for_each(|entry| entry.translation = accented(&entry.source).into());
        std::fs::write(&path, crate::po::write("fr", entries)).unwrap();
    }
    let picture = "system/TITLE_CHIP.png";
    let mut title = format::decode(&archive("system").read_named("TITLE_CHIP.DDS").unwrap()).unwrap();
    title.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    std::fs::create_dir_all(translation.join("images/system")).unwrap();
    std::fs::write(translation.join("images").join(picture), title.to_png()).unwrap();
    std::fs::create_dir(translation.join("images/bg")).unwrap();
    let background = archive("bg").read(3).unwrap();
    let shown = translation.join("images/bg").join(&archive("bg").entries()[0].name).with_extension("png");
    std::fs::write(shown, &background).unwrap();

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
    crate::install(&game, &location, found.as_ref().unwrap(), None, crate::videos::Way::Burned, &Progress::default())
        .unwrap();
    timer("install", start);
    let State::Translated(installed) = crate::state(&game).unwrap() else { panic!("not installed") };
    let edition = catalog_of_the_game().unwrap().edition;
    assert_eq!(installed.translation, Info { edition, ..info });
    assert!(current("script") != official("script") && current("system") != official("system"));
    println!("script.mpk: {} bytes", current("script").len());
    let [mut before, mut after] = [archive("bg"), Archive::open(&root.join("USRDIR/bg.mpk")).unwrap()];
    assert_eq!(before.entries().len(), after.entries().len());
    assert!(after.read(0).unwrap() == background);
    for entry in 1..before.entries().len() {
        assert!(before.read_start(entry, 64).unwrap() == after.read_start(entry, 64).unwrap(), "{entry}");
    }
    compare_strings(&mut archive("script"), &mut Archive::open(&root.join("USRDIR/script.mpk")).unwrap());
    draw_dialogues(&root.join("USRDIR"));

    let start = std::time::Instant::now();
    crate::install(&game, &location, found.as_ref().unwrap(), None, crate::videos::Way::Burned, &Progress::default())
        .unwrap();
    timer("install again", start);
    let start = std::time::Instant::now();
    crate::restore(&game).unwrap();
    timer("restore", start);
    assert_eq!(crate::state(&game).unwrap(), State::Original);
    for name in ["script", "system", "manual"] {
        assert!(current(name) == official(name), "{name}");
    }
    assert!(backgrounds() == official_backgrounds);
    assert!(!root.join("SteinsGatePatcher").exists());
}

/// Opens a translation of every text in the studio, and changes it.
#[test]
#[ignore = "needs the game"]
fn a_full_translation_opens_in_the_studio() {
    let game = the_game();
    let folder = Folder::temporary();
    let translation = folder.path.join("fr");
    let info = Info { name: "Accents".into(), language: "fr".into(), version: "1".into(), ..Info::default() };
    crate::create(&game, &translation, &info).unwrap();
    let timer = |name: &str, start: std::time::Instant| println!("{name}: {:?}", start.elapsed());

    let start = std::time::Instant::now();
    let mut project = crate::Project::open(&game, &translation, &Progress::default()).unwrap();
    timer("open, empty", start);
    let start = std::time::Instant::now();
    for file in 0..project.documents().len() {
        for line in 0..project.documents()[file].lines.len() {
            let place = crate::Place { file, line };
            let text = accented(project.original(place).text);
            project.write(place, &text, false).unwrap();
        }
    }
    timer("write everything", start);
    let start = std::time::Instant::now();
    project.save().unwrap();
    timer("save everything", start);
    let start = std::time::Instant::now();
    let mut project = crate::Project::open(&game, &translation, &Progress::default()).unwrap();
    timer("open, full", start);
    let start = std::time::Instant::now();
    let word = project.original(crate::Place { file: 1, line: 0 }).text.chars().take(3).collect::<String>();
    assert!(!project.search(&word).is_empty(), "{word}");
    timer("search", start);
    let start = std::time::Instant::now();
    assert!(!project.refresh().0);
    timer("look for changes", start);
    let scene = translation.join(&project.documents()[1].path);
    std::fs::write(&scene, std::fs::read_to_string(&scene).unwrap() + "\n").unwrap();
    let start = std::time::Instant::now();
    assert!(project.refresh().0);
    timer("read a file again", start);
    let mut screen = Screen::new(&game);
    for name in ["draw the first text", "draw the next one"] {
        let start = std::time::Instant::now();
        let line = usize::from(name.contains("next"));
        let preview = project.preview(crate::Place { file: 1, line }, true).unwrap();
        screen.draw(&preview, (1280, 720)).unwrap();
        timer(name, start);
    }
    let start = std::time::Instant::now();
    project.pack(&folder.path.join("fr.sgpatch")).unwrap();
    timer("pack", start);
    let problems =
        project.documents().iter().flat_map(|document| &document.lines).filter(|line| line.problem.is_some());
    println!("{} problems", problems.count());
    let coverage: Vec<_> = (0..project.documents().len()).map(|file| project.coverage(file).share()).collect();
    assert!(coverage.iter().all(|&share| share > 0.95), "{coverage:?}");
}

#[test]
#[ignore = "needs the game"]
fn the_example_fits_the_game() {
    let game = the_game();
    if !Catalog::read(&game).unwrap().edition.is_english() {
        return;
    }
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
                let count = |string| markup::glyphs(Tokens::read(string).unwrap()).count();
                assert_eq!(count(before), count(after), "{name} {number}");
            }
        }
    }
    println!("largest script: {largest:?}");
}

/// Writes a picture of the first dialogues, with the font and the strings of the patched game.
fn draw_dialogues(archives: &std::path::Path) {
    let sheet = sheet(&mut Archive::open(&archives.join("system.mpk")).unwrap());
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
        for glyph in markup::glyphs(Tokens::read(string).unwrap()) {
            paste(&mut line, width, (x as usize, 6), &sheet.cell(glyph));
            x += Edition::English.width(glyph) as f32 * 1.5;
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
    std::fs::write(&path, Image { width, height: pixels.len() / width / 4, pixels }.to_png()).unwrap();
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

/// Writes the pictures that have words in `$SGP_PICTURES`: the official ones, then with every word
/// written again as it was, then with French words. `$SGP_ONLY` names them: `system/CONFIG,manual/PAGE1`.
#[test]
#[ignore = "pictures to look at"]
fn pictures_with_words() {
    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let only = std::env::var("SGP_ONLY").unwrap_or_default();
    let french: std::collections::HashMap<&str, &str> = FRENCH.into_iter().collect();
    for picture in pictures_of_the_table().filter(|picture| only.is_empty() || only.contains(&picture.name)) {
        let mut archive = archive(picture.archive());
        let Some(entry) = picture.find_in(&archive) else { continue };
        assert!(picture.is(&mut archive, entry).unwrap(), "{} is not the picture of the table", picture.name);
        let data = archive.read(entry).unwrap();
        let mut source = format::Source::new(Cursor::new(&data)).unwrap();
        let name = picture.name.replace('/', "-");
        let same = picture.words.iter().map(|words| words.text.clone());
        let translated = picture
            .words
            .iter()
            .map(|words| french.get(words.text.as_str()).map_or_else(|| words.text.clone(), |text| (*text).to_owned()));
        for (kind, texts) in [("same", same.collect::<Vec<_>>()), ("french", translated.collect())] {
            let start = std::time::Instant::now();
            let texts = texts.into_iter().enumerate().collect();
            let edits = picture.edits(source.area(), &texts);
            let parts = picture.make(&mut source, &edits, &Fonts::default()).unwrap();
            println!("{} {kind}: {:?}", picture.name, start.elapsed());
            let png = format::encode_with(&mut source, &parts).unwrap();
            std::fs::write(folder.join(format!("{name}-{kind}.png")), png).unwrap();
        }
    }
}

const FRENCH: [(&str, &str); 60] = [
    ("SKIP RELEASE AT PHONE TRIGGER", "ARRÊTER LE SKIP AU TÉLÉPHONE"),
    ("TIPS INFORMATION", "PRÉVENIR DES NOUVELLES ENTRÉES"),
    ("AUTO QUICK SAVE", "SAUVEGARDE RAPIDE AUTO"),
    ("FULLSCREEN", "PLEIN ÉCRAN"),
    ("RESOLUTION", "RÉSOLUTION"),
    ("MESSAGE SPEED", "VITESSE DU TEXTE"),
    ("AUTO MODE SPEED", "VITESSE DU MODE AUTO"),
    ("SKIP MODE", "MODE SKIP"),
    ("VOICE VOLUME", "VOLUME DES VOIX"),
    ("MUSIC VOLUME", "MUSIQUE"),
    ("slow", "lent"),
    ("fast", "rapide"),
    ("ON", "OUI"),
    ("OFF", "NON"),
    ("READ ONLY", "TEXTE DÉJÀ LU"),
    ("ALL", "TOUT"),
    ("WINDOW", "FENÊTRE"),
    ("FULL SCREEN", "PLEIN ÉCRAN"),
    ("SELECT", "CHOISIR"),
    ("ENTER", "VALIDER"),
    ("DEFAULT", "PAR DÉFAUT"),
    ("CHARACTER VOICE ON/OFF", "VOIX DU PERSONNAGE OUI/NON"),
    ("BACK", "RETOUR"),
    ("CONFIG", "OPTIONS"),
    ("START", "JOUER"),
    ("LOAD", "CHARGER"),
    ("EXTRA", "BONUS"),
    ("HELP", "AIDE"),
    ("QUICK LOAD", "CHARGEMENT RAPIDE"),
    ("QUICKLOAD", "CHARGEMENT RAPIDE"),
    ("CLEAR LIST", "CHAPITRES FINIS"),
    ("CG LIBRARY", "GALERIE D'IMAGES"),
    ("SOUND LIBRARY", "MUSIQUES"),
    ("MOVIE LIBRARY", "VIDÉOS"),
    ("SYSTEM SAVE", "SAUVEGARDE SYSTÈME"),
    ("Press Enter", "Appuyez sur Entrée"),
    ("SAVE", "SAUVEGARDER"),
    ("NO DATA", "VIDE"),
    ("BACK LOG", "HISTORIQUE"),
    ("BACKLOG", "HISTORIQUE"),
    ("QUICK SAVE", "SAUVEGARDE RAPIDE"),
    ("TIPS LIST", "GLOSSAIRE"),
    ("TITLE MENU", "ÉCRAN TITRE"),
    ("CLOSE MENU", "FERMER"),
    ("EXIT GAME", "QUITTER LE JEU"),
    ("QUICK SAVED", "SAUVEGARDÉ"),
    ("NEW TIP", "NOUVELLE ENTRÉE"),
    ("Got a new tip.", "Le glossaire a une nouvelle entrée."),
    ("NO IMAGE", "PAS D'IMAGE"),
    ("-Open The Steins Gate-", "-Ouvrir la porte de Steins-"),
    ("-Paradox Meltdown-", "-Effondrement du paradoxe-"),
    ("-Stardust Sky-", "-Ciel de poussière d'étoiles-"),
    ("KEYBOARD & MOUSE", "CLAVIER ET SOURIS"),
    ("CONTROLLER", "MANETTE"),
    ("EXIT", "QUITTER"),
    ("AUTO MODE", "MODE AUTO"),
    ("TOGGLE FULL SCREEN", "PLEIN ÉCRAN"),
    ("SCREEN SHOT", "CAPTURE D'ÉCRAN"),
    ("SYSTEM MENU", "MENU SYSTÈME"),
    ("Voice Only", "Voix seule"),
];

#[test]
#[ignore = "needs the game"]
fn the_list_of_the_videos_is_the_one_of_the_program() {
    let program = std::fs::read(the_game().root().join("Game.exe")).unwrap();
    // Each name is alone between two zeros.
    let mut names: Vec<_> = program
        .split(|&byte| byte == 0)
        .filter_map(|text| std::str::from_utf8(text).ok()?.strip_suffix(".bk2"))
        .filter(|name| name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
        .map(str::to_ascii_lowercase)
        .collect();
    names.dedup();
    assert_eq!(names, crate::movies::NAMES);
}
