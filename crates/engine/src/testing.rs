//! Helpers shared by the tests, of the window too: temporary folders and a very small game.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::bink::maker::{self, Recipe};
use crate::charset::{Alphabet, Style};
use crate::edition::Edition;
use crate::format;
use crate::image::{Area, Image};
use crate::launcher::LAUNCHER;
use crate::mpk::{ENTRY, HEADER, align};

/// The two kinds of letters of the English version.
pub(crate) const P: Alphabet = Edition::English.alphabet(Style::Proportional);
pub(crate) const F: Alphabet = Edition::English.alphabet(Style::Fixed);

/// What the tests put in the place of the launcher of the game.
pub const OFFICIAL_LAUNCHER: &[u8] = b"the launcher of the game";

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

/// A texture of the game.
pub(crate) fn texture(image: &Image) -> Vec<u8> {
    let mut data = vec![0; 128 + image.width.div_ceil(4) * image.height.div_ceil(4) * 16];
    data[..4].copy_from_slice(b"DDS ");
    data[12..16].copy_from_slice(&(image.height as u32).to_le_bytes());
    data[16..20].copy_from_slice(&(image.width as u32).to_le_bytes());
    data[84..88].copy_from_slice(b"DXT5");
    format::put(&mut data, image, (0, 0)).unwrap();
    data
}

/// A picture with two words, and the table that says where they are.
pub(crate) fn sign() -> (Vec<u8>, String) {
    use crate::retouch::{self, Align, Face, Look, Place};

    let look = Look {
        face: Face::SansBold,
        color: [255; 3],
        bottom: None,
        halo: None,
        stretch: 1.0,
        on_line: false,
        in_rows: false,
    };
    let mut picture = Image::filled(320, 160, [40, 60, 90, 255]);
    for (text, at) in [("OPEN", Area(20, 20, 84, 44)), ("CLOSED", Area(20, 100, 118, 124))] {
        let place = Place { at, ink: Some(at), room: at.grown(20), align: Align::Left };
        retouch::write(&mut picture, (0, 0), &place, &look, text, &look.face.font());
    }
    let picture = texture(&picture);
    let table = format!(
        "[look.sign]\nface = \"sans-bold\"\ncolor = [255, 255, 255]\n\n\
         [[picture]]\nname = \"system/SIGN\"\nsha256 = \"{}\"\nsize = [320, 160]\nwhere = \"Door\"\nwords = [\n\
         {{ text = \"OPEN\", look = \"sign\", at = [20, 20, 84, 44], room = [10, 8, 310, 60] }},\n\
         {{ text = \"CLOSED\", look = \"sign\", at = [20, 100, 118, 124], room = [10, 88, 310, 140] }},\n]\n",
        crate::captions::fingerprint(picture.as_slice()).unwrap()
    );
    (picture, table)
}

/// Characters as the game stores them.
pub(crate) fn letters(text: &str, alphabet: Alphabet) -> Vec<u8> {
    let glyph = |c| alphabet.glyph(c).unwrap_or_else(|| panic!("no glyph for {c}"));
    text.chars().flat_map(|c| (glyph(c) | 0x8000).to_be_bytes()).collect()
}

/// A line of dialogue.
pub(crate) fn dialogue(speaker: &str, text: &str) -> Vec<u8> {
    let name = if speaker.is_empty() { vec![] } else { [&[1], &letters(speaker, P)[..], &[2]].concat() };
    [&name[..], &letters(text, P), &[3, 0xFF]].concat()
}

/// A string without any code.
pub(crate) fn plain(text: &str, alphabet: Alphabet) -> Vec<u8> {
    [&letters(text, alphabet)[..], &[0xFF]].concat()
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

/// Instructions of a scene that shows its first texts over the first background.
pub(crate) fn stage(texts: u16) -> Vec<u16> {
    let mut code = vec![0x10, 0x01, 0x81, 0, 0, 0x80, 0, 0, 0x00, 0x12, 0xA9, 0x60, 0, 0];
    for text in 0..texts {
        code.extend([0x01, 0x0B, 0x01, 0x0C, 0, 0x80, 0, 0]);
        code.extend(text.to_le_bytes());
    }
    code.as_chunks().0.iter().map(|&word| u16::from_le_bytes(word)).collect()
}

/// A scene with all the instructions of each text: a place where the game can be saved, the text without a voice, and a
/// wait for the player. Its labels are the starts of the texts.
#[cfg(test)]
pub(crate) fn whole_scene(name: &str, texts: &[Vec<u8>]) -> crate::sc3::Script {
    let blocks = (0..texts.len() as u16).map(|text| {
        let [low, high] = text.to_le_bytes();
        let save = [0x01, 0x09, 0x00, low, high, 0x01, 0x11, 0x01, 0x01, 0x11, 0x02];
        [&save[..], &[0x01, 0x0B, 0x01, 0x0C, 0x00, 0x80, 0x00, 0x00, low, high], &[0x01, 0x0D, 0x00]].concat()
    });
    let blocks: Vec<_> = blocks.collect();
    let starts: Vec<_> = (0..texts.len()).map(|text| blocks[..text].concat().len()).collect();
    let parts =
        crate::sc3::Parts { labels: starts.clone(), code: blocks.concat(), places: starts, strings: texts.to_vec() };
    crate::sc3::Script::from_parts(name, &parts).unwrap()
}

/// The strings of a script, each with everything that follows it.
#[cfg(test)]
pub(crate) fn strings(script: &[u8]) -> Vec<&[u8]> {
    let word = |at| crate::mpk::u32_at(script, at) as usize;
    (word(4)..word(8)).step_by(4).map(|at| &script[word(at)..]).collect()
}

/// The line rules of a font that only knows English.
pub(crate) fn system_script() -> Vec<u8> {
    script(
        &[],
        &[plain(",.’ ", P), plain("’“", P), plain("Load", P), plain("Save", P), vec![0xFF], plain("No data", P)],
    )
}

/// The phone, the glossary and the message boards of a small game: a few contacts, two mails, two words and a page.
fn scripts_of_the_phone() -> [(&'static str, Vec<u8>); 3] {
    let numbered = |count: usize, texts: &[(usize, &str)], alphabet| -> Vec<Vec<u8>> {
        let text = |number| texts.iter().find(|&&(known, _)| known == number).map_or("", |&(_, text)| text);
        (0..count).map(|number| plain(text(number), alphabet)).collect()
    };
    let texts = [
        (35, "Open Mailbox"),
        (109, "Trouble"),
        (110, "Daru"),
        (111, "Where are you?"),
        (112, "Mayuri"),
        (113, "Tutturu!"),
    ];
    let mail = |sent: u16, time: u16, strings: [u16; 3]| {
        let mut mail = vec![999; 15];
        mail[..3].copy_from_slice(&[sent, 728, time]);
        mail[12..].copy_from_slice(&strings);
        mail
    };
    let mails = [mail(1, 1254, [109, 110, 111]), mail(0, 1301, [108, 112, 113])].concat();
    let mails = script(&[(90, mails)], &numbered(114, &texts, F));

    let texts = [(6, "No Data"), (32, "Science"), (33, "IBN 5100"), (34, "An old computer."), (35, "SERN")];
    let words = vec![1, 32, 33, 33, 33, 34, 1, 32, 35, 35, 35, 36, 255];
    let mut strings = numbered(37, &texts, P);
    let colored = [&[4, 0x82, 0, 0][..], &letters("know", P), &[4, 0x80, 0, 0]].concat();
    strings[36] = [letters("They ", P), colored, plain(".", P)].concat();
    let words = script(&[(3, words)], &strings);

    // Only the first page has lines.
    let texts = [(0, "294 JOHN TITOR"), (2, "  I came from"), (3, "  the year 2036."), (6, "295 Anonymous")];
    let end = |page| (page, vec![0xFFFF]);
    let pages: Vec<_> = [(2, (0..7).chain([0xFFFF]).collect())].into_iter().chain((3..=28).map(end)).collect();
    let boards = script(&pages, &numbered(7, &texts, F));
    [("_MAIL.SCX", mails), ("_TIPS.SCX", words), ("_ATCH.SCX", boards)]
}

/// The same game, with a phone, a glossary, message boards and a launcher.
pub fn game_with_a_phone(folder: &Folder) -> crate::Game {
    let game = make(folder, "I open the door.", &[], &scripts_of_the_phone());
    fs::write(game.root().join(LAUNCHER), OFFICIAL_LAUNCHER).unwrap();
    game
}

/// Whether the scene of a small game has these words now. The letters that a translation adds have no number of their
/// own: they are not to be asked for.
pub fn says(game: &crate::Game, words: &str) -> bool {
    let scripts = fs::read(game.root().join("USRDIR/script.mpk")).unwrap();
    let words = letters(words, P);
    scripts.windows(words.len()).any(|part| part == words)
}

/// A folder that looks like the game, with one scene, one font and one picture.
pub fn game(folder: &Folder) -> crate::Game {
    make(folder, "I open the door.", &[], &[])
}

/// Instructions, with zeros at their end if there is an odd number of bytes.
fn words(code: &[&[u8]]) -> Vec<u16> {
    let mut code = code.concat();
    code.resize(code.len().next_multiple_of(2), 0);
    code.as_chunks().0.iter().map(|&word| u16::from_le_bytes(word)).collect()
}

const STOP_THE_VIDEO: [u8; 3] = [0x01, 0x23, 0x02];

/// What plays the two videos of a small game, after the first label of its scene: `prologue01`, whose end is waited for,
/// then `imv005`, which the third label goes round with.
fn playing() -> [Vec<u16>; 3] {
    let waited = [0x01, 0x22, 0x01, 0x00, 0xA0, 0x22, 0, 0, 0x81, 0, 0, 0x01, 0x23, 0x00, 0x00, 0x00];
    let watched = [0x01, 0x22, 0x01, 0x00, 0x8A, 0, 0, 0x80, 0, 0];
    let draw = [0x01, 0x23, 0x03];
    let again = [0x00, 0x10, 0x01, 0xA7, 0x3B, 0, 0, 3, 0];
    let round = words(&[&[0x00, 0x05, 0x81, 0, 0], &draw, &draw, &again, &STOP_THE_VIDEO, &[0x00, 0x00]]);
    [words(&[&waited]), words(&[&watched]), round]
}

/// The script that empties the screen before each scene.
fn common_script() -> Vec<u8> {
    let reset = [0xFE, 0x28, 0x0A, 0xC0, 0xBA, 0x18, 0x14, 0x14, 0, 0x8E, 0, 0, 0x00, 0x0E];
    script(&[(0, words(&[&STOP_THE_VIDEO, &reset]))], &[vec![0xFF]])
}

const SIZES_OF_THE_VIDEOS: [(&str, (u32, u32)); 2] = [("1280x720", (128, 72)), ("1920x1080", (192, 108))];

/// The same game, with two of its videos in both sizes, much smaller than the real ones. `imv005` has 45 pictures and no
/// sound, `prologue01` has 90 and a tone that is heard half of the time. See [`brightness_of_a_picture`].
pub fn game_with_videos(folder: &Folder) -> crate::Game {
    let game = make(folder, "I open the door.", &playing(), &[("MACROSYS.SCX", common_script())]);
    add_videos(folder);
    game
}

/// Puts these videos in a small game.
pub fn add_videos(folder: &Folder) {
    for (quality, size) in SIZES_OF_THE_VIDEOS {
        let silent = Recipe { size, count: 45, keys: &[], tint: (0, 0), squares: 0, sound: None };
        let is_heard = |at: std::time::Duration| at.as_millis() % 1000 < 500;
        let heard = Recipe { count: 90, keys: &[60], tint: (10, -10), sound: Some(is_heard), ..silent };
        for (name, video) in [("imv005", silent), ("prologue01", heard)] {
            folder.write(&format!("STEINS;GATE/USRDIR/movie/{quality}/{name}.bk2"), video.make());
        }
    }
}

/// Puts squares in `imv005`, for what follows something. They go to the left by 15 pixels of the screen every three
/// pictures.
pub fn put_squares_in_a_video(folder: &Folder) {
    put_squares_until(folder, 45);
}

/// The same squares, which are gone from a picture on.
pub fn put_squares_until(folder: &Folder, picture: usize) {
    for (quality, size) in SIZES_OF_THE_VIDEOS {
        let video = Recipe { size, count: 45, keys: &[picture], tint: (0, 0), squares: picture, sound: None };
        folder.write(&format!("STEINS;GATE/USRDIR/movie/{quality}/imv005.bk2"), video.make());
    }
}

/// The level of light of a picture in the videos of the small game. It tells its number.
pub fn brightness_of_a_picture(number: usize) -> u8 {
    maker::brightness(number)
}

/// A sound that is already read, with one channel.
pub fn sound(rate: u32, levels: &[i16]) -> std::sync::Arc<crate::bink::Sound> {
    crate::bink::Sound::of(rate, levels).into()
}

/// The same game, whose second text is another one.
pub fn game_that_says(folder: &Folder, text: &str) -> crate::Game {
    make(folder, text, &[], &[])
}

/// `labels` are those of the scene after the first one.
fn make(folder: &Folder, text: &str, labels: &[Vec<u16>], others: &[(&str, Vec<u8>)]) -> crate::Game {
    let texts = [dialogue("Rintaro", "“Who is it?”"), dialogue("", text), dialogue("Mayuri", "“Me.”")];
    let labels: Vec<_> = [stage(3)].into_iter().chain(labels.iter().cloned()).enumerate().collect();
    let scene = script(&labels, &texts);
    let system = system_script();
    let files = [("SG00_01.SCX", &scene[..]), ("_SYSTEM.SCX", &system)];
    let files: Vec<_> = files.into_iter().chain(others.iter().map(|(name, script)| (*name, &script[..]))).collect();
    folder.write("STEINS;GATE/USRDIR/script.mpk", archive(&files));
    let (width, height) = (64 * 48, 46 * 48);
    let mut pixels = vec![255; width * height * 4];
    pixels
        .iter_mut()
        .skip(3)
        .step_by(4)
        .enumerate()
        .for_each(|(at, alpha)| *alpha = if at % 48 < 12 { 255 } else { 0 });
    let font = Image { width, height, pixels }.to_png();
    let picture = Image::filled(4, 2, [9; 4]).to_png();
    let dialogue_box = texture(&Image::filled(3072, 1788, [30, 20, 40, 200]));
    let sign = sign().0;
    let files = [
        ("FONT.PNG", &font[..]),
        ("FONT2.PNG", &font),
        ("TITLE.PNG", &picture),
        ("DATA01.DDS", &dialogue_box),
        ("SIGN.DDS", &sign),
    ];
    folder.write("STEINS;GATE/USRDIR/system.mpk", archive(&files));
    let background = Image::filled(1920, 1080, [70, 90, 60, 255]).to_png();
    folder.write("STEINS;GATE/USRDIR/bg.mpk", archive(&[("BG00.PNG", &background)]));
    for name in ["chara", "manual", "mask", "se"] {
        folder.write(&format!("STEINS;GATE/USRDIR/{name}.mpk"), archive(&[]));
    }
    crate::Game::open(&folder.path.join("STEINS;GATE")).unwrap()
}

/// A game that is only a path, to show it.
pub fn game_at(root: impl Into<PathBuf>) -> crate::Game {
    crate::Game { root: root.into() }
}

/// The translation of a file that does not exist, to show it.
pub fn file_at(path: impl Into<PathBuf>) -> crate::Location {
    crate::Location::in_a_file(path.into(), String::new())
}

/// The file for the players of a translation of the small game.
pub fn share(game: &crate::Game, translation: &crate::Location) -> PathBuf {
    let project = crate::Project::open(game, &translation.path, &crate::Progress::default()).unwrap();
    let file = translation.path.with_file_name(project.file_name());
    project.pack(&file).unwrap();
    file
}

/// A translation of a part of the small game.
pub fn translation(folder: &Folder, name: &str, scene: &str) -> crate::Location {
    let info = crate::Info { name: name.into(), language: "fr".into(), version: "1".into(), ..Default::default() };
    folder.write(&format!("{name}/patch.toml"), info.to_toml());
    folder.write(&format!("{name}/text/story/SG00_01.po"), scene);
    crate::find_translations(&folder.path.join(name)).unwrap().remove(0).0
}
