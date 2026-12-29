//! The video that is open: what plays it, and what is drawn over it.

use std::sync::Arc;

use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use sgp_engine::videos::{Line, Time};
use sgp_engine::{Error, Movie, Quality, Result};

use super::overlay::Overlay;
use super::scout::Facts;
use crate::card::Cards;
use crate::player::Player;

pub struct Booth {
    /// The video, by its number in the list.
    pub number: usize,
    pub player: Player,
    pub facts: Facts,
    /// The number of the picture on the screen.
    shown: Option<usize>,
    picture: Option<TextureHandle>,
    /// A picture could not be read whole.
    pub is_damaged: bool,
    pub overlay: Overlay,
}

impl Booth {
    pub fn open(ctx: &Context, number: usize, movie: &Movie, cards: Arc<dyn Cards>) -> Result<Self> {
        let waking = ctx.clone();
        let player = Player::open(movie.path(Quality::Standard)?, cards, move || waking.request_repaint())?;
        let facts = Facts::of(player.header());
        Ok(Self { number, player, facts, shown: None, picture: None, is_damaged: false, overlay: Overlay::new(ctx) })
    }

    /// The number of the image where the video is.
    pub fn image(&mut self) -> u32 {
        self.player.number() as u32
    }

    /// When this image starts, as the lines count.
    pub fn time_of(&self, image: u32) -> Time {
        Time::of_image(image, self.facts.rate)
    }

    pub fn last(&self) -> u32 {
        self.facts.count.saturating_sub(1)
    }

    /// Goes to an image, and plays on from there if it was playing.
    pub fn go_to(&mut self, image: u32) {
        let place = self.player.header().time_of(image.min(self.last()) as usize);
        self.player.jump(place);
    }

    /// Plays a line, and stops on its last image.
    pub fn play_line(&mut self, line: &Line) {
        let header = self.player.header();
        let place = |at: Time| {
            let image = at.first_image(self.facts.rate);
            if image > self.last() { header.duration() } else { header.time_of(image as usize) }
        };
        let (from, to) = (place(line.from), place(line.to));
        self.player.play_between(from, to);
    }

    /// The picture of the video to show now. An older one stays until it is ready.
    pub fn picture(&mut self, ctx: &Context) -> Option<TextureId> {
        if let Some(shown) = self.player.picture()
            && self.shown != Some(shown.number)
        {
            self.shown = Some(shown.number);
            self.is_damaged |= shown.is_damaged;
            let header = self.player.header();
            let size = [header.width(), header.height()];
            let image = ColorImage::from_rgba_premultiplied(size, &shown.pixels);
            match &mut self.picture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => self.picture = Some(ctx.load_texture("video", image, TextureOptions::LINEAR)),
            }
        }
        self.picture.as_ref().map(TextureHandle::id)
    }

    /// Why the video stopped.
    pub fn failure(&self) -> Option<Arc<Error>> {
        self.player.failure()
    }

    /// Whether the right picture and the lines are on the screen.
    #[cfg(test)]
    pub fn is_drawn(&mut self) -> bool {
        self.shown == Some(self.player.number()) && !self.overlay.is_busy()
    }
}
