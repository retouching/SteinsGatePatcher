//! The list of the videos.

use eframe::egui::{Id, Key, Modifiers, Rect, Response, Role, ScrollArea, Sense, Ui, Vec2, pos2, vec2};

use super::Filter;
use super::reel::Reel;
use crate::button;
use crate::language::Language;
use crate::studio::cards;
use crate::studio::sets::marks;
use crate::studio::view::{View, search_id};
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Search, Way, line_of, within};

/// Around what a line has, and between two things of it.
const MARGIN: f32 = 6.0;
const GAP: f32 = 12.0;
/// Size of the thumbnails, and the same in a narrow list.
const THUMBNAILS: [Vec2; 2] = [vec2(88.0, 50.0), vec2(64.0, 36.0)];
const NARROW: f32 = 280.0;

impl View<'_> {
    pub(in crate::studio) fn video_browser(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        if !self.studio.videos.is_choosing {
            self.line_browser(ui, area);
            return;
        }
        let (search, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let videos = &mut self.studio.videos;
        let done = widgets::search_field(ui, search, search_id(), &mut videos.search, t, t.search_video());
        let mut has_changed = done == Search::Changed;
        if done == Search::Entered
            && let Some(&first) = videos.rows.first()
        {
            videos.open_lines(first);
            self.studio.is_away = true;
            self.studio.takes_focus = true;
        }
        let mut rows = rest.with_min_y(rest.top() + 6.0);
        // Most of the time there is nothing to sort: these words come with something to look at.
        let left = videos.left();
        if left.to_review + left.wrong > 0 {
            let (filters, below) = rows.split_top_bottom_at_y(rows.top() + button::HEIGHT);
            let filters = filters.shrink2(vec2(8.0, 0.0));
            let mut names = vec![(Filter::All, t.all_videos()), (Filter::WithLines, t.with_lines())];
            names.extend((left.to_review > 0).then_some((Filter::ToReview, t.to_review())));
            names.extend((left.wrong > 0).then_some((Filter::Problems, t.with_problems())));
            let current = videos.filter;
            let chosen = within(ui, filters, |ui| widgets::choice(ui, filters, t.shown_videos(), current, &names));
            if let Some(filter) = chosen {
                videos.filter = filter;
                has_changed = true;
            }
            rows = below.with_min_y(below.top() + 2.0);
        } else if videos.filter != Filter::All {
            videos.filter = Filter::All;
            has_changed = true;
        }
        if has_changed {
            videos.list();
            self.studio.is_away = true;
        }
        let videos = &self.studio.videos;
        let found = if videos.rows.is_empty() { t.no_video().to_owned() } else { t.videos_found(videos.rows.len()) };
        let is_told = videos.rows.is_empty() || !videos.search.trim().is_empty();
        widgets::announce(ui, "found", if is_told { &found } else { "" }, false);
        within(ui, rows, |ui| self.video_rows(ui));
    }

    fn video_rows(&mut self, ui: &mut Ui) {
        let id = Id::unique("videos");
        let takes_focus = !self.is_behind && std::mem::take(&mut self.studio.takes_focus);
        let videos = &self.studio.videos;
        let is_filtered = videos.filter != Filter::All;
        if videos.rows.is_empty() {
            if widgets::nothing(ui, self.t.no_video(), is_filtered.then_some(self.t.look_in_all_videos())) {
                self.studio.videos.filter = Filter::All;
                self.studio.videos.list();
            }
            // What is not drawn cannot keep the keyboard.
            if takes_focus {
                ui.memory_mut(|memory| memory.request_focus(search_id()));
            }
            return;
        }
        let thumbnail = THUMBNAILS[usize::from(ui.max_rect().width() < NARROW)];
        let height = thumbnail.y + 2.0 * MARGIN;
        self.studio.videos.look(ui.ctx(), cards::pixels(ui, Rect::from_min_size(pos2(0.0, 0.0), THUMBNAILS[0])));
        let videos = &self.studio.videos;
        let current = videos.rows.iter().position(|&row| row == videos.current);
        let is_away = std::mem::take(&mut self.studio.is_away);
        let area = widgets::whole_rows(ui.max_rect(), height);
        let list = ScrollArea::vertical().auto_shrink(false).id_salt("videos");
        let (mut opened, mut moved) = (None, None);
        Choices::show(ui, (id, area), (Role::ListBox, self.t.list_of_videos()), |ui, group| {
            ui.spacing_mut().item_spacing.y = 0.0;
            moved = group.moved(ui, current, videos.rows.len(), Way::Down).map(|row| videos.rows[row]);
            if group.has_keyboard() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
                opened = current.map(|row| videos.rows[row]);
            }
            list.show_rows(ui, height, videos.rows.len(), |ui, range| {
                if let Some(row) = current.filter(|_| is_away) {
                    widgets::scroll_to_row(ui, height, row, range.start);
                }
                for &number in &videos.rows[range] {
                    let row = video_row(ui, self.t, videos.reel(number), thumbnail, number == videos.current);
                    if number == videos.current {
                        group.mark(ui, &row, theme::INSIDE);
                    }
                    if is_one_click(&row) {
                        opened = Some(number);
                    }
                }
            });
        });
        if takes_focus {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if let Some(number) = opened {
            self.studio.videos.open_lines(number);
            (self.studio.is_away, self.studio.takes_focus) = (true, true);
        } else if let Some(number) = moved {
            self.studio.videos.current = number;
            self.studio.is_away = true;
        }
    }
}

/// What a video looks like, its name, how long it is, and what the translation has in it.
fn video_row(ui: &mut Ui, t: Language, reel: &Reel, size: Vec2, is_current: bool) -> Response {
    let height = size.y + 2.0 * MARGIN;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::CLICK);
    let name = reel.movie.name;
    let lines = match (reel.video.broken(), &reel.trouble) {
        (Some(_), _) => t.unreadable_file().to_owned(),
        (None, Some(error)) => t.trouble(error).to_owned(),
        (None, None) => t.count_of_lines(reel.video.len()),
    };
    let is_wrong = reel.video.broken().is_some() || reel.trouble.is_some();
    let length = reel.length().map(|length| t.minutes(length.seconds()));
    let about = length.iter().cloned().chain([lines]).collect::<Vec<_>>().join(" · ");
    let left = reel.left();
    let said = format!("{name}, {}{}", about.replace(" · ", ", "), t.left(left.to_review, left.wrong));
    widgets::is_an_option(&response, Role::ListBoxOption, &said, is_current);
    widgets::line_back(ui, &response, is_current);
    let picture = Rect::from_min_size(rect.min + Vec2::splat(MARGIN), size);
    cards::thumbnail(ui, picture, reel.thumbnail.as_ref());
    let marked = marks(ui, t, left, pos2(rect.right() - 2.0 * MARGIN, rect.center().y));
    let start = pos2(picture.right() + GAP, rect.center().y);
    let room = rect.right() - 2.0 * MARGIN - marked - start.x;
    line_of(ui, theme::strong(name), start - vec2(0.0, 9.0), room);
    let color = if is_wrong { theme::BAD } else { theme::FAINT };
    line_of(ui, theme::small_figures(ui, &about, color), start + vec2(0.0, 10.0), room);
    match &reel.trouble {
        Some(error) => widgets::show_name_of_a_line(response, &t.error_in_the_studio(error)),
        None => response,
    }
}
