//! Checks on the videos of the installed game. See `game_tests.rs` of the crate.
//! `sums.txt` tells what they are: folder, name, bytes of the file, pictures, sum of the first pictures, sum of all of
//! them, samples of a channel, loudness. The sums come from what the library of the game draws.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, thread};

use super::picture::{Layout, Picture, chroma};
use super::{Above, Film, Rewriter, open, plain};
use crate::game_tests::the_game;
use crate::{Image, Movie, Quality};

const SUMS: &str = include_str!("sums.txt");
/// Pictures in the first sum. Without `--release`, the test stops there: all of them would take minutes.
const FIRST_ONES: usize = 60;

/// Does something with each video in both sizes, the longest ones first, several at a time.
fn for_each_video(check: impl Fn(&Movie, Quality, Option<&[&str]>) + Sync) {
    let lines: Vec<Vec<_>> = SUMS.lines().map(|line| line.split_whitespace().collect()).collect();
    let mut videos = Vec::new();
    for movie in Movie::all(&the_game()) {
        for (quality, folder) in [(Quality::Standard, "1280x720"), (Quality::High, "1920x1080")] {
            let size = fs::metadata(movie.path(quality).unwrap()).unwrap().len();
            // The files are not the same in all the versions of the game.
            let known = |line: &&Vec<&str>| line[..3] == [folder, movie.name, &size.to_string()];
            videos.push((size, movie.clone(), quality, lines.iter().find(known)));
        }
    }
    assert_eq!(videos.len(), 66);
    println!("{} of the 66 videos are in the table", videos.iter().filter(|video| video.3.is_some()).count());
    videos.sort_by_key(|video| std::cmp::Reverse(video.0));
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, |count| (count.get() / 2).clamp(1, 8));
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((_, movie, quality, line)) = videos.get(next.fetch_add(1, Ordering::Relaxed)) {
                    check(movie, *quality, line.map(Vec::as_slice));
                }
            });
        }
    });
}

/// Adds the planes of a picture to a sum.
fn fold(sum: u64, picture: &Picture, (width, height): (usize, usize)) -> u64 {
    let mix = |sum: u64, value: u64| {
        let sum = (sum ^ value).wrapping_mul(0x100_0000_01b3);
        sum ^ sum >> 32
    };
    picture.planes.iter().enumerate().filter(|(_, data)| !data.is_empty()).fold(sum, |sum, (plane, data)| {
        let rows = data.chunks(picture.pitch[plane]).take(height >> chroma(plane));
        let words = rows.flat_map(|row| row[..width >> chroma(plane)].as_chunks().0);
        mix(sum, words.fold(START, |sum, &word| mix(sum, u64::from_le_bytes(word))))
    })
}

const START: u64 = 0xcbf2_9ce4_8422_2325;

#[test]
#[ignore = "needs the game"]
fn the_videos_look_as_in_the_game() {
    for_each_video(|movie, quality, line| {
        let mut film = movie.film(quality).unwrap();
        let (size, count) = ((film.header().width(), film.header().height()), film.header().count());
        assert_eq!(size, if quality == Quality::High { (1920, 1080) } else { (1280, 720) }, "{}", movie.name);
        let last = if cfg!(debug_assertions) { FIRST_ONES.min(count) } else { count };
        let (mut sum, mut first) = (START, START);
        for number in 0..last {
            film.advance().unwrap();
            assert!(!film.still().is_damaged(), "{} {number}", movie.name);
            sum = fold(sum, &film.still().picture, size);
            if number < FIRST_ONES {
                first = sum;
            }
        }
        if let Some(line) = line {
            assert_eq!(line[3], count.to_string(), "{}", movie.name);
            assert_eq!(line[4], format!("{first:016x}"), "{}", movie.name);
            assert!(last < count || line[5] == format!("{sum:016x}"), "{}", movie.name);
        }
    });
}

/// A white square on some pictures of each video. The rules alone, without the code that writes, find the square there,
/// and the official pictures everywhere else.
#[test]
#[ignore = "needs the game"]
fn something_can_be_written_on_each_video() {
    const WITH: std::ops::Range<usize> = 6..18;
    const LAST: usize = 24;
    const PLACE: (usize, usize) = (500, 300);
    const SIDE: usize = 150;
    /// How far around it the macroblocks change too.
    const AROUND: usize = 40;
    for_each_video(|movie, quality, _| {
        let path = movie.path(quality).unwrap();
        let (mut film, mut official) = (movie.film(quality).unwrap(), open(path).unwrap());
        let (setup, size) = (official.header.setup, (film.header().width(), film.header().height()));
        let mut rewriter = Rewriter::open(path).unwrap();
        let ink = rewriter.ink(&Image { width: SIDE, height: SIDE, pixels: vec![255; 4 * SIDE * SIDE] }, PLACE);
        let mut shown = Picture::new(&Layout::new(&setup), setup.alpha);
        for number in 0..LAST.min(film.header().count()) {
            let ink = ink.as_ref().filter(|_| WITH.contains(&number));
            let above = Above { ink, is_still: number > WITH.start, stays: WITH.contains(&(number + 1)) };
            let packet = rewriter.advance(above).unwrap().unwrap_or_else(|| {
                let mut packet = Vec::new();
                official.picture(number, &mut packet).unwrap();
                packet
            });
            let (picture, _) = plain::decode(&setup, &packet, film.header().is_key(number), &shown).unwrap();
            film.advance().unwrap();
            let wanted = &film.still().picture;
            let (mut inside, mut outside) = (Vec::new(), Vec::new());
            for y in 0..size.1 {
                for x in 0..size.0 {
                    let far =
                        |at: usize, start: usize| start.saturating_sub(at).max(at.saturating_sub(start + SIDE - 1));
                    let far = far(x, PLACE.0).max(far(y, PLACE.1));
                    let at = y * picture.pitch[0] + x;
                    let [light, wanted] = [picture.planes[0][at], wanted.planes[0][at]];
                    if far == 0 && ink.is_some() {
                        inside.push(light.abs_diff(255));
                    } else if far > AROUND || ink.is_none() {
                        outside.push(light.abs_diff(wanted));
                    }
                }
            }
            let error = |all: &[u8]| {
                let squares: u64 = all.iter().map(|&gap| u64::from(gap).pow(2)).sum();
                squares as f64 / all.len().max(1) as f64
            };
            let (inside, outside) = (error(&inside), error(&outside));
            assert!(inside < 12.0 && outside < 2.0, "{} {number}: {inside} {outside}", movie.name);
            assert!(number >= WITH.start || outside == 0.0, "{} {number}", movie.name);
            shown = picture;
        }
    });
}

#[test]
#[ignore = "needs the game"]
fn the_videos_sound_as_in_the_game() {
    for_each_video(|movie, quality, line| {
        let Some(sound) = movie.sound(quality).unwrap() else {
            assert!(line.is_none_or(|line| line[6] == "0"), "{}", movie.name);
            return;
        };
        assert_eq!((sound.damaged(), sound.loaded()), (0, sound.length), "{}", movie.name);
        if let Some(line) = line {
            let levels = (0..sound.length).flat_map(|place| sound.at(place).unwrap());
            let squares: f64 = levels.map(|level| f64::from(level).powi(2)).sum();
            let loudness = (squares / (2 * sound.length) as f64).sqrt();
            assert_eq!(line[6], sound.length.to_string(), "{}", movie.name);
            assert!((loudness - line[7].parse::<f64>().unwrap()).abs() < 0.003, "{} {loudness}", movie.name);
        }
    });
}

#[test]
#[ignore = "needs the game"]
fn every_video_has_a_thumbnail() {
    for_each_video(|movie, quality, _| {
        let image = movie.film(quality).unwrap().thumbnail((320, 320)).unwrap();
        assert_eq!((image.width, image.height), (320, 180));
        let greens = || image.pixels.chunks(4).map(|pixel| pixel[1]);
        let spread = greens().max().unwrap() - greens().min().unwrap();
        assert!(spread > 10, "{}", movie.name);
    });
}

/// One picture alone, wherever it is, is the same as after all those before it.
#[test]
#[ignore = "needs the game"]
fn a_picture_of_a_video_can_be_read_alone() {
    let movies = Movie::all(&the_game());
    let movie = movies.iter().find(|movie| movie.name == "op2").unwrap();
    let mut played = movie.film(Quality::Standard).unwrap();
    for number in [5, 150, 151, 260] {
        let mut alone = Film::open(movie.path(Quality::Standard).unwrap()).unwrap().in_a_hurry();
        alone.go_to(number).unwrap();
        while played.still().number() != Some(number) {
            played.advance().unwrap();
        }
        assert!(alone.still().picture == played.still().picture, "{number}");
    }
}
