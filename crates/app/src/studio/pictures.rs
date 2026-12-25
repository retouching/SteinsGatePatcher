//! The list of pictures, and what can be done with one of them.

use eframe::egui::{
    Align, Color32, Id, InputState, Key, Label, Layout, Modifiers, Pos2, Rect, Response, Role, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use eframe::epaint::RectShape;
use sgp_engine::{Place, ProblemKind};

use super::WantedPictures;
use super::texts::column;
use super::view::{View, search_id};
use crate::app::Action;
use crate::button::{self, Button};
use crate::system::Choice;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Search, Way, caption, line_of, within, within_color};

/// Height of a line of the list, size of its thumbnail, and roundness of its corners.
const ROW: f32 = 62.0;
const THUMBNAIL: [f32; 2] = [89.0, 50.0];
const CORNER: u8 = 4;

impl View<'_> {
    pub(super) fn picture_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (search, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let gallery = &mut self.studio.gallery;
        let done = widgets::search_field(ui, search, search_id(), &mut gallery.search, t.search_picture(), t.clear());
        let mut has_changed = done == Search::Changed;
        if done == Search::Entered
            && let Some(&first) = gallery.rows.first()
        {
            gallery.select(first);
            self.studio.is_away = true;
            self.studio.takes_focus = true;
        }
        let rest = rest.with_min_y(rest.top() + 6.0);
        let (filters, rows) = rest.split_top_bottom_at_y(rest.top() + button::HEIGHT);
        // Where the names of the pictures start.
        let filters = filters.shrink2(vec2(8.0, 0.0));
        let names = [
            (WantedPictures::WithWords, t.with_words()),
            (WantedPictures::Replaced, t.replaced()),
            (WantedPictures::All, t.all_pictures()),
        ];
        let current = gallery.wanted;
        let chosen = within(ui, filters, |ui| widgets::choice(ui, filters, t.shown_pictures(), current, &names));
        if let Some(wanted) = chosen {
            gallery.wanted = wanted;
            has_changed = true;
        }
        if has_changed {
            gallery.list();
            self.studio.is_away = true;
        }
        let is_searching = !gallery.search.trim().is_empty();
        let found = if is_searching { t.pictures_found(gallery.rows.len()) } else { String::new() };
        widgets::announce(ui, "found", &found, false);
        within(ui, rows.with_min_y(rows.top() + 2.0), |ui| self.picture_rows(ui));
    }

    fn picture_rows(&mut self, ui: &mut Ui) {
        let id = Id::unique("pictures");
        let takes_focus = std::mem::take(&mut self.studio.takes_focus);
        let count = self.studio.gallery.rows.len();
        if count == 0 {
            self.no_picture(ui);
            // The filter can have emptied the list, and what is not drawn cannot keep the keyboard.
            if takes_focus {
                ui.memory_mut(|memory| memory.request_focus(search_id()));
            }
            return;
        }
        let gallery = &self.studio.gallery;
        let current = gallery.rows.iter().position(|&number| gallery.is_selected(number));
        let is_away = std::mem::take(&mut self.studio.is_away);
        let area = widgets::whole_rows(ui.max_rect(), ROW);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("pictures");
        let (mut chosen, mut moved) = (None, None);
        Choices::show(ui, (id, area), (Role::ListBox, self.t.list_of_pictures()), |ui, group| {
            ui.spacing_mut().item_spacing.y = 0.0;
            moved = group.moved(ui, current, count, Way::Down);
            list.show_rows(ui, ROW, count, |ui, range| {
                if let Some(row) = current.filter(|_| is_away) {
                    widgets::scroll_to_row(ui, ROW, row, range.start);
                }
                for row in range {
                    let number = self.studio.gallery.rows[row];
                    let line = self.picture_row(ui, number);
                    if current == Some(row) {
                        group.mark(ui, &line, theme::INSIDE);
                    }
                    if is_one_click(&line) {
                        chosen = Some(row);
                    }
                }
            });
        });
        // Once the list is there: the click that opened it would take the keyboard away from it.
        if takes_focus {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if let Some(row) = chosen.or(moved) {
            let number = self.studio.gallery.rows[row];
            self.studio.gallery.select(number);
            // A line on the edge comes whole into view.
            self.studio.is_away = true;
            self.studio.takes_focus = chosen.is_some();
        }
    }

    /// Why the list is empty: the picture can be among those that the filter leaves out.
    fn no_picture(&mut self, ui: &mut Ui) {
        let (t, gallery) = (self.t, &mut self.studio.gallery);
        let is_filtered = gallery.wanted != WantedPictures::All;
        let (text, way_out) = match gallery.search.trim().is_empty() {
            true => (t.nothing_replaced(), None),
            false if is_filtered => (t.no_picture_here(), Some(t.look_in_all_pictures())),
            false => (t.no_picture(), None),
        };
        if widgets::nothing(ui, text, way_out) {
            gallery.wanted = WantedPictures::All;
            gallery.list();
            self.studio.is_away = true;
        }
    }

    /// A picture of the list: its thumbnail, its name and its state.
    fn picture_row(&mut self, ui: &mut Ui, number: usize) -> Response {
        let t = self.t;
        let (words, translated) = self.studio.gallery.count(&self.studio.project, number);
        let gallery = &self.studio.gallery;
        let picture = gallery.picture(number);
        let is_current = gallery.is_selected(number);
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
        let name = picture.name.rsplit('/').next().unwrap_or(&picture.name);
        let (state, color) = match (&picture.problem, &picture.own, words, translated) {
            (Some(_), ..) => (t.is_ignored().to_owned(), theme::BAD),
            (None, Some(_), ..) => (t.is_replaced().to_owned(), theme::SOFT),
            (None, None, 0, _) => (String::new(), theme::FAINT),
            (None, None, _, None) => (t.unreadable().to_owned(), theme::BAD),
            // In a few signs: the list is narrow.
            (None, None, _, Some(translated)) => (t.words_done(words, translated), theme::FAINT),
        };
        let said = match (&picture.problem, &picture.own, words, translated) {
            (None, None, 1.., Some(translated)) => t.words(words, translated),
            _ => state.clone(),
        };
        let said = if said.is_empty() { name.to_owned() } else { format!("{name}, {said}") };
        widgets::is_an_option(&response, Role::ListBoxOption, &said, is_current);
        widgets::line_back(ui, &response, is_current);
        let place = Rect::from_min_size(rect.min + vec2(8.0, 6.0), THUMBNAIL.into());
        ui.painter().rect_filled(place, CORNER, theme::WALL_TOP);
        if let Some(texture) = gallery.thumbnail(&picture.name) {
            let size = texture.resolution_vec2();
            let scale = (place.width() / size.x).min(place.height() / size.y);
            let shown = Rect::from_center_size(place.center(), (size * scale).round());
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            // A picture of another shape keeps its corners.
            let radius = if shown.contains_rect(place.shrink(1.0)) { CORNER } else { 0 };
            ui.painter().add(RectShape::filled(shown, radius, Color32::WHITE).with_texture(texture.id(), uv));
        }
        let wanted = gallery.needs_thumbnail(&picture.name).then(|| picture.name.clone());
        // The dark ones would be lost in the list.
        let edge = Stroke::new(1.0, Color32::from_white_alpha(26));
        ui.painter().rect_stroke(place, CORNER, edge, StrokeKind::Inside);
        let left = place.right() + 11.0;
        let room = rect.right() - left - 8.0;
        let down = if state.is_empty() { 0.0 } else { 9.0 };
        line_of(ui, theme::strong(name), pos2(left, rect.center().y - down), room);
        line_of(ui, theme::small(state).color(color), pos2(left, rect.center().y + 11.0), room);
        if let Some(name) = wanted {
            let side = |length: f32| (length * ui.pixels_per_point()).round() as usize;
            self.studio.ask_for_thumbnail(&name, THUMBNAIL.map(side).into());
        }
        response
    }

    /// The words of the picture, and how to put another one in its place.
    pub(super) fn picture_panel(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (header, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let (panel, footer) = rest.split_top_bottom_at_y(rest.bottom() - button::HEIGHT);
        let panel = Rect::from_min_max(panel.min + vec2(0.0, 6.0), panel.max - vec2(0.0, 8.0));
        theme::well(ui.painter(), panel);
        let Some(picture) = self.studio.gallery.current().cloned() else { return };
        let line = self.screen_choice(ui, header);
        let name = picture.name.rsplit('/').next().unwrap_or(&picture.name);
        let at = line.left_center() + vec2(2.0, 0.0);
        let shown = caption(ui, theme::strong(name), at, line.width() - 90.0);
        widgets::is_a_title(&shown, name);
        let size = self.studio.gallery.size(&self.studio.project);
        if let Some((width, height)) = size {
            let after = pos2(shown.rect.right() + 10.0, at.y);
            let size = theme::small(format!("{width} × {height}"));
            caption(ui, size.color(theme::SOFT), after, line.right() - after.x);
        }

        let is_placed = picture.own.is_some() && self.studio.placed.as_ref() == Some(&picture.name);
        let is_broken = picture.own.is_some() && picture.problem.is_none() && self.studio.is_broken();
        let unreadable = t.problem(&ProblemKind::BadPicture(String::new()));
        let told = match is_broken {
            true => &unreadable,
            false if is_placed => t.replaced_help(),
            false => "",
        };
        widgets::announce(ui, "picture", told, is_broken);
        let words = self.studio.project.words_in(&picture.name);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(&picture.name);
        // Away from the round corners.
        let list = list.scroll_bar_rect(panel.shrink2(vec2(0.0, 9.0)));
        within_color(ui, panel.shrink2(vec2(12.0, 8.0)), theme::WELL, |ui| {
            list.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if picture.own.is_some() {
                    let (text, color) = match &picture.problem {
                        Some(problem) => (t.problem(problem), theme::BAD),
                        None if is_broken => (unreadable, theme::BAD),
                        None => (t.replaced_help().to_owned(), theme::SOFT),
                    };
                    ui.add(Label::new(theme::body(text).color(color)).wrap());
                } else if words.is_empty() {
                    ui.add(Label::new(theme::body(t.without_words())).wrap());
                } else if let Some((path, (line, problem))) = words.first().and_then(|place| {
                    let document = &self.studio.project.documents()[place.file];
                    Some((document.path.clone(), document.error.clone()?))
                }) {
                    let place = if line == 0 { path } else { format!("{path}:{line}") };
                    ui.add(Label::new(theme::strong(t.unreadable_file()).color(theme::BAD)).wrap());
                    ui.add(Label::new(theme::small(place)).wrap());
                    ui.add(Label::new(theme::body(t.problem(&problem)).color(theme::TEXT)).wrap());
                    ui.add(Label::new(theme::body(t.unreadable_file_help())).wrap());
                } else {
                    for (number, &place) in words.iter().enumerate() {
                        let next = words.get(number + 1).copied().unwrap_or(place);
                        self.word(ui, [place, next], column(panel));
                    }
                    ui.add_space(2.0);
                    ui.add(Label::new(theme::small(t.same_words())).wrap());
                }
                if !self.is_behind {
                    widgets::scroll_by_page(ui);
                }
            });
        });
        within(ui, footer, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.add(Button::new(t.save_picture()).help(t.save_picture_help())).clicked() {
                    self.studio.export_picture();
                }
                if picture.own.is_some() && ui.add(Button::new(t.restore_picture())).clicked() {
                    self.studio.remove_picture();
                }
                let size = size.map(|size| t.size_of_the_picture(size));
                let replace = Button::new(t.replace_picture());
                let replace = size.as_ref().map_or(replace, |size| replace.help(size));
                button::at_the_end(ui, replace.width(ui));
                if ui.add(replace).clicked() {
                    self.studio.replacing = Some(picture.name.clone());
                    self.actions.push(Action::Choose(Choice::Picture));
                }
            });
        });
    }

    /// One of the words of a picture, and its translation that starts at `middle`. The keyboard goes on to the next.
    fn word(&mut self, ui: &mut Ui, [place, next]: [Place; 2], middle: f32) {
        const HEIGHT: f32 = 32.0;
        let t = self.t;
        let line = self.studio.project.line(place);
        let mut text = line.translation.to_string();
        let is_draft = line.is_draft;
        let problem = line.problem.as_ref().map(|problem| t.problem(problem));
        let original = self.studio.project.original(place).text.to_owned();
        // Whole, on as many lines as it takes: two words of a picture can start the same way.
        let words = widgets::lines_of(ui, theme::body(&original), middle - ui.cursor().left() - 12.0, usize::MAX);
        let height = HEIGHT.max(words.size().y + 6.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let shown = Rect::from_min_size(rect.left_center() - vec2(0.0, words.size().y / 2.0), words.size());
        within(ui, shown, |ui| ui.add(Label::new(words)));
        let edit = widgets::line_edit(&mut text, &original).id(word_id(place));
        let field = Rect::from_center_size(rect.center(), vec2(rect.width(), HEIGHT)).with_min_x(middle);
        let response = widgets::write_line(ui, field, (10, 10), problem.is_some(), edit).accessible_name(&original);
        if response.changed() {
            self.studio.write(place, &text, is_draft);
        }
        // Taken from the next field, which would leave it too.
        let is_entered = |input: &mut InputState| input.consume_key(Modifiers::NONE, Key::Enter);
        if response.lost_focus() && ui.input_mut(is_entered) {
            ui.memory_mut(|memory| memory.request_focus(word_id(next)));
        }
        if let Some(problem) = problem {
            ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(problem.clone()));
            ui.add(Label::new(theme::small(problem).color(theme::BAD)).wrap());
        }
        if is_draft && !text.is_empty() {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), button::HEIGHT), Sense::hover());
            let review = within(ui, line.with_min_x(middle), |ui| widgets::switch(ui, true, t.to_review(), true));
            let review = review.accessible_name(format!("{}, {original}", t.to_review()));
            if widgets::explain(review, t.accept_help()).clicked() {
                self.studio.write(place, &text, false);
                ui.memory_mut(|memory| memory.request_focus(word_id(next)));
            }
        }
    }
}

/// The field of a word of a picture.
fn word_id(place: Place) -> Id {
    Id::unique(("word", place))
}
