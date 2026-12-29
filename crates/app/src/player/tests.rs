//! The player on the small videos of the tests, with outputs that are plugged in and taken away. They are played for
//! real, so each test takes a few seconds.

use std::any::Any;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, sleep};
use std::time::Instant;

use sgp_engine::testing::{self, Folder};
use sgp_engine::{Movie, Quality};

use super::*;
use crate::card::Output;

const MS: Duration = Duration::from_millis(1);
/// Where the table of the pictures is, in the file of the video that has a sound.
const TABLE: usize = 60;

/// The outputs of a false computer. The usual one is the first.
#[derive(Clone, Default)]
struct Desk(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    outputs: Vec<&'static str>,
    /// Each output that was opened.
    opened: Vec<&'static str>,
    playing: Vec<Playing>,
    /// When each block of sound is heard, and how loud it is.
    heard: Vec<(Instant, f32)>,
}

struct Playing {
    output: &'static str,
    is_usual: bool,
    /// The program let it go, or the output went away.
    is_over: Arc<AtomicBool>,
    plug: Plug,
}

/// What the player gets: dropping it stops the sound.
struct Handle(Arc<AtomicBool>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Desk {
    fn with(outputs: &[&'static str]) -> Self {
        let desk = Self::default();
        desk.state().outputs = outputs.to_vec();
        desk
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// Changes the outputs. As on Windows, a sound fails when its output goes away, or when it is on the usual output and
    /// this one is not the same any more.
    fn change(&self, outputs: &[&'static str]) {
        let mut state = self.state();
        state.outputs = outputs.to_vec();
        for playing in &state.playing {
            let is_right = if playing.is_usual {
                outputs.first() == Some(&playing.output)
            } else {
                outputs.contains(&playing.output)
            };
            if !is_right && !playing.is_over.swap(true, Ordering::Relaxed) {
                playing.plug.fail();
            }
        }
    }

    /// The outputs that something plays on.
    fn playing(&self) -> Vec<&'static str> {
        let mut state = self.state();
        state.playing.retain(|playing| !playing.is_over.load(Ordering::Relaxed));
        state.playing.iter().map(|playing| playing.output).collect()
    }
}

impl Cards for Desk {
    fn outputs(&self) -> Result<Vec<Output>, Silence> {
        let about =
            |(rank, name): (usize, &&str)| Output { id: (*name).into(), name: (*name).into(), is_usual: rank == 0 };
        Ok(self.state().outputs.iter().enumerate().map(about).collect())
    }

    fn open(&self, output: Option<&str>, plug: &Plug) -> Result<Box<dyn Any>, Silence> {
        const FRAMES: usize = 480;
        let mut state = self.state();
        let output = match output {
            Some(id) => state.outputs.iter().find(|&&known| known == id),
            None => state.outputs.first(),
        };
        let is_over = Arc::new(AtomicBool::new(false));
        let name = *output.ok_or(Silence::NoOutput)?;
        let is_usual = state.outputs.first() == Some(&name);
        state.opened.push(name);
        state.playing.push(Playing { output: name, is_usual, is_over: is_over.clone(), plug: plug.clone() });
        let (desk, plug, over) = (self.clone(), plug.clone(), is_over.clone());
        thread::spawn(move || {
            let mut next = Instant::now();
            while !over.load(Ordering::Relaxed) {
                // Each block of 10 ms is heard 30 ms later.
                let mut out = [0.0; 2 * FRAMES];
                let heard = (next + 30 * MS).max(Instant::now());
                plug.fill(&mut out, 2, 48_000, heard - Instant::now());
                let loudness = out.iter().fold(0.0f32, |loudest, level| loudest.max(level.abs()));
                desk.state().heard.push((heard, loudness));
                next += 10 * MS;
                sleep(next.saturating_duration_since(Instant::now()));
            }
        });
        Ok(Box::new(Handle(is_over)))
    }
}

/// The small game with its videos.
struct Room {
    _folder: Folder,
    silent: PathBuf,
    loud: PathBuf,
}

impl Room {
    fn new() -> Self {
        let folder = Folder::temporary();
        let movies = Movie::all(&testing::game_with_videos(&folder));
        let path = |name| {
            let movie: &Movie = movies.iter().find(|movie| movie.name == name).unwrap();
            movie.path(Quality::Standard).unwrap().to_owned()
        };
        Self { silent: path("imv005"), loud: path("prologue01"), _folder: folder }
    }
}

fn open(path: &Path, desk: &Desk) -> Player {
    Player::open(path, Arc::new(desk.clone()), || {}).unwrap()
}

fn wait(what: &str, mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what} never happens");
        sleep(2 * MS);
    }
}

/// Waits for the picture that is wished, and looks at its light.
fn picture(player: &mut Player) -> Arc<Shown> {
    let number = player.number();
    wait("the picture", || player.picture().is_some_and(|shown| shown.number == number));
    let shown = player.picture().unwrap();
    if !shown.is_damaged {
        let green = i32::from(shown.pixels[1]);
        let light = i32::from(testing::brightness_of_a_picture(number));
        assert!((green - light).abs() < 12, "{number}: {green} {light}");
    }
    shown
}

/// Follows a video that plays for a while: it never stops nor goes back, whatever happens to its sound.
fn follow(player: &mut Player, time: Duration) -> Vec<(Instant, Duration)> {
    let start = Instant::now();
    let mut places = vec![(start, player.place())];
    while start.elapsed() < time {
        sleep(5 * MS);
        let (now, place) = (Instant::now(), player.place());
        assert!(place >= places[places.len() - 1].1);
        places.push((now, place));
    }
    let (first, last) = (places[0], places[places.len() - 1]);
    // Nothing is lost but the time that a card takes to say that it plays.
    let late = (last.0 - first.0).saturating_sub(last.1 - first.1);
    assert!(late < 200 * MS, "{late:?} late");
    places
}

#[test]
fn plays_to_the_end_and_starts_again() {
    let room = Room::new();
    let mut player = open(&room.silent, &Desk::default());
    assert_eq!((player.number(), player.is_playing(), player.header().has_sound()), (0, false, false));
    picture(&mut player);
    player.play();
    let start = Instant::now();
    let mut seen = Vec::new();
    wait("the end", || {
        if let Some(shown) = player.picture() {
            seen.push(shown.number);
        }
        !player.is_playing()
    });
    assert!(start.elapsed().abs_diff(player.header().duration()) < 150 * MS, "{:?}", start.elapsed());
    seen.dedup();
    assert!(seen.is_sorted() && seen.len() > 20, "{seen:?}");
    assert_eq!((player.number(), player.silence()), (44, None));
    picture(&mut player);
    player.play();
    assert!(player.is_playing() && player.number() < 10);
}

#[test]
fn jumps_and_steps() {
    let room = Room::new();
    let mut player = open(&room.loud, &Desk::with(&["speakers"]));
    let time = |player: &Player, number| player.header().time_of(number);
    for number in [70, 12, 89, 0, 45] {
        player.jump(time(&player, number));
        assert_eq!(player.number(), number);
        assert_eq!(picture(&mut player).number, number);
    }
    for (by, number) in [(1, 46), (1, 47), (-2, 45), (-60, 0), (3, 3), (200, 89)] {
        player.step(by);
        assert_eq!((player.number(), player.place()), (number, time(&player, number)));
        picture(&mut player);
    }
    player.jump(Duration::from_secs(900));
    assert_eq!(player.number(), 89);
    wait("the end of the first reading", || player.explored() == 90);
    // A jump goes on when it plays, and a step stops.
    player.jump(Duration::ZERO);
    player.play();
    player.jump(time(&player, 40));
    assert!(player.is_playing() && player.number() >= 40);
    player.step(1);
    let number = player.number();
    sleep(60 * MS);
    assert!(!player.is_playing() && player.number() == number);
}

#[test]
fn the_pictures_follow_the_sound() {
    let room = Room::new();
    let desk = Desk::with(&["speakers"]);
    let mut player = open(&room.loud, &desk);
    player.play();
    wait("the sound", || player.place() > Duration::ZERO);
    let places = follow(&mut player, 2500 * MS);
    assert_eq!((player.silence(), desk.state().opened.clone()), (None, vec!["speakers"]));
    // The tone is heard in the first half of each second of the video.
    let heard = desk.state().heard.clone();
    let mut compared = 0;
    for (when, place) in places {
        let place = place.as_millis() % 1000;
        // The tone takes a while to come and to go.
        if (60..440).contains(&(place % 500)) {
            let block = heard.iter().rev().find(|block| block.0 <= when).unwrap();
            assert_eq!(block.1 > 0.01, place < 500, "{place} {}", block.1);
            compared += 1;
        }
    }
    assert!(compared > 100, "{compared}");
    player.set_volume(0.0);
    player.jump(Duration::ZERO);
    sleep(100 * MS);
    assert!(follow(&mut player, 200 * MS).len() > 10 && desk.state().heard.last().unwrap().1 == 0.0);
}

#[test]
fn plays_a_part_and_stops_on_its_last_picture() {
    let room = Room::new();
    let desk = Desk::with(&["speakers"]);
    let mut player = open(&room.loud, &desk);
    let (from, to) = (player.header().time_of(31), player.header().time_of(40));
    player.play_between(from, to);
    assert_eq!(player.number(), 31);
    wait("the end of the part", || {
        assert!(player.number() < 40);
        !player.is_playing()
    });
    assert_eq!((player.number(), player.place()), (39, player.header().time_of(39)));
    picture(&mut player);
    // An end in the middle of a picture, then a part that ends before it starts.
    player.play_between(from, to - 10 * MS);
    wait("the end of the part", || !player.is_playing());
    assert_eq!(player.number(), 39);
    player.play_between(to, from);
    assert!(!player.is_playing());
    assert_eq!(player.number(), 40);
}

#[test]
fn plays_at_another_speed() {
    let room = Room::new();
    let mut player = open(&room.loud, &Desk::with(&["speakers"]));
    for speed in SPEEDS {
        player.set_speed(speed);
        player.jump(Duration::ZERO);
        player.play();
        wait("the sound", || player.place() > Duration::ZERO);
        let (start, place) = (Instant::now(), player.place());
        sleep(400 * MS);
        let (time, done) = (start.elapsed(), player.place() - place);
        assert!(done.abs_diff(time.mul_f64(speed)) < 60 * MS, "{speed}: {done:?} in {time:?}");
        player.pause();
    }
}

#[test]
fn a_computer_without_an_output_plays_without_sound() {
    let room = Room::new();
    let desk = Desk::default();
    let mut player = open(&room.loud, &desk);
    player.play();
    wait("the reason", || player.silence() == Some(Silence::NoOutput));
    follow(&mut player, 300 * MS);
    // Headphones are plugged in.
    desk.change(&["headphones"]);
    let start = Instant::now();
    while player.silence().is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        follow(&mut player, 100 * MS);
        if !player.is_playing() {
            player.play();
        }
    }
    assert_eq!(desk.playing(), ["headphones"]);
}

#[test]
fn the_chosen_output_goes_away_and_comes_back() {
    let room = Room::new();
    let desk = Desk::with(&["speakers", "headphones"]);
    let mut player = open(&room.loud, &desk);
    player.set_output(Some("headphones".into()));
    player.play();
    wait("the sound", || player.place() > Duration::ZERO);
    follow(&mut player, 200 * MS);
    assert_eq!((desk.playing(), player.is_elsewhere()), (vec!["headphones"], false));
    wait("another try", || player.place() > 1100 * MS);
    desk.change(&["speakers"]);
    follow(&mut player, 400 * MS);
    assert_eq!((desk.playing(), player.is_elsewhere(), player.silence()), (vec!["speakers"], true, None));
    desk.change(&["speakers", "headphones"]);
    follow(&mut player, 1200 * MS);
    assert_eq!((desk.playing(), player.is_elsewhere()), (vec!["headphones"], false));
    assert_eq!(desk.state().opened, ["headphones", "speakers", "headphones"]);
    // Back to the usual one, by choice.
    player.set_output(None);
    wait("the usual output", || desk.playing() == ["speakers"]);
    assert!(!player.is_elsewhere());
}

#[test]
fn an_output_that_does_not_exist_any_more_gives_way_at_the_start() {
    let room = Room::new();
    let mut player = open(&room.loud, &Desk::with(&["speakers"]));
    player.set_output(Some("headphones".into()));
    player.play();
    wait("the sound", || player.place() > Duration::ZERO);
    assert!(player.is_elsewhere() && player.silence().is_none());
    // Another choice is heard at once, even in a pause.
    player.pause();
    player.set_output(None);
    wait("the choice", || !player.is_elsewhere());
}

#[test]
fn the_usual_output_changes_and_the_sound_follows() {
    let room = Room::new();
    let desk = Desk::with(&["speakers", "headphones"]);
    let mut player = open(&room.loud, &desk);
    player.play();
    wait("another try", || player.place() > 1100 * MS);
    desk.change(&["headphones", "speakers"]);
    let places = follow(&mut player, 500 * MS);
    assert_eq!((desk.playing(), player.is_elsewhere(), player.silence()), (vec!["headphones"], false, None));
    // The tone starts again at two seconds: it is still at its place.
    assert!(places.last().unwrap().1 > 1500 * MS);
    let places = follow(&mut player, 700 * MS);
    let heard = desk.state().heard.clone();
    for (when, place) in places.into_iter().filter(|(_, place)| (*place > 2060 * MS) && (*place < 2440 * MS)) {
        let block = heard.iter().rev().find(|block| block.0 <= when).unwrap();
        assert!(block.1 > 0.01, "{place:?}");
    }
}

#[test]
fn the_output_is_free_after_a_pause_and_when_the_page_closes() {
    let room = Room::new();
    let desk = Desk::with(&["speakers"]);
    let mut player = open(&room.loud, &desk);
    assert!(desk.playing().is_empty(), "nothing is opened before it plays");
    player.play();
    wait("the sound", || player.place() > Duration::ZERO);
    player.pause();
    let place = player.place();
    let start = Instant::now();
    wait("the end of the rest", || desk.playing().is_empty());
    // A pause can be short: the output is kept for a while.
    assert!(start.elapsed() > Duration::from_secs(2));
    assert_eq!(player.place(), place);
    player.play();
    wait("the sound", || player.place() > place && desk.playing() == ["speakers"]);
    drop(player);
    wait("the silence", || desk.playing().is_empty());
}

/// Overwrites the start of a picture, or the sound that comes with it.
fn spoil(path: &Path, picture: usize, is_sound: bool) {
    let mut video = fs::read(path).unwrap();
    let word = |at: usize| u32::from_le_bytes(video[at..at + 4].try_into().unwrap()) as usize;
    let packet = word(TABLE + 4 * picture) & !1;
    let picture = packet + 4 + word(packet);
    if is_sound {
        // Its length stays.
        video[(packet + 8).min(picture)..picture].fill(255);
    } else {
        video[picture..picture + 4].fill(0);
    }
    fs::write(path, video).unwrap();
}

#[test]
fn a_damaged_video_plays_all_the_same() {
    let room = Room::new();
    // The picture 60 needs nothing before it.
    spoil(&room.loud, 50, false);
    for packet in [0, 5, 10] {
        spoil(&room.loud, packet, true);
    }
    let mut player = open(&room.loud, &Desk::with(&["speakers"]));
    for (number, is_damaged) in [(49, false), (50, true), (59, true), (60, false)] {
        player.jump(player.header().time_of(number));
        assert_eq!(picture(&mut player).is_damaged, is_damaged, "{number}");
    }
    player.jump(Duration::ZERO);
    player.play();
    wait("the sound", || player.place() > Duration::ZERO);
    follow(&mut player, 500 * MS);
    assert!(player.sound().unwrap().damaged() > 0 && player.silence().is_none() && player.failure().is_none());

    // The rate of its sound cannot be true.
    let mut video = fs::read(&room.loud).unwrap();
    video[52..54].copy_from_slice(&1u16.to_le_bytes());
    fs::write(&room.loud, video).unwrap();
    let mut player = open(&room.loud, &Desk::with(&["speakers"]));
    player.play();
    wait("the reason", || player.silence() == Some(Silence::Unreadable));
    follow(&mut player, 200 * MS);
    fs::write(&room.loud, "not a video").unwrap();
    assert!(Player::open(&room.loud, Arc::new(Desk::default()), || {}).is_err());
}
