//! Checks against the installed game, which cannot be shipped with the tests.
//! Run them with `cargo test -p sgp-engine -- --ignored`. `STEINSGATE_DIR` overrides the folder.
//! They never write to the game folder.

use std::path::PathBuf;

use crate::catalog::{self, Catalog, Target};
use crate::charset;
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
