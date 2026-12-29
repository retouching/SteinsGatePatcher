//! The list of texts, and the text being translated.

use std::ops::Range;

use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::{
    Align, FontFamily, FontId, Id, InputState, Key, KeyboardShortcut, Label, Layout, Margin, Modifiers, Rect, Response,
    RichText, Role, ScrollArea, Sense, TextBuffer, TextEdit, Ui, WidgetText, pos2, vec2,
};
use sgp_engine::{Place, ProblemKind, Section, find_words};

use super::sets::{number, ring, warning};
use super::view::{View, search_id, writing, writing_font, written};
use super::{Filter, Part};
use crate::app::Action;
use crate::button::{self, Button};
use crate::language::{self, Language};
use crate::theme;
use crate::view::{USUAL, is_one_click};
use crate::widgets::{self, Choices, Icon, Search, Way, caption, line_of, within, within_color};

/// Height of a line of the list.
const ROW: f32 = 30.0;
const NEW_LINE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);

impl View<'_> {
    /// The files or the menus of the part, or the texts of one of them.
    pub(super) fn text_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (search, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        match widgets::search_field(ui, search, search_id(), &mut self.studio.words, t, t.search()) {
            Search::Changed => self.studio.search(),
            Search::Entered => _ = self.studio.rows.first().copied().inspect(|&first| self.studio.select(first)),
            Search::Nothing => {}
        }
        let rest = rest.with_min_y(rest.top() + 6.0);
        let (header, rest) = rest.split_top_bottom_at_y(rest.top() + self.height_of_the_header(ui));
        let found = self.studio.is_searching().then(|| self.what_was_found());
        let words = match &found {
            Some(found) => found.clone(),
            None if self.studio.is_choosing || !self.studio.rows.is_empty() => String::new(),
            None => self.why_no_row(),
        };
        widgets::announce(ui, "found", &words, false);
        if let Some(found) = found {
            let found = widgets::lines_of(ui, theme::body(found), header.width() - 16.0, 2);
            let start = header.left_center() + vec2(8.0, -found.size().y / 2.0);
            within(ui, Rect::from_min_size(start, found.size()), |ui| ui.add(Label::new(found)));
        } else {
            self.header(ui, header);
        }
        let rest = rest.with_min_y(rest.top() + 6.0);
        if self.studio.is_choosing {
            within(ui, rest, |ui| match self.studio.part {
                Part::Texts(Section::Story) => self.files(ui),
                _ => self.cards(ui),
            });
            return;
        }
        let (filters, rows) = rest.split_top_bottom_at_y(rest.top() + button::HEIGHT);
        // Where the texts of the list start.
        let filters = filters.shrink2(vec2(8.0, 0.0));
        let names = [Filter::All, Filter::ToDo, Filter::ToReview, Filter::Problems];
        let names = names.map(|filter| (filter, name_of_the_filter(filter, t)));
        let current = self.studio.filter;
        if let Some(filter) = within(ui, filters, |ui| widgets::choice(ui, filters, t.shown_texts(), current, &names)) {
            self.studio.set_filter(filter);
        }
        within(ui, rows.with_min_y(rows.top() + 2.0), |ui| self.rows(ui));
    }

    fn rows(&mut self, ui: &mut Ui) {
        let t = self.t;
        if self.studio.rows.is_empty() {
            self.no_row(ui);
            return;
        }
        let names = if self.studio.is_searching() { self.widest_name(ui) } else { 0.0 };
        let current = self.studio.rows.iter().position(|&place| place == self.studio.current);
        let is_away = std::mem::take(&mut self.studio.is_away);
        let is_searching = self.studio.is_searching();
        let name = if is_searching { t.found_texts().into() } else { t.texts_of(&self.name_of(self.studio.set)) };
        let area = widgets::whole_rows(ui.max_rect(), ROW);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("texts");
        let (mut opened, mut moved) = (None, None);
        Choices::show(ui, (list_id(), area), (Role::ListBox, &name), |ui, group| {
            ui.spacing_mut().item_spacing.y = 0.0;
            moved = group.moved(ui, current, self.studio.rows.len(), Way::Down).map(|row| self.studio.rows[row]);
            if group.has_keyboard() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
                opened = current.map(|row| self.studio.rows[row]);
            }
            list.show_rows(ui, ROW, self.studio.rows.len(), |ui, range| {
                if let Some(row) = current.filter(|_| is_away) {
                    widgets::scroll_to_row(ui, ROW, row, range.start);
                }
                for &place in &self.studio.rows[range] {
                    let row = self.row(ui, place, names);
                    if place == self.studio.current {
                        group.mark(ui, &row, theme::INSIDE);
                    }
                    if is_one_click(&row) {
                        opened = Some(place);
                    }
                }
            });
        });
        if let Some(place) = opened {
            self.studio.select(place);
        } else if let Some(place) = moved {
            self.studio.browse(place);
        }
    }

    /// The title of the results.
    fn what_was_found(&self) -> String {
        let (t, count) = (self.t, self.studio.rows.len());
        match self.studio.filter {
            _ if count > 0 => t.texts_found(count),
            Filter::All => t.nothing_found().to_owned(),
            filter => t.nothing_found_in(name_of_the_filter(filter, t)),
        }
    }

    /// The words of the empty list. What is looked for can be somewhere else in the game.
    fn why_no_row(&self) -> String {
        let (t, studio) = (self.t, &*self.studio);
        let here = match studio.filter {
            _ if studio.is_unreadable(studio.current.file) => t.unreadable_file(),
            Filter::All | Filter::ToDo => t.nothing_to_do(),
            Filter::ToReview => t.nothing_to_review(),
            Filter::Problems => t.no_problem(),
        };
        match (self.elsewhere(), studio.wanted_in_the_videos()) {
            (0, 0) => here.to_owned(),
            (0, lines) => format!("{here}\n{}", t.in_the_videos(lines)),
            (texts, _) => format!("{here}\n{}", t.elsewhere(texts)),
        }
    }

    /// How many texts the filter keeps outside of the list.
    fn elsewhere(&self) -> usize {
        if self.studio.filter == Filter::All { 0 } else { self.studio.wanted_elsewhere() }
    }

    fn no_row(&mut self, ui: &mut Ui) {
        let (t, studio) = (self.t, &mut *self.studio);
        if studio.is_searching() {
            // The title of the results already says that there are none.
            let way_out = (studio.filter != Filter::All).then_some(t.look_in_all());
            if widgets::nothing(ui, "", way_out) {
                studio.set_filter(Filter::All);
            }
            return;
        }
        let is_elsewhere = self.elsewhere() + self.studio.wanted_in_the_videos() > 0;
        let way_out = is_elsewhere.then_some(t.go_there());
        if widgets::nothing(ui, &self.why_no_row(), way_out) {
            self.studio.go_to_wanted();
        }
    }

    /// Room for the names of the files and of the menus where something was found.
    fn widest_name(&self, ui: &Ui) -> f32 {
        const MOST: f32 = 84.0;
        let mut sets: Vec<_> = self.studio.rows.iter().map(|&place| self.studio.set_of(place)).collect();
        sets.dedup();
        let font = FontId::proportional(13.0);
        let width = |set| ui.painter().layout_no_wrap(self.name_of(set), font.clone(), theme::FAINT).size().x;
        sets.into_iter().map(width).fold(0.0, f32::max).min(MOST)
    }

    /// A text of the list: its number or where it is, its state, who speaks and the start of what is said.
    fn row(&self, ui: &mut Ui, place: Place, names: f32) -> Response {
        let studio = &*self.studio;
        let (line, original) = (studio.project.line(place), studio.project.original(place));
        let is_current = place == studio.current;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
        let is_translated = !line.translation.is_empty();
        // The results show the text where the words were found.
        let is_official =
            !is_translated || studio.is_searching() && find_words(&line.translation, &studio.words).is_none();
        let text = if is_official { original.text } else { &line.translation }.replace('\n', " ");
        let speaker = original.speaker.map(|name| studio.project.speaker(name));
        // In the glossary and in the mails, what the text is takes the place of who speaks.
        let section = studio.project.documents()[place.file].section;
        let speaker = speaker.or_else(|| self.t.kind(section, original.context?));
        let is_unreadable = studio.is_unreadable(place.file);
        let state = match (&line.problem, is_translated, line.is_draft) {
            (Some(problem), ..) => self.t.problem(problem),
            _ if is_unreadable => self.t.unreadable_file().to_owned(),
            (None, true, true) => self.t.to_review().to_owned(),
            (None, true, false) => String::new(),
            (None, false, _) => self.t.to_do().to_owned(),
        };
        let name = studio.is_searching().then(|| self.name_of(studio.set_of(place)));
        let number_of_it = name.clone().unwrap_or_else(|| studio.number(place).0.to_string());
        let said = [speaker.unwrap_or_default(), &text].join(" ");
        let words =
            [&number_of_it, &state, said.trim()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>();
        widgets::is_an_option(&response, Role::ListBoxOption, &words.join(", "), is_current);
        widgets::line_back(ui, &response, is_current);
        let mut left = rect.left() + 8.0;
        let middle = rect.center().y;
        if let Some(name) = name {
            line_of(ui, theme::small(name), pos2(left, middle), names);
            left += names + 9.0;
        } else {
            let is_wrong = line.problem.is_some() || is_unreadable;
            let color = if is_wrong { theme::BAD } else { theme::FAINT };
            number(ui, &number_of_it, pos2(left + 24.0, middle), color);
            left += 34.0;
        }
        // Each state has a shape: a color alone is not seen by everyone.
        let mark = pos2(left + 2.0, middle);
        match (&line.problem, is_translated, line.is_draft) {
            (Some(_), ..) => warning(ui, mark),
            _ if is_unreadable => warning(ui, mark),
            (None, true, true) => ring(ui, mark),
            (None, true, false) => _ = ui.painter().circle_filled(mark, 2.8, theme::GLOW),
            (None, false, _) => {}
        }
        left += 13.0;
        if let Some(speaker) = speaker {
            let color = if is_translated { theme::SOFT } else { theme::FAINT };
            let name = RichText::new(speaker).font(FontId::new(13.0, theme::medium())).color(color);
            left += line_of(ui, name, pos2(left, middle), rect.right() - left - 8.0) + 7.0;
        }
        let color = if is_official { theme::FAINT } else { theme::TEXT };
        let room = rect.right() - left - 8.0;
        let text = match find_words(&text, &studio.words) {
            Some(found) => around(ui, &text, found, room).into(),
            None => WidgetText::from(theme::small(text).color(color)),
        };
        line_of(ui, text, pos2(left, middle), room);
        response
    }

    /// The original on the left, and the translation on the right.
    pub(super) fn editor(&mut self, ui: &mut Ui, area: Rect) {
        let (header, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let (panels, footer) = rest.split_top_bottom_at_y(rest.bottom() - button::HEIGHT);
        let mut panels = Rect::from_min_max(panels.min + vec2(0.0, 6.0), panels.max - vec2(0.0, 8.0));
        if let Some(problem) = &self.studio.project.line(self.studio.current).problem {
            panels.max.y -= explain(ui, panels, &self.t.problem(problem)) + 6.0;
        }
        let right = panels.with_min_x(column(panels));
        self.editor_header(ui, header);
        self.original(ui, panels.with_max_x(right.left() - 10.0));
        let error = self.studio.project.documents()[self.studio.current.file].error.clone();
        let t = self.t;
        let words = error.as_ref().map(|(_, problem)| format!("{}. {}", t.unreadable_file(), t.problem(problem)));
        widgets::announce(ui, "unreadable", &words.unwrap_or_default(), false);
        match error {
            Some((line, problem)) => {
                let file = self.studio.project.documents()[self.studio.current.file].path.clone();
                // There is no field for the keyboard: it goes on along the texts, if they are in the list.
                let has_rows = !self.studio.is_choosing && !self.studio.rows.is_empty();
                self.unreadable_file(ui, [right, footer], &file, (line, &problem), has_rows.then(list_id));
            }
            None => {
                self.translation(ui, right);
                within(ui, footer, |ui| self.editor_footer(ui));
            }
        }
    }

    /// Who speaks, and what the screen shows.
    fn editor_header(&mut self, ui: &mut Ui, area: Rect) {
        const GAP: f32 = 10.0;
        let t = self.t;
        let rest = self.screen_choice(ui, area);
        let place = self.studio.current;
        let (number, count) = self.studio.number(place);
        let count = format!("{} / {}", t.number(number), t.number(count));
        let mut at = area.left_center() + vec2(2.0, 0.0);
        if let Some(title) = self.title_of(place) {
            let shown = caption(ui, theme::strong(&title), at, rest.right() - at.x);
            widgets::is_a_title(&shown, &title);
            at.x = shown.rect.right() + GAP;
        }
        // The title comes first, then the number, then the word that names it. This word is not in a small window, where
        // it would come and go with the length of the titles.
        let is_wide = ui.ctx().content_rect().width() >= USUAL.x;
        let counts = [format!("{} {count}", t.text()), count];
        // The light of the screen falls there: a faint text would not be read.
        let mut counts = counts.iter().skip(usize::from(!is_wide)).map(|count| {
            let count = theme::small_figures(ui, count, theme::SOFT);
            ui.painter().layout_job(count)
        });
        let room = rest.right() - at.x;
        if let Some(count) = counts.find(|count| count.size().x <= room) {
            caption(ui, count, at, room);
        }
    }

    /// Who says a text, what it is in the glossary or in the mails, or else the menu or the list where it is.
    fn title_of(&self, place: Place) -> Option<String> {
        let project = &self.studio.project;
        let original = project.original(place);
        if let Some(speaker) = original.speaker {
            return Some(speaker.to_owned());
        }
        let document = &project.documents()[place.file];
        let section = document.section;
        match (section, self.studio.set_of(place)) {
            (Section::Interface | Section::Launcher, set @ super::Set::Menu(_)) => Some(self.name_of(set)),
            // The characters, which are not a scene.
            (Section::Story, set) if !document.name.contains('/') => Some(self.name_of(set)),
            // The contexts of the scenes are numbers, which say nothing.
            _ => {
                let context = original.context.filter(|context| context.parse::<u32>().is_err())?;
                Some(self.t.context(section, context))
            }
        }
    }

    fn original(&mut self, ui: &mut Ui, area: Rect) {
        let place = self.studio.current;
        let original = self.studio.project.original(place);
        let former = self.studio.project.line(place).former();
        // Some have the same words twice, and some screens are made of several of them.
        let mut pictures: Vec<String> = Vec::new();
        for (name, screen) in self.studio.project.pictures_with(place) {
            let name = self.t.picture(name, Some(screen));
            if !pictures.contains(&name) {
                pictures.push(name);
            }
        }
        let section = self.studio.project.documents()[place.file].section;
        let notes = match original.room {
            _ if is_an_address(original.text) => self.t.an_address().to_owned(),
            _ if !pictures.is_empty() => String::new(),
            // The picture shows the rest.
            _ if section == Section::Launcher => self.t.word_of_the_launcher(original.context).to_owned(),
            Some((lines, letters)) => self.t.room(lines, letters),
            None => original.notes.lines().map(|note| self.t.note(section, note)).collect::<Vec<_>>().join("\n"),
        };
        theme::well(ui.painter(), area);
        // Its frame can be lower than what egui keeps for a list.
        let list = ScrollArea::vertical().auto_shrink(false).min_scrolled_height(0.0).id_salt(("original", place));
        // Away from the round corners.
        let list = list.scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
        within_color(ui, area.shrink2(vec2(12.0, 10.0)), theme::WELL, |ui| {
            list.show(ui, |ui| {
                for note in notes.lines() {
                    ui.add(Label::new(theme::small(note)).wrap());
                }
                ui.add(Label::new(writing(original.text, theme::TEXT)).wrap().selectable(true));
                if !pictures.is_empty() {
                    ui.add(Label::new(theme::small(self.t.in_pictures(&pictures))).wrap());
                }
                if let Some(former) = former {
                    ui.add_space(6.0);
                    ui.add(Label::new(theme::small(self.t.former())).wrap());
                    ui.add(Label::new(writing(former, theme::SOFT)).wrap().selectable(true));
                }
                if !self.is_behind {
                    widgets::scroll_by_page(ui);
                }
            });
        });
    }

    fn translation(&mut self, ui: &mut Ui, area: Rect) {
        let place = self.studio.current;
        let (line, original) = (self.studio.project.line(place), self.studio.project.original(place));
        let (mut text, is_draft, is_wrong) = (line.translation.to_string(), line.is_draft, line.problem.is_some());
        // Someone who listens to the window hears all that is around the field.
        let problem = line.problem.as_ref().map_or_default(|problem| self.t.problem(problem));
        let about = [&problem, original.speaker.unwrap_or_default(), original.text];
        let about = about.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        let language = language::own_name(&self.studio.project.info().language).to_owned();
        theme::well(ui.painter(), area);
        let mut lay = |ui: &Ui, text: &dyn TextBuffer, width: f32| written(ui, text.as_str(), width);
        let field = TextEdit::multiline(&mut text)
            .id(field_id(place))
            .font(writing_font())
            .layouter(&mut lay)
            .hint_text(writing(&language, theme::FAINT))
            .return_key(NEW_LINE);
        let margin = Margin::symmetric(12, 10);
        let response = within_color(ui, area, theme::WELL, |ui| widgets::write_text(ui, place, margin, field));
        let response = response.accessible_name(self.t.translation());
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(about));
        widgets::edge_of_a_field(ui, area, theme::PANEL, &response, is_wrong);
        // A dialog keeps the keyboard as long as it is there.
        if !self.is_behind && std::mem::take(&mut self.studio.takes_focus) {
            response.request_focus();
        }
        if response.changed() {
            self.studio.write(place, &text.replace('\r', ""), is_draft);
        }
        // egui takes Shift + Enter for Enter too: the new line comes first.
        let is_next = |input: &mut InputState| {
            !input.consume_shortcut(&NEW_LINE) && input.consume_key(Modifiers::NONE, Key::Enter)
        };
        if response.has_focus() && ui.input_mut(is_next) {
            self.studio.step(true);
        }
    }

    /// In the place of the translation, when its file cannot be read: nothing is written over it.
    /// `list` is where the keyboard can go on.
    pub(super) fn unreadable_file(
        &mut self,
        ui: &mut Ui,
        [area, footer]: [Rect; 2],
        file: &str,
        (line, problem): (usize, &ProblemKind),
        list: Option<Id>,
    ) {
        let t = self.t;
        let path = self.studio.folder().join(file);
        let name = file.rsplit('/').next().unwrap_or(file);
        let place = if line == 0 { name.to_owned() } else { format!("{name}:{line}") };
        theme::well(ui.painter(), area);
        let words = ScrollArea::vertical().auto_shrink(false).id_salt("unreadable");
        let words = words.scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
        within_color(ui, area.shrink2(vec2(12.0, 10.0)), theme::WELL, |ui| {
            words.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                // The first line stands at the height of the first line of the original.
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal_wrapped(|ui| {
                    ui.add(Label::new(theme::strong(t.unreadable_file()).color(theme::BAD)));
                    ui.add(Label::new(theme::small(place)).selectable(true)).on_hover_text(file);
                });
                ui.add(Label::new(theme::body(t.problem(problem)).color(theme::TEXT)).wrap());
                ui.add(Label::new(theme::body(t.unreadable_file_help())).wrap());
                if !self.is_behind {
                    widgets::scroll_by_page(ui);
                }
            });
        });
        within(ui, footer, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let open = Button::main(t.open_folder());
                button::at_the_end(ui, open.width(ui));
                let open = ui.add(open);
                if !self.is_behind && std::mem::take(&mut self.studio.takes_focus) {
                    let place = list.unwrap_or(open.id);
                    ui.memory_mut(|memory| memory.request_focus(place));
                }
                if open.clicked() {
                    self.actions.push(Action::Open(path));
                }
            });
        });
    }

    /// What can be done with the text. The line ends with the way to the next one.
    fn editor_footer(&mut self, ui: &mut Ui) {
        /// Between the switch and the button that follows it.
        const APART: f32 = 12.0;
        let t = self.t;
        let place = self.studio.current;
        let line = self.studio.project.line(place);
        let (is_draft, translation) = (line.is_draft, line.translation.clone());
        let tags = tags(self.studio.project.original(place).text);
        let is_last = self.studio.next(true).is_none();
        let last = match self.studio.filter {
            _ if self.studio.is_searching() => t.last_found(),
            Filter::All => t.last_text(),
            _ => t.last_kept(),
        };
        let next = Button::main(t.next()).help(t.next_help()).unless(is_last.then_some(last));
        let copy = Button::new(t.copy_original()).help(t.copy_original_help());
        let area = ui.max_rect();
        let review = widgets::width_of_a_switch(ui, t.to_review());
        let (left, right) = area.split_left_right_at_x(area.right() - next.width(ui) - APART - review);
        let across = Layout::left_to_right(Align::Center);
        within(ui, left.with_max_x(left.right() - 2.0 * APART), |ui| {
            ui.with_layout(across, |ui| {
                // The tags of the original come first, up to half of the line.
                let (room, gap) = (ui.available_width(), ui.spacing().item_spacing.x);
                let all_tags: f32 = tags.iter().map(|tag| gap + Button::new(tag).width(ui)).sum();
                let has_words = copy.width(ui) <= (room - all_tags).max(room / 2.0);
                let copy = if has_words { copy } else { copy.without_words(Icon::Copy) };
                if ui.add(copy).clicked() {
                    let original = self.studio.project.original(place).text.to_owned();
                    self.remember(ui, place, &translation);
                    self.studio.write(place, &original, is_draft);
                    self.studio.takes_focus = true;
                }
                let label = theme::small(format!("{}{}", t.insert(), t.colon()));
                if !tags.is_empty() && widgets::width_of(ui, label.clone()) + all_tags <= ui.available_width() {
                    ui.add(Label::new(label));
                }
                if let Some(tag) = widgets::tags(ui, &tags, t.insert_tag(), [t.tags(), t.more_tags()]) {
                    self.insert(ui, tag);
                }
            });
        });
        within(ui, right, |ui| {
            ui.with_layout(across, |ui| {
                ui.spacing_mut().item_spacing.x = APART;
                let has_text = !translation.is_empty();
                let review = widgets::switch(ui, has_text, t.to_review(), is_draft && has_text);
                if review.clicked() {
                    self.studio.write(place, &translation, !is_draft);
                }
                widgets::explain(review, if has_text { t.to_review_help() } else { t.write_first() });
                if ui.add(next).clicked() {
                    self.studio.step(true);
                }
            });
        });
    }

    /// Ctrl + Z gives this text back, even if the keyboard was never in the field: egui only follows a field
    /// that has it.
    fn remember(&self, ui: &Ui, place: Place, text: &str) {
        let mut state = TextEdit::load_state(ui.ctx(), field_id(place)).unwrap_or_default();
        let mut undoer = state.undoer();
        undoer.add_undo(&(state.cursor.char_range().unwrap_or_default(), text.to_owned()));
        state.set_undoer(undoer);
        state.store(ui.ctx(), field_id(place));
    }

    /// Puts a tag where the cursor is, around the selected words.
    fn insert(&mut self, ui: &Ui, tag: &str) {
        let place = self.studio.current;
        self.remember(ui, place, &self.studio.project.line(place).translation);
        let line = self.studio.project.line(place);
        let (is_draft, text): (_, Vec<char>) = (line.is_draft, line.translation.chars().collect());
        let mut state = TextEdit::load_state(ui.ctx(), field_id(place)).unwrap_or_default();
        let selected = state.cursor.char_range().map(|range| range.as_sorted_char_range());
        let (start, end) = selected.map_or((text.len(), text.len()), |range| (range.start.0, range.end.0));
        let (start, end) = (start.min(text.len()), end.min(text.len()));
        let (open, close) = tag.split_once('…').unwrap_or((tag, ""));
        let part = |from: usize, to: usize| text[from..to].iter().collect::<String>();
        let written = [&part(0, start), open, &part(start, end), close, &part(end, text.len())].concat();
        self.studio.write(place, &written, is_draft);
        let cursor = CCursor::new(end + open.chars().count());
        state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
        state.store(ui.ctx(), field_id(place));
        self.studio.takes_focus = true;
    }
}

fn name_of_the_filter(filter: Filter, t: Language) -> &'static str {
    match filter {
        Filter::All => t.all(),
        Filter::ToDo => t.to_do(),
        Filter::ToReview => t.to_review(),
        Filter::Problems => t.with_problems(),
    }
}

/// Whether a text is only an e-mail address.
fn is_an_address(text: &str) -> bool {
    let is_one = |(name, place): (&str, &str)| !name.is_empty() && place.contains('.');
    text.split_once('@').is_some_and(is_one) && !text.contains(char::is_whitespace)
}

/// A line of the results, with what was found in white. If the start of the text takes all the room, it starts up to
/// two words before, as long as what was found is whole.
fn around(ui: &Ui, text: &str, found: Range<usize>, room: f32) -> LayoutJob {
    let write = |job: &mut LayoutJob, text: &str, family, color| {
        job.append(text, 0.0, TextFormat::simple(FontId::new(13.0, family), color));
    };
    let start_at = |start: usize| {
        let mut job = LayoutJob::default();
        write(&mut job, if start > 0 { "…" } else { "" }, FontFamily::Proportional, theme::FAINT);
        write(&mut job, &text[start..found.start], FontFamily::Proportional, theme::FAINT);
        write(&mut job, &text[found.clone()], theme::medium(), theme::TEXT);
        job
    };
    let fits = |job: &LayoutJob| ui.painter().layout_job(job.clone()).size().x <= room - 12.0;
    let mut job = start_at(0);
    if !fits(&job) {
        let blanks = text[..found.start].char_indices().rev().filter(|(_, c)| c.is_whitespace());
        let starts = blanks.map(|(at, blank)| at + blank.len_utf8()).filter(|&at| at < found.start).take(2);
        job = starts.map(start_at).take_while(fits).last().unwrap_or_else(|| start_at(found.start));
    }
    write(&mut job, &text[found.end..], FontFamily::Proportional, theme::FAINT);
    job
}

fn list_id() -> Id {
    Id::unique("texts")
}

/// Each text keeps its own cursor, and what can be undone.
fn field_id(place: Place) -> Id {
    Id::unique(("translation", place))
}

/// Where the translations start, at the right of the originals.
pub(super) fn column(area: Rect) -> f32 {
    (area.center().x + 5.0).round()
}

/// What is wrong with a translation, under it at the bottom of an area. Returns the height it takes.
fn explain(ui: &mut Ui, area: Rect, problem: &str) -> f32 {
    const MARK: f32 = 18.0;
    /// Next to a narrow translation, it goes on under the original.
    const LEAST: f32 = 320.0;
    let under = area.with_min_x(column(area));
    let text = RichText::new(problem).small().color(theme::BAD);
    let text = widgets::lines_of(ui, text, under.width().max(LEAST).min(area.width()) - MARK - 2.0, usize::MAX);
    let size = text.size();
    let left = under.left().min(area.right() - size.x - MARK - 2.0);
    let place = Rect::from_min_size(pos2(left + MARK, area.bottom() - size.y), size + vec2(1.0, 0.0));
    warning(ui, pos2(left + 9.0, place.top() + size.y / text.rows.len().max(1) as f32 / 2.0));
    within(ui, place, |ui| ui.add(Label::new(text)));
    size.y
}

/// The tags of a text, once each. Those that go around some words are shown as `{tip}…{/tip}`. The readings of the
/// Japanese characters are words of the original.
fn tags(text: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let text = text.replace("{{", "");
    for part in text.split('{').skip(1) {
        let Some((tag, _)) = part.split_once('}').filter(|(tag, _)| !tag.starts_with('/')) else { continue };
        let name = tag.split_whitespace().next().unwrap_or(tag);
        if name == "ruby" {
            continue;
        }
        let end = format!("{{/{name}}}");
        let shown = if text.contains(&end) { format!("{{{tag}}}…{end}") } else { format!("{{{tag}}}") };
        if !tags.contains(&shown) {
            tags.push(shown);
        }
    }
    tags
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, RawInput};

    use super::*;

    #[test]
    fn what_was_found_comes_with_the_words_before_it() {
        const TEXT: &str = "I open the door of the laboratory, and nobody is there.";
        let ctx = Context::default();
        theme::install(&ctx);
        let output = ctx.run_ui(RawInput::default(), |ui| {
            let found = find_words(TEXT, "laboratory").unwrap();
            let shown = |room| around(ui, TEXT, found.clone(), room).text;
            assert_eq!(shown(1000.0), TEXT);
            assert_eq!(shown(160.0), "…of the laboratory, and nobody is there.");
            assert_eq!(shown(20.0), "…laboratory, and nobody is there.");
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn an_address_is_not_a_message_with_one() {
        assert!(is_an_address("sg-epk@jtk93.x29.jp"));
        assert!(["@channel", "Lab@Akiba", "Write to sg-epk@jtk93.x29.jp."].iter().all(|text| !is_an_address(text)));
    }

    #[test]
    fn finds_the_tags_to_insert() {
        assert_eq!(tags("See {tip}this{/tip} and {tip}that{/tip}{glyph 10}."), ["{tip}…{/tip}", "{glyph 10}"]);
        assert_eq!(tags("{ruby 牧瀬|まきせ}{tip}紅莉栖{/tip}"), ["{tip}…{/tip}"]);
        assert_eq!(tags("A {{ brace, and a broken {tag"), [""; 0]);
    }
}
