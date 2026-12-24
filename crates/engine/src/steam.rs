//! Looks for the game in the Steam libraries.

use std::fs;
use std::path::{Path, PathBuf};

const APP: u32 = 412_830;
/// Folder of the game in a library, unless Steam says otherwise.
const FOLDER: &str = "STEINS;GATE";

/// Folders where Steam may have installed the game.
pub fn game_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for steam in steam_folders() {
        let list = ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"]
            .iter()
            .find_map(|file| fs::read_to_string(steam.join(file)).ok())
            .unwrap_or_default();
        let others = values(&list, "path").into_iter().map(PathBuf::from);
        for library in std::iter::once(steam).chain(others) {
            let apps = library.join("steamapps");
            let manifest = fs::read_to_string(apps.join(format!("appmanifest_{APP}.acf"))).unwrap_or_default();
            let name = values(&manifest, "installdir").pop().unwrap_or_else(|| FOLDER.to_owned());
            folders.push(apps.join("common").join(name));
        }
    }
    folders
}

#[cfg(windows)]
fn steam_folders() -> Vec<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let read = |root, key: &str, value: &str| -> Option<PathBuf> {
        let path: String = RegKey::predef(root).open_subkey(key).ok()?.get_value(value).ok()?;
        Some(path.into())
    };
    [
        read(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        read(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        read(HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
        Some(r"C:\Program Files (x86)\Steam".into()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(not(windows))]
fn steam_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::home_dir() else { return Vec::new() };
    let folders: &[&str] = if cfg!(target_os = "macos") {
        &["Library/Application Support/Steam"]
    } else {
        &[
            ".local/share/Steam",
            ".steam/steam",
            ".steam/root",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            ".var/app/com.valvesoftware.Steam/data/Steam",
            "snap/steam/common/.local/share/Steam",
        ]
    };
    let data = std::env::var_os("XDG_DATA_HOME").map(|data| Path::new(&data).join("Steam"));
    data.into_iter().chain(folders.iter().map(|folder| home.join(folder))).collect()
}

/// Every value of a key in a Steam configuration file: `"key" "value"`, with `\\` for a backslash.
fn values(text: &str, key: &str) -> Vec<String> {
    let strings = quoted(text);
    strings.windows(2).filter(|pair| pair[0] == key).map(|pair| pair[1].clone()).collect()
}

fn quoted(text: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut chars = text.chars();
    while chars.any(|c| c == '"') {
        let mut string = String::new();
        while let Some(c) = chars.next().filter(|&c| c != '"') {
            string.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
        }
        strings.push(string);
    }
    strings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_library_list() {
        let text = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"412830"		"0"
		}
	}
	"1"
	{
		"path"		"/mnt/games \"fast\""
	}
}"#;
        assert_eq!(values(text, "path"), [r"C:\Program Files (x86)\Steam", r#"/mnt/games "fast""#]);
        assert_eq!(values("\"installdir\"\t\t\"STEINS;GATE\"\n", "installdir"), ["STEINS;GATE"]);
        assert!(values("\"path", "path").is_empty());
    }
}
