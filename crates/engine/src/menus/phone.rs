//! The phone of Okabe, and its mails.

use super::*;
use crate::catalog::Mail;

const PHONE: &str = "system/PHONE";
/// The wallpapers, nine on each line, 415 × 477 pixels apart.
const WALLPAPERS: &str = "system/PWCG";
/// The part of the screen around the phone.
const SIZE: (i32, i32) = (996, 560);
/// Top left corner of what the phone shows, and its width.
const LEFT: i32 = 296;
const TOP: i32 = 16;
const WIDE: i32 = 416;

const DARK: Look = Look::new(0.5, BLACK);
const LIGHT: Look = Look::new(0.5, WHITE);
const SENTENCE: Look = DARK.centred().lines(27);
const TITLE: Look = LIGHT.centred();
const DATE: Look = Look::new(0.44, [110, 110, 120]).right();
const SUBJECT: Look = Look::new(0.42, [90, 90, 100]);

const RULE: [u8; 4] = [200, 200, 210, 255];

/// The names of some people.
const DARU: usize = 85;
const MAYURI: usize = 83;

pub fn groups(edition: Edition) -> Vec<Group> {
    let menu = |kind, screens| Group { kind, section: Section::Phone, screens };
    vec![
        menu(MenuKind::Phone, (0..4).map(home).collect()),
        menu(MenuKind::Mailbox, mailbox(edition)),
        menu(MenuKind::Settings, settings()),
        menu(MenuKind::Ringtones, ringtones()),
        menu(MenuKind::Wallpapers, wallpapers()),
        menu(MenuKind::Contacts, contacts()),
        menu(MenuKind::Calls, calls(edition)),
    ]
}

/// The phone, and what it shows.
fn phone(show: impl IntoIterator<Item = Vec<Item>>) -> Layout {
    let mut all = vec![
        Item::Fill([0, 0, 0, 120], Area(0, 0, SIZE.0, SIZE.1)),
        piece(PHONE, Area(0, 0, 560, 712), (LEFT - 78, TOP - 166)),
        // The signal and the battery.
        piece(PHONE, Area(2656, 0, 3072, 46), (LEFT, TOP)),
    ];
    all.extend(show.into_iter().flatten());
    // The light on the glass.
    all.push(piece(PHONE, Area(616, 632, 1032, 1024), (LEFT, TOP + 46)));
    Layout::new(all).sized(SIZE.0, SIZE.1).over(LAB)
}

fn words(index: usize) -> Run {
    string(MAILS, index)
}

fn say(run: Run, look: Look, x: i32, y: i32) -> Item {
    text([run], look, (LEFT + x, TOP + y))
}

/// Some lines in the middle of the phone.
fn sentence(index: usize, y: i32) -> Item {
    paragraph(words(index), SENTENCE, (LEFT + WIDE / 2, TOP + y), 400)
}

fn title(index: usize, y: i32) -> Item {
    say(words(index), TITLE, WIDE / 2, y)
}

/// A color across the phone.
fn band(color: [u8; 4], top: i32, bottom: i32) -> Item {
    Item::Fill(color, Area(LEFT, TOP + top, LEFT + WIDE, TOP + bottom))
}

fn paper(bottom: i32) -> Item {
    band([240, 240, 244, 255], 92, bottom)
}

fn wallpaper(number: i32) -> Item {
    let (left, top) = (415 * (number % 9), 477 * (number / 9));
    piece(WALLPAPERS, Area(left, top, left + 414, top + 476), (LEFT, TOP + 46))
}

/// A part of the picture as wide as the phone, under its first bar.
fn strip(top: i32, bottom: i32) -> Item {
    piece(PHONE, Area(2656, top, 3072, bottom), (LEFT, TOP + 46))
}

/// The heading of the mails, of the settings or of the contacts: each has its icon.
fn heading(icon: i32, title: usize) -> Vec<Item> {
    vec![strip(96 + 46 * icon, 142 + 46 * icon), say(words(title), LIGHT, 50, 69)]
}

/// A line of a list.
fn row(index: usize, y: i32, is_chosen: bool) -> Vec<Item> {
    let chosen = is_chosen.then(|| band([70, 150, 225, 255], y - 21, y + 21));
    chosen.into_iter().chain([say(words(index), if is_chosen { LIGHT } else { DARK }, 20, y)]).collect()
}

/// What the two keys under the phone do.
fn keys(left: Option<usize>, right: Option<usize>) -> Vec<Item> {
    let bar = piece(PHONE, Area(2656, 238, 3072, 284), (LEFT, TOP + 478));
    let left = left.map(|index| say(words(index), LIGHT, 14, 501));
    let right = right.map(|index| say(words(index), LIGHT.right(), 402, 501));
    [Some(bar), left, right].into_iter().flatten().collect()
}

/// A box over the wallpaper.
fn notice(lines: &[(usize, i32)]) -> Vec<Item> {
    let mut show = vec![wallpaper(0), piece(PHONE, Area(2266, 250, 2626, 456), (LEFT + 28, TOP + 170))];
    show.extend(lines.iter().map(|&(index, y)| paragraph(words(index), SENTENCE, (LEFT + WIDE / 2, TOP + y), 336)));
    show
}

fn home(chosen: i32) -> Layout {
    let mut show = vec![strip(284, 762)];
    for number in 0..4 {
        let from = Area(2676, 1324, 2756, 1404).moved(102 * number, if number == chosen { 102 } else { 0 });
        let to = (LEFT + 74 + 188 * (number % 2), TOP + 190 + 120 * (number / 2));
        show.push(piece(PHONE, from, to));
    }
    show.extend([band([0, 0, 0, 120], 440, 524), title(35 + chosen as usize, 482)]);
    phone([show])
}

fn mailbox(edition: Edition) -> Vec<Layout> {
    let boxes = |chosen: usize| {
        let mut show = vec![strip(284, 762), strip(762, 834)];
        for (number, y) in [210, 320].into_iter().enumerate() {
            show.push(if number == chosen {
                piece(PHONE, Area(960, 1132, 1328, 1234), (LEFT + 24, TOP + y - 51))
            } else {
                piece(PHONE, Area(578, 1118, 942, 1212), (LEFT + 26, TOP + y - 47))
            });
            show.push(title(number, y));
        }
        show.extend([band([0, 0, 0, 120], 440, 524), title(42 + chosen, 482)]);
        phone([show])
    };
    let list = |title, mails: &[(usize, &str, &str)], keys| {
        let mut show = vec![paper(478)];
        show.extend(heading(0, title));
        for (number, &(contact, subject, date)) in (0..).zip(mails) {
            let y = 120 + 74 * number;
            show.extend([
                piece(PHONE, Area(618, 582, 652, 610), (LEFT + 10, TOP + y - 14)),
                say(words(contact), DARK, 56, y),
                say(plain(date), DATE, 404, y),
                say(plain(subject), SUBJECT, 56, y + 30),
                band(RULE, y + 50, y + 51),
            ]);
        }
        phone([show, keys])
    };
    let letter = |keys| {
        let subject = [say(plain("Re: Akiba"), DARK, 20, 120), band(RULE, 146, 147)];
        phone([vec![paper(478)], heading(0, DARU), subject.into(), keys])
    };
    let received =
        [(MAYURI, "Tutturu", "7/28"), (DARU, "Re: Akiba", "7/28"), (101, "Nyan nyan!", "7/29"), (97, "…", "7/30")];
    let flying = |index| {
        let envelope = piece(PHONE, Area(2240, 1336, 2332, 1406), (LEFT + 162, TOP + 196));
        phone([notice(&[(index, 312)]), vec![envelope]])
    };
    let mut screens = vec![
        boxes(0),
        boxes(1),
        list(40, &received, keys(None, None)),
        list(39, &[received[1], received[0]], keys(Some(55), None)),
        phone([vec![paper(478)], heading(0, 0), vec![say(words(2), SENTENCE, WIDE / 2, 280)]]),
        letter(keys(Some(10), Some(11))),
        letter(keys(Some(54), Some(55))),
    ];
    screens.extend([14, 80, 12, 9].map(flying));
    if !edition.is_english() {
        // The English version says the same as above.
        screens.push(flying(20));
    }
    screens
}

fn settings() -> Vec<Layout> {
    // Each setting has a line that explains it.
    let menu = |chosen: usize| {
        let mut show = vec![band([240, 240, 244, 255], 124, 524), strip(1058, 1136)];
        show.extend((0..5).flat_map(|number| row(4 + number, 152 + 46 * number as i32, number == chosen)));
        show.extend([band([210, 214, 226, 255], 392, 524), sentence(45 + chosen, 444)]);
        phone([show])
    };
    let mut vibration = vec![paper(478)];
    vibration.extend(heading(1, 7));
    vibration.extend((0..4).flat_map(|number| row(23 + number, 124 + 46 * number as i32, number == 1)));
    vibration.push(sentence(50, 360));
    let vibration = phone([vibration, keys(Some(79), Some(22))]);
    (0..5).map(menu).chain([vibration]).chain([52, 53].map(|index| phone([notice(&[(index, 246)])]))).collect()
}

fn ringtones() -> Vec<Layout> {
    const RINGTONES: [usize; 11] = [27, 28, 29, 30, 31, 32, 33, 56, 57, 58, 59];
    let list = |title, first: usize| {
        let lines = (0..).zip(&RINGTONES[first..first + 8]);
        let rows = lines.flat_map(|(number, &index)| row(index, 118 + 46 * number, number == 0));
        phone([vec![paper(478)], heading(1, title), rows.collect(), keys(Some(21), Some(22))])
    };
    let done = [34, 51].map(|index| phone([notice(&[(index, 280)])]));
    [list(5, 0), list(6, 3)].into_iter().chain(done).collect()
}

fn wallpapers() -> Vec<Layout> {
    const WALLPAPERS: [usize; 17] = [60, 77, 78, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74];
    let one = |(number, index)| {
        let show = vec![wallpaper(number), band([0, 0, 0, 170], 432, 478), title(index, 455)];
        phone([show, keys(Some(76), Some(22))])
    };
    (0..).zip(WALLPAPERS).map(one).chain([phone([notice(&[(75, 280)])])]).collect()
}

fn contacts() -> Vec<Layout> {
    const CONTACTS: [usize; 11] = [MAYURI, DARU, 87, 89, 91, 93, 97, 99, 101, 105, 107];
    let list = |first: usize| {
        let lines = (0..).zip(&CONTACTS[first..first + 9]);
        let rows = lines.flat_map(|(number, &index)| row(index, 118 + 46 * number, number == 0));
        phone([vec![paper(524)], heading(2, 41), rows.collect()])
    };
    let empty = phone([vec![paper(524)], heading(2, 41), vec![say(words(3), SENTENCE, WIDE / 2, 300)]]);
    vec![list(0), list(2), empty]
}

fn calls(edition: Edition) -> Vec<Layout> {
    let call = |(index, contact)| {
        let bell = piece(PHONE, Area(2248, 1440, 2320, 1532), (LEFT + 174, TOP + 184));
        phone([notice(&[(index, 300), (contact, 334)]), vec![bell]])
    };
    let calls = [(81, MAYURI), (18, MAYURI), (13, DARU), (17, DARU)].map(call);
    // The English version has the same word for a call from someone and for a call to someone.
    let to_someone = (!edition.is_english()).then(|| call((15, DARU)));
    let question = vec![say(words(86), SENTENCE, WIDE / 2, 280)];
    let network = piece(PHONE, Area(496, 1292, 830, 1346), (LEFT + 42, TOP + 250));
    let silent = piece(PHONE, Area(832, 1284, 1232, 1348), (LEFT + 8, TOP + 430));
    let others = [
        phone([vec![paper(478)], heading(2, DARU), question, keys(Some(16), Some(39))]),
        phone([vec![band([20, 24, 30, 255], 46, 524), network]]),
        phone([vec![wallpaper(0), band([0, 0, 0, 150], 400, 524), silent]]),
    ];
    calls.into_iter().chain(to_someone).chain(others).collect()
}

/// The letters of a mail, and the width of its lines in pixels.
pub const MAIL: (Look, u32) = (Look::new(0.68, BLACK).lines(40), 794);

/// The phone seen from closer, without its sides nor its bottom.
pub(super) mod near {
    use super::*;

    pub const PHONE: &str = "system/PHONE2";
    pub const SIZE: (i32, i32) = (1078, 606);
    /// Left and right of what it shows, and bottom of its first bar.
    pub const LEFT: i32 = 120;
    pub const RIGHT: i32 = 958;
    pub const TOP: i32 = 74;

    pub fn body(height: i32) -> impl Iterator<Item = Item> {
        // The sides go on as far as needed.
        (0..height).step_by(900).map(|top| piece(PHONE, Area(416, 0, 1494, 900), (0, top)))
    }

    pub fn bar() -> Item {
        piece(PHONE, Area(0, 1082, 832, 1154), (LEFT + 3, 0))
    }
}

/// A mail, whose text has some number of lines.
pub fn mail(mail: &Mail, lines: usize) -> Layout {
    const FACT: Look = Look::new(0.62, BLACK);
    /// Top of the text.
    const TEXT: i32 = 292;
    // The labels: the time, “from”, “to” and the subject.
    let label = |number: i32, y: i32| {
        piece(PHONE, Area(2240, 1013, 2278, 1053).moved(39 * number, 0), (near::LEFT + 20, y - 20))
    };
    let height = near::SIZE.1.max(TEXT + MAIL.0.line * lines as i32);
    let left = near::LEFT + 74;
    let (month, day, hour, minute) = (mail.date / 100, mail.date % 100, mail.time / 100, mail.time % 100);
    let mut show: Vec<_> = near::body(height).collect();
    show.extend([
        Item::Fill([244, 244, 248, 255], Area(near::LEFT, near::TOP, near::RIGHT, height)),
        near::bar(),
        Item::Fill([226, 226, 234, 255], Area(near::LEFT, near::TOP, near::RIGHT, 246)),
        Item::Fill([190, 60, 50, 255], Area(near::LEFT, 246, near::RIGHT, 248)),
        label(if mail.is_sent { 2 } else { 1 }, 106),
        text([words(mail.contact)], FACT, (left, 106)),
        label(0, 160),
        text([plain(format!("2010/{month:02}/{day:02} {hour:02}:{minute:02}"))], FACT, (left, 160)),
        label(3, 214),
        text([words(mail.subject)], FACT, (left, 214)),
        paragraph(words(mail.text), MAIL.0, (near::LEFT + 22, TEXT), MAIL.1),
    ]);
    Layout::new(show).sized(near::SIZE.0, height)
}
