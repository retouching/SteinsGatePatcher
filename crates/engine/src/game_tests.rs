//! Checks against the installed game, which cannot be shipped with the tests.
//! Run them with `cargo test -p sgp-engine -- --ignored`. `STEINSGATE_DIR` overrides the folder.
//! They never write to the game folder.

use std::path::PathBuf;

use crate::catalog::{self, Catalog, Target};
use crate::charset::{self, Style};
use crate::drawing::{CELL, Cell, Composer, Drawn, Sheet};
use crate::markup;
use crate::mpk::Archive;

fn archive(name: &str) -> Archive {
    let game = std::env::var_os("STEINSGATE_DIR").map(PathBuf::from).unwrap_or_else(|| {
        std::env::home_dir().expect("home folder").join(".local/share/Steam/steamapps/common/STEINS;GATE")
    });
    Archive::open(&game.join("USRDIR").join(name)).unwrap()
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
    pixels.chunks_exact_mut(4).for_each(|pixel| {
        pixel[3] = 255;
        pixel[2] = pixel[2].max(24);
    });
    let path = std::env::temp_dir().join("sgp-letters.png");
    std::fs::write(&path, crate::image::encode_png(width, pixels.len() / width / 4, &pixels)).unwrap();
    println!("{}", path.display());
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
