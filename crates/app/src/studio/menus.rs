//! The menus of the game, its mails, its glossary and its message boards, to choose from their pictures.

use eframe::egui::{Context, Id, Rect, TextureHandle, TextureOptions, Ui};
use sgp_engine::Result;

use super::cards::{self, Card, Grid, Shown};
use super::view::View;
use super::viewer::Lit;
use super::{Set, can_come_back};
use crate::theme;
use crate::widgets::within;

/// The pictures of the menus, with the translation as it was when they were drawn.
pub struct Thumbnails(Vec<Thumbnail>);

#[derive(Clone, Default)]
struct Thumbnail {
    /// Goes up with each change of the texts of the menu.
    version: u64,
    /// The version that was drawn.
    drawn: Option<u64>,
    /// Nothing for a menu that cannot be drawn.
    texture: Option<TextureHandle>,
    /// It may be, a little later.
    can_come_back: bool,
    /// What the texture shows, which cannot be read back.
    #[cfg(test)]
    image: Option<eframe::egui::ColorImage>,
}

impl Thumbnails {
    pub fn new(menus: usize) -> Self {
        Self(vec![Thumbnail::default(); menus])
    }

    /// The texts of a menu have changed. Its picture stays until there is another one.
    pub fn renew(&mut self, menu: usize) {
        self.0[menu].version += 1;
    }

    /// The version to draw, unless it is already there.
    pub fn wanted(&self, menu: usize) -> Option<u64> {
        let Thumbnail { version, drawn, .. } = self.0[menu];
        (drawn != Some(version)).then_some(version)
    }

    /// Whether something could not be drawn, and may be a little later.
    pub fn can_try_again(&self) -> bool {
        self.0.iter().any(|thumbnail| thumbnail.can_come_back)
    }

    /// The game may be back: what could not be drawn is drawn again.
    pub fn try_again(&mut self) {
        self.0.iter_mut().filter(|thumbnail| thumbnail.can_come_back).for_each(|thumbnail| thumbnail.drawn = None);
    }

    #[cfg(test)]
    pub fn image(&self, menu: usize) -> Option<&eframe::egui::ColorImage> {
        self.0[menu].image.as_ref()
    }

    pub fn keep(&mut self, ctx: &Context, menu: usize, version: u64, result: Result<Lit>) {
        let thumbnail = &mut self.0[menu];
        thumbnail.drawn = Some(version);
        thumbnail.can_come_back = result.as_ref().is_err_and(can_come_back);
        #[cfg(test)]
        {
            thumbnail.image = result.as_ref().ok().map(|lit| lit.image.clone());
        }
        match (result, &mut thumbnail.texture) {
            (Ok(lit), Some(texture)) => texture.set(lit.image, TextureOptions::LINEAR),
            (Ok(lit), None) => {
                thumbnail.texture = Some(ctx.load_texture(format!("menu {menu}"), lit.image, TextureOptions::LINEAR));
            }
            (Err(_), _) => thumbnail.texture = None,
        }
    }
}

impl View<'_> {
    /// The menus of the part, each with its first screen.
    pub(super) fn cards(&mut self, ui: &mut Ui) {
        let id = Id::unique("menus");
        let sets = self.studio.sets().to_vec();
        let current = sets.iter().position(|&set| set == self.studio.set);
        let is_away = std::mem::take(&mut self.studio.is_away);
        let grid = Grid { id, name: self.title_of_the_list(), count: sets.len(), current, is_away };
        let done = grid.show(ui, |ui, at, place| self.card(ui, id, place, sets[at]));
        // Once the list is there: the click that opened it would take the keyboard away from it.
        if !self.is_behind && std::mem::take(&mut self.studio.is_list_waiting) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if let Some(at) = done.opened {
            self.studio.open_set(sets[at]);
        } else if let Some(at) = done.moved {
            self.studio.browse_set(sets[at]);
        }
    }

    /// A menu: its first screen, its name, and what is left to do.
    fn card(&mut self, ui: &mut Ui, id: Id, place: Rect, set: Set) -> Shown {
        let Set::Menu(menu) = set else { unreachable!("the files have a list of their own") };
        let (t, name) = (self.t, self.name_of(set));
        let progress = self.studio.progress_of(set);
        let share = progress.coverage.share();
        let state = t.percent(share);
        let card = Card {
            name: &name,
            state: [&state, &state],
            color: theme::FAINT,
            share: Some(share),
            left: progress,
            said: format!("{name}, {state}{}", t.left(progress.to_review, progress.wrong)),
            is_current: set == self.studio.set,
        };
        let shown = card.show(ui, id.with(menu), place, t);
        self.studio.ask_for_menu(menu, cards::pixels(ui, shown.picture));
        cards::thumbnail(ui, shown.picture, self.studio.thumbnails.0[menu].texture.as_ref());
        if self.studio.project.menus()[menu].screens() == 0 {
            within(ui, shown.picture, |ui| ui.centered_and_justified(|ui| ui.label(theme::small("…"))));
        }
        shown
    }
}
