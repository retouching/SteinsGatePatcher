//! The list of texts, and the text being translated.

use std::ops::Range;

use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::{
    Align, Color32, FontFamily, FontId, Id, InputState, Key, KeyboardShortcut, Label, Layout, Margin, Modifiers, Pos2,
    Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, TextBuffer, TextEdit, TextStyle, TextWrapMode, Ui,
    WidgetInfo, WidgetText, pos2, vec2,
};
use sgp_engine::{Place, ProblemKind, find_words};

use super::view::{View, search_id, writing, writing_font, written};
use super::{Chapter, Filter, Progress};
use crate::app::Action;
use crate::language::{self, Language};
use crate::theme::{self, Kind};
use crate::widgets::{self, Choices, Icon, Search, caption, line_of, within, within_color};

/// Height of a line of the list.
const ROW: f32 = 30.0;
/// The same for the list of files.
const ENTRY: f32 = 34.0;
const ENTRY_GAP: f32 = 2.0;
/// Width of the translation under which the buttons lose their words.
const NARROW: f32 = 280.0;

const NEW_LINE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);

impl View<'_> {
    /// The files, or the texts of one of them.
    pub(super) fn text_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (search, rest) = area.split_top_bottom_at_y(area.top() + 36.0);
        match widgets::search_field(ui, search, search_id(), &mut self.studio.words, t.search(), t.clear()) {
            Search::Changed => self.studio.search(),
            Search::Entered => _ = self.studio.rows.first().copied().inspect(|&first| self.studio.select(first)),
            Search::Nothing => {}
        }
        let (header, rest) = rest.with_min_y(rest.top() + 6.0).split_top_bottom_at_y(rest.top() + 52.0);
        let found = self.studio.is_searching().then(|| t.texts_found(self.studio.rows.len()));
        widgets::announce(ui, "found", found.as_deref().unwrap_or_default(), false);
        if let Some(found) = found {
            caption(ui, theme::body(found), header.left_center() + vec2(8.0, 0.0), header.width() - 16.0);
        } else {
            self.file_header(ui, header);
        }
        let rest = rest.with_min_y(rest.top() + 6.0);
        if self.studio.is_choosing {
            within(ui, widgets::whole_rows(rest, ENTRY + ENTRY_GAP), |ui| self.files(ui));
            return;
        }
        let (filters, rows) = rest.split_top_bottom_at_y(rest.top() + 30.0);
        let names = [
            (Filter::All, t.all()),
            (Filter::ToDo, t.to_do()),
            (Filter::ToReview, t.to_review()),
            (Filter::Problems, t.with_problems()),
        ];
        let current = self.studio.filter;
        if let Some(filter) = within(ui, filters, |ui| widgets::filters(ui, filters, t.shown_texts(), current, &names))
        {
            self.studio.set_filter(filter);
        }
        within(ui, rows.with_min_y(rows.top() + 6.0), |ui| self.rows(ui));
    }

    /// The file whose texts are listed, with its chapter. A click opens the list of files.
    fn file_header(&mut self, ui: &mut Ui, area: Rect) {
        let studio = &mut *self.studio;
        let file = studio.current.file;
        let is_current = |chapter: &Chapter| chapter.files.contains(&file);
        let chapter = studio.chapters.iter().position(is_current);
        let name = self.t.file(&studio.project.documents()[file].name);
        let folder = chapter.and_then(|chapter| studio.chapters[chapter].folder.as_deref());
        let progress = studio.sum([file]);
        let (title, detail, progress) = match folder {
            _ if studio.is_choosing => {
                (self.t.files().to_owned(), String::new(), studio.sum(0..studio.project.documents().len()))
            }
            Some(folder) => (language::chapter(folder), format!("{name} · "), progress),
            None => (name, String::new(), progress),
        };
        let share = progress.coverage.share();
        let is_unreadable = !studio.is_choosing && studio.is_unreadable(file);
        let (state, color) = if is_unreadable {
            (self.t.unreadable().to_owned(), theme::BAD)
        } else {
            (self.t.percent(share), theme::FAINT)
        };
        let detail = format!("{detail}{state}");
        let response = ui.interact(area, file_id(), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title}, {detail}")));
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(studio.is_choosing));
        if let Some(fill) = theme::touched(ui, &response, theme::HOVERED) {
            ui.painter().rect_filled(area, theme::INSIDE, fill);
        }
        let middle = area.top() + 17.0;
        let width = number(ui, &detail, pos2(area.right() - 26.0, middle), color);
        line_of(ui, theme::strong(title), pos2(area.left() + 8.0, middle), area.width() - width - 46.0);
        chevron(studio.is_choosing).paint(ui, pos2(area.right() - 13.0, middle), theme::FAINT);
        let rail = Rect::from_min_max(pos2(area.left() + 8.0, area.bottom() - 12.0), area.max - vec2(8.0, 6.0));
        within(ui, rail, |ui| theme::gauge(ui, rail.size(), share as f32));
        theme::focus_ring_inside(ui, &response, theme::INSIDE);
        if widgets::explain(response, self.t.choose_file()).clicked() {
            studio.is_choosing = !studio.is_choosing;
            studio.open_chapter = chapter;
        }
    }

    /// The chapters, and the files of the one that is open.
    fn files(&mut self, ui: &mut Ui) {
        let t = self.t;
        let mut chosen = None;
        let mut toggled = None;
        ScrollArea::vertical().auto_shrink(false).id_salt("files").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = ENTRY_GAP;
            let studio = &*self.studio;
            let mut one = |ui: &mut Ui, file: usize, is_inside: bool| {
                let document = &studio.project.documents()[file];
                let is_current = file == studio.current.file;
                let state = (!studio.is_unreadable(file)).then(|| studio.sum([file]));
                let entry = Entry { name: t.file(&document.name), state, is_inside, is_current, is_open: None };
                if entry.show(ui, t).clicked() {
                    chosen = Some(file);
                }
            };
            for (number, chapter) in studio.chapters.iter().enumerate() {
                let Some(folder) = &chapter.folder else {
                    one(ui, chapter.files[0], false);
                    continue;
                };
                let is_open = studio.open_chapter == Some(number);
                let entry = Entry {
                    name: language::chapter(folder),
                    state: Some(studio.sum(chapter.files.iter().copied())),
                    is_inside: false,
                    is_current: false,
                    is_open: Some(is_open),
                };
                if entry.show(ui, t).clicked() {
                    toggled = Some((!is_open).then_some(number));
                }
                chapter.files.iter().filter(|_| is_open).for_each(|&file| one(ui, file, true));
            }
        });
        if let Some(open) = toggled {
            self.studio.open_chapter = open;
        }
        if let Some(file) = chosen {
            self.studio.open_file(file);
        }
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
        let file = &self.studio.project.documents()[self.studio.current.file].name;
        let name = if self.studio.is_searching() { t.found_texts().to_owned() } else { t.texts_of(&t.file(file)) };
        let area = widgets::whole_rows(ui.max_rect(), ROW);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("texts");
        let (mut opened, mut moved) = (None, None);
        Choices::show(ui, (list_id(), area), (Role::ListBox, &name), |ui, group| {
            ui.spacing_mut().item_spacing.y = 0.0;
            moved = group.moved(ui, current, self.studio.rows.len(), true).map(|row| self.studio.rows[row]);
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
                    if row.clicked() {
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

    /// Why the list is empty: what is looked for can be in the other files.
    fn no_row(&mut self, ui: &mut Ui) {
        let (t, studio) = (self.t, &mut *self.studio);
        if studio.is_searching() {
            let is_filtered = studio.filter != Filter::All;
            let text = if is_filtered { t.nothing_found_here() } else { t.nothing_found() };
            if widgets::nothing(ui, text, is_filtered.then_some(t.look_in_all())) {
                studio.set_filter(Filter::All);
            }
            return;
        }
        let here = match studio.filter {
            _ if studio.is_unreadable(studio.current.file) => t.unreadable_file(),
            Filter::All | Filter::ToDo => t.nothing_to_do(),
            Filter::ToReview => t.nothing_to_review(),
            Filter::Problems => t.no_problem(),
        };
        match studio.wanted_elsewhere() {
            (texts, files) if texts > 0 && studio.filter != Filter::All => {
                let text = format!("{here}\n{}", t.elsewhere(texts, files));
                if widgets::nothing(ui, &text, Some(t.go_there())) {
                    studio.go_to_wanted();
                }
            }
            _ => _ = widgets::nothing(ui, here, None),
        }
    }

    /// Room for the names of the files where something was found.
    fn widest_name(&self, ui: &Ui) -> f32 {
        const MOST: f32 = 72.0;
        let mut files: Vec<_> = self.studio.rows.iter().map(|place| place.file).collect();
        files.dedup();
        let font = FontId::proportional(13.0);
        let name = |file: usize| self.t.file(&self.studio.project.documents()[file].name);
        let width = |file| ui.painter().layout_no_wrap(name(file), font.clone(), theme::FAINT).size().x;
        files.into_iter().map(width).fold(0.0, f32::max).min(MOST)
    }

    /// A text of the list: its number or its file, its state, who speaks and the start of what is said.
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
        let number_of_it = (place.line + 1).to_string();
        let said = [speaker.unwrap_or_default(), &text].join(" ");
        let words =
            [&number_of_it, &state, said.trim()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>();
        widgets::is_an_option(&response, Role::ListBoxOption, &words.join(", "), is_current);
        widgets::line_back(ui, &response, is_current);
        let mut left = rect.left() + 8.0;
        let middle = rect.center().y;
        if studio.is_searching() {
            let name = self.t.file(&studio.project.documents()[place.file].name);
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
        let (header, rest) = area.split_top_bottom_at_y(area.top() + 30.0);
        let (panels, footer) = rest.split_top_bottom_at_y(rest.bottom() - 36.0);
        let panels = Rect::from_min_max(panels.min + vec2(0.0, 6.0), panels.max - vec2(0.0, 6.0));
        let right = panels.with_min_x(column(panels));
        self.editor_header(ui, header);
        self.original(ui, panels.with_max_x(right.left() - 10.0));
        match self.studio.project.documents()[self.studio.current.file].error.clone() {
            Some((line, problem)) => self.unreadable_file(ui, [right, footer], line, &problem),
            None => {
                self.translation(ui, right);
                within(ui, footer, |ui| self.editor_footer(ui));
            }
        }
    }

    /// Who speaks, and what the screen shows.
    fn editor_header(&mut self, ui: &mut Ui, area: Rect) {
        let rest = self.screen_choice(ui, area);
        let studio = &*self.studio;
        let place = studio.current;
        let original = studio.project.original(place);
        let document = &studio.project.documents()[place.file];
        // The contexts of the scenes are numbers, which say nothing.
        let context = original.context.filter(|context| context.parse::<u32>().is_err());
        let mut at = area.left_center() + vec2(2.0, 0.0);
        let title = original.speaker.map(str::to_owned);
        let title = title.or_else(|| Some(self.t.context(document.section, context?)));
        if let Some(title) = title {
            let shown = caption(ui, theme::strong(&title), at, rest.right() - at.x - 80.0);
            widgets::is_a_title(&shown, &title);
            at.x = shown.rect.right() + 10.0;
        }
        let count = format!("{} / {}", self.t.number(place.line + 1), self.t.number(document.lines.len()));
        // The light of the screen falls there: a faint text would not be read.
        caption(ui, theme::small_figures(ui, &count, theme::SOFT), at, rest.right() - at.x);
    }

    fn original(&mut self, ui: &mut Ui, area: Rect) {
        let place = self.studio.current;
        let original = self.studio.project.original(place);
        let former = self.studio.project.line(place).former();
        theme::well(ui.painter(), area);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(("original", place));
        // Away from the round corners.
        let list = list.scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
        within_color(ui, area.shrink2(vec2(12.0, 10.0)), theme::WELL, |ui| {
            list.show(ui, |ui| {
                for note in original.notes {
                    ui.add(Label::new(theme::small(note)).wrap());
                }
                ui.add(Label::new(writing(original.text)).wrap().selectable(true));
                if let Some(former) = former {
                    ui.add_space(6.0);
                    ui.add(Label::new(theme::small(self.t.former())).wrap());
                    ui.add(Label::new(writing(former).color(theme::SOFT)).wrap().selectable(true));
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
        let (mut text, is_draft, is_wrong) = (line.translation.clone(), line.is_draft, line.problem.is_some());
        // Someone who listens to the window hears all that is around the field.
        let problem = line.problem.as_ref().map(|problem| self.t.problem(problem)).unwrap_or_default();
        let about = [&problem, original.speaker.unwrap_or_default(), original.text];
        let about = about.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        let language = language::own_name(&self.studio.project.info().language).to_owned();
        theme::well(ui.painter(), area);
        let mut lay = |ui: &Ui, text: &dyn TextBuffer, width: f32| written(ui, text.as_str(), width);
        let field = TextEdit::multiline(&mut text)
            .id(field_id(place))
            .font(writing_font())
            .layouter(&mut lay)
            .hint_text(writing(&language).color(theme::FAINT))
            .return_key(NEW_LINE);
        let margin = Margin::symmetric(12, 10);
        let response = within_color(ui, area, theme::WELL, |ui| widgets::write_text(ui, place, margin, field));
        let response = response.accessible_name(self.t.translation());
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(about));
        widgets::edge_of_a_field(ui, area, theme::PANEL, &response, is_wrong);
        if std::mem::take(&mut self.studio.takes_focus) {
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
    fn unreadable_file(&mut self, ui: &mut Ui, [area, footer]: [Rect; 2], line: usize, problem: &ProblemKind) {
        let t = self.t;
        let file = &self.studio.project.documents()[self.studio.current.file].path;
        let path = self.studio.folder().join(file);
        let name = file.rsplit('/').next().unwrap_or(file);
        let place = if line == 0 { name.to_owned() } else { format!("{name}:{line}") };
        theme::well(ui.painter(), area);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("unreadable");
        let list = list.scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
        within_color(ui, area.shrink2(vec2(12.0, 10.0)), theme::WELL, |ui| {
            list.show(ui, |ui| {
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
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let open = theme::button(ui, Kind::Secondary, t.open_folder());
                // There is no field for the keyboard: it goes on along the texts, if they are in the list.
                if std::mem::take(&mut self.studio.takes_focus) {
                    let has_rows = !self.studio.is_choosing && !self.studio.rows.is_empty();
                    let place = if has_rows { list_id() } else { open.id };
                    ui.memory_mut(|memory| memory.request_focus(place));
                }
                if open.clicked() {
                    self.actions.push(Action::Open(path));
                }
            });
        });
    }

    /// What can be done with the text, and what is wrong with it.
    fn editor_footer(&mut self, ui: &mut Ui) {
        let t = self.t;
        let place = self.studio.current;
        let line = self.studio.project.line(place);
        let (is_draft, translation) = (line.is_draft, line.translation.clone());
        let problem = line.problem.as_ref().map(|problem| t.problem(problem));
        let original = self.studio.project.original(place).text.to_owned();
        let has_words = ui.max_rect().right() - column(ui.max_rect()) >= NARROW;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // The light is on what comes next, once there is something to keep.
            let is_done = !translation.is_empty() && problem.is_none();
            let is_last = self.studio.next(true).is_none();
            let kind = if is_done { Kind::Primary } else { Kind::Secondary };
            let next = theme::button_if(ui, !is_last, kind, t.next(), vec2(0.0, 36.0));
            if next.clicked() {
                self.studio.step(true);
            }
            let last = if self.studio.is_searching() { t.last_found() } else { t.last_text() };
            widgets::explain(next, if is_last { last } else { t.next_help() });
            let review = ui.add_enabled_ui(!translation.is_empty(), |ui| widgets::toggle(ui, t.to_review(), is_draft));
            let review = review.inner.on_disabled_hover_text(t.write_first());
            if review.clicked() {
                self.studio.write(place, &translation, !is_draft);
            }
            if !translation.is_empty() {
                widgets::explain(review, t.to_review_help());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let copy = if has_words {
                    let button = widgets::icon_and_words(ui, Icon::Copy, t.copy_original());
                    widgets::explain(button, t.copy_original_help())
                } else {
                    let button = widgets::icon_alone(ui, Icon::Copy, t.copy_original());
                    widgets::explain(button, &format!("{}\n{}", t.copy_original(), t.copy_original_help()))
                };
                if copy.clicked() {
                    self.studio.write(place, &original, is_draft);
                    self.studio.takes_focus = true;
                }
                for tag in tags(&original) {
                    let chip = widgets::chip(ui, &tag);
                    if widgets::explain(chip, t.insert_tag()).clicked() {
                        self.insert(ui, &tag);
                    }
                }
                if let Some(problem) = problem {
                    explain(ui, &problem);
                }
            });
        });
    }

    /// Puts a tag where the cursor is, around the selected words.
    fn insert(&mut self, ui: &Ui, tag: &str) {
        let place = self.studio.current;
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

/// A line of the results, with what was found in white. It starts two words before if the start of the text
/// takes all the room.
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
    let mut job = start_at(0);
    if ui.painter().layout_job(job.clone()).size().x > room - 12.0 {
        let words = text[..found.start].rmatch_indices(' ').nth(2);
        job = start_at(words.map_or(0, |(at, _)| at + 1));
    }
    write(&mut job, &text[found.end..], FontFamily::Proportional, theme::FAINT);
    job
}

fn list_id() -> Id {
    Id::unique("texts")
}

/// The button that opens the list of files.
pub(super) fn file_id() -> Id {
    Id::unique("file")
}

/// Each text keeps its own cursor, and what can be undone.
fn field_id(place: Place) -> Id {
    Id::unique(("translation", place))
}

/// Where the translations start, at the right of the originals.
pub(super) fn column(area: Rect) -> f32 {
    (area.center().x + 5.0).round()
}

/// What is wrong with a translation, on two lines at most, against what follows.
fn explain(ui: &mut Ui, problem: &str) {
    const MARK: f32 = 16.0;
    let area = ui.available_rect_before_wrap();
    let text = RichText::new(problem).small().color(theme::BAD);
    let text = widgets::lines_of(ui, text, area.width() - MARK - 14.0, 2);
    let size = text.size();
    let place = Rect::from_min_size(
        pos2(area.right() - size.x - 6.0, area.center().y - size.y / 2.0),
        vec2(size.x + 1.0, size.y),
    );
    warning(ui, pos2(place.left() - 9.0, place.top() + size.y / text.rows.len().max(1) as f32 / 2.0));
    within(ui, place, |ui| ui.add(Label::new(text)).on_hover_text(problem));
}

/// Something is wrong here.
fn warning(ui: &Ui, centre: Pos2) {
    let mark = WidgetText::from(RichText::new("!").font(FontId::new(14.0, theme::display())).color(theme::BAD));
    let mark = mark.into_galley(ui, None, f32::INFINITY, TextStyle::Small);
    ui.painter().galley(centre - mark.size() / 2.0, mark, theme::BAD);
}

/// A translation that someone should look at again.
fn ring(ui: &Ui, centre: Pos2) {
    ui.painter().circle_stroke(centre, 3.0, Stroke::new(1.6, theme::GLOW));
}

/// A number that ends at a place. Returns its width.
fn number(ui: &Ui, text: &str, right_centre: Pos2, color: Color32) -> f32 {
    let text = ui.painter().layout_job(theme::small_figures(ui, text, color));
    let size = text.size();
    ui.painter().galley(right_centre - vec2(size.x, size.y / 2.0), text, color);
    size.x
}

/// Width of the longest percentage.
fn percent_width(ui: &Ui) -> f32 {
    ui.painter().layout_no_wrap("100 %".into(), FontId::proportional(13.0), theme::SOFT).size().x
}

/// The arrow of what opens and closes.
fn chevron(is_open: bool) -> Icon {
    if is_open { Icon::Up } else { Icon::Down }
}

/// A file or a chapter of the list.
struct Entry {
    name: String,
    /// Nothing for a file that cannot be read.
    state: Option<Progress>,
    /// The file is under the name of its chapter.
    is_inside: bool,
    is_current: bool,
    /// Whether the files of a chapter show.
    is_open: Option<bool>,
}

impl Entry {
    /// The name on the left. On the right, what is left to look at, then the translated part.
    fn show(self, ui: &mut Ui, t: Language) -> Response {
        const GAP: f32 = 12.0;
        let Self { name, state, is_inside, is_current, is_open } = self;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ENTRY), Sense::click());
        let Progress { coverage, to_review, wrong } = state.unwrap_or_default();
        let share = state.map_or_else(|| t.unreadable().to_owned(), |_| t.percent(coverage.share()));
        let words = format!("{name}, {share}{}", t.left(to_review, wrong));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
        ui.ctx().accesskit_node_builder(response.id, |node| match is_open {
            Some(is_open) => node.set_expanded(is_open),
            None => node.set_selected(is_current),
        });
        widgets::line_back(ui, &response, is_current);
        let middle = rect.center().y;
        let mut right = rect.right() - 26.0;
        if state.is_some() {
            number(ui, &share, pos2(right, middle), theme::FAINT);
            right -= percent_width(ui) + GAP;
        } else {
            right -= number(ui, &share, pos2(right, middle), theme::BAD) + GAP;
        }
        for (count, mark) in [(to_review, ring as fn(&Ui, Pos2)), (wrong, warning)] {
            if count > 0 {
                right -= number(ui, &t.number(count), pos2(right, middle), theme::SOFT) + 8.0;
                mark(ui, pos2(right, middle));
                right -= GAP;
            }
        }
        let left = rect.left() + if is_inside { 24.0 } else { 8.0 };
        let text = match (is_inside, is_current) {
            (true, false) => theme::body(&name),
            (true, true) => theme::body(&name).color(theme::TEXT),
            (false, _) => theme::strong(&name),
        };
        let text = WidgetText::from(text);
        let text = text.into_galley(ui, Some(TextWrapMode::Truncate), (right - left).max(0.0), TextStyle::Body);
        let is_cut = text.elided;
        ui.painter().galley(pos2(left, middle - text.size().y / 2.0), text, theme::TEXT);
        if let Some(is_open) = is_open {
            chevron(is_open).paint(ui, rect.right_center() - vec2(13.0, 0.0), theme::FAINT);
        }
        theme::focus_ring_inside(ui, &response, theme::INSIDE);
        if is_cut { widgets::show_name(response, &words) } else { response }
    }
}

/// The tags of a text, once each. Those that go around some words are shown as `{tip}…{/tip}`.
fn tags(text: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let text = text.replace("{{", "");
    for part in text.split('{').skip(1) {
        let Some((tag, _)) = part.split_once('}').filter(|(tag, _)| !tag.starts_with('/')) else { continue };
        let name = tag.split_whitespace().next().unwrap_or(tag);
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
    use super::*;

    #[test]
    fn finds_the_tags_to_insert() {
        assert_eq!(tags("See {tip}this{/tip} and {tip}that{/tip}{glyph 10}."), ["{tip}…{/tip}", "{glyph 10}"]);
        assert_eq!(tags("A {{ brace, and a broken {tag"), [""; 0]);
    }
}
