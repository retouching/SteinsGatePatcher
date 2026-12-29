//! The line of a video that is open: when it shows, what it says, and what can be done with it.

use std::ops::Range;

use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::{
    Area, Color32, Frame, Id, InputState, Key, KeyboardShortcut, Label, Margin, Modifiers, Order, Popup, Rect,
    RectAlign, RichText, TextBuffer, TextEdit, Ui, pos2, vec2,
};
use sgp_engine::videos::{Line, Time};
use sgp_engine::{Edition, ProblemKind, videos::Mistake};

use super::Unit;
use super::bar::{Row, at};
use super::lines::what_it_says;
use super::panel::{Asked, forget, value};
use super::reel::{About, Side};
use crate::button::{self, Button};
use crate::studio::sets::warning;
use crate::studio::view::{LINE, View, is_low, writing, writing_font};
use crate::theme;
use crate::widgets::{self, Icon, within, within_color};

/// Between two lines of what is under the video.
const GAP: f32 = 6.0;
/// Height of the text, and the same in a low page.
const TEXTS: [f32; 2] = [72.0, 56.0];
/// Width of a moment, and of the arrow between two of them.
const MOMENT: f32 = 74.0;
const ARROW: f32 = 16.0;
/// Between two parts of a line that are not about the same thing.
const APART: f32 = 14.0;
const NEW_LINE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);

/// Room for what is under the video and its sound, in a page of this height.
pub(super) fn height(page: f32) -> f32 {
    /// Under this height, a part of the text gives its place to the sound.
    const LOW: f32 = 700.0;
    2.0 * (button::HEIGHT + GAP) + TEXTS[usize::from(page < LOW)]
}

impl View<'_> {
    pub(super) fn line_page(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let reel = self.studio.videos.current();
        if let Some(row) = reel.video.broken() {
            let kind = reel.problems.iter().find(|(_, problem)| problem.line == row).map(|(_, problem)| &problem.kind);
            let kind = kind.cloned().unwrap_or(ProblemKind::Video(Mistake::Unreadable));
            let file = sgp_engine::videos::Video::path_of(reel.movie.name);
            let (panel, foot) = area.split_top_bottom_at_y(area.bottom() - button::HEIGHT);
            let panel = panel.with_max_y(panel.bottom() - GAP);
            self.unreadable_file(ui, [panel, foot], &file, (row, &kind), None);
            return;
        }
        let Some(number) = reel.current() else {
            self.studio.videos.wants_text = false;
            if self.studio.videos.timeline.is_there {
                let words = theme::small(t.write_along_the_sound());
                let place =
                    pos2(area.center().x - widgets::width_of(ui, words.clone()) / 2.0, area.top() + APART * 2.0);
                widgets::line_of(ui, words, place, area.width());
            }
            return;
        };
        let (header, rest) = area.split_top_bottom_at_y(area.top() + button::HEIGHT);
        let (mut text, foot) = rest.split_top_bottom_at_y(rest.bottom() - button::HEIGHT);
        text = Rect::from_min_max(text.min + vec2(0.0, GAP), text.max - vec2(0.0, GAP));
        self.line_header(ui, header);
        let problem = self.studio.videos.current().problem_of(number).map(|problem| t.problem(&problem.kind));
        // Someone who is still writing has not finished the tag that is wrong.
        let said = problem.as_deref().filter(|_| !self.studio.is_typing()).unwrap_or_default();
        widgets::announce(ui, "problem of the line", said, false);
        let is_wrong = problem.is_some();
        if let Some(problem) = problem {
            const MARK: f32 = 18.0;
            let words = RichText::new(problem).small().color(theme::BAD);
            let words = widgets::lines_of(ui, words, text.width() - MARK - 2.0, 2);
            let place = Rect::from_min_max(text.left_bottom() + vec2(MARK, -words.size().y), text.max);
            warning(ui, place.min + vec2(MARK / 2.0 - MARK, words.size().y / words.rows.len().max(1) as f32 / 2.0));
            text.max.y = place.top() - GAP;
            within(ui, place, |ui| ui.add(Label::new(words)));
        }
        self.line_text(ui, text, is_wrong);
        self.line_foot(ui, foot);
    }

    /// When the line shows, and what can be done with all of it.
    fn line_header(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let units = [(Unit::Time, t.in_time()), (Unit::Images, t.in_images())];
        let choice = widgets::width_of_a_choice(ui, &units);
        let (mut left, square) = (Row(area), button::HEIGHT);
        let start = left.take(MOMENT);
        let arrow = left.take(ARROW);
        let end = left.take(MOMENT);
        let more = Rect::from_min_max(area.right_top() - vec2(square, 0.0), area.max);
        // The keyboard and the menu can play the line too.
        let has_again = left.0.width() - APART - choice - APART >= 2.0 * square + GAP;
        let again = more.translate(vec2(-square - GAP, 0.0));
        self.moment(ui, start, Side::Start);
        Icon::To.paint(ui.painter(), arrow.center(), theme::FAINT);
        self.moment(ui, end, Side::End);
        left.0.min.x += APART - GAP;
        let unit = self.studio.videos.unit;
        if self.studio.videos.current().facts.is_some() {
            let place = left.take(choice);
            if let Some(unit) = at(ui, place, "unit", |ui| widgets::choice(ui, place, t.count_in(), unit, &units)) {
                self.studio.videos.count_in(unit);
            }
        }
        left.0.min.x += APART - GAP;
        let room = (if has_again { again } else { more }).left() - APART - left.0.left();
        if let Some(words) = self.about_the_line(ui, room) {
            widgets::caption(ui, theme::small_figures(ui, &words, theme::FAINT), left.0.left_center(), room);
        }
        if has_again {
            let button = Button::icon(Icon::Again, t.play_again());
            if at(ui, again, "again", |ui| ui.add(button)).clicked() {
                self.studio.play_line();
            }
        }
        let more = at(ui, more, "line", |ui| ui.add(Button::icon(Icon::More, t.line_actions())));
        let mut wants_versions = false;
        widgets::menu(&more, t.line_actions(), RectAlign::BOTTOM_END, |ui| wants_versions = self.line_menu(ui));
        if wants_versions {
            Popup::open_id(ui.ctx(), versions_id());
        }
        let id = (versions_id(), t.versions());
        widgets::panel_of(&more, id, RectAlign::BOTTOM_END, |ui| self.versions(ui));
    }

    /// How long the line shows, and how fast it has to be read, as much as there is room for.
    fn about_the_line(&self, ui: &Ui, room: f32) -> Option<String> {
        let t = self.t;
        let reel = self.studio.videos.current();
        let line = reel.current_line()?;
        let count = reel.chosen().len();
        let length = line.to.seconds() - line.from.seconds();
        let shows = match (self.studio.videos.unit, reel.facts) {
            (Unit::Images, Some(facts)) => {
                t.images(line.to.first_image(facts.rate).saturating_sub(line.from.first_image(facts.rate)))
            }
            _ => t.seconds(length.max(0.0)),
        };
        let letters = what_it_says(line, "").chars().count() * usize::from(!line.words().trim().is_empty());
        let speed = t.letters_per_second((letters as f64 / length.max(0.01)).round() as usize);
        let words = if count > 1 { vec![t.chosen_lines(count)] } else { vec![format!("{shows} · {speed}"), speed] };
        words.into_iter().find(|words| {
            let words = theme::small_figures(ui, words, theme::FAINT);
            ui.painter().layout_job(words).size().x <= room
        })
    }

    /// The first image of the line, or its last one: someone writes it, or goes from an image to the next one.
    fn moment(&mut self, ui: &mut Ui, area: Rect, side: Side) {
        let t = self.t;
        let (name, help) = match side {
            Side::Start => (t.line_start(), t.line_start_help()),
            Side::End => (t.line_end(), t.line_end_help()),
        };
        let (field, asked) = value(ui, area, moment_id(side), [name, help], &self.shown(side));
        if field.has_focus() {
            self.studio.videos.work_on_the_lines();
        }
        match asked {
            Some(Asked::Written(text)) => self.write_moment(side, &text),
            Some(Asked::Moved(by)) => self.nudge(side, by),
            None => {}
        }
        self.under_a_moment(ui, area, side, field.has_focus());
    }

    /// When the line starts, or its last image when it ends.
    fn shown(&self, side: Side) -> String {
        let videos = &self.studio.videos;
        let Some(line) = videos.current().current_line() else { return String::new() };
        match (side, videos.unit, videos.current().facts) {
            (Side::End, Unit::Images, Some(facts)) => line.to.first_image(facts.rate).saturating_sub(1).to_string(),
            (Side::End, ..) => self.t.time(line.to.seconds()),
            (Side::Start, ..) => videos.moment(self.t, line.from),
        }
    }

    /// What cannot be read changes nothing.
    fn write_moment(&mut self, side: Side, text: &str) {
        if self.studio.videos.unit == Unit::Images {
            if let Ok(image) = text.trim().parse() {
                self.studio.set_side_on(side, image, About::Alone);
            }
        } else if let Some(at) = self.t.read_time(text).and_then(Time::new) {
            self.studio.change_lines(About::Alone, |reel| reel.set_side(side, at));
        }
    }

    /// Moves the start or the end of the line by so many images.
    fn nudge(&mut self, side: Side, by: i32) {
        let videos = &self.studio.videos;
        let (Some(facts), Some(line), true) = (videos.current().facts, videos.current().current_line(), by != 0) else {
            return;
        };
        let image = match side {
            Side::Start => line.from.first_image(facts.rate),
            Side::End => line.to.first_image(facts.rate).saturating_sub(1),
        };
        self.studio.set_side_on(side, image.saturating_add_signed(by), About::Typing(moment_id(side)));
    }

    /// Under a moment that someone is on, what the mouse can do with it. The keyboard has keys for all of this.
    fn under_a_moment(&mut self, ui: &Ui, field: Rect, side: Side, has_keyboard: bool) {
        let t = self.t;
        let id = moment_id(side).with("under");
        // A click there takes the keyboard away from the field before it is over.
        let is_held = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or_default();
        if !has_keyboard && !is_held || self.studio.videos.current().facts.is_none() || self.is_behind {
            ui.data_mut(|data| data.remove::<bool>(id));
            return;
        }
        let key = if side == Side::Start { "F8" } else { "F9" };
        let place = field.left_bottom() + vec2(0.0, 4.0);
        let area = Area::new(id).order(Order::Foreground).fixed_pos(place).constrain(true);
        let (mut by, mut is_here) = (0, false);
        let shown = area.show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    let mut pressed = |button: Button<'_>| ui.add(button.for_the_mouse()).clicked();
                    by -= i32::from(pressed(Button::icon(Icon::Minus, t.earlier())));
                    by += i32::from(pressed(Button::icon(Icon::Plus, t.later())));
                    is_here = pressed(Button::new(&t.image_of_the_screen(key)));
                });
            });
        });
        let is_on = shown.response.contains_pointer();
        let is_held = is_on && ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
        ui.data_mut(|data| data.insert_temp(id, is_held));
        if is_held {
            ui.memory_mut(|memory| memory.request_focus(moment_id(side)));
        }
        self.nudge(side, by);
        if is_here {
            self.studio.set_side_here(side);
        }
        if is_here || by != 0 {
            forget(ui, moment_id(side));
        }
    }

    /// The words of the line, with their tags.
    fn line_text(&mut self, ui: &mut Ui, area: Rect, is_wrong: bool) {
        let t = self.t;
        let reel = self.studio.videos.current();
        let Some((number, line)) = reel.current().zip(reel.current_line()) else { return };
        let mut text = line.text.clone();
        let id = text_id();
        theme::well(ui.painter(), area);
        // egui shows them to someone who is in the text, and forgets them after.
        let has_keyboard = ui.memory(|memory| memory.has_focus(id));
        let chosen = if has_keyboard { 0..0 } else { self.chosen_words(line) };
        let mut lay = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
            let mut job = with_tags(text.as_str(), &chosen, ui.visuals().selection.bg_fill);
            job.wrap.max_width = width;
            ui.painter().layout_job(job)
        };
        let field = TextEdit::multiline(&mut text)
            .id(id)
            .font(writing_font())
            .layouter(&mut lay)
            .hint_text(writing(t.write_the_line(), theme::FAINT))
            .return_key(NEW_LINE);
        let margin = Margin::symmetric(12, if is_low(ui) || is_wrong { 5 } else { 9 });
        let field = within_color(ui, area, theme::WELL, |ui| widgets::write_text(ui, id, margin, field));
        let field = field.accessible_name(t.text_of_the_line());
        widgets::edge_of_a_field(ui, area, theme::PANEL, &field, is_wrong);
        if !self.is_behind && std::mem::take(&mut self.studio.videos.wants_text) {
            self.studio.takes_focus = false;
            field.request_focus();
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(text.chars().count()))));
            state.store(ui.ctx(), id);
        }
        if field.has_focus() {
            self.studio.videos.work_on_the_lines();
            let state = TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range());
            let place = |letter| text.char_indices().nth(letter).map_or(text.len(), |(place, _)| place);
            let part = state.map_or(0..0, |range| {
                let range = range.as_sorted_char_range();
                place(range.start.into())..place(range.end.into())
            });
            self.studio.videos.words = (number, part);
        }
        if field.changed() {
            let text = text.replace('\r', "");
            self.studio.change_lines(About::Typing(id), |reel| reel.edit(|line| line.text = text));
        }
        // egui takes Shift + Enter for Enter too: the new line comes first.
        let is_next = |input: &mut InputState| {
            !input.consume_shortcut(&NEW_LINE) && input.consume_key(Modifiers::NONE, Key::Enter)
        };
        if field.has_focus() && ui.input_mut(is_next) && self.studio.videos.current().next(true).is_some() {
            self.studio.step_line(true);
            self.studio.videos.wants_text = true;
        }
    }

    /// How the line looks, where it is and whether it can show. It ends with the way to the next one.
    fn line_foot(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let reel = self.studio.videos.current();
        let last = reel.next(true).is_none().then(|| t.last_line());
        let next = Button::main(t.next_line()).help(t.next_line_help()).unless(last);
        let is_to_review = reel.current_line().is_some_and(|line| line.review);
        let (rest, end) = area.split_left_right_at_x(area.right() - next.width(ui));
        let review = widgets::width_of_a_switch(ui, t.to_review());
        let place = Rect::from_min_max(rest.right_top() - vec2(APART + review, 0.0), rest.max - vec2(APART, 0.0));
        // Their words leave when they have no room.
        let named = [
            (t.style(), t.style_help(), Icon::Letters),
            (t.place(), t.place_help(), Icon::Move),
            (t.draw(), t.draw_help(), Icon::Pencil),
        ];
        let long = named.map(|(name, help, icon)| Button::new(name).with(icon).help(help));
        let has_room =
            long.iter().map(|button| button.width(ui) + GAP).sum::<f32>() + APART <= place.left() - rest.left();
        let short = |number: usize| Button::icon(named[number].2, named[number].0).help(named[number].1);
        let [style, position, draw] = [0, 1, 2].map(|number| if has_room { long[number] } else { short(number) });
        let mut left = Row(rest);
        let area = left.take(style.width(ui));
        self.opens(ui, area, ("style", t.style(), style), Self::style);
        let area = left.take(position.width(ui));
        self.opens(ui, area, ("place", t.place(), position), Self::place);
        let area = left.take(draw.width(ui));
        if at(ui, area, "draw", |ui| ui.add(draw)).clicked() {
            self.studio.start_drawing(None);
        }
        let switch = at(ui, place, "review", |ui| {
            ui.with_layout(eframe::egui::Layout::left_to_right(eframe::egui::Align::Center), |ui| {
                widgets::switch(ui, true, t.to_review(), is_to_review)
            })
            .inner
        });
        if switch.clicked() {
            self.studio.review_lines();
        }
        widgets::explain(switch, t.line_to_review_help());
        if at(ui, end, "next line", |ui| ui.add(next)).clicked() {
            self.studio.step_line(true);
            self.studio.videos.wants_text = true;
        }
    }

    /// What can be done with the chosen lines. Returns whether someone wants to choose the versions of the game.
    pub(super) fn line_menu(&mut self, ui: &mut Ui) -> bool {
        let t = self.t;
        let reel = self.studio.videos.current();
        let Some(line) = reel.current_line() else { return false };
        let review = if line.review { t.accept_the_line() } else { t.mark_to_review() };
        let versions = match line.only.len() {
            0 => t.all_versions().to_owned(),
            count => format!("{count} / {}", Edition::ALL.len()),
        };
        let (can_undo, can_redo) = (reel.can_go(true), reel.can_go(false));
        let item = |ui: &mut Ui, is_ready: bool, label: &str, keys: &str| {
            widgets::menu_item_with(ui, is_ready, label, &t.keys(keys)).clicked()
        };
        if item(ui, true, review, "") {
            self.studio.review_lines();
        }
        let wants_versions = widgets::menu_item_with(ui, true, t.versions(), &versions).clicked();
        ui.separator();
        if item(ui, true, t.duplicate(), "Ctrl+D") {
            self.studio.duplicate_line();
        }
        if item(ui, true, t.cut_here(), "Ctrl+K") {
            self.studio.cut_line();
        }
        if item(ui, true, t.remove_line(), "Ctrl+Delete") {
            self.studio.remove_lines();
        }
        ui.separator();
        if item(ui, can_undo, t.undo(), "Ctrl+Z") {
            self.studio.go_through_changes(true);
        }
        if item(ui, can_redo, t.redo(), "Ctrl+Y") {
            self.studio.go_through_changes(false);
        }
        wants_versions
    }

    /// Which versions of the game show the chosen lines. At least one of them does.
    fn versions(&mut self, ui: &mut Ui) {
        /// The original comes first.
        const VERSIONS: [Edition; 4] =
            [Edition::Japanese, Edition::English, Edition::TraditionalChinese, Edition::SimplifiedChinese];
        let t = self.t;
        let Some(line) = self.studio.videos.current().current_line().cloned() else { return };
        ui.set_max_width(ui.available_width().min(280.0));
        ui.add(Label::new(theme::small(t.versions_help())).wrap());
        for edition in VERSIONS {
            let is_on = line.is_for(edition);
            let is_last = is_on && VERSIONS.iter().filter(|&&edition| line.is_for(edition)).count() == 1;
            if !widgets::switch(ui, !is_last, t.version_of_the_game(edition), is_on).clicked() {
                continue;
            }
            let shown = |&other: &Edition| line.is_for(other) != (other == edition);
            let only: Vec<_> = VERSIONS.into_iter().filter(shown).collect();
            // Without any, all of them show it: a new version too.
            let only = if only.len() == VERSIONS.len() { Vec::new() } else { only };
            self.studio.change_lines(About::Alone, |reel| reel.each(|line| line.only.clone_from(&only)));
        }
    }
}

/// The words of a line and its tags. Those that the game does not know are red, and a part of the text can be lit.
fn with_tags(text: &str, lit: &Range<usize>, light: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut write = |part: Range<usize>, color| {
        let [start, end] = [lit.start, lit.end].map(|place| place.clamp(part.start, part.end));
        for (part, background) in
            [(part.start..start, Color32::TRANSPARENT), (start..end, light), (end..part.end, Color32::TRANSPARENT)]
        {
            let format = TextFormat::simple(writing_font(), color);
            job.append(&text[part], 0.0, TextFormat { line_height: Some(LINE), background, ..format });
        }
    };
    let mut end = 0;
    for (tag, is_right) in Line::tags(text) {
        write(end..tag.start, theme::TEXT);
        write(tag.clone(), if is_right { theme::FAINT } else { theme::BAD });
        end = tag.end;
    }
    write(end..text.len(), theme::TEXT);
    job
}

/// The same for all the lines: the keyboard stays there when someone else adds one before.
pub(super) fn text_id() -> Id {
    Id::unique("text of the line")
}

fn moment_id(side: Side) -> Id {
    Id::unique(("moment of a line", side))
}

pub(super) fn versions_id() -> Id {
    Id::unique("versions of a line")
}
