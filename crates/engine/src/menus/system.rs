//! The menus around the story, from the title of the game to its help.

use super::*;

/// The pictures of the album, 725 × 206 pixels apart, with the part that a save shows.
const THUMBNAILS: &str = "system/ALBUM_THUM";
/// The keys that work in a menu, in `CHIPS`.
const KEYS_OF_A_LIST: Area = Area(28, 1538, 504, 1578);

pub fn groups(edition: Edition) -> Vec<Group> {
    let menu = |kind, screens| Group { kind, section: Section::Interface, screens };
    vec![
        menu(MenuKind::Title, title()),
        menu(MenuKind::Game, game()),
        menu(MenuKind::Options, options(edition)),
        menu(MenuKind::Saves, saves()),
        menu(MenuKind::Endings, vec![endings(edition)]),
        menu(MenuKind::Album, album(edition)),
        menu(MenuKind::Movies, (0..12).map(movies).collect()),
        menu(MenuKind::Music, (0..4).map(music).collect()),
        menu(MenuKind::Log, vec![log(2..9), log(9..15)]),
        menu(MenuKind::Messages, messages(edition)),
        menu(MenuKind::Route, route(edition)),
        menu(MenuKind::Help, help(edition)),
    ]
}

fn system(index: usize) -> Run {
    string(SYSTEM, index)
}

/// The title screen, then the same with each submenu.
fn title() -> Vec<Layout> {
    const TITLE: &str = "system/TITLE_CHIP";
    // The entry that is open, the top of the lines of its submenu in the picture, and that of the bracket before them.
    let open = |chosen: i32, submenu: &[i32], bracket: (i32, i32)| {
        const LEFT: i32 = 1560;
        const TOP: i32 = 116;
        const STEP: i32 = 84;
        let mut show = vec![background(TITLE)];
        // The entry that is open is drawn in another color, on the right.
        show.extend((0..4).map(|entry| {
            let left = if entry == chosen { 2122 } else { 1920 };
            piece(TITLE, Area(left, 50 * entry, left + 200, 50 * entry + 48), (LEFT, TOP + STEP * entry))
        }));
        show.push(piece(TITLE, Area(2324, 0, 2524, 48), (LEFT, TOP + STEP * 4)));
        let middle = TOP + STEP * chosen + 24;
        let count = submenu.len() as i32;
        show.extend((0..).zip(submenu).map(|(line, &top)| {
            let at = middle + (2 * line - count + 1) * 25 - 20;
            piece(TITLE, Area(2242, top, 2496, top + 40), (LEFT - 294, at))
        }));
        let (top, bottom) = bracket;
        show.push(piece(TITLE, Area(2784, top, 2816, bottom), (LEFT - 34, middle - (bottom - top) / 2)));
        Layout::new(show)
    };
    vec![
        Layout::new(vec![background(TITLE), piece(TITLE, Area(140, 1080, 490, 1124), (305, 800))]),
        open(1, &[198, 236], (0, 54)),
        open(2, &[276, 314, 354, 392, 432], (78, 282)),
        open(3, &[510, 548], (0, 54)),
    ]
}

/// The menu that opens during a scene, then what appears over one.
fn game() -> Vec<Layout> {
    /// Middle of the lines of the menu in the picture: an icon, then words.
    const LINES: [i32; 12] = [31, 96, 161, 228, 296, 361, 426, 491, 557, 623, 688, 754];
    let mut menu = vec![Item::Fill([0, 0, 0, 90], WHOLE), piece(CHIPS, Area(1268, 40, 1336, 754), (64, 180))];
    for (number, middle) in (0..).zip(LINES) {
        let to = 230 + 57 * number;
        menu.push(piece(CHIPS, Area(922, middle - 28, 980, middle + 28), (71, to - 28)));
        menu.push(piece(CHIPS, Area(1002, middle - 26, 1264, middle + 26), (150, to - 26)));
    }
    let signs = [
        (Area(1446, 0, 2206, 100), (1160, 40)),
        (Area(72, 408, 256, 486), (60, 60)),
        (Area(436, 144, 560, 184), (1740, 560)),
        (Area(430, 184, 560, 222), (1734, 604)),
        (Area(0, 722, 220, 766), (1400, 1026)),
        (Area(0, 766, 220, 808), (1640, 1026)),
        (Area(1456, 174, 1600, 242), (60, 960)),
    ];
    let signs = signs.map(|(from, to)| piece(CHIPS, from, to)).into();
    [menu, signs].map(|show| Layout::new(show).over(TALK)).into()
}

/// The options, on the pages of a notebook.
fn options(edition: Edition) -> Vec<Layout> {
    const CONFIG: &str = "system/CONFIG";
    /// The choices of the player: their top in the picture, and their width.
    const ON: (i32, i32) = (156, 56);
    const OFF: (i32, i32) = (192, 72);
    let choice = |(top, width): (i32, i32), to| piece(CONFIG, Area(1922, top, 1922 + width, top + 34), to);
    let sheet = |from, left| piece(CONFIG, from, (left, 120));
    let first = vec![
        background(CONFIG),
        sheet(Area(16, 1136, 940, 2012), 24),
        sheet(Area(968, 1136, 1896, 2012), 976),
        choice(ON, (648, 281)),
        choice(OFF, (748, 281)),
        choice(ON, (648, 341)),
        choice(OFF, (748, 341)),
        // Quick saves at a phone trigger, at a scene, never, or at both.
        choice((372, 140), (438, 384)),
        choice((408, 100), (598, 384)),
        choice(OFF, (748, 384)),
        choice((444, 260), (438, 419)),
        // In a window, or on the whole screen.
        piece(CONFIG, Area(1936, 524, 2114, 570), (468, 454)),
        piece(CONFIG, Area(2136, 524, 2314, 570), (668, 454)),
        // Skip what was read, or everything.
        choice((300, 180), (438, 804)),
        choice((336, 60), (668, 804)),
        choice(ON, (1428, 522)),
        choice(OFF, (1608, 522)),
        // How the voices are skipped.
        choice((228, 112), (1428, 582)),
        choice((264, 112), (1608, 582)),
        keys(edition, CONFIG, Area(1372, 1084, 2232, 1128), (1040, 1028), 166),
    ];
    let keyboard = vec![
        background(CONFIG),
        sheet(Area(1926, 1136, 2852, 2012), 24),
        piece(CONFIG, Area(4, 1084, 1148, 1128), (760, 1028)),
    ];
    vec![Layout::new(first), Layout::new(keyboard)]
}

/// What a box shows in the lists of saves.
#[derive(Clone, Copy)]
enum Save {
    Empty,
    Broken,
    /// The chapter, its title, the time played, the date and the picture: its column and its line.
    Of(usize, Option<usize>, &'static str, &'static str, (i32, i32)),
}

/// The saves: eight on each page. Then those that the game makes by itself.
fn saves() -> Vec<Layout> {
    use Save::{Broken, Empty, Of};
    const SAVES: [Save; 13] = [
        Of(108, None, "00:12:40", "2010/07/28 12:54", (0, 0)),
        Of(109, Some(110), "02:31:08", "2010/07/28 19:20", (3, 0)),
        Of(111, Some(112), "05:02:51", "2010/07/29 10:05", (2, 1)),
        Of(113, Some(114), "08:44:12", "2010/08/02 16:33", (1, 1)),
        Of(115, Some(116), "11:20:09", "2010/08/04 21:47", (0, 2)),
        Of(117, Some(118), "14:58:30", "2010/08/09 13:12", (3, 1)),
        Of(119, Some(120), "17:36:44", "2010/08/11 20:01", (0, 3)),
        Of(121, Some(122), "20:15:27", "2010/08/13 19:59", (3, 3)),
        Of(123, Some(124), "23:07:55", "2010/08/14 22:30", (0, 11)),
        Of(125, Some(126), "25:49:03", "2010/08/16 09:41", (3, 5)),
        Of(127, Some(128), "28:12:36", "2010/08/17 18:18", (0, 7)),
        Of(129, Some(130), "28:30:11", "2010/08/17 18:42", (2, 4)),
        Of(131, Some(132), "31:05:20", "2010/08/21 11:56", (0, 18)),
    ];
    const KEYS: Area = Area(1564, 1538, 2264, 1578);
    // Each picture has its own words for an empty box.
    let boxes = |saves: &[Save]| std::array::from_fn(|number| saves.get(number).copied().unwrap_or(Empty));
    let first = boxes(&SAVES[..7]);
    let mut second = boxes(&SAVES[7..]);
    second[6] = Broken;
    let quick = boxes(&[SAVES[2], SAVES[1]]);
    vec![
        list_of_saves("system/SAVEMENU", first, 1, (KEYS, (1180, 1030))),
        list_of_saves("system/LOADMENU", second, 9, (KEYS, (1180, 1030))),
        list_of_saves("system/QLOADMENU", quick, 1, (KEYS_OF_A_LIST, (1400, 1030))),
    ]
}

fn list_of_saves(of: &'static str, saves: [Save; 8], first: i32, keys: (Area, (i32, i32))) -> Layout {
    const TITLE: Look = Look::new(0.56, WHITE);
    const SMALL: Look = Look::new(0.46, BLUE);
    let mut show = vec![background(of)];
    for (number, save) in (0..).zip(saves) {
        let (x, y) = (154 + 826 * (number % 2), 122 + 202 * (number / 2));
        let left = x + 276;
        let place = [system(11), plain((first + number).to_string())];
        show.push(piece(of, Area(1920, 0, 2712, 170), (x - 2, y - 2)));
        let Save::Of(chapter, title, played, date, (column, line)) = save else {
            show.push(piece(of, Area(2714, 0, 2954, 138), (x + 16, y + 14)));
            show.push(text(place, SMALL, (left, y + 40)));
            show.push(text([system(if matches!(save, Save::Broken) { 5 } else { 6 })], TITLE, (left, y + 84)));
            continue;
        };
        let picture = Area(362 * column + 62, 206 * line + 34, 362 * column + 302, 206 * line + 172);
        show.push(piece(THUMBNAILS, picture, (x + 16, y + 14)));
        show.push(text(place.into_iter().chain([plain("   "), system(chapter)]), SMALL, (left, y + 32)));
        show.extend(title.map(|title| text([system(title)], TITLE, (left, y + 70))));
        show.push(text([system(7), plain(format!(" {played}"))], SMALL, (left, y + 110)));
        show.push(text([system(8), plain(format!(" {date}"))], SMALL, (left, y + 142)));
    }
    show.push(piece(CHIPS, keys.0, keys.1));
    Layout::new(show)
}

/// The endings reached so far.
fn endings(edition: Edition) -> Layout {
    const LIST: &str = "system/CLEARLIST";
    const NAME: Look = Look::new(0.62, WHITE);
    const VALUE: Look = Look::new(0.62, BLUE).right();
    /// Top of each ending in the picture.
    const TOPS: [i32; 6] = [3, 173, 342, 512, 681, 851];
    let mut show = vec![background(LIST)];
    show.extend((0..).zip(TOPS).map(|(number, top)| {
        let to = (152 + 826 * (number % 2), 317 + 202 * (number / 2));
        piece(LIST, Area(1920, top, 2712, top + 170), to)
    }));
    let time = [plain("31"), system(15), plain("  05"), system(13), plain("  20"), system(14)];
    show.extend([
        text([system(12)], NAME, (160, 190)),
        text(time, VALUE, (900, 190)),
        text([system(21)], NAME, (1000, 190)),
        text([plain("6"), system(18), plain("6")], VALUE, (1760, 190)),
        text([system(22)], NAME, (160, 250)),
        text([plain("154"), system(18), words_of_the_glossary(edition)], VALUE, (900, 250)),
        text([system(23)], NAME, (1000, 250)),
        text([plain("92"), system(16), plain("5"), system(17)], VALUE, (1760, 250)),
        piece(CHIPS, Area(1564, 1706, 1920, 1746), (1520, 1030)),
    ]);
    Layout::new(show)
}

/// The pictures already seen, then one of them.
fn album(edition: Edition) -> Vec<Layout> {
    const ALBUM: &str = "system/ALBUM";
    /// Those that the player did not see yet.
    const UNSEEN: [i32; 3] = [6, 7, 10];
    let mut show = vec![background(ALBUM)];
    show.extend((0..12).map(|number| {
        let (column, line) = (number % 4, number / 4);
        let (x, y) = ([178, 582, 982, 1390][column as usize], [148, 390, 628][line as usize]);
        if UNSEEN.contains(&number) {
            return piece(ALBUM, Area(1920, 552, 2284, 760), (x - 1, y - 2));
        }
        // 362.5 pixels from one to the next.
        let (left, top) = (column * 725 / 2, 206 * line);
        piece(THUMBNAILS, Area(left, top, left + 360, top + 204), (x, y))
    }));
    show.push(keys(edition, CHIPS, Area(1564, 1580, 2216, 1620), (1230, 1030), 100));
    let one = vec![keys(edition, CHIPS, Area(28, 1622, 948, 1662), (960, 1030), 90)];
    vec![Layout::new(show), Layout::new(one).over(TALK)]
}

/// The movies: the one that is chosen shows above the list.
fn movies(chosen: i32) -> Layout {
    const MOVIES: &str = "system/MOVMENU";
    const NAME: Look = Look::new(0.6, WHITE);
    const NUMBER: Look = Look::new(0.6, BLUE);
    // The list has eight lines.
    let first = if chosen < 8 { 0 } else { 4 };
    let line = |number: i32| 611 + 42 * number;
    // Two on each line of the picture, then the last ones at its bottom left.
    let (left, top) = match chosen {
        10 | 11 => (1 + 533 * (chosen - 10), 1237),
        _ => (2009 + 532 * (chosen % 2), 37 + 300 * (chosen / 2)),
    };
    let mut show = vec![
        background(MOVIES),
        piece(MOVIES, Area(left, top, left + 530, top + 297), (826, 256)),
        piece(MOVIES, Area(360, 1082, 1780, 1124), (360, line(chosen - first) - 21)),
    ];
    for number in 0..8 {
        let movie = first + number;
        show.push(text([plain(format!("{:02}", movie + 1))], NUMBER, (380, line(number))));
        show.push(text([system(133 + movie as usize)], NAME, (460, line(number))));
    }
    show.push(piece(CHIPS, KEYS_OF_A_LIST, (1400, 1030)));
    Layout::new(show)
}

/// The music, with one of the ways to play it.
fn music(way: i32) -> Layout {
    const MUSIC: &str = "system/MUSIC";
    const HEAD: Look = Look::new(0.5, BLUE);
    const TRACK: Look = Look::new(0.56, WHITE);
    /// Left of the number, of the title and of the artist, and right of the length.
    const COLUMNS: [i32; 4] = [376, 500, 1120, 1780];
    let [number, title, artist, length] = COLUMNS;
    let mut show = vec![
        background(MUSIC),
        piece(MUSIC, Area(360, 1082, 1780, 1124), (360, 256)),
        text([system(145)], HEAD, (number, 236)),
        text([system(147)], HEAD, (title, 236)),
        text([system(149)], HEAD, (artist, 236)),
        text([system(146)], HEAD.right(), (length, 236)),
    ];
    for track in 0..15 {
        let y = 277 + 421 * track as i32 / 10;
        show.push(text([plain(format!("{:02}", track + 1))], TRACK, (number, y)));
        show.push(text([system(152 + 3 * track)], TRACK, (title, y)));
        show.push(text([system(153 + 3 * track)], TRACK, (artist, y)));
        show.push(text([system(151 + 3 * track)], TRACK.right(), (length, y)));
    }
    show.extend([
        piece(MUSIC, Area(1980, 120, 2600, 220), (640, 124)),
        piece(MUSIC, Area(2036, 2, 2160, 34), (450, 150)),
        piece(CHIPS, Area(1564, 1622, 2440, 1662), (1010, 1030)),
        piece(MUSIC, Area(1992, 291 + 24 * way, 2144, 315 + 24 * way), (1650, 155)),
    ]);
    Layout::new(show)
}

/// The log: what was said, and the start of each chapter.
fn log(chapters: std::ops::Range<usize>) -> Layout {
    const LOG: &str = "system/BACKLOG";
    const SCRIPT: &str = "MACROSYS";
    const SAID: Look = Look::new(0.72, WHITE);
    let mut show = vec![piece(LOG, Area(0, 0, 1826, 1080), (0, 0))];
    for (number, chapter) in (0..).zip(chapters) {
        let lines = (0..).zip([0, chapter, 1]);
        show.extend(
            lines.map(|(line, index)| text([string(SCRIPT, index)], SAID, (400, 178 + 124 * number + 42 * line))),
        );
    }
    show.push(piece(CHIPS, Area(28, 1706, 580, 1746), (1330, 1030)));
    Layout::new(show).over(LAB)
}

/// The lines of a message, then the answers.
type Message = (&'static [usize], &'static [usize]);

/// The messages of the system.
fn messages(edition: Edition) -> Vec<Layout> {
    /// The first ones have the same numbers in every version of the game.
    const FIRST: [Message; 7] = [
        (&[0, 1], &[2, 3]),
        (&[38, 39], &[40, 41]),
        (&[46], &[47, 48]),
        (&[52], &[53, 54]),
        (&[55], &[]),
        (&[56], &[57, 58]),
        (&[64, 63], &[65, 66]),
    ];
    const ENGLISH: &[Message] = &[
        (&[67, 68, 69, 70], &[]),
        (&[75, 76, 77], &[78, 79]),
        (&[80, 81], &[]),
        (&[82, 83, 84], &[85, 86]),
        (&[87, 88], &[]),
        (&[89, 90], &[]),
        (&[91], &[]),
        (&[92], &[]),
        (&[93, 94], &[]),
        (&[95, 96], &[]),
        (&[97, 98], &[]),
        (&[99, 100], &[]),
        (&[101, 102], &[]),
        (&[103, 104], &[]),
        (&[105, 106], &[]),
        (&[107, 108], &[]),
    ];
    const JAPANESE: &[Message] = &[
        (&[67, 68, 69, 70], &[]),
        (&[75, 76, 77], &[78, 79]),
        (&[80, 81], &[]),
        (&[82, 83, 84], &[85, 86]),
        (&[87], &[]),
        (&[88, 89], &[]),
        (&[90], &[]),
        (&[91], &[]),
        (&[92, 93], &[]),
        (&[94, 95], &[]),
        (&[96, 97], &[]),
        (&[98, 99], &[]),
        (&[100, 101], &[]),
        (&[102, 103], &[]),
        (&[104, 105], &[]),
        (&[106, 107], &[]),
    ];
    const CHINESE: &[Message] = &[
        (&[67, 68, 69], &[]),
        (&[73, 74, 75], &[76, 77]),
        (&[78, 79], &[]),
        (&[80, 81, 82], &[83, 84]),
        (&[85], &[]),
        (&[86, 87], &[]),
        (&[88], &[]),
        (&[89], &[]),
        (&[90, 91], &[]),
        (&[92, 93], &[]),
        (&[94, 95], &[]),
        (&[96, 97], &[]),
        (&[100, 101], &[]),
        (&[102, 103], &[]),
        (&[104, 105], &[]),
    ];
    let others = match edition {
        Edition::English => ENGLISH,
        Edition::Japanese => JAPANESE,
        Edition::SimplifiedChinese | Edition::TraditionalChinese => CHINESE,
    };
    let all = FIRST.iter().chain(others);
    all.map(|(lines, answers)| message(MESSAGES, lines, answers, 150)).collect()
}

/// The end of a route.
fn route(edition: Edition) -> Vec<Layout> {
    // What a new entry of the title menu takes. Some lines are empty, but not in every version.
    let lines = if edition.is_english() { 2 } else { 3 };
    let ends = [1, 4, 7, 10, 13, 16].map(|index| vec![index]);
    let entries = (0..4).map(|entry| (18 + entry * lines..18 + (entry + 1) * lines).collect());
    ends.into_iter().chain(entries).map(|lines| message("CLRFLG", &lines, &[], 200)).collect()
}

/// How to use the phone, then the pages of the manual.
fn help(edition: Edition) -> Vec<Layout> {
    let lines = if edition.is_english() { 4 } else { 5 };
    let phone = [0, 1].map(|half| {
        let lines: Vec<_> = (half * lines..(half + 1) * lines).collect();
        message("MACROSYS2", &lines, &[], 150)
    });
    let manual = ["manual/PAGE1", "manual/PAGE2"];
    let keys = || keys(edition, CHIPS, Area(28, 1748, 360, 1786), (1560, 1030), 34);
    phone.into_iter().chain(manual.map(|page| Layout::new(vec![background(page), keys()]))).collect()
}
