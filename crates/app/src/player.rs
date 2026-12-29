//! Plays a video. The sound is the clock and the pictures follow it. Without sound, or without a sound card, the clock
//! is the one of the computer.

mod line;
mod pictures;
mod speaker;
#[cfg(test)]
mod tests;
mod voice;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sgp_engine::bink::{Header, Sound};
use sgp_engine::{Error, Result};

use self::line::Line;
use self::pictures::Pictures;
pub use self::pictures::Shown;
pub use self::speaker::Plug;
use self::speaker::Speaker;
use crate::card::{Cards, Silence};

/// Memory for the pictures to jump from, in bytes. In the longest video, in its large size, the
/// longest jump then takes about half a second.
const ROOM: usize = 64 << 20;
/// How fast a video can play. The sound keeps its height.
pub const SPEEDS: [f64; 4] = [0.5, 0.75, 1.0, 1.5];

pub struct Player {
    pictures: Pictures,
    line: Arc<Line>,
    /// Nothing for a video without sound.
    speaker: Option<Speaker>,
    /// Where the video is when it does not play.
    place: Duration,
    /// Where it stops when it plays.
    end: Option<End>,
}

#[derive(Clone, Copy)]
struct End {
    place: Duration,
    /// The picture that stays.
    last: usize,
}

impl Player {
    /// Opens a video, stopped on its first picture. `wake` is called when a picture that was asked for is ready.
    pub fn open(path: &Path, cards: Arc<dyn Cards>, wake: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let pictures = Pictures::open(path, ROOM, Box::new(wake))?;
        let has_sound = pictures.header().has_sound();
        let line = Arc::new(Line::new(has_sound));
        let speaker = has_sound.then(|| Speaker::start(path.to_owned(), line.clone(), cards));
        Ok(Self { pictures, line, speaker, place: Duration::ZERO, end: None })
    }

    pub fn header(&self) -> &Header {
        self.pictures.header()
    }

    /// The whole sound, to draw it. It comes a little after the video is open, then second by second.
    #[cfg_attr(not(test), expect(dead_code, reason = "nothing draws the sound yet"))]
    pub fn sound(&self) -> Option<&Arc<Sound>> {
        self.line.sound.get()
    }

    /// Why nothing is heard, when the video has a sound. It plays all the same.
    pub fn silence(&self) -> Option<Silence> {
        self.line.silence()
    }

    /// The chosen output is not there, so the sound goes to the usual one.
    pub fn is_elsewhere(&self) -> bool {
        self.line.is_elsewhere()
    }

    /// How many pictures were already read, from the first one. A jump beyond them takes longer: seconds at worst.
    pub fn explored(&self) -> usize {
        self.pictures.explored()
    }

    /// Why the pictures stopped: the file cannot be read any more.
    pub fn failure(&self) -> Option<Arc<Error>> {
        self.pictures.failure()
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.line.set_volume(volume);
    }

    /// One of `SPEEDS`.
    pub fn set_speed(&self, speed: f64) {
        self.line.set_speed(speed);
    }

    /// Chooses where the sound goes, by the identifier of an output. Nothing is the usual one.
    pub fn set_output(&self, output: Option<String>) {
        if let Some(speaker) = &self.speaker {
            speaker.set_output(output);
        }
    }

    /// Whether it plays. It stops by itself at the end.
    pub fn is_playing(&mut self) -> bool {
        self.place();
        self.end.is_some()
    }

    /// Where the video is.
    pub fn place(&mut self) -> Duration {
        if let Some(end) = self.end {
            self.place = self.line.now();
            if self.place >= end.place {
                self.stop_at(self.header().time_of(end.last));
            }
        }
        self.place
    }

    /// The number of the picture that is there.
    pub fn number(&mut self) -> usize {
        let place = self.place();
        self.header().picture_at(place)
    }

    /// The picture to show now. It can be an older one, while the right one is being drawn.
    pub fn picture(&mut self) -> Option<Arc<Shown>> {
        let number = self.number();
        self.pictures.wish(number, self.end.is_some())
    }

    /// Plays to the end of the video. From its last picture, it starts again.
    pub fn play(&mut self) {
        let place = self.place();
        let is_at_the_end = self.header().picture_at(place) == self.last();
        self.play_from(if is_at_the_end { Duration::ZERO } else { place }, self.whole());
    }

    /// Plays a part of the video, then stops on its last picture.
    #[cfg_attr(not(test), expect(dead_code, reason = "the page does not play a line again yet"))]
    pub fn play_between(&mut self, from: Duration, to: Duration) {
        let header = self.header();
        let (first, last) = (header.picture_at(from), header.picture_at(to));
        // The picture that starts at the end is not in this part.
        let last = if header.time_of(last) >= to { last.saturating_sub(1) } else { last };
        let end = End { place: to.min(header.duration()), last: last.max(first) };
        self.play_from(from, end);
    }

    fn play_from(&mut self, place: Duration, end: End) {
        self.line.play(place, end.place);
        self.end = Some(end);
        if let Some(speaker) = &self.speaker {
            speaker.play();
        }
    }

    pub fn pause(&mut self) {
        let place = self.place();
        self.stop_at(place);
    }

    fn stop_at(&mut self, place: Duration) {
        self.place = place;
        if self.end.take().is_some() {
            self.line.pause();
            if let Some(speaker) = &self.speaker {
                speaker.rest();
            }
        }
    }

    /// Goes to a place, and plays on from there to the end of the video if it was playing.
    pub fn jump(&mut self, place: Duration) {
        let place = place.min(self.header().time_of(self.last()));
        if self.is_playing() {
            self.play_from(place, self.whole());
        } else {
            self.place = place;
        }
    }

    /// Stops on the picture that is so many ones further, or before.
    pub fn step(&mut self, by: isize) {
        let number = self.number().saturating_add_signed(by).min(self.last());
        self.stop_at(self.header().time_of(number));
    }

    fn last(&self) -> usize {
        self.header().count() - 1
    }

    fn whole(&self) -> End {
        End { place: self.header().duration(), last: self.last() }
    }
}
