//! The list of pictures, and what can be done with one of them.

use eframe::egui::{
    Align, Color32, Label, Layout, Pos2, Rect, Response, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2,
};
use eframe::epaint::RectShape;

use super::WantedPictures;
use super::texts::column;
use super::view::{View, search_id};
use crate::app::Action;
use crate::system::Choice;
use crate::theme::{self, Kind};
use crate::widgets::{self, caption, line_of, within};

/// Height of a line of the list, and size of its thumbnail.
const ROW: f32 = 62.0;
const THUMBNAIL: [f32; 2] = [89.0, 50.0];

impl View<'_> {
    pub(super) fn picture_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (search, rest) = area.split_top_bottom_at_y(area.top() + 36.0);
        let gallery = &mut self.studio.gallery;
        let mut has_changed =
            widgets::search_field(ui, search, search_id(), &mut gallery.search, t.search_picture(), t.clear());
        let rest = rest.with_min_y(rest.top() + 6.0);
        let (filters, rows) = rest.split_top_bottom_at_y(rest.top() + 30.0);
        let names = [
            (WantedPictures::WithWords, t.with_words()),
            (WantedPictures::Replaced, t.replaced()),
            (WantedPictures::All, t.all_pictures()),
        ];
        if let Some(wanted) = within(ui, filters, |ui| widgets::filters(ui, filters, gallery.wanted, &names)) {
            gallery.wanted = wanted;
            has_changed = true;
        }
        if has_changed {
            gallery.list();
            self.studio.is_away = true;
        }
        within(ui, rows.with_min_y(rows.top() + 6.0), |ui| self.picture_rows(ui));
    }

    fn picture_rows(&mut self, ui: &mut Ui) {
        let gallery = &self.studio.gallery;
        if gallery.rows.is_empty() {
            let is_searching = !gallery.search.trim().is_empty();
            widgets::nothing(ui, if is_searching { self.t.no_picture() } else { self.t.nothing_replaced() });
            return;
        }
        let current = gallery.rows.iter().position(|&number| gallery.is_selected(number));
        let is_away = std::mem::take(&mut self.studio.is_away);
        let mut selected = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("pictures");
        let count = gallery.rows.len();
        within(ui, widgets::whole_rows(ui.max_rect(), ROW), |ui| {
            list.show_rows(ui, ROW, count, |ui, range| {
                if let Some(row) = current.filter(|_| is_away) {
                    widgets::scroll_to_row(ui, ROW, row, range.start);
                }
                for row in range {
                    let number = self.studio.gallery.rows[row];
                    if self.picture_row(ui, number).clicked() {
                        selected = Some(number);
                    }
                }
            });
        });
        if let Some(number) = selected {
            self.studio.gallery.select(number);
        }
    }

    /// A picture of the list: its thumbnail, its name and its state.
    fn picture_row(&mut self, ui: &mut Ui, number: usize) -> Response {
        let t = self.t;
        let (words, translated) = self.studio.gallery.count(&self.studio.project, number);
        let gallery = &self.studio.gallery;
        let picture = gallery.picture(number);
        let is_current = gallery.is_selected(number);
        let sense = if is_current { Sense::click() } else { Sense::CLICK };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
        let name = picture.name.rsplit('/').next().unwrap_or(&picture.name);
        let (state, color) = match (&picture.problem, &picture.own, words) {
            (Some(_), ..) => (t.to_look_at().to_owned(), theme::BAD),
            (None, Some(_), _) => (t.is_replaced().to_owned(), theme::SOFT),
            (None, None, 0) => (String::new(), theme::FAINT),
            (None, None, _) => (t.words(words, translated), theme::FAINT),
        };
        response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, is_current, format!("{name} {state}")));
        if is_current || response.hovered() {
            let fill = if is_current { theme::SELECTED } else { theme::HOVERED };
            ui.painter().rect_filled(rect, 9, fill);
        }
        let place = Rect::from_min_size(rect.min + vec2(6.0, 6.0), THUMBNAIL.into());
        ui.painter().rect_filled(place, 5, theme::WALL_TOP);
        match gallery.thumbnail(&picture.name) {
            Some(Some(texture)) => {
                let size = texture.resolution_vec2();
                let scale = (place.width() / size.x).min(place.height() / size.y);
                let shown = Rect::from_center_size(place.center(), size * scale);
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                ui.painter().add(RectShape::filled(shown, 5, Color32::WHITE).with_texture(texture.id(), uv));
            }
            Some(None) => {}
            None => {
                let side = |length: f32| (length * ui.pixels_per_point()).round() as usize;
                self.studio.ask_for_thumbnail(&picture.name, THUMBNAIL.map(side).into());
            }
        }
        let left = place.right() + 11.0;
        let room = rect.right() - left - 8.0;
        let down = if state.is_empty() { 0.0 } else { 9.0 };
        line_of(ui, theme::strong(name), pos2(left, rect.center().y - down), room);
        line_of(ui, theme::small(state).color(color), pos2(left, rect.center().y + 11.0), room);
        theme::focus_ring_inside(ui, &response, 9);
        response
    }

    /// The words of the picture, and how to put another one in its place.
    pub(super) fn picture_panel(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (header, rest) = area.split_top_bottom_at_y(area.top() + 30.0);
        let (panel, footer) = rest.split_top_bottom_at_y(rest.bottom() - 36.0);
        let panel = Rect::from_min_max(panel.min + vec2(0.0, 6.0), panel.max - vec2(0.0, 6.0));
        theme::well(ui.painter(), panel);
        let Some(picture) = self.studio.gallery.current().cloned() else { return };
        let line = self.screen_choice(ui, header);
        let name = picture.name.rsplit('/').next().unwrap_or(&picture.name);
        let at = line.left_center() + vec2(2.0, 0.0);
        let width = caption(ui, theme::strong(name), at, line.width() - 90.0) + 10.0;
        let size = format!("{} × {}", picture.size.0, picture.size.1);
        caption(ui, theme::small(size), at + vec2(width, 0.0), line.width() - width);

        let words = self.studio.project.words_in(&picture.name);
        within(ui, panel.shrink2(vec2(12.0, 8.0)), |ui| {
            ScrollArea::vertical().auto_shrink(false).id_salt(&picture.name).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if let Some(problem) = &picture.problem {
                    ui.add(Label::new(theme::body(t.problem(problem)).color(theme::BAD)).wrap());
                } else if picture.own.is_some() {
                    ui.add(Label::new(theme::body(t.replaced_help())).wrap());
                } else if words.is_empty() {
                    ui.add(Label::new(theme::body(t.without_words())).wrap());
                } else {
                    for &place in &words {
                        self.word(ui, place, column(panel));
                    }
                    ui.add_space(2.0);
                    ui.add(Label::new(theme::small(t.same_words())).wrap());
                }
            });
        });
        within(ui, footer, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if theme::button(ui, Kind::Secondary, t.replace_picture()).clicked() {
                    self.actions.push(Action::Choose(Choice::Picture));
                }
                if theme::button(ui, Kind::Quiet, t.save_picture()).on_hover_text(t.save_picture_help()).clicked() {
                    self.studio.export_picture();
                }
                if picture.own.is_some() && theme::button(ui, Kind::Quiet, t.restore_picture()).clicked() {
                    self.studio.remove_picture();
                }
            });
        });
    }

    /// One of the words of a picture, and its translation that starts at `middle`.
    fn word(&mut self, ui: &mut Ui, place: sgp_engine::Place, middle: f32) {
        const HEIGHT: f32 = 32.0;
        let line = self.studio.project.line(place);
        let mut text = line.translation.clone();
        let is_draft = line.is_draft;
        let problem = line.problem.as_ref().map(|problem| self.t.problem(problem));
        let original = self.studio.project.original(place).text.to_owned();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        caption(ui, theme::body(&original), rect.left_center(), middle - rect.left() - 12.0);
        let edit = widgets::line_edit(&mut text, &original).id_salt(place);
        let response = widgets::write_line(ui, rect.with_min_x(middle), (10, 10), edit).accessible_name(&original);
        if response.changed() {
            self.studio.write(place, &text, is_draft);
        }
        if let Some(problem) = problem {
            ui.add(Label::new(theme::small(problem).color(theme::BAD)).wrap());
        }
    }
}
