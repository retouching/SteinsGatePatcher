//! The list of texts, and the text being translated.

use std::ops::Range;

use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::{
    Align, Color32, FontFamily, FontId, Id, Key, KeyboardShortcut, Label, Layout, Margin, Modifiers, Pos2, Rect,
    Response, RichText, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, Ui, WidgetInfo,
    WidgetText, pos2, vec2,
};
use sgp_engine::{Place, find_words};

use super::view::{View, search_id, writing, writing_font};
use super::{Chapter, Filter};
use crate::language;
use crate::theme::{self, Kind};
use crate::widgets::{self, Icon, caption, icon_button, line_of, within};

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
        if widgets::search_field(ui, search, search_id(), &mut self.studio.words, t.search(), t.clear()) {
            self.studio.search();
        }
        let (header, rest) = rest.with_min_y(rest.top() + 6.0).split_top_bottom_at_y(rest.top() + 52.0);
        if self.studio.is_searching() {
            let count = t.texts_found(self.studio.rows.len());
            caption(ui, theme::body(count), header.left_center() + vec2(8.0, 0.0), header.width() - 16.0);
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
        if let Some(filter) = within(ui, filters, |ui| widgets::filters(ui, filters, self.studio.filter, &names)) {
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
        let (title, detail, share) = match folder {
            _ if studio.is_choosing => (self.t.files().to_owned(), String::new(), studio.share()),
            Some(folder) => (language::chapter(folder), format!("{name} · "), studio.coverage(file).share()),
            None => (name, String::new(), studio.coverage(file).share()),
        };
        let detail = format!("{detail}{}", self.t.percent(share));
        let response = ui.interact(area, ui.scope_id().with("file"), Sense::click());
        response
            .widget_info(|| WidgetInfo::selected(Role::Button, true, studio.is_choosing, format!("{title}, {detail}")));
        if response.hovered() {
            ui.painter().rect_filled(area, theme::RADIUS, theme::HOVERED);
        }
        let middle = area.top() + 17.0;
        let width = number(ui, &detail, pos2(area.right() - 26.0, middle), theme::FAINT);
        line_of(ui, theme::strong(title), pos2(area.left() + 8.0, middle), area.width() - width - 46.0);
        chevron(ui, pos2(area.right() - 13.0, middle), studio.is_choosing);
        let rail = Rect::from_min_max(pos2(area.left() + 8.0, area.bottom() - 12.0), area.max - vec2(8.0, 6.0));
        within(ui, rail, |ui| theme::gauge(ui, rail.size(), share as f32));
        theme::focus_ring_inside(ui, &response, theme::RADIUS);
        if response.on_hover_text(self.t.files()).clicked() {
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
            let name = |file: usize| t.file(&studio.project.documents()[file].name);
            for (number, chapter) in studio.chapters.iter().enumerate() {
                let share = t.percent(studio.coverage_of(chapter).share());
                let Some(folder) = &chapter.folder else {
                    let file = chapter.files[0];
                    if entry(ui, &name(file), &share, false, file == studio.current.file).clicked() {
                        chosen = Some(file);
                    }
                    continue;
                };
                let is_open = studio.open_chapter == Some(number);
                let response = entry(ui, &language::chapter(folder), &share, false, false);
                chevron(ui, response.rect.right_center() - vec2(13.0, 0.0), is_open);
                if response.clicked() {
                    toggled = Some((!is_open).then_some(number));
                }
                for &file in chapter.files.iter().filter(|_| is_open) {
                    let share = t.percent(studio.coverage(file).share());
                    if entry(ui, &name(file), &share, true, file == studio.current.file).clicked() {
                        chosen = Some(file);
                    }
                }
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
        if self.studio.rows.is_empty() {
            let message = match self.studio.filter {
                Filter::All => self.t.nothing_found(),
                Filter::ToDo => self.t.nothing_to_do(),
                Filter::ToReview => self.t.nothing_to_review(),
                Filter::Problems => self.t.no_problem(),
            };
            widgets::nothing(ui, message);
            return;
        }
        let names = if self.studio.is_searching() { self.widest_name(ui) } else { 0.0 };
        let current = self.studio.rows.iter().position(|&place| place == self.studio.current);
        let is_away = std::mem::take(&mut self.studio.is_away);
        let mut selected = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("texts");
        within(ui, widgets::whole_rows(ui.max_rect(), ROW), |ui| {
            list.show_rows(ui, ROW, self.studio.rows.len(), |ui, range| {
                if let Some(row) = current.filter(|_| is_away) {
                    widgets::scroll_to_row(ui, ROW, row, range.start);
                }
                for &place in &self.studio.rows[range] {
                    if self.row(ui, place, names).clicked() {
                        selected = Some(place);
                    }
                }
            });
        });
        if let Some(place) = selected {
            self.studio.select(place);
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
        // The arrows go from one text to the other: only one of them needs the keyboard.
        let sense = if is_current { Sense::click() } else { Sense::CLICK };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
        let is_translated = !line.translation.is_empty();
        // The results show the text where the words were found.
        let is_official =
            !is_translated || studio.is_searching() && find_words(&line.translation, &studio.words).is_none();
        let text = if is_official { original.text } else { &line.translation }.replace('\n', " ");
        let speaker = original.speaker.map(|name| studio.project.speaker(name));
        // In the glossary and in the mails, what the text is takes the place of who speaks.
        let section = studio.project.documents()[place.file].section;
        let speaker = speaker.or_else(|| self.t.kind(section, original.context?));
        response.widget_info(|| {
            let said = [speaker.unwrap_or_default(), &text].join(" ");
            WidgetInfo::selected(Role::ListItem, true, is_current, said.trim())
        });
        if is_current || response.hovered() {
            let fill = if is_current { theme::SELECTED } else { theme::HOVERED };
            ui.painter().rect_filled(rect, 7, fill);
        }
        let mut left = rect.left() + 8.0;
        let middle = rect.center().y;
        if studio.is_searching() {
            let name = self.t.file(&studio.project.documents()[place.file].name);
            line_of(ui, theme::small(name), pos2(left, middle), names);
            left += names + 9.0;
        } else {
            let color = if line.problem.is_some() { theme::BAD } else { theme::FAINT };
            number(ui, &(place.line + 1).to_string(), pos2(left + 24.0, middle), color);
            left += 34.0;
        }
        // Each state has a shape: a color alone is not seen by everyone.
        let mark = pos2(left + 2.0, middle);
        match (&line.problem, is_translated, line.is_draft) {
            (Some(_), ..) => warning(ui, mark),
            (None, true, true) => _ = ui.painter().circle_stroke(mark, 3.0, Stroke::new(1.6, theme::GLOW)),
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
        theme::focus_ring_inside(ui, &response, 7);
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
        self.translation(ui, right);
        within(ui, footer, |ui| self.editor_footer(ui));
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
            at.x += caption(ui, theme::strong(title), at, rest.right() - at.x - 80.0) + 10.0;
        }
        let count = format!("{} / {}", place.line + 1, document.lines.len());
        caption(ui, theme::small(count), at, rest.right() - at.x);
    }

    fn original(&mut self, ui: &mut Ui, area: Rect) {
        let place = self.studio.current;
        let original = self.studio.project.original(place);
        let former = self.studio.project.line(place).former();
        theme::well(ui.painter(), area);
        within(ui, area.shrink2(vec2(12.0, 10.0)), |ui| {
            ScrollArea::vertical().auto_shrink(false).id_salt(("original", place)).show(ui, |ui| {
                for note in original.notes {
                    ui.add(Label::new(theme::small(note)).wrap());
                }
                ui.add(Label::new(writing(original.text)).wrap().selectable(true));
                if let Some(former) = former {
                    ui.add_space(6.0);
                    ui.add(Label::new(theme::small(self.t.former())).wrap());
                    ui.add(Label::new(writing(former).color(theme::SOFT)).wrap().selectable(true));
                }
            });
        });
    }

    fn translation(&mut self, ui: &mut Ui, area: Rect) {
        let place = self.studio.current;
        let line = self.studio.project.line(place);
        let (mut text, is_draft, is_wrong) = (line.translation.clone(), line.is_draft, line.problem.is_some());
        let language = language::own_name(&self.studio.project.info().language).to_owned();
        theme::well(ui.painter(), area);
        let field = TextEdit::multiline(&mut text)
            .id(field_id(place))
            .font(writing_font())
            .text_color(theme::TEXT)
            .hint_text(writing(&language).color(theme::FAINT))
            .return_key(NEW_LINE);
        let response = within(ui, area, |ui| widgets::write_text(ui, place, Margin::symmetric(12, 10), field));
        let response = response.accessible_name(self.t.translation());
        let edge = match (is_wrong, response.has_focus()) {
            (true, _) => theme::BAD,
            (false, true) => theme::SOFT,
            (false, false) => theme::LINE,
        };
        ui.painter().rect_stroke(area, theme::PANEL, Stroke::new(1.0, edge), StrokeKind::Inside);
        if std::mem::take(&mut self.studio.takes_focus) {
            response.request_focus();
        }
        if response.changed() {
            self.studio.write(place, &text.replace('\r', ""), is_draft);
        }
        if response.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
            self.studio.finish();
        }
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
            let kind = if is_done { Kind::Primary } else { Kind::Secondary };
            if theme::button(ui, kind, t.next()).on_hover_text(t.next_help()).clicked() {
                self.studio.finish();
            }
            ui.add_enabled_ui(!translation.is_empty(), |ui| {
                if widgets::toggle(ui, t.to_review(), is_draft).on_hover_text(t.to_review_help()).clicked() {
                    self.studio.write(place, &translation, !is_draft);
                }
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let copy = if has_words {
                    widgets::icon_and_words(ui, Icon::Copy, t.copy_original()).on_hover_text(t.copy_original_help())
                } else {
                    icon_button(ui, Icon::Copy, t.copy_original())
                };
                if copy.clicked() {
                    self.studio.write(place, &original, is_draft);
                    self.studio.takes_focus = true;
                }
                for tag in tags(&original) {
                    if widgets::chip(ui, &tag).on_hover_text(t.insert_tag()).clicked() {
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

/// A number that ends at a place. Returns its width.
fn number(ui: &Ui, text: &str, right_centre: Pos2, color: Color32) -> f32 {
    let text = WidgetText::from(theme::small(text).color(color)).into_galley(ui, None, f32::INFINITY, TextStyle::Small);
    let size = text.size();
    ui.painter().galley(right_centre - vec2(size.x, size.y / 2.0), text, color);
    size.x
}

/// Width of the longest percentage.
fn percent_width(ui: &Ui) -> f32 {
    ui.painter().layout_no_wrap("100 %".into(), FontId::proportional(13.0), theme::SOFT).size().x
}

/// A small arrow: towards the bottom, or towards the top when what it opens is open.
fn chevron(ui: &Ui, centre: Pos2, is_open: bool) {
    let down = if is_open { -2.2 } else { 2.2 };
    let points = [vec2(-4.0, -down), vec2(0.0, down), vec2(4.0, -down)].map(|point| centre + point);
    ui.painter().add(Shape::line(points.to_vec(), Stroke::new(1.5, theme::FAINT)));
}

/// A file or a chapter of the list, with its translated part.
fn entry(ui: &mut Ui, name: &str, share: &str, is_inside: bool, is_current: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ENTRY), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_current, format!("{name}, {share}")));
    if is_current || response.hovered() {
        let fill = if is_current { theme::SELECTED } else { theme::HOVERED };
        ui.painter().rect_filled(rect, 7, fill);
    }
    let left = rect.left() + if is_inside { 24.0 } else { 8.0 };
    let name = match (is_inside, is_current) {
        (true, false) => theme::body(name),
        (true, true) => theme::body(name).color(theme::TEXT),
        (false, _) => theme::strong(name),
    };
    line_of(ui, name, pos2(left, rect.center().y), rect.right() - percent_width(ui) - 36.0 - left);
    number(ui, share, pos2(rect.right() - 26.0, rect.center().y), theme::FAINT);
    theme::focus_ring_inside(ui, &response, 7);
    response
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
