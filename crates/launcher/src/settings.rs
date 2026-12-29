//! `config.dat`, the settings that the game reads when it starts. The bytes that nobody understands stay as they are.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sgp_engine::Edition;

const FILE: &str = "config.dat";
const LENGTH: usize = 108;
/// The number of the controller, 38 letters.
const CONTROLLER: usize = 4;
const NUMBER: usize = 38;
const WIDTH: usize = 44;
const HEIGHT: usize = 48;
const FULL_SCREEN: usize = 52;
const SIZE: usize = 56;
const VIDEOS: usize = 68;
const NO_CONTROLLER: &[u8; NUMBER] = b"{00000000-0000-0000-0000-000000000000}";

/// The sizes of the window, in the order of the official launcher: the file has the rank too.
pub const SIZES: [[i32; 2]; 3] = [[1024, 576], [1280, 720], [1920, 1080]];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    pub is_full_screen: bool,
    /// A rank in `SIZES`.
    pub size: usize,
    /// Whether the videos have their standard quality, and not the high one.
    pub is_standard: bool,
}

/// What the button DEFAULT of the official launcher sets.
pub const USUAL: Display = Display { is_full_screen: false, size: 1, is_standard: true };

pub struct Settings {
    path: PathBuf,
    data: Vec<u8>,
    /// Nobody has played yet: the file was made just now.
    pub is_new: bool,
}

impl Settings {
    /// Reads the settings of the game. Someone who has not played yet gets the usual ones.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let path = folder.join(FILE);
        match fs::read(&path) {
            Ok(data) if data.len() == LENGTH => Ok(Self { path, data, is_new: false }),
            Ok(data) => Err(io::Error::other(format!("{} bytes in {FILE}, and not {LENGTH}", data.len()))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut new = Self { path, data: vec![0; LENGTH], is_new: true };
                new.data[CONTROLLER..CONTROLLER + NUMBER].copy_from_slice(NO_CONTROLLER);
                new.set_display(USUAL);
                fs::create_dir_all(folder)?;
                new.save()?;
                Ok(new)
            }
            Err(error) => Err(error),
        }
    }

    fn number(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.data[at..at + 4].try_into().expect("four bytes"))
    }

    fn put(&mut self, at: usize, number: i32) {
        self.data[at..at + 4].copy_from_slice(&number.to_le_bytes());
    }

    pub fn display(&self) -> Display {
        let size = [self.number(WIDTH), self.number(HEIGHT)];
        Display {
            is_full_screen: self.number(FULL_SCREEN) == 1,
            size: SIZES.iter().position(|known| *known == size).unwrap_or(USUAL.size),
            is_standard: self.number(VIDEOS) == 1,
        }
    }

    pub fn set_display(&mut self, display: Display) {
        let [width, height] = SIZES[display.size];
        self.put(WIDTH, width);
        self.put(HEIGHT, height);
        self.put(FULL_SCREEN, display.is_full_screen.into());
        self.put(SIZE, display.size as i32);
        self.put(VIDEOS, display.is_standard.into());
    }

    /// The number of the controller that the game listens to, as Windows gives it.
    pub fn controller(&self) -> Option<&str> {
        let number = &self.data[CONTROLLER..CONTROLLER + NUMBER];
        let number = str::from_utf8(number).ok().filter(|number| is_a_number(number))?;
        (number.as_bytes() != NO_CONTROLLER).then_some(number)
    }

    pub fn set_controller(&mut self, number: &str) {
        if is_a_number(number) {
            self.data[CONTROLLER..CONTROLLER + NUMBER].copy_from_slice(number.as_bytes());
        }
    }

    pub fn save(&self) -> io::Result<()> {
        write_whole(&self.path, &self.data)
    }
}

/// Writes a file that only takes its name once all of it is there.
pub fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut draft = path.as_os_str().to_owned();
    draft.push(".tmp");
    fs::write(&draft, data)?;
    fs::rename(&draft, path).inspect_err(|_| _ = fs::remove_file(&draft))
}

/// `{B7ADDFE0-25D6-11F0-8001-444553540000}`
fn is_a_number(number: &str) -> bool {
    let is_right = |(at, letter): (usize, u8)| match at {
        0 => letter == b'{',
        37 => letter == b'}',
        9 | 14 | 19 | 24 => letter == b'-',
        _ => letter.is_ascii_hexdigit(),
    };
    number.len() == NUMBER && number.bytes().enumerate().all(is_right)
}

/// Where a version of the game keeps its settings, next to the saves.
#[cfg_attr(not(windows), allow(dead_code))]
fn below_the_documents(edition: Edition) -> PathBuf {
    let own = match edition {
        Edition::English => "eng",
        Edition::Japanese => "jpn",
        Edition::SimplifiedChinese => "zhc",
        Edition::TraditionalChinese => "zht",
    };
    ["My Games", "mages_steam", "STEINS;GATE", own].iter().collect()
}

#[cfg(windows)]
pub fn folder(edition: Edition) -> Option<PathBuf> {
    let folders = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
        .ok()?;
    let documents: String = folders.get_value("Personal").ok()?;
    let documents = documents.replace("%USERPROFILE%", &std::env::var("USERPROFILE").ok()?);
    Some(Path::new(&documents).join(below_the_documents(edition)))
}

/// The launcher only runs elsewhere to be tried.
#[cfg(not(windows))]
pub fn folder(_: Edition) -> Option<PathBuf> {
    std::env::var_os("SGP_LAUNCHER_SETTINGS").map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use sgp_engine::testing::Folder;

    use super::*;

    const XBOX: &str = "{B7ADDFE0-25D6-11F0-8001-444553540000}";

    fn file(numbers: [i32; 16]) -> Vec<u8> {
        let numbers = numbers.iter().flat_map(|number| number.to_le_bytes());
        [0; 4].into_iter().chain(*NO_CONTROLLER).chain([0; 2]).chain(numbers).collect()
    }

    /// What the official launcher wrote for each choice.
    #[test]
    fn writes_like_the_official_launcher() {
        let known = [
            (Display { is_full_screen: true, size: 2, is_standard: false }, [1920, 1080, 1, 2, 0]),
            (Display { is_full_screen: false, size: 0, is_standard: false }, [1024, 576, 0, 0, 0]),
            (Display { is_full_screen: false, size: 1, is_standard: false }, [1280, 720, 0, 1, 0]),
            (Display { is_full_screen: false, size: 2, is_standard: true }, [1920, 1080, 0, 2, 1]),
            (USUAL, [1280, 720, 0, 1, 1]),
        ];
        let folder = Folder::temporary();
        folder.write(FILE, file([7; 16]));
        for (display, [width, height, full, size, videos]) in known {
            let mut settings = Settings::open(&folder.path).unwrap();
            settings.set_display(display);
            settings.save().unwrap();
            // The sevens are what nobody understands, like the place of the window of the game.
            let expected = [width, height, full, size, 7, 7, videos, 7, 7, 7, 7, 7, 7, 7, 7, 7];
            assert_eq!(folder.read(FILE), file(expected));
            let settings = Settings::open(&folder.path).unwrap();
            assert_eq!((settings.display(), settings.controller(), settings.is_new), (display, None, false));
        }
        assert_eq!(fs::read_dir(&folder.path).unwrap().count(), 1);
    }

    #[test]
    fn changes_the_controller_and_nothing_else() {
        let folder = Folder::temporary();
        folder.write(FILE, file([7; 16]));
        let mut settings = Settings::open(&folder.path).unwrap();
        settings.set_controller("../another/file");
        settings.set_controller(XBOX);
        settings.save().unwrap();
        let mut expected = file([7; 16]);
        expected[4..42].copy_from_slice(XBOX.as_bytes());
        assert_eq!(folder.read(FILE), expected);
        assert_eq!(settings.controller(), Some(XBOX));
    }

    #[test]
    fn someone_who_has_not_played_gets_the_usual_settings() {
        let folder = Folder::temporary();
        let new = folder.path.join("My Games/eng");
        let settings = Settings::open(&new).unwrap();
        assert_eq!((settings.display(), settings.controller(), settings.is_new), (USUAL, None, true));
        assert_eq!(fs::read(new.join(FILE)).unwrap(), file([1280, 720, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!Settings::open(&new).unwrap().is_new);
        // An unknown file is not ours to change.
        folder.write(FILE, [0; 20]);
        assert!(Settings::open(&folder.path).is_err());
        assert_eq!(folder.read(FILE), [0; 20]);
    }

    #[test]
    fn each_version_has_its_folder() {
        let folders = Edition::ALL.map(below_the_documents);
        assert_eq!(folders[1], Path::new("My Games/mages_steam/STEINS;GATE/jpn"));
        assert!(folders.iter().enumerate().all(|(at, folder)| !folders[..at].contains(folder)));
    }
}
