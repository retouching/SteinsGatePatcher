//! The list of the lines of a video.

use eframe::egui::{Id, Key, Label, Modifiers, Popup, Pos2, Rect, Response, Role, ScrollArea, Sense, Ui, pos2, vec2};
use sgp_engine::Edition;
use sgp_engine::videos::Line;

use super::bar::{at, rail_id};
use super::{Filter, Unit};
use crate::button::{self, Button};
use crate::studio::sets::{ring, warning};
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Icon, Way, line_of, within};

/// Height of a line of the list.
const ROW: f32 = 31.0;
/// Room for when a line starts. A narrow list leaves it out.
const TIME: f32 = 56.0;
const NARROW: f32 = 280.0;

impl View<'_> {
    /// The lines of the video that is open, and the way back to the other videos.
    pub(super) fn line_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let (header, mut rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let is_back = self.video_header(ui, header);
        rest.min.y += 6.0;
        let reel = self.studio.videos.current();
        if let Some((_, problem)) = reel.problems.iter().find(|(line, _)| line.is_none()) {
            // It is about all of the file.
            let words = theme::small(t.problem(&problem.kind)).color(theme::BAD);
            let words = widgets::lines_of(ui, words, rest.width() - 16.0, 4);
            let place = Rect::from_min_size(rest.min + vec2(8.0, 0.0), words.size());
            rest.min.y = place.bottom() + 6.0;
            within(ui, place, |ui| ui.add(Label::new(words)));
        }
        let left = self.studio.videos.current().left();
        let videos = &mut self.studio.videos;
        if left.to_review + left.wrong > 0 {
            let (filters, below) = rest.split_top_bottom_at_y(rest.top() + button::HEIGHT);
            let filters = filters.shrink2(vec2(8.0, 0.0));
            let mut names = vec![(Filter::All, t.all_lines())];
            names.extend((left.to_review > 0).then_some((Filter::ToReview, t.to_review())));
            names.extend((left.wrong > 0).then_some((Filter::Problems, t.with_problems())));
            let kept = videos.kept;
            let choose = |ui: &mut Ui| widgets::choice(ui, filters, t.shown_lines(), kept, &names);
            if let Some(kept) = at(ui, filters, "lines to show", choose) {
                videos.kept = kept;
                self.studio.is_away = true;
            }
            rest = below.with_min_y(below.top() + 2.0);
        } else {
            videos.kept = Filter::All;
        }
        let (rows, foot) = rest.split_top_bottom_at_y(rest.bottom() - button::HEIGHT);
        within(ui, rows.with_max_y(rows.bottom() - 6.0), |ui| self.line_rows(ui));
        // Without the image of the screen, nobody can tell when a line starts.
        if self.studio.videos.booth.is_some() && self.studio.videos.current().video.broken().is_none() {
            let button = Button::adds(t.new_line()).help(t.new_line_help());
            if at(ui, foot, "new line", |ui| ui.add(button)).clicked() {
                self.studio.add_line(None, None);
            }
        }
        if is_back {
            self.studio.videos.is_choosing = true;
            (self.studio.is_away, self.studio.takes_focus) = (true, true);
        }
    }

    /// The name of the video, and how many lines it has. Returns whether someone goes back to the other videos.
    fn video_header(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let t = self.t;
        let reel = self.studio.videos.current();
        let (back, rest) = area.split_left_right_at_x(area.left() + button::HEIGHT);
        let is_back = at(ui, back, "videos", |ui| ui.add(Button::icon(Icon::Back, t.list_of_videos()))).clicked();
        let count = theme::small_figures(ui, &t.count_of_lines(reel.video.len()), theme::FAINT);
        let width = ui.painter().layout_job(count.clone()).size().x;
        let start = rest.left_center() + vec2(10.0, 0.0);
        let end = rest.right() - 8.0 - width;
        let title = widgets::caption(ui, theme::strong(reel.movie.name), start, end - 10.0 - start.x);
        widgets::is_a_title(&title, reel.movie.name);
        widgets::caption(ui, count, pos2(end, start.y), width + 1.0);
        is_back
    }

    fn line_rows(&mut self, ui: &mut Ui) {
        let t = self.t;
        let takes_focus = !self.is_behind && !self.studio.videos.wants_text;
        let takes_focus = takes_focus && std::mem::take(&mut self.studio.takes_focus);
        let videos = &self.studio.videos;
        let reel = videos.current();
        let is_kept = |&line: &usize| match videos.kept {
            Filter::All | Filter::WithLines => true,
            Filter::ToReview => reel.video.line(line).review,
            Filter::Problems => reel.problem_of(line).is_some(),
        };
        let rows: Vec<_> = reel.order().into_iter().filter(is_kept).collect();
        if rows.is_empty() {
            let words = if videos.kept == Filter::All { t.no_line() } else { t.no_line_here() };
            if reel.video.broken().is_none() {
                widgets::nothing(ui, words, None);
            }
            if takes_focus {
                ui.memory_mut(|memory| memory.request_focus(rail_id()));
            }
            return;
        }
        let current = rows.iter().position(|&line| Some(line) == reel.current());
        let is_away = std::mem::take(&mut self.studio.is_away);
        let area = widgets::whole_rows(ui.max_rect(), ROW);
        let has_times = area.width() >= NARROW;
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(("lines", self.studio.videos.current));
        let reel = self.studio.videos.current();
        let (mut clicked, mut moved, mut entered) = (None, None, false);
        Choices::show(ui, (list_id(), area), (Role::ListBox, t.lines()), |ui, group| {
            ui.spacing_mut().item_spacing.y = 0.0;
            moved = group.moved(ui, current, rows.len(), Way::Down).map(|row| rows[row]);
            entered = group.has_keyboard() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            list.show_rows(ui, ROW, rows.len(), |ui, range| {
                if let Some(row) = current.filter(|_| is_away) {
                    widgets::scroll_to_row(ui, ROW, row, range.start);
                }
                for &line in &rows[range] {
                    let row = self.line_row(ui, line, has_times);
                    if Some(line) == reel.current() {
                        group.mark(ui, &row, theme::INSIDE);
                    }
                    if row.clicked() || row.secondary_clicked() {
                        clicked = Some((line, row));
                    }
                }
            });
        });
        if takes_focus || clicked.is_some() {
            ui.memory_mut(|memory| memory.request_focus(list_id()));
        }
        if let Some(line) = moved {
            self.studio.choose_line(|reel| reel.choose(Some(line)));
        }
        if let Some((line, row)) = clicked {
            entered |= row.clicked() && !is_one_click(&row);
            self.click_a_line(ui, line, row.secondary_clicked());
        }
        self.studio.videos.wants_text |= entered;
    }

    /// A click on a line, in the list or along the sound. With the other button of the mouse, its menu opens there.
    pub(super) fn click_a_line(&mut self, ui: &Ui, line: usize, is_for_the_menu: bool) {
        let keys = ui.input(|input| input.modifiers);
        let is_chosen = self.studio.videos.current().chosen().contains(&line);
        self.studio.choose_line(|reel| match is_for_the_menu {
            // The menu is for all the lines that are chosen, if this one is among them.
            true if is_chosen => {}
            true => reel.choose(Some(line)),
            false if keys.shift => reel.choose_up_to(line),
            false if keys.command => reel.choose_too(line),
            false => reel.choose(Some(line)),
        });
        if is_for_the_menu && let Some(place) = ui.input(|input| input.pointer.interact_pos()) {
            ui.data_mut(|data| data.insert_temp(menu_id(), place));
            Popup::open_id(ui.ctx(), menu_id());
        }
    }

    /// The menu that a click on a line has opened. To call after all that can open it: one that nobody shows closes.
    pub(super) fn menu_of_the_lines(&mut self, ui: &Ui) {
        let place = ui.data(|data| data.get_temp::<Pos2>(menu_id())).unwrap_or_default();
        let mut wants_versions = false;
        let name = self.t.line_actions();
        widgets::menu_at(ui, (menu_id(), name), place, list_id(), |ui| wants_versions = self.line_menu(ui));
        if wants_versions {
            Popup::open_id(ui.ctx(), super::line::versions_id());
        }
    }

    /// When a line starts, what it says, and what there is to know about it.
    fn line_row(&self, ui: &mut Ui, number: usize, has_times: bool) -> Response {
        let t = self.t;
        let reel = self.studio.videos.current();
        let line = reel.video.line(number);
        let (is_current, is_chosen) = (reel.current() == Some(number), reel.chosen().contains(&number));
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
        let (problem, words) = (reel.problem_of(number), what_it_says(line, t.only_a_drawing()));
        let versions = line.only.iter().map(|&edition| short(edition)).collect::<Vec<_>>().join(" ");
        let state = match problem {
            Some(problem) => t.problem(&problem.kind),
            None if line.review => t.to_review().to_owned(),
            None => String::new(),
        };
        let time = self.studio.videos.moment(t, line.from);
        let said = [time.as_str(), &words, &state, &versions];
        let said: Vec<_> = said.into_iter().filter(|part| !part.is_empty()).collect();
        widgets::is_an_option(&response, Role::ListBoxOption, &said.join(", "), is_chosen);
        if is_chosen && !is_current {
            ui.painter().rect_filled(rect, theme::INSIDE, theme::HOVERED);
        }
        widgets::line_back(ui, &response, is_current);
        let (mut left, middle, mut right) = (rect.left() + 8.0, rect.center().y, rect.right() - 8.0);
        if has_times {
            line_of(ui, theme::small_figures(ui, &time, theme::FAINT), pos2(left, middle), TIME);
            left += TIME + 10.0;
        }
        if problem.is_some() {
            warning(ui, pos2(right - 4.0, middle));
            right -= 18.0;
        } else if line.review {
            ring(ui, pos2(right - 4.0, middle));
            right -= 18.0;
        }
        if !versions.is_empty() {
            let width = widgets::width_of(ui, theme::small(&versions));
            line_of(ui, theme::small(&versions).color(theme::FAINT), pos2(right - width, middle), width + 1.0);
            right -= width + 10.0;
        }
        let color = if line.text.is_empty() { theme::FAINT } else { theme::TEXT };
        line_of(ui, theme::small(words).color(color), pos2(left, middle), right - left);
        if state.is_empty() { response } else { widgets::show_name_of_a_line(response, &state) }
    }
}

/// The words of a line, on one line.
pub(super) fn what_it_says(line: &Line, only_a_drawing: &str) -> String {
    let words = line.words().split_whitespace().collect::<Vec<_>>().join(" ");
    match words.is_empty() {
        true if !line.shapes.is_empty() => only_a_drawing.to_owned(),
        true => "…".to_owned(),
        false => words,
    }
}

/// A version of the game where there is no room for its name.
fn short(edition: Edition) -> &'static str {
    match edition {
        Edition::English => "EN",
        Edition::Japanese => "JA",
        Edition::SimplifiedChinese => "ZH-S",
        Edition::TraditionalChinese => "ZH-T",
    }
}

pub(super) fn list_id() -> Id {
    Id::unique("lines of the video")
}

fn menu_id() -> Id {
    Id::unique("menu of the lines")
}

impl super::Videos {
    /// A moment of the video, in what the page counts in.
    pub(super) fn moment(&self, t: crate::language::Language, at: sgp_engine::videos::Time) -> String {
        match (self.unit, self.current().facts) {
            (Unit::Images, Some(facts)) => at.first_image(facts.rate).to_string(),
            _ => t.time(at.seconds()),
        }
    }
}
