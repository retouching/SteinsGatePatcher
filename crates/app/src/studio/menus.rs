//! The menus of the game, its mails, its glossary and its message boards, to choose from their pictures.

use eframe::egui::{
    Color32, Context, FontId, Id, Key, Modifiers, Pos2, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use eframe::epaint::RectShape;
use sgp_engine::Result;

use super::sets::{marks, thread};
use super::view::View;
use super::viewer::Lit;
use super::{Set, can_come_back};
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Way, line_of, within};

/// Usual width of a card, and the least and the most cards on a line.
const WIDTH: f32 = 165.0;
const COLUMNS: [f32; 2] = [2.0, 4.0];
/// Between two cards, and around what is in one of them.
const GAP: f32 = 4.0;
const MARGIN: f32 = 6.0;
/// Under its picture: its name, then how far it is.
const WORDS: f32 = 46.0;
const CORNER: u8 = 4;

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

    pub fn keep(&mut self, ctx: &Context, menu: usize, version: u64, result: Result<Lit>) {
        let thumbnail = &mut self.0[menu];
        thumbnail.drawn = Some(version);
        thumbnail.can_come_back = result.as_ref().is_err_and(can_come_back);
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
        let area = ui.max_rect();
        let columns = (area.width() / WIDTH).round().clamp(COLUMNS[0], COLUMNS[1]);
        let width = ((area.width() - GAP * (columns - 1.0)) / columns).floor();
        let height = ((width - 2.0 * MARGIN) * 9.0 / 16.0).round() + MARGIN + WORDS;
        let columns = columns as usize;
        let sets = self.studio.sets().to_vec();
        let current = sets.iter().position(|&set| set == self.studio.set);
        let is_away = std::mem::take(&mut self.studio.is_away);
        let (mut opened, mut moved) = (None, None);
        let name = self.title_of_the_list();
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(name);
        Choices::show(ui, (id, area), (Role::ListBox, name), |ui, group| {
            ui.spacing_mut().item_spacing.y = GAP;
            moved = group.moved(ui, current, sets.len(), Way::Grid(columns));
            if group.has_keyboard() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
                opened = current;
            }
            list.show_rows(ui, height, sets.len().div_ceil(columns), |ui, range| {
                if let Some(row) = current.map(|at| at / columns).filter(|_| is_away) {
                    widgets::scroll_to_row(ui, height + GAP, row, range.start);
                }
                for row in range {
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                    for (column, &set) in sets.iter().skip(row * columns).take(columns).enumerate() {
                        let left = line.left() + column as f32 * (width + GAP);
                        let card = Rect::from_min_size(pos2(left, line.top()), vec2(width, height));
                        let response = self.card(ui, id, card, set);
                        if set == self.studio.set {
                            group.mark(ui, &response, theme::INSIDE);
                        }
                        if is_one_click(&response) {
                            opened = Some(row * columns + column);
                        }
                    }
                }
            });
        });
        // Once the list is there: the click that opened it would take the keyboard away from it.
        if std::mem::take(&mut self.studio.is_list_waiting) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if let Some(at) = opened {
            self.studio.open_set(sets[at]);
        } else if let Some(at) = moved {
            self.studio.browse_set(sets[at]);
        }
    }

    /// A menu: its first screen, its name, and what is left to do.
    fn card(&mut self, ui: &mut Ui, id: Id, card: Rect, set: Set) -> Response {
        let Set::Menu(menu) = set else { unreachable!("the files have a list of their own") };
        let (t, name) = (self.t, self.name_of(set));
        let progress = self.studio.progress_of(set);
        let is_current = set == self.studio.set;
        let response = ui.interact(card, id.with(menu), Sense::CLICK);
        let share = t.percent(progress.coverage.share());
        let words = format!("{name}, {share}{}", t.left(progress.to_review, progress.wrong));
        widgets::is_an_option(&response, Role::ListBoxOption, &words, is_current);
        widgets::line_back(ui, &response, is_current);
        let inside = card.shrink2(vec2(MARGIN, 0.0));
        let picture = Rect::from_min_size(
            inside.min + vec2(0.0, MARGIN),
            vec2(inside.width(), (inside.width() * 9.0 / 16.0).round()),
        );
        self.first_screen(ui, picture, menu);
        let below = Rect::from_x_y_ranges(picture.x_range(), picture.bottom() + 4.0..=picture.bottom() + 6.0);
        thread(ui, below, progress.coverage.share());
        let font = FontId::new(13.0, theme::medium());
        let title = RichText::new(&name).font(font).color(theme::TEXT);
        line_of(ui, title, pos2(inside.left(), picture.bottom() + 17.0), inside.width());
        let below = pos2(inside.left(), picture.bottom() + 34.0);
        line_of(ui, theme::small_figures(ui, &share, theme::FAINT), below, inside.width());
        marks(ui, t, progress, pos2(inside.right(), below.y));
        response
    }

    fn first_screen(&mut self, ui: &mut Ui, place: Rect, menu: usize) {
        let side = |length: f32| (length * ui.pixels_per_point()).round() as usize;
        self.studio.ask_for_menu(menu, (side(place.width()), side(place.height())));
        ui.painter().rect_filled(place, CORNER, theme::WALL_TOP);
        if let Some(texture) = &self.studio.thumbnails.0[menu].texture {
            let size = texture.resolution_vec2();
            let scale = (place.width() / size.x).min(place.height() / size.y);
            let shown = Rect::from_center_size(place.center(), (size * scale).round());
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            // A picture of another shape keeps its corners.
            let radius = if shown.contains_rect(place.shrink(1.0)) { CORNER } else { 0 };
            ui.painter().add(RectShape::filled(shown, radius, Color32::WHITE).with_texture(texture.id(), uv));
        } else if self.studio.project.menus()[menu].screens() == 0 {
            within(ui, place, |ui| ui.centered_and_justified(|ui| ui.label(theme::small("…"))));
        }
        // The dark ones would be lost in the list.
        let edge = Stroke::new(1.0, Color32::from_white_alpha(26));
        ui.painter().rect_stroke(place, CORNER, edge, StrokeKind::Inside);
    }
}
