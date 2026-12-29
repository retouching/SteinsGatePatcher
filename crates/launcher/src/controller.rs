//! The buttons of a controller, and the controllers that are connected.
//!
//! The game reads the buttons in a file that has the number of the controller for name, next to `config.dat`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use crate::settings::write_whole;

const LENGTH: usize = 40;
/// Whether the buttons are one of the sets of the official launcher.
const SET: usize = 4;
const FIRST: usize = 8;
const OWN: u8 = 0;
const XINPUT: u8 = 1;
const NOTHING: u8 = 0xFF;

/// What a button can do.
pub const ACTIONS: usize = 11;
pub const BUTTONS: usize = 12;

/// The button of each action, in the order of the game.
pub type Buttons = [Option<u8>; ACTIONS];

/// The set XINPUT of the official launcher.
pub const USUAL: Buttons =
    [Some(0), Some(1), Some(2), Some(5), Some(7), Some(6), Some(4), Some(3), Some(9), Some(10), Some(11)];

pub struct Controller {
    path: PathBuf,
    data: [u8; LENGTH],
}

impl Controller {
    /// Without a file, a controller has the buttons of the official launcher.
    pub fn open(folder: &Path, number: &str) -> io::Result<Self> {
        let mut controller = Self { path: folder.join(number), data: [0; LENGTH] };
        match fs::read(&controller.path) {
            Ok(data) => controller.data = data.try_into().map_err(|_| io::Error::other("unknown file of buttons"))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => controller.put(USUAL),
            Err(error) => return Err(error),
        }
        Ok(controller)
    }

    /// The usual buttons, to show them without a controller.
    pub fn sample() -> Self {
        let mut controller = Self { path: PathBuf::new(), data: [0; LENGTH] };
        controller.put(USUAL);
        controller
    }

    pub fn buttons(&self) -> Buttons {
        std::array::from_fn(|action| Some(self.data[FIRST + action]).filter(|button| usize::from(*button) < BUTTONS))
    }

    pub fn action(&self, button: u8) -> Option<usize> {
        self.buttons().iter().position(|known| *known == Some(button))
    }

    /// Nobody understands the bytes after the buttons: they stay.
    fn put(&mut self, buttons: Buttons) {
        self.data[SET] = if buttons == USUAL { XINPUT } else { OWN };
        for (byte, button) in self.data[FIRST..].iter_mut().zip(buttons) {
            *byte = button.unwrap_or(NOTHING);
        }
    }

    pub fn reset(&mut self) {
        self.put(USUAL);
    }

    /// Gives an action to a button. When another one had it, the two buttons swap theirs.
    pub fn give(&mut self, button: u8, action: Option<usize>) {
        let before = self.action(button);
        if before == action {
            return;
        }
        let mut buttons = self.buttons();
        if let Some(before) = before {
            buttons[before] = action.and_then(|action| buttons[action]);
        }
        if let Some(action) = action {
            buttons[action] = Some(button);
        }
        self.put(buttons);
    }

    pub fn save(&self) -> io::Result<()> {
        write_whole(&self.path, &self.data)
    }
}

/// A controller that is connected. The number is the one that Windows gave it, and that the game wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub number: String,
    pub name: String,
}

/// The controllers that are connected, and a line for the log.
#[derive(Clone, Default)]
pub struct Found {
    pub controllers: Vec<Connected>,
    pub note: String,
}

/// Where the list of the controllers comes from.
pub type Source = Arc<dyn Fn() -> Found + Send + Sync>;

/// Reads the list on another thread: the window never waits for it.
pub fn look(source: Source, wake: impl FnOnce() + Send + 'static) -> Receiver<Found> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let _ = sender.send(source());
        wake();
    });
    receiver
}

/// Something connected. The page and the usage tell a mouse from a keyboard or a controller.
#[cfg_attr(not(windows), allow(dead_code))]
struct Device {
    model: String,
    name: String,
    page: u16,
    usage: u16,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Device {
    fn is_a_controller(&self) -> bool {
        const DESKTOP: u16 = 1;
        const JOYSTICK: u16 = 4;
        const GAMEPAD: u16 = 5;
        self.page == DESKTOP && matches!(self.usage, JOYSTICK | GAMEPAD)
    }
}

/// Keeps the controllers that have a number. `numbers` gives those of a model, one for each that was ever connected.
#[cfg_attr(not(windows), allow(dead_code))]
fn sort(devices: &[Device], numbers: impl Fn(&str) -> Vec<String>) -> Found {
    let mut controllers: Vec<Connected> = Vec::new();
    let mut notes = Vec::new();
    let found: Vec<_> = devices.iter().filter(|device| device.is_a_controller()).collect();
    for (at, device) in found.iter().enumerate() {
        let rank = found[..at].iter().filter(|before| before.model == device.model).count();
        let numbers = numbers(&device.model);
        let Some(number) = numbers.get(rank) else {
            notes.push(format!("{} {} without a number", device.name, device.model));
            continue;
        };
        notes.push(format!("{} {} {number} ({} of {})", device.name, device.model, rank + 1, numbers.len()));
        let same =
            |known: &&Connected| known.name == device.name || known.name.starts_with(&format!("{} (", device.name));
        let name = match controllers.iter().filter(same).count() {
            0 => device.name.clone(),
            before => format!("{} ({})", device.name, before + 1),
        };
        controllers.push(Connected { number: number.clone(), name });
    }
    let list = if notes.is_empty() { "none".to_owned() } else { notes.join(", ") };
    Found { controllers, note: format!("controllers: {list} ({} devices)", devices.len()) }
}

/// `Controller (Xbox One For Windows)` is `Xbox One`.
#[cfg_attr(not(windows), allow(dead_code))]
fn short_name(name: &str) -> String {
    let name = name.trim();
    let name = name.strip_prefix("Controller (").and_then(|name| name.strip_suffix(')')).unwrap_or(name);
    name.strip_suffix(" For Windows").unwrap_or(name).trim().chars().take(40).collect()
}

/// A number as the game writes it. The bytes of its first three parts are the other way round.
#[cfg_attr(not(windows), allow(dead_code))]
fn written(number: &[u8]) -> Option<String> {
    const ORDER: [usize; 16] = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
    let number: &[u8; 16] = number.try_into().ok()?;
    let mut text = String::from("{");
    for (place, byte) in ORDER.into_iter().enumerate() {
        if matches!(place, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text += &format!("{:02X}", number[byte]);
    }
    Some(text + "}")
}

/// The controllers that are connected now.
#[cfg(windows)]
pub fn connected() -> Found {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    const MEDIA: &str = r"System\CurrentControlSet\Control\MediaProperties\PrivateProperties";
    let open = |key: &str| RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!(r"{MEDIA}\{key}"));
    // Windows keeps the number of everything that was ever connected. Those in use come first.
    let numbers = |model: &str| {
        let Ok(known) = open(&format!(r"DirectInput\{model}\Calibration")) else { return Vec::new() };
        let entry = |name: String| {
            let key = known.open_subkey(&name).ok()?;
            let number = written(&key.get_raw_value("GUID").ok()?.bytes)?;
            Some((key.get_raw_value("Joystick Id").is_err(), name.parse().unwrap_or(u32::MAX), number))
        };
        let mut found: Vec<_> = known.enum_keys().flatten().filter_map(entry).collect();
        found.sort();
        found.into_iter().map(|(.., number)| number).collect()
    };
    let api = match hidapi::HidApi::new() {
        Ok(api) => api,
        Err(error) => return Found { note: format!("controllers cannot be read: {error}"), ..Found::default() },
    };
    let device = |device: &hidapi::DeviceInfo| {
        let model = format!("VID_{:04X}&PID_{:04X}", device.vendor_id(), device.product_id());
        let known = open(&format!(r"Joystick\OEM\{model}")).and_then(|key| key.get_value::<String, _>("OEMName"));
        let name = known.ok().or_else(|| device.product_string().map(str::to_owned));
        let name = name.filter(|name| !name.trim().is_empty()).map_or_else(|| model.clone(), |name| short_name(&name));
        Device { model, name, page: device.usage_page(), usage: device.usage() }
    };
    let devices: Vec<_> = api.device_list().map(device).collect();
    sort(&devices, numbers)
}

#[cfg(not(windows))]
pub fn connected() -> Found {
    Found::default()
}

#[cfg(test)]
mod tests {
    use sgp_engine::testing::Folder;

    use super::*;

    const NUMBER: &str = "{B7ADDFE0-25D6-11F0-8001-444553540000}";

    /// The file as the official launcher wrote it, then what was left there and has no meaning.
    #[test]
    fn keeps_what_it_does_not_understand() {
        let folder = Folder::temporary();
        let mut data = [7; LENGTH];
        data[..8].copy_from_slice(&[0, 0, 0, 0, 1, 0, 0, 0]);
        data[8..19].copy_from_slice(&[0, 1, 2, 5, 7, 6, 4, 3, 9, 10, 11]);
        folder.write(NUMBER, data);
        let mut controller = Controller::open(&folder.path, NUMBER).unwrap();
        assert_eq!(controller.buttons(), USUAL);
        // Y confirms, and A gets the backlog that Y had.
        controller.give(3, Some(0));
        controller.save().unwrap();
        data[4] = 0;
        data[8..19].copy_from_slice(&[3, 1, 2, 5, 7, 6, 4, 0, 9, 10, 11]);
        assert_eq!(folder.read(NUMBER), data);
        controller.reset();
        controller.save().unwrap();
        data[4] = 1;
        data[8..19].copy_from_slice(&[0, 1, 2, 5, 7, 6, 4, 3, 9, 10, 11]);
        assert_eq!(folder.read(NUMBER), data);
        assert_eq!(fs::read_dir(&folder.path).unwrap().count(), 1);
    }

    #[test]
    fn a_button_can_do_nothing() {
        let folder = Folder::temporary();
        let mut controller = Controller::open(&folder.path, NUMBER).unwrap();
        assert_eq!((controller.buttons(), controller.action(8)), (USUAL, None));
        controller.give(3, None);
        assert_eq!((controller.action(3), controller.buttons()[7], controller.data[FIRST + 7]), (None, None, NOTHING));
        // An action without a button goes on a free one, then takes the place of another.
        controller.give(8, Some(7));
        assert_eq!((controller.action(8), controller.action(3)), (Some(7), None));
        controller.give(3, Some(7));
        assert_eq!((controller.action(3), controller.action(8)), (Some(7), None));
        assert_eq!(controller.data[SET], XINPUT, "the buttons of the official launcher again");
    }

    #[test]
    fn refuses_an_unknown_file() {
        let folder = Folder::temporary();
        folder.write(NUMBER, [0; 12]);
        assert!(Controller::open(&folder.path, NUMBER).is_err());
    }

    #[test]
    fn reads_the_names_of_windows() {
        let number = [0xE0, 0xDF, 0xAD, 0xB7, 0xD6, 0x25, 0xF0, 0x11, 0x80, 0x01, 0x44, 0x45, 0x53, 0x54, 0, 0];
        assert_eq!(written(&number).as_deref(), Some(NUMBER));
        assert_eq!(written(&number[1..]), None);
        assert_eq!(short_name("Controller (Xbox One For Windows)"), "Xbox One");
        assert_eq!(short_name("Wireless Controller"), "Wireless Controller");
    }

    /// Windows gives a number to a mouse too, and a controller keeps its own once it is gone.
    #[test]
    fn only_the_connected_controllers_stay() {
        let device =
            |model: &str, name: &str, page, usage| Device { model: model.into(), name: name.into(), page, usage };
        let numbers = |model: &str| match model {
            "MOUSE" => vec!["{M}".to_owned()],
            "XBOX" => ["{X0}", "{X1}", "{X2}"].map(str::to_owned).to_vec(),
            "FORMER" => vec!["{F}".to_owned()],
            _ => Vec::new(),
        };
        let devices = [
            device("MOUSE", "G402", 1, 2),
            device("MOUSE", "G402", 1, 6),
            device("XBOX", "Xbox One", 1, 5),
            device("XBOX", "Xbox One", 1, 5),
            device("NEW", "Wheel", 1, 4),
            device("HEADSET", "Headset", 12, 5),
        ];
        let found = sort(&devices, numbers);
        let seen: Vec<_> = found.controllers.iter().map(|one| (one.number.as_str(), one.name.as_str())).collect();
        assert_eq!(seen, [("{X0}", "Xbox One"), ("{X1}", "Xbox One (2)")]);
        assert!(found.note.contains("Wheel NEW without a number") && found.note.ends_with("(6 devices)"));
        assert_eq!(sort(&[], numbers).note, "controllers: none (0 devices)");
    }
}
