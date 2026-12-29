//! Looks at all the videos of the game: how long they are, and what they look like in the list.

use eframe::egui::{ColorImage, Context};
use sgp_engine::bink::Header;
use sgp_engine::videos::Time;
use sgp_engine::{Error, Image, Movie, Quality};

use super::worker::Worker;

/// What is known of a video without reading its pictures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    /// Pictures of a second.
    pub rate: f64,
    pub count: u32,
    pub length: Time,
}

pub enum Found {
    /// Of the video that has this number in the list.
    Facts(usize, Facts),
    Thumbnail(usize, ColorImage),
    /// The video cannot be shown.
    Trouble(usize, Error),
}

/// The videos to look at, and the pixels that their thumbnails can take.
pub type Wanted = (Vec<Movie>, (usize, usize));

impl Facts {
    pub fn of(header: &Header) -> Self {
        let rate = f64::from(header.rate.0) / f64::from(header.rate.1);
        let length = Time::new(header.duration().as_secs_f64()).unwrap_or_default();
        Self { rate, count: header.count() as u32, length }
    }
}

pub fn start(ctx: &Context) -> Worker<Wanted, Found> {
    Worker::start(ctx, |(movies, room): Wanted, desk| {
        let mut films = Vec::new();
        for (number, movie) in movies.iter().enumerate() {
            match movie.film(Quality::Standard) {
                Ok(film) => {
                    desk.tell(Found::Facts(number, Facts::of(film.header())));
                    films.push((number, movie));
                }
                Err(error) => desk.tell(Found::Trouble(number, error)),
            }
        }
        for (number, movie) in films {
            if desk.is_stale() {
                return;
            }
            let image = movie.film(Quality::Standard).and_then(|film| film.in_a_hurry().thumbnail(room));
            desk.tell(match image {
                Ok(image) => Found::Thumbnail(number, opaque(&image)),
                Err(error) => Found::Trouble(number, error),
            });
        }
    })
}

/// A picture of a video, for the window. Nothing shows through it.
pub fn opaque(image: &Image) -> ColorImage {
    ColorImage::from_rgba_premultiplied([image.width, image.height], &image.pixels)
}
