//! The images of a video next to each other, small, for someone who works on one of them.

use std::collections::BTreeMap;
use std::ops::Range;

use eframe::egui::{Context, TextureHandle, TextureId, TextureOptions};
use sgp_engine::{Movie, Quality};

use super::scout::opaque;
use super::worker::Worker;
use crate::player::Shelf;

/// How many of them stay in memory.
const MOST: usize = 240;

pub struct Strip {
    worker: Worker<Wanted, (u32, eframe::egui::ColorImage)>,
    asked: Option<Range<u32>>,
    /// The pixels that an image can take.
    room: (usize, usize),
    images: BTreeMap<u32, TextureHandle>,
}

struct Wanted {
    images: Range<u32>,
    room: (usize, usize),
    /// Those that are drawn already.
    known: Vec<u32>,
}

impl Strip {
    pub fn new(ctx: &Context, movie: &Movie, shelf: Shelf) -> Self {
        let movie = movie.clone();
        let mut film = None;
        let worker = Worker::start(ctx, move |wanted: Wanted, desk| {
            if film.is_none() {
                film = movie.film(Quality::Standard).ok();
            }
            let Some(film) = &mut film else { return };
            // In their order: each one is made from the one before.
            for number in wanted.images.filter(|number| !wanted.known.contains(number)) {
                match shelf.reach(film, number as usize, || !desk.is_stale()) {
                    Ok(true) => desk.tell((number, opaque(&film.small(wanted.room)))),
                    // The player says what is wrong with the file.
                    Ok(false) | Err(_) => return,
                }
            }
        });
        Self { worker, asked: None, room: (0, 0), images: BTreeMap::new() }
    }

    /// Asks for some images, and takes those that are ready.
    pub fn look(&mut self, ctx: &Context, images: Range<u32>, room: (usize, usize)) {
        for (number, image) in self.worker.answers() {
            let texture = ctx.load_texture(format!("image {number}"), image, TextureOptions::LINEAR);
            self.images.insert(number, texture);
        }
        if self.room != room {
            (self.room, self.asked) = (room, None);
            self.images.clear();
        }
        if self.asked.as_ref() == Some(&images) {
            return;
        }
        let middle = u32::midpoint(images.start, images.end);
        while self.images.len() > MOST {
            let farthest = self.images.keys().copied().max_by_key(|number| number.abs_diff(middle));
            farthest.and_then(|number| self.images.remove(&number));
        }
        let known = self.images.range(images.clone()).map(|(number, _)| *number).collect();
        self.asked = Some(images.clone());
        self.worker.ask(Wanted { images, room, known });
    }

    pub fn image(&self, number: u32) -> Option<TextureId> {
        self.images.get(&number).map(TextureHandle::id)
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.worker.is_busy()
    }
}
