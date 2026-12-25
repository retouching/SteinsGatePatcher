//! Cards with a picture, on lines of a few of them: the menus of the game, and its pictures.

use std::ops::Range;

use eframe::egui::{
    Color32, FontId, Id, Key, Modifiers, Pos2, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    TextureHandle, Ui, pos2, vec2,
};
use eframe::epaint::RectShape;

use super::Progress;
use super::sets::{marks, thread};
use crate::language::Language;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Way, line_of};

/// Usual width of a card, and the least and the most cards on a line.
const WIDTH: f32 = 165.0;
const COLUMNS: [f32; 2] = [2.0, 4.0];
/// Between two cards, and around what is in one of them.
const GAP: f32 = 4.0;
const MARGIN: f32 = 6.0;
/// Under its picture: its name, then how far it is. A narrow card has a second line for its name.
const WORDS: f32 = 46.0;
const LINE: f32 = 16.0;
const NARROW: f32 = 130.0;
const CORNER: u8 = 4;

/// A list of cards. The keyboard goes from one to the other with the arrows.
pub(super) struct Grid<'a> {
    pub id: Id,
    /// What they are all together.
    pub name: &'a str,
    pub count: usize,
    pub current: Option<usize>,
    /// The current one has to come into view.
    pub is_away: bool,
}

/// What someone did with the cards.
#[derive(Default)]
pub(super) struct Done {
    /// With a click or with Enter.
    pub opened: Option<usize>,
    /// With the arrows.
    pub moved: Option<usize>,
    /// The cards that are drawn.
    pub shown: Range<usize>,
}

/// What a card says.
pub(super) struct Card<'a> {
    pub name: &'a str,
    /// Under its name: how far it is, and the same for a card that has no room for it.
    pub state: [&'a str; 2],
    pub color: Color32,
    /// The same as a line under its picture.
    pub share: Option<f64>,
    /// What is left to look at.
    pub left: Progress,
    /// All of it in words.
    pub said: String,
    pub is_current: bool,
}

/// A card in its place.
pub(super) struct Shown {
    response: Response,
    /// Where its picture goes.
    pub picture: Rect,
    /// All that it says, if some of it does not show in words.
    words: Option<String>,
}

impl Grid<'_> {
    /// `draw` shows a card in the place that it is given.
    pub fn show(self, ui: &mut Ui, mut draw: impl FnMut(&mut Ui, usize, Rect) -> Shown) -> Done {
        let Self { id, name, count, current, is_away } = self;
        let area = ui.max_rect();
        let columns = (area.width() / WIDTH).round().clamp(COLUMNS[0], COLUMNS[1]);
        let width = ((area.width() - GAP * (columns - 1.0)) / columns).floor();
        let words = WORDS + LINE * (lines(width) - 1) as f32;
        let height = ((width - 2.0 * MARGIN) * 9.0 / 16.0).round() + MARGIN + words;
        let columns = columns as usize;
        let mut done = Done::default();
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(name);
        Choices::show(ui, (id, area), (Role::ListBox, name), |ui, group| {
            ui.spacing_mut().item_spacing.y = GAP;
            done.moved = group.moved(ui, current, count, Way::Grid(columns));
            if group.has_keyboard() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
                done.opened = current;
            }
            list.show_rows(ui, height, count.div_ceil(columns), |ui, rows| {
                done.shown = rows.start * columns..(rows.end * columns).min(count);
                if let Some(row) = current.map(|at| at / columns).filter(|_| is_away) {
                    widgets::scroll_to_row(ui, height + GAP, row, rows.start);
                }
                for row in rows {
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                    for at in row * columns..((row + 1) * columns).min(count) {
                        let left = line.left() + (at % columns) as f32 * (width + GAP);
                        let place = Rect::from_min_size(pos2(left, line.top()), vec2(width, height));
                        let Shown { response, words, .. } = draw(ui, at, place);
                        if current == Some(at) {
                            group.mark(ui, &response, theme::INSIDE);
                            words.iter().for_each(|words| group.explain(&response, words));
                        }
                        if is_one_click(&response) {
                            done.opened = Some(at);
                        }
                    }
                }
            });
        });
        done
    }
}

impl Card<'_> {
    pub fn show(self, ui: &Ui, id: Id, place: Rect, t: Language) -> Shown {
        let response = ui.interact(place, id, Sense::CLICK);
        widgets::is_an_option(&response, Role::ListBoxOption, &self.said, self.is_current);
        widgets::line_back(ui, &response, self.is_current);
        let inside = place.shrink2(vec2(MARGIN, 0.0));
        let picture = Rect::from_min_size(
            inside.min + vec2(0.0, MARGIN),
            vec2(inside.width(), (inside.width() * 9.0 / 16.0).round()),
        );
        if let Some(share) = self.share {
            thread(ui, picture.left_bottom() + vec2(0.0, 4.0), picture.width(), share);
        }
        let name = RichText::new(self.name).font(FontId::new(13.0, theme::medium())).color(theme::TEXT);
        let name = widgets::lines_of(ui, name, inside.width(), lines(place.width()));
        let is_cut = name.elided;
        let (height, line) = (name.size().y, name.size().y / name.rows.len().max(1) as f32);
        let top = picture.left_bottom() + vec2(0.0, 17.0 - line / 2.0);
        ui.painter().galley(top, name, theme::TEXT);
        let below = top + vec2(0.0, height - line / 2.0 + 17.0);
        // The marks are signs: their words tell what they count.
        let marked = marks(ui, t, self.left, pos2(inside.right(), below.y));
        let room = inside.width() - marked - if marked > 0.0 { MARGIN } else { 0.0 };
        // Half a count would be another count.
        let states = self.state.map(|state| theme::small_figures(ui, state, self.color));
        let shown = states.iter().position(|state| widgets::width_of(ui, state.clone()) <= room);
        if let Some(shown) = shown {
            line_of(ui, states[shown].clone(), below, room);
        }
        let words = (is_cut || shown != Some(0) || marked > 0.0).then_some(self.said);
        let response = match &words {
            Some(words) => widgets::show_name(response, words),
            None => response,
        };
        Shown { response, picture, words }
    }
}

/// How many lines the name of a card can take.
fn lines(width: f32) -> usize {
    if width < NARROW { 2 } else { 1 }
}

/// Size of a place in pixels.
pub(super) fn pixels(ui: &Ui, place: Rect) -> (usize, usize) {
    let side = |length: f32| (length * ui.pixels_per_point()).round() as usize;
    (side(place.width()), side(place.height()))
}

/// The picture of a card, once it is drawn.
pub(super) fn thumbnail(ui: &Ui, place: Rect, texture: Option<&TextureHandle>) {
    ui.painter().rect_filled(place, CORNER, theme::WALL_TOP);
    if let Some(texture) = texture {
        let size = texture.resolution_vec2();
        let scale = (place.width() / size.x).min(place.height() / size.y);
        let shown = Rect::from_center_size(place.center(), (size * scale).round());
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        // A picture of another shape keeps its corners.
        let radius = if shown.contains_rect(place.shrink(1.0)) { CORNER } else { 0 };
        ui.painter().add(RectShape::filled(shown, radius, Color32::WHITE).with_texture(texture.id(), uv));
    }
    // The dark ones would be lost in the list.
    let edge = Stroke::new(1.0, Color32::from_white_alpha(26));
    ui.painter().rect_stroke(place, CORNER, edge, StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use eframe::egui::Shape;
    use egui_kittest::Harness;

    use super::*;

    /// What is written on a card, and what it only says when someone points at it.
    fn written(width: f32, name: &str, state: [&str; 2], to_review: usize) -> (Vec<String>, Option<String>) {
        let show = |ui: &mut Ui, words: &mut Option<String>| {
            let card = Card {
                name,
                state,
                color: theme::FAINT,
                share: None,
                left: Progress { to_review, ..Progress::default() },
                said: format!("{name}, {}", state[0]),
                is_current: false,
            };
            let place = Rect::from_min_size(ui.max_rect().min, vec2(width, 200.0));
            *words = card.show(ui, Id::unique("card"), place, Language::French).words;
        };
        let window = Harness::builder().with_size(vec2(300.0, 300.0)).with_context_setup(theme::install);
        let mut window = window.build_ui_state(show, None);
        window.run_steps(2);
        let texts = window.output().shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) => Some(text.galley.rows.iter().map(|row| row.text()).collect::<Vec<_>>().join("|")),
            _ => None,
        });
        (texts.collect(), window.state().clone())
    }

    /// The narrow cards of a small window have the whole names of the screens, and shorter counts.
    #[test]
    fn a_narrow_card_says_the_same_as_a_wide_one() {
        let texts = |texts: &[&str]| texts.iter().map(|&text| text.to_owned()).collect::<Vec<_>>();
        let (name, count) = ("Galerie de vidéos", ["31/48 traduits", "31/48"]);
        assert_eq!(written(165.0, name, count, 0), (texts(&[name, count[0]]), None));
        let (narrow, words) = written(110.0, name, ["1/3", "1/3"], 0);
        assert_eq!((narrow.len(), words), (2, None), "{narrow:?}");
        assert!(narrow[0].contains('|'), "on two lines: {narrow:?}");
        let said = Some("Galerie de vidéos, 31/48 traduits".into());
        let (narrow, words) = written(100.0, name, count, 0);
        assert_eq!((narrow[1].as_str(), &words), (count[1], &said));
        // A part of the count would be another count.
        let (narrow, words) = written(100.0, "Mails", count, 1540);
        assert_eq!((narrow, words), (texts(&["Mails", "1\u{a0}540"]), Some("Mails, 31/48 traduits".into())));
    }
}
