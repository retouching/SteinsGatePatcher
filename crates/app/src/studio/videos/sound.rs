//! The sound of a video as it is drawn, read away from the window.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use sgp_engine::bink::Sound;
use sgp_engine::bink::trace::{COLUMNS, LEVELS, Spectrum, levels, starts, volumes};

use super::scout::opaque;
use super::worker::{Desk, Worker};

/// Columns of the spectrum that are drawn together.
const TILE: usize = 1024;

/// A sound as it is drawn. What does not show yet is not looked for.
pub struct Trace {
    worker: Worker<Wanted, Found>,
    asked: Option<Range<usize>>,
    /// The lowest and the highest level of each part of the wave.
    levels: Vec<[f32; 2]>,
    /// How far the wave goes from the silence.
    height: f32,
    /// Where something starts to be heard, in seconds.
    starts: Vec<f64>,
    tiles: Vec<(usize, TextureHandle)>,
}

struct Wanted {
    sound: Arc<Sound>,
    tiles: Range<usize>,
}

enum Found {
    /// What follows of the wave.
    Levels(Vec<[f32; 2]>),
    Starts(Vec<f64>),
    Tile(usize, ColorImage),
}

impl Trace {
    pub fn new(ctx: &Context) -> Self {
        let mut reader = Reader::default();
        let worker = Worker::start(ctx, move |wanted, desk| reader.read(&wanted, desk));
        Self { worker, asked: None, levels: Vec::new(), height: 0.05, starts: Vec::new(), tiles: Vec::new() }
    }

    /// Asks for what shows between two moments, in seconds, and takes what is ready.
    pub fn look(&mut self, ctx: &Context, sound: &Arc<Sound>, seen: Range<f64>) {
        let tile = |seconds: f64| (seconds.max(0.0) * COLUMNS as f64) as usize / TILE;
        let tiles = tile(seen.start)..tile(seen.end) + 1;
        if self.asked.as_ref() != Some(&tiles) {
            self.asked = Some(tiles.clone());
            self.worker.ask(Wanted { sound: sound.clone(), tiles });
        }
        for found in self.worker.answers() {
            match found {
                Found::Levels(levels) => {
                    let highest = levels.iter().flatten().fold(self.height, |highest, level| highest.max(level.abs()));
                    self.height = highest;
                    self.levels.extend(levels);
                }
                Found::Starts(starts) => self.starts = starts,
                Found::Tile(number, image) => {
                    let texture = ctx.load_texture(format!("spectrum {number}"), image, TextureOptions::LINEAR);
                    self.tiles.push((number, texture));
                }
            }
        }
    }

    /// The lowest and the highest level between two moments, from -1 to 1. Nothing where it is not read yet.
    pub fn wave(&self, sound: &Sound, from: f64, to: f64) -> Option<[f32; 2]> {
        let join = |a: [f32; 2], b: [f32; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        let levels = if (to - from) * LEVELS as f64 >= 1.0 {
            let place = |seconds: f64| ((seconds * LEVELS as f64) as usize).min(self.levels.len());
            self.levels[place(from)..place(to)].iter().copied().reduce(join)
        } else {
            // Closer than what was read of it: the samples themselves.
            let place = |seconds: f64| (seconds * f64::from(sound.rate)) as usize;
            let samples = place(from)..place(to).max(place(from) + 1);
            samples.filter_map(|sample| sound.at(sample)).map(|[left, right]| [(left + right) / 2.0; 2]).reduce(join)
        };
        levels.map(|levels| levels.map(|level| level / self.height))
    }

    pub fn starts(&self) -> &[f64] {
        &self.starts
    }

    /// The parts of the spectrum that are ready, with their moments.
    pub fn tiles(&self) -> impl Iterator<Item = (Range<f64>, TextureId)> {
        self.tiles.iter().map(|(number, texture)| {
            let start = (number * TILE) as f64 / COLUMNS as f64;
            (start..start + texture.resolution()[0] as f64 / COLUMNS as f64, texture.id())
        })
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.worker.is_busy()
    }
}

/// Reads the sound as it comes, away from the window.
#[derive(Default)]
struct Reader {
    /// Seconds of the wave that are read.
    seconds: usize,
    /// How loud each column is, in decibels.
    volumes: Vec<f32>,
    is_over: bool,
    /// The tiles that are drawn.
    drawn: Vec<usize>,
}

impl Reader {
    fn read(&mut self, wanted: &Wanted, desk: &Desk<'_, Wanted, Found>) {
        /// The sound comes second by second.
        const PAUSE: Duration = Duration::from_millis(15);
        let sound = &*wanted.sound;
        let rate = sound.rate as usize;
        let columns = (sound.length * COLUMNS).div_ceil(rate);
        let mut spectrum = Spectrum::default();
        while !desk.is_stale() {
            let loaded = sound.loaded();
            while self.seconds * rate < loaded {
                let first = self.seconds * rate;
                let Some(samples) = sound.mono(first..(first + rate).min(sound.length)) else { break };
                desk.tell(Found::Levels(levels(&samples, sound.rate)));
                self.volumes.extend(volumes(&samples, sound.rate));
                self.seconds += 1;
            }
            if loaded == sound.length && !self.is_over {
                self.is_over = true;
                desk.tell(Found::Starts(starts(&self.volumes)));
            }
            let is_left = |tile: &usize| tile * TILE < columns && !self.drawn.contains(tile);
            let mut left = wanted.tiles.clone().filter(is_left).peekable();
            if left.peek().is_none() && self.is_over {
                return;
            }
            let drawn = left.find_map(|tile| {
                let columns = tile * TILE..((tile + 1) * TILE).min(columns);
                Some((tile, opaque(&spectrum.draw(sound, columns)?)))
            });
            match drawn {
                Some((tile, image)) => {
                    self.drawn.push(tile);
                    desk.tell(Found::Tile(tile, image));
                }
                None => std::thread::sleep(PAUSE),
            }
        }
    }
}
