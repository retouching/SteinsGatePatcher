use std::fs;

use super::decoder::Decoder;
use super::decoder::notes::Notes;
use super::decoder::writer::Goal;
use super::maker::{self, Recipe, brightness};
use super::picture::{Layout, Picture, chroma};
use super::*;
use crate::image::Image;
use crate::testing::Folder;
use crate::videos::{Images, Span, follow_surface};

/// Numbers that look random and are always the same.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }
}

const RECIPE: Recipe =
    Recipe { size: (192, 136), count: 130, keys: &[40, 90], tint: (10, -10), squares: 0, sound: None };

fn heard(at: std::time::Duration) -> bool {
    at.as_millis() % 1000 < 500
}

/// The light of the last picture of a film, in its middle.
fn light(film: &Film) -> u8 {
    let picture = &film.still().picture;
    picture.planes[0][picture.pitch[0] * film.header().height() / 2 + film.header().width() / 2]
}

/// Changes the bytes of a picture that come after its flags, so that nothing of it can be read.
fn spoil(video: &mut [u8], picture: usize) {
    let word = |at: usize| u32::from_le_bytes(video[at..at + 4].try_into().unwrap()) as usize & !1;
    let start = word(48 + 4 * picture);
    video[start..start + 4].fill(0);
}

#[test]
fn shows_each_picture() {
    let folder = Folder::temporary();
    folder.write("a.bk2", RECIPE.make());
    let mut film = Film::open(&folder.path.join("a.bk2")).unwrap();
    assert_eq!((film.header().width(), film.header().height(), film.header().count()), (192, 136, 130));
    assert!(!film.header().has_sound());
    for number in 0..130 {
        film.advance().unwrap();
        assert_eq!((film.still().number(), light(&film)), (Some(number), brightness(number)));
        let planes = &film.still().picture.planes;
        assert!(planes[0].iter().all(|&level| level == brightness(number)));
        assert!(!film.still().is_damaged());
    }
    let image = film.image(20).unwrap();
    let light = i32::from(brightness(20));
    let [red, green, blue, alpha] = *image.pixels.first_chunk().unwrap();
    assert!(i32::from(red) < light && i32::from(blue) > light, "{red} {green} {blue}");
    assert_eq!((image.width, image.height, alpha), (192, 136, 255));
}

#[test]
fn goes_to_any_picture() {
    let folder = Folder::temporary();
    folder.write("a.bk2", RECIPE.make());
    let mut film = Film::open(&folder.path.join("a.bk2")).unwrap().in_a_hurry();
    let mut dice = Dice(5);
    for _ in 0..60 {
        let number = dice.throw(130);
        film.go_to(number).unwrap();
        assert_eq!((film.still().number(), light(&film)), (Some(number), brightness(number)));
    }
    // From the closest place: a key picture, here, or a picture that was kept.
    film.go_to(70).unwrap();
    let kept = film.still().clone();
    assert_eq!(film.approach(72, None), 2);
    assert_eq!(film.approach(45, None), 6);
    assert_eq!(film.approach(75, Some(&kept)), 5);
    (0..5).for_each(|_| film.advance().unwrap());
    assert_eq!(light(&film), brightness(75));
    assert_eq!(film.approach(95, Some(&kept)), 6);
    assert_eq!(film.approach(60, Some(&kept)), 21);
    film.go_to(70).unwrap();
    assert_eq!(film.approach(70, None), 0);
}

#[test]
fn keeps_pictures_to_go_back() {
    let folder = Folder::temporary();
    folder.write("a.bk2", Recipe { count: 2300, keys: &[], ..RECIPE }.make());
    let path = folder.path.join("a.bk2");
    let mut film = Film::open(&path).unwrap();
    // As a search does: the start, what comes after, then groups that go back.
    let mut look = |number: usize| {
        let gray = film.gray(number as u32).unwrap();
        assert_eq!((gray.width, gray.height, gray.pitch), (192, 136, 192));
        assert_eq!(gray.pixels[136 * 192 - 1], brightness(number), "{number}");
        film.kept.iter().map(|kept| kept.number().unwrap()).collect::<Vec<_>>()
    };
    let kept = look(200);
    assert_eq!(kept, [0, 64, 128, 192]);
    (201..210).chain(150..190).chain([64, 60]).for_each(|number| assert_eq!(look(number), kept));
    // Those that were drawn last stay.
    let kept = look(2299);
    assert_eq!((kept.len(), kept[0], kept[31]), (32, 256, 2240));
    assert_eq!(look(2200), kept);
    assert_eq!(look(70)[30..], [0, 64]);
    assert!(film.gray(2300).is_err());
}

#[test]
fn the_squares_go_to_the_left() {
    let folder = Folder::temporary();
    folder.write("a.bk2", Recipe { count: 45, keys: &[], squares: 45, ..RECIPE }.make());
    let mut film = Film::open(&folder.path.join("a.bk2")).unwrap();
    let mut level = |number: u32, x: usize, y: usize| {
        let gray = film.gray(number).unwrap();
        i32::from(gray.pixels[y * gray.pitch + x]) - i32::from(brightness(number as usize))
    };
    for (x, y) in [(64, 0), (71, 64), (100, 120), (120, 63)] {
        let first = level(0, x, y);
        assert_eq!(first, maker::square(x / 8, y / 8), "{x} {y}");
        assert_eq!([level(2, x, y), level(3, x - 1, y), level(44, x - 14, y)], [first; 3], "{x} {y}");
    }
}

#[test]
fn what_is_on_a_video_can_be_followed() {
    let folder = Folder::temporary();
    let game = crate::testing::game_with_videos(&folder);
    crate::testing::put_squares_in_a_video(&folder);
    let movie = crate::Movie::all(&game).into_iter().find(|movie| movie.name == "imv005").unwrap();
    let mut film = movie.film(crate::Quality::Standard).unwrap();
    let corners = [[900.0, 300.0], [1500.0, 300.0], [1500.0, 750.0], [900.0, 750.0]];
    let span = Span { start: 20, first: 0, last: 44, rate: 30.0 };
    let found = follow_surface(&mut film, span, corners, &crate::Progress::default()).unwrap();
    assert_eq!((found.first, found.last), (0, 44));
    for (row, moves) in [(found.path[0], 6.0), (*found.path.last().unwrap(), -8.0)] {
        for (value, corner) in row.values.iter().zip(corners.as_flattened()).step_by(2) {
            assert!((value - corner - 15.0 * moves).abs() < 1.0, "{row:?}");
        }
    }
}

#[test]
fn the_thumbnail_shows_something() {
    let folder = Folder::temporary();
    folder.write("a.bk2", RECIPE.make());
    let mut film = Film::open(&folder.path.join("a.bk2")).unwrap();
    // These pictures have nothing in them: it is the first one.
    let image = film.thumbnail((96, 500)).unwrap();
    assert_eq!((image.width, image.height), (96, 68));
    let light = |image: &Image| {
        let greens = image.pixels.chunks(4).map(|pixel| usize::from(pixel[1]));
        greens.sum::<usize>() / (image.width * image.height)
    };
    assert!(light(&image).abs_diff(brightness(0).into()) < 10, "{}", light(&image));
    // It is never larger than the video.
    let image = film.thumbnail((1000, 1000)).unwrap();
    assert_eq!((image.width, image.height), (192, 136));

    // Any other one can be small too.
    film.go_to(33).unwrap();
    let image = film.small((500, 34));
    assert_eq!((image.width, image.height), (48, 34));
    assert!(light(&image).abs_diff(brightness(33).into()) < 10, "{}", light(&image));
}

#[test]
fn a_damaged_picture_keeps_the_one_before() {
    let folder = Folder::temporary();
    let mut video = RECIPE.make();
    spoil(&mut video, 20);
    folder.write("a.bk2", video);
    let mut film = Film::open(&folder.path.join("a.bk2")).unwrap();
    film.go_to(20).unwrap();
    assert_eq!((light(&film), film.still().is_damaged()), (brightness(19), true));
    film.go_to(39).unwrap();
    assert!(film.still().is_damaged());
    film.go_to(45).unwrap();
    assert_eq!((light(&film), film.still().is_damaged()), (brightness(45), false));
}

#[test]
fn refuses_what_is_not_a_video() {
    let folder = Folder::temporary();
    let reason = |bytes: &[u8]| {
        folder.write("a.bk2", bytes);
        match Film::open(&folder.path.join("a.bk2")) {
            Err(Error::BadGameFile { file, reason }) => {
                assert_eq!(file, "a.bk2");
                reason
            }
            Err(error) => panic!("{error}"),
            Ok(_) => String::new(),
        }
    };
    let video = RECIPE.make();
    assert_eq!(reason(&video), "");
    assert_eq!(reason(&video[..video.len() - 1]), "wrong table of the pictures");
    assert_eq!(reason(&video[..60]), "the file is cut short");
    assert_eq!(reason(b""), "the file is cut short");
    assert_eq!(reason(&[b"KB2n", &video[4..]].concat()), "not a Bink 2 video of the game");
    assert!(matches!(Film::open(&folder.path.join("b.bk2")), Err(Error::Io { .. })));
}

#[test]
fn reads_the_sound() {
    let folder = Folder::temporary();
    let path = folder.path.join("a.bk2");
    folder.write("a.bk2", RECIPE.make());
    assert!(Sound::open(&path).unwrap().is_none());

    let video = Recipe { sound: Some(heard), ..RECIPE }.make();
    folder.write("a.bk2", &video);
    let mut film = Film::open(&path).unwrap();
    film.go_to(129).unwrap();
    assert_eq!(light(&film), brightness(129));
    let mut loading = Sound::open(&path).unwrap().unwrap();
    let sound = loading.sound().clone();
    // 130 pictures last 4.3 seconds.
    assert_eq!((sound.rate, sound.channels, sound.length.div_ceil(48_000)), (48_000, 2, 5));
    assert!(sound.length as f64 / 48_000.0 >= film.header().duration().as_secs_f64());
    assert_eq!((sound.loaded(), sound.at(0), sound.mono(0..10)), (0, None, None));
    assert!(loading.read_on());
    assert_eq!(sound.loaded(), 48_000);
    assert!(sound.mono(47_000..48_000).is_some() && sound.mono(47_000..48_001).is_none());
    while loading.read_on() {}
    assert_eq!((sound.loaded(), sound.damaged()), (sound.length, 0));
    assert_eq!(sound.at(sound.length), Some([0.0; 2]));
    let loudest = |from: usize| {
        let sound = sound.mono(48 * from..48 * (from + 300)).unwrap();
        sound.into_iter().fold(0.0f32, |loudest, level| loudest.max(level.abs()))
    };
    for second in [0, 1, 2, 3] {
        assert!((0.1..0.9).contains(&loudest(1000 * second + 100)), "{second} {}", loudest(1000 * second + 100));
        assert!(loudest(1000 * second + 600) < 0.001, "{second}");
    }
}

#[test]
fn a_damaged_sound_is_silent_where_it_is() {
    let folder = Folder::temporary();
    let mut video = Recipe { keys: &[], sound: Some(|_| true), ..RECIPE }.make();
    // The table is longer by the track. The picture 33 comes at 1.1 seconds.
    let word = |at: usize| u32::from_le_bytes(video[at..at + 4].try_into().unwrap()) as usize & !1;
    let packet = (33..).map(|picture| word(60 + 4 * picture)).find(|&at| word(at) > 4).unwrap();
    let size = word(packet);
    video[packet + 8..packet + 4 + size].fill(255);
    folder.write("a.bk2", video);
    let sound = Sound::read(&folder.path.join("a.bk2")).unwrap().unwrap();
    assert_eq!(sound.damaged(), 1);
    let silent = |sound: &[f32]| sound.iter().filter(|level| level.abs() < 1e-4).count();
    let around = silent(&sound.mono(48_000..2 * 48_000).unwrap());
    assert!((1800..4000).contains(&around), "{around}");
    assert!(silent(&sound.mono(2 * 48_000..3 * 48_000).unwrap()) < 1000);
}

/// The part of the planes that is drawn.
fn drawn<'a>(layout: &Layout, picture: &'a Picture) -> Vec<&'a [u8]> {
    let size = |plane: usize| picture.pitch[plane] * (layout.drawn_height >> chroma(plane));
    picture.planes.iter().enumerate().map(|(plane, data)| &data[..size(plane).min(data.len())]).collect()
}

/// The packet of a picture that looks like nothing.
fn some_picture(dice: &mut Dice, layout: &Layout) -> Vec<u8> {
    // The low quantisers and the short codes are the most common ones in a real picture.
    let ones = 1 + dice.throw(7);
    let mut packet: Vec<u8> = (0..1000 + dice.throw(30_000))
        .map(|_| (0..8).fold(0, |byte, bit| byte | u8::from(dice.throw(8) < ones) << bit))
        .collect();
    packet[..4].copy_from_slice(&(dice.throw(1 << 31) as u32 | 1 << 13).to_le_bytes());
    for slice in 1..layout.slices.len() {
        let at = layout.head() + dice.throw(packet.len() / 2);
        packet[4 * slice..][..4].copy_from_slice(&(at as u32).to_le_bytes());
    }
    packet
}

#[test]
fn draws_what_the_rules_say() {
    let mut dice = Dice(1);
    let mut drawings = 0;
    for turn in 0..200 {
        let (width, height) = [(40, 40), (96, 70), (64, 144), (33, 260)][turn % 4];
        let alpha = turn % 5 == 0;
        let setup = Setup { width, height, flags: dice.throw(4) as u32, alpha };
        let layout = Layout::new(&setup);
        let mut decoder = Decoder::new(setup);
        decoder.is_shared = turn % 3 == 0;
        let mut before = decoder.blank();
        let mut other = before.clone();
        for number in 0..6 {
            let packet = some_picture(&mut dice, &layout);
            let is_key = number == 0 || dice.throw(4) == 0;
            let expected = plain::decode(&setup, &packet, is_key, &other);
            let result = decoder.decode(&packet, is_key, &before.clone(), &mut before);
            assert_eq!(result.is_ok(), expected.is_ok(), "{turn} {number}");
            let Ok((picture, _)) = expected else { break };
            assert!(drawn(&layout, &before) == drawn(&layout, &picture), "{turn} {number}");
            other = picture;
            drawings += 1;
        }
    }
    assert!(drawings > 100, "{drawings}");
}

/// A drawing of a few pixels, or of many, somewhere in a picture.
fn some_ink(dice: &mut Dice, layout: &Layout, (width, height): (usize, usize)) -> Option<Ink> {
    let (left, top) = (dice.throw(width), dice.throw(height));
    let size = (1 + dice.throw(width - left), 1 + dice.throw(height - top));
    let colors: [[u8; 4]; 3] = std::array::from_fn(|_| {
        // The hardest thing to write goes from black to white.
        std::array::from_fn(|_| [0, 255, dice.throw(256) as u8][dice.throw(3)])
    });
    let pixels = (0..size.0 * size.1).flat_map(|_| colors[dice.throw(3)]).collect();
    Ink::new(layout, &Image { width: size.0, height: size.1, pixels }, (left, top))
}

/// Whatever the official pictures and what goes above them, the game shows what the writer has drawn.
#[test]
fn draws_what_it_writes() {
    let mut dice = Dice(3);
    let (mut written, mut official) = (0, 0);
    for turn in 0..400 {
        let (width, height) = [(40, 40), (96, 70), (64, 144), (33, 260)][turn % 4];
        let setup = Setup { width, height, flags: dice.throw(4) as u32, alpha: turn % 5 == 0 };
        let layout = Layout::new(&setup);
        let mut decoder = Decoder::new(setup);
        let mut notes = Notes::new(&decoder);
        let (mut before, mut shown) = (decoder.blank(), decoder.blank());
        let (mut own, mut to) = (decoder.blank(), decoder.blank());
        let mut read = own.clone();
        let mut is_changed = vec![false; layout.mb_cols * layout.mb_rows];
        for number in 0..8 {
            let packet = some_picture(&mut dice, &layout);
            let is_key = number == 0 || dice.throw(5) == 0;
            if decoder.draw(&packet, is_key, &before, &mut shown, Some(&mut notes)).is_err() {
                break;
            }
            let ink = if dice.throw(2) == 0 { some_ink(&mut dice, &layout, (width, height)) } else { None };
            let is_official = ink.is_none() && (is_key || !is_changed.contains(&true));
            let (is_still, stays) = (dice.throw(2) == 0, dice.throw(2) == 0);
            let goal =
                Goal { packet: &packet, is_key, official: &shown, from: &own, ink: ink.as_ref(), is_still, stays };
            let packet = decoder.rewrite(&goal, &mut notes, &mut to, &mut is_changed).unwrap();
            let (picture, _) = plain::decode(&setup, &packet, is_key, &read).unwrap();
            assert!(drawn(&layout, &picture) == drawn(&layout, &to), "{turn} {number}");
            if is_official {
                assert!(
                    !is_changed.contains(&true) && drawn(&layout, &to) == drawn(&layout, &shown),
                    "{turn} {number}"
                );
                official += 1;
            }
            read = picture;
            std::mem::swap(&mut own, &mut to);
            std::mem::swap(&mut before, &mut shown);
            written += 1;
        }
    }
    assert!(written > 300 && official > 50, "{written} {official}");
}

#[test]
fn a_damaged_file_never_stops_the_program() {
    let folder = Folder::temporary();
    let path = folder.path.join("a.bk2");
    let video = Recipe { size: (64, 136), count: 12, keys: &[6], tint: (3, 4), sound: Some(heard), ..RECIPE }.make();
    let mut dice = Dice(2);
    let mut opened = 0;
    for _ in 0..300 {
        let mut damaged = video.clone();
        match dice.throw(4) {
            0 => damaged.truncate(dice.throw(video.len())),
            1 => (0..3).for_each(|_| damaged[dice.throw(120)] = dice.throw(256) as u8),
            _ => (0..40).for_each(|_| damaged[120 + dice.throw(video.len() - 120)] = dice.throw(256) as u8),
        }
        fs::write(&path, damaged).unwrap();
        let Ok(mut film) = Film::open(&path) else { continue };
        // A wrong header can say anything of the pictures.
        (0..film.header().count().min(20)).for_each(|_| film.advance().unwrap());
        let _ = Sound::read(&path);
        opened += 1;
    }
    assert!(opened > 100, "{opened}");
}
