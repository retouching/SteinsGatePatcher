//! Helpers shared by the tests, of the window too: temporary folders and a very small game.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::charset::{self, Style};
use crate::image::encode_png;
use crate::mpk::{ENTRY, HEADER, align};

/// A temporary folder, deleted at the end of the test.
pub struct Folder {
    pub path: PathBuf,
}

impl Folder {
    pub fn temporary() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("sgp-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    pub fn write(&self, path: &str, data: impl AsRef<[u8]>) {
        let path = self.path.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    pub fn read(&self, path: &str) -> Vec<u8> {
        fs::read(self.path.join(path)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// An archive made the way the game's are.
pub(crate) fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut data = b"MPK\0\0\0\x02\0".to_vec();
    data.extend((files.len() as u64).to_le_bytes());
    data.resize(align((HEADER + files.len() * ENTRY) as u64) as usize, 0);
    for (index, (name, content)) in files.iter().enumerate() {
        let offset = align(data.len() as u64);
        data.resize(offset as usize, 0);
        data.extend_from_slice(content);
        let size = (content.len() as u64).to_le_bytes();
        let raw = &mut data[HEADER + index * ENTRY..][..ENTRY];
        raw[4..8].copy_from_slice(&(index as u32).to_le_bytes());
        raw[0x08..0x10].copy_from_slice(&offset.to_le_bytes());
        raw[0x10..0x18].copy_from_slice(&size);
        raw[0x18..0x20].copy_from_slice(&size);
        raw[0x20..0x20 + name.len()].copy_from_slice(name.as_bytes());
    }
    data
}

/// Characters as the game stores them.
pub(crate) fn letters(text: &str, style: Style) -> Vec<u8> {
    let glyph = |c| charset::glyph(c, style).unwrap_or_else(|| panic!("no glyph for {c}"));
    text.chars().flat_map(|c| (glyph(c) | 0x8000).to_be_bytes()).collect()
}

/// A line of dialogue.
pub(crate) fn dialogue(speaker: &str, text: &str) -> Vec<u8> {
    let p = Style::Proportional;
    let name = if speaker.is_empty() { vec![] } else { [&[1], &letters(speaker, p)[..], &[2]].concat() };
    [&name[..], &letters(text, p), &[3, 0xFF]].concat()
}

/// A string without any code.
pub(crate) fn plain(text: &str, style: Style) -> Vec<u8> {
    [&letters(text, style)[..], &[0xFF]].concat()
}

/// A script made of its labels and strings.
pub(crate) fn script(labels: &[(usize, Vec<u16>)], strings: &[Vec<u8>]) -> Vec<u8> {
    let count = labels.iter().map(|&(label, _)| label + 1).max().unwrap_or(1);
    let mut starts = Vec::new();
    let mut code = Vec::new();
    for label in 0..count {
        starts.push(0x0C + 4 * count + code.len());
        let words = labels.iter().find(|&&(number, _)| number == label).map_or(&[][..], |(_, words)| words);
        code.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    }
    let table = 0x0C + 4 * count + code.len();
    let mut offset = table + 4 * strings.len();
    let mut data = b"SC3\0".to_vec();
    let push = |data: &mut Vec<u8>, value: usize| data.extend((value as u32).to_le_bytes());
    push(&mut data, table);
    push(&mut data, offset);
    starts.into_iter().for_each(|start| push(&mut data, start));
    data.extend(code);
    for string in strings {
        push(&mut data, offset);
        offset += string.len();
    }
    data.extend(strings.concat());
    data
}

/// The strings of a script, each with everything that follows it.
#[cfg(test)]
pub(crate) fn strings(script: &[u8]) -> Vec<&[u8]> {
    let word = |at| crate::mpk::u32_at(script, at) as usize;
    (word(4)..word(8)).step_by(4).map(|at| &script[word(at)..]).collect()
}

/// The line rules of a font that only knows English.
pub(crate) fn system_script() -> Vec<u8> {
    let p = Style::Proportional;
    script(
        &[],
        &[plain(",.’ ", p), plain("’“", p), plain("Load", p), plain("Save", p), vec![0xFF], plain("No data", p)],
    )
}

/// A folder that looks like the game, with one scene, one font and one picture.
pub fn game(folder: &Folder) -> crate::Game {
    let scene = script(
        &[],
        &[dialogue("Rintaro", "“Who is it?”"), dialogue("", "I open the door."), dialogue("Mayuri", "“Me.”")],
    );
    let files = [("SG00_01.SCX", &scene[..]), ("_SYSTEM.SCX", &system_script())];
    folder.write("STEINS;GATE/USRDIR/script.mpk", archive(&files));
    let (width, height) = (64 * 48, 46 * 48);
    let mut pixels = vec![255; width * height * 4];
    pixels
        .iter_mut()
        .skip(3)
        .step_by(4)
        .enumerate()
        .for_each(|(at, alpha)| *alpha = if at % 48 < 12 { 255 } else { 0 });
    let font = encode_png(width, height, &pixels);
    let picture = encode_png(4, 2, &[9; 32]);
    let files = [("FONT.PNG", &font[..]), ("FONT2.PNG", &font), ("TITLE.PNG", &picture)];
    folder.write("STEINS;GATE/USRDIR/system.mpk", archive(&files));
    crate::Game::open(&folder.path.join("STEINS;GATE")).unwrap()
}

/// A game that is only a path, to show it.
pub fn game_at(root: impl Into<PathBuf>) -> crate::Game {
    crate::Game { root: root.into() }
}

/// A translation of a part of the small game.
pub fn translation(folder: &Folder, name: &str, scene: &str) -> crate::Location {
    let info = crate::Info { name: name.into(), language: "fr".into(), version: "1".into(), ..Default::default() };
    folder.write(&format!("{name}/patch.toml"), info.to_toml());
    folder.write(&format!("{name}/text/story/SG00_01.po"), scene);
    crate::find_translations(&folder.path.join(name)).unwrap().remove(0).0
}
