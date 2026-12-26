//! The list of pictures, and what can be done with one of them.

use eframe::egui::{Align, Id, InputState, Key, Label, Layout, Modifiers, Rect, ScrollArea, Sense, Ui, pos2, vec2};
use sgp_engine::{Picture, Place};

use super::WantedPictures;
use super::cards::{self, Card, Grid, Shown};
use super::texts::column;
use super::view::{View, search_id};
use crate::app::Action;
use crate::button::{self, Button};
use crate::language::{self, Language};
use crate::system::Choice;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Icon, Search, caption, within, within_color};

/// Height of a field for the words of a picture, and of the switch that goes under it.
const WORD: f32 = button::HEIGHT;
const REVIEW: f32 = 24.0;
/// Between two of them, and between what is about the same words.
const WORD_GAP: f32 = 4.0;
const CLOSE: f32 = 2.0;
/// Around the words: the title, the buttons under them, and the margins.
const AROUND: f32 = 2.0 * button::HEIGHT + 62.0;

impl View<'_> {
    pub(super) fn picture_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (search, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let gallery = &mut self.studio.gallery;
        let done = widgets::search_field(ui, search, search_id(), &mut gallery.search, t, t.search_picture());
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
        let names = [WantedPictures::WithWords, WantedPictures::Replaced, WantedPictures::All];
        let names = names.map(|wanted| (wanted, name_of_the_filter(wanted, t)));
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
        let count = self.studio.gallery.rows.len();
        let found = match self.why_no_picture() {
            Some(why) => why,
            None if self.is_searching_a_picture() => t.pictures_found(count),
            None => String::new(),
        };
        widgets::announce(ui, "found", &found, false);
        within(ui, rows.with_min_y(rows.top() + 2.0), |ui| self.picture_cards(ui));
    }

    fn is_searching_a_picture(&self) -> bool {
        !self.studio.gallery.search.trim().is_empty()
    }

    /// The pictures of the list, as the menus are shown.
    fn picture_cards(&mut self, ui: &mut Ui) {
        let id = Id::unique("pictures");
        // A dialog keeps the keyboard as long as it is there.
        let takes_focus = !self.is_behind && std::mem::take(&mut self.studio.takes_focus);
        if let Some(why) = self.why_no_picture() {
            self.no_picture(ui, &why);
            // The filter can have emptied the list, and what is not drawn cannot keep the keyboard.
            if takes_focus {
                ui.memory_mut(|memory| memory.request_focus(search_id()));
            }
            return;
        }
        let gallery = &self.studio.gallery;
        let current = gallery.rows.iter().position(|&number| gallery.is_selected(number));
        let count = gallery.rows.len();
        let is_away = std::mem::take(&mut self.studio.is_away);
        let grid = Grid { id, name: self.t.list_of_pictures(), count, current, is_away };
        let done = grid.show(ui, |ui, at, place| self.picture_card(ui, id, place, at));
        self.studio.gallery.shown = done.shown;
        // Once the list is there: the click that opened it would take the keyboard away from it.
        if takes_focus {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if let Some(at) = done.opened.or(done.moved) {
            let number = self.studio.gallery.rows[at];
            self.studio.gallery.select(number);
            // A card on the edge comes whole into view.
            self.studio.is_away = true;
            // Enter, or a click on the one that is already there, goes on to its words.
            let is_open = done.opened.is_some() && current == Some(at);
            let first = self.studio.gallery.words_to_write(&self.studio.project).first().copied();
            let word = self.studio.gallery.word.or(first).filter(|_| is_open);
            if word.is_some() {
                (self.studio.gallery.word, self.studio.gallery.is_word_waiting) = (word, true);
            }
            self.studio.takes_focus = done.opened.is_some() && word.is_none();
        }
    }

    /// The words of the empty list.
    fn why_no_picture(&self) -> Option<String> {
        let (t, gallery) = (self.t, &self.studio.gallery);
        gallery.rows.is_empty().then(|| match gallery.wanted {
            _ if !self.is_searching_a_picture() => t.nothing_replaced().to_owned(),
            WantedPictures::All => t.no_picture().to_owned(),
            wanted => t.no_picture_in(name_of_the_filter(wanted, t)),
        })
    }

    /// The picture that someone looks for can be among those that the filter leaves out.
    fn no_picture(&mut self, ui: &mut Ui, why: &str) {
        let is_filtered = self.studio.gallery.wanted != WantedPictures::All && self.is_searching_a_picture();
        if widgets::nothing(ui, why, is_filtered.then_some(self.t.look_in_all_pictures())) {
            self.studio.gallery.wanted = WantedPictures::All;
            self.studio.gallery.list();
            self.studio.is_away = true;
        }
    }

    /// A picture of the list: what it looks like in the game, its name, and what is left to do.
    fn picture_card(&mut self, ui: &mut Ui, id: Id, place: Rect, at: usize) -> Shown {
        let t = self.t;
        let number = self.studio.gallery.rows[at];
        let (words, known) = self.studio.gallery.count(&self.studio.project, number);
        let gallery = &self.studio.gallery;
        let picture = gallery.picture(number);
        // The picture of the translation has its own words.
        let known = known.filter(|_| !picture.is_replaced());
        let left = known.map_or_default(|(_, left)| left);
        let (state, color) = match (&picture.problem, &picture.own, words, known) {
            (Some(_), ..) => (t.is_ignored().to_owned(), theme::BAD),
            (None, Some(_), ..) => (t.is_replaced().to_owned(), theme::SOFT),
            (None, None, 0, _) => (String::new(), theme::FAINT),
            (None, None, _, None) => (t.unreadable().to_owned(), theme::BAD),
            // In a few signs: the cards are narrow.
            (None, None, _, Some((translated, _))) => (t.words_done(words, translated), theme::FAINT),
        };
        let name = t.picture(&picture.name, picture.screen);
        let in_words = match (words, known) {
            (1.., Some((translated, _))) if picture.own.is_none() => t.words(words, translated),
            _ => state.clone(),
        };
        let said = if in_words.is_empty() { name.clone() } else { format!("{name}, {in_words}") };
        let short = known.filter(|_| words > 0).map(|(translated, _)| format!("{translated}/{words}"));
        let card = Card {
            name: &name,
            state: [&state, short.as_ref().unwrap_or(&state)],
            color,
            share: known.filter(|_| words > 0).map(|(translated, _)| translated as f64 / words as f64),
            left,
            said: said + &t.left(left.to_review, left.wrong),
            is_current: gallery.is_selected(number),
        };
        let shown = card.show(ui, id.with(number), place, t);
        cards::thumbnail(ui, shown.picture, gallery.thumbnail(&picture.name));
        if gallery.needs_thumbnail(&picture.name) {
            let file = picture.name.clone();
            self.studio.ask_for_thumbnail(&file, cards::pixels(ui, shown.picture));
        }
        shown
    }

    /// Height that would show all the words of the picture. What is written in them does not change it: the screen
    /// keeps its size.
    pub(super) fn height_of_the_words(&mut self) -> f32 {
        let words = self.studio.gallery.words_to_write(&self.studio.project).len();
        AROUND + words as f32 * (WORD + WORD_GAP)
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
        self.title_of_the_picture(ui, line, &picture);
        let problem = picture.problem.as_ref().map(|problem| t.problem(problem));
        let (has_former, is_replaced) = (self.studio.has_former(&picture.name), picture.is_replaced());
        let placed = match (is_replaced, has_former) {
            (true, false) => t.replaced_help(),
            (true, true) => t.another_picture(),
            (false, _) => t.original_is_back(),
        };
        let is_new = self.studio.placed.as_ref() == Some(&picture.name);
        let told = problem.as_deref().or(is_new.then_some(placed));
        widgets::announce(ui, "picture", told.unwrap_or_default(), false);
        let words = self.studio.gallery.words_to_write(&self.studio.project).to_vec();
        let mut is_wanted_back = false;
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(&picture.name);
        // Away from the round corners.
        let list = list.scroll_bar_rect(panel.shrink2(vec2(0.0, 9.0)));
        within_color(ui, panel.shrink2(vec2(12.0, 8.0)), theme::WELL, |ui| {
            // In the margin, away from the fields.
            ui.spacing_mut().scroll.bar_outer_margin = -8.0;
            list.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if let Some(problem) = problem {
                    ui.add(Label::new(theme::body(problem).color(theme::BAD)).wrap());
                }
                if is_replaced {
                    ui.add(Label::new(theme::body(t.replaced_help())).wrap());
                }
                // The way back to the one that was there before, even if this one cannot be read.
                if picture.own.is_some() && has_former {
                    ui.add_space(4.0);
                    is_wanted_back = is_one_click(&ui.add(Button::new(t.put_former_back())));
                }
                if is_replaced {
                    // Its words have no field: the picture of the translation has its own.
                } else if words.is_empty() {
                    if picture.problem.is_none() {
                        ui.add(Label::new(theme::body(t.without_words())).wrap());
                    }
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
                    ui.spacing_mut().item_spacing.y = CLOSE;
                    for (number, &place) in words.iter().enumerate() {
                        let next = words.get(number + 1).copied().unwrap_or(place);
                        self.word(ui, [place, next], column(panel));
                    }
                    ui.add_space(4.0);
                    ui.add(Label::new(theme::small(t.same_words())).wrap());
                }
                self.studio.gallery.is_word_waiting = false;
                if !self.is_behind {
                    widgets::scroll_by_page(ui);
                }
            });
        });
        within(ui, footer, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // In the order that someone draws one: save it, put the new one in its place, go back.
                let size = self.studio.gallery.size(&self.studio.project).map(|size| t.size_of_the_picture(size));
                let replace = Button::new(t.replace_picture());
                let replace = size.as_ref().map_or(replace, |size| replace.help(size));
                let back = match &picture.own {
                    Some(_) => Some(t.restore_picture()),
                    None => has_former.then_some(t.put_yours_back()),
                };
                let back = back.map(Button::new);
                let gap = ui.spacing().item_spacing.x;
                let others = replace.width(ui) + back.map_or(0.0, |back| gap + back.width(ui));
                let save = Button::new(t.save_picture()).help(t.save_picture_help());
                let has_words = save.width(ui) + gap + others <= ui.available_width();
                if ui.add(if has_words { save } else { save.without_words(Icon::Save) }).clicked() {
                    self.studio.export_picture();
                }
                if ui.add(replace).clicked() {
                    self.studio.replacing = Some(picture.name.clone());
                    self.actions.push(Action::Choose(Choice::Picture));
                }
                // The other way back comes in its place.
                if back.is_some_and(|back| is_one_click(&ui.add(back))) {
                    if picture.own.is_some() {
                        self.studio.remove_picture();
                    } else {
                        is_wanted_back = true;
                    }
                }
            });
        });
        if is_wanted_back {
            self.studio.put_back(&picture.name);
        }
    }

    /// The name of a picture, then that of its file and its size as long as there is room for them.
    fn title_of_the_picture(&mut self, ui: &mut Ui, line: Rect, picture: &Picture) {
        let title = self.t.picture(&picture.name, picture.screen);
        let start = line.left_center() + vec2(2.0, 0.0);
        let shown = caption(ui, theme::strong(&title), start, line.right() - start.x);
        widgets::is_a_title(&shown, &title);
        let file = picture.name.rsplit('/').next().filter(|file| *file != title).map(str::to_owned);
        let size = self.studio.gallery.size(&self.studio.project);
        let size = size.map(|(width, height)| format!("{width} × {height}"));
        let details: Vec<_> = [file, size].into_iter().flatten().collect();
        let after = pos2(shown.rect.right() + 10.0, start.y);
        for count in (1..=details.len()).rev() {
            // The light of the screen falls there: a faint text would not be read.
            let words = theme::small(details[..count].join(" · ")).color(theme::SOFT);
            let width = widgets::width_of(ui, words.clone());
            if width <= line.right() - after.x {
                caption(ui, words, after, width + 1.0);
                return;
            }
        }
    }

    /// One of the words of a picture, and its translation that starts at `middle`. The keyboard goes on to the next.
    fn word(&mut self, ui: &mut Ui, [place, next]: [Place; 2], middle: f32) {
        let t = self.t;
        let line = self.studio.project.line(place);
        let mut text = line.translation.to_string();
        let is_draft = line.is_draft;
        let problem = line.problem.as_ref().map(|problem| t.problem(problem));
        let original = self.studio.project.original(place).text.to_owned();
        let language = language::own_name(&self.studio.project.info().language).to_owned();
        // Whole, on as many lines as it takes: two words of a picture can start the same way.
        let words = widgets::lines_of(ui, theme::body(&original), middle - ui.cursor().left() - 12.0, usize::MAX);
        let height = WORD.max(words.size().y + 6.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let shown = Rect::from_min_size(rect.left_center() - vec2(0.0, words.size().y / 2.0), words.size());
        within(ui, shown, |ui| ui.add(Label::new(words)));
        let edit = widgets::line_edit(&mut text, &language).id(word_id(place));
        let field = Rect::from_center_size(rect.center(), vec2(rect.width(), WORD)).with_min_x(middle);
        let response = widgets::write_line(ui, field, (10, 10), problem.is_some(), edit).accessible_name(&original);
        let gallery = &mut self.studio.gallery;
        if gallery.is_word_waiting && gallery.word == Some(place) {
            response.request_focus();
            response.scroll_to_me(None);
        } else if response.has_focus() {
            gallery.word = Some(place);
        }
        if response.changed() {
            self.studio.write(place, &text, is_draft);
        }
        // Taken from the next field, which would leave it too.
        let is_entered = |input: &mut InputState| input.consume_key(Modifiers::NONE, Key::Enter);
        if response.lost_focus() && ui.input_mut(is_entered) {
            ui.memory_mut(|memory| memory.request_focus(word_id(next)));
        }
        // What is about these words stays under their field, and away from the next one.
        let is_to_review = is_draft && !text.is_empty();
        let has_more = is_to_review || problem.is_some();
        if let Some(problem) = problem {
            ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(problem.clone()));
            let problem = theme::small(problem).color(theme::BAD);
            let problem = widgets::lines_of(ui, problem, rect.right() - middle, usize::MAX);
            let (line, _) = ui.allocate_exact_size(vec2(rect.width(), problem.size().y), Sense::hover());
            within(ui, line.with_min_x(middle), |ui| ui.add(Label::new(problem)));
        }
        if is_to_review {
            let (line, _) = ui.allocate_exact_size(vec2(rect.width(), REVIEW), Sense::hover());
            let review = within(ui, line.with_min_x(middle), |ui| {
                ui.spacing_mut().interact_size.y = REVIEW;
                widgets::switch(ui, true, t.to_review(), true)
            });
            let review = review.accessible_name(format!("{}, {original}", t.to_review()));
            if widgets::explain(review, t.accept_help()).clicked() {
                self.studio.write(place, &text, false);
                // The field that comes after would leave the keyboard when the mouse is released: it takes it once drawn.
                (self.studio.gallery.word, self.studio.gallery.is_word_waiting) = (Some(next), true);
                ui.memory_mut(|memory| memory.request_focus(word_id(next)));
            }
        }
        ui.add_space(if has_more { 3.0 * WORD_GAP } else { WORD_GAP } - CLOSE);
    }
}

fn name_of_the_filter(wanted: WantedPictures, t: Language) -> &'static str {
    match wanted {
        WantedPictures::WithWords => t.with_words(),
        WantedPictures::Replaced => t.replaced(),
        WantedPictures::All => t.all_pictures(),
    }
}

/// The field of a word of a picture.
fn word_id(place: Place) -> Id {
    Id::unique(("word", place))
}
