//! What plays the video: its buttons, where it is, and how it shows.

use eframe::egui::{EventFilter, Id, Key, Modifiers, Popup, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};

use super::line::text_id;
use super::reel::Side;
use super::{Mode, Unit};
use crate::button::{self, Button};
use crate::studio::view::View;
use crate::theme;
use crate::widgets::Icon;

const GAP: f32 = 6.0;
/// The least width of the line that tells where the video is.
const LEAST: f32 = 72.0;
/// Height of this line, and of the knob on it.
const RAIL: f32 = 4.0;
const KNOB: f32 = 6.0;
/// How far a jump goes, in seconds.
pub(super) const JUMP: f64 = 5.0;

impl View<'_> {
    /// Under the picture, from the left to the right.
    pub(super) fn playback(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let videos = &mut self.studio.videos;
        let Some(booth) = &mut videos.booth else { return };
        let (is_playing, image) = (booth.player.is_playing(), booth.image());
        let (now, length) = (booth.time_of(image).seconds(), booth.facts.length.seconds());
        let (now, end) = match videos.unit {
            Unit::Time => (t.time(now), t.time(length)),
            Unit::Images => (image.to_string(), booth.last().to_string()),
        };
        let clocks = [format!("{now} / {end}"), now];
        // The numbers change, and nothing moves.
        let widest = [format!("{end} / {end}"), end];
        let widest = widest
            .map(|words| ui.painter().layout_job(theme::small_figures(ui, &words, theme::SOFT)).size().x.ceil() + 2.0);
        let button = button::HEIGHT + GAP;
        // First the length leaves, then the buttons that the keyboard and the sound have too.
        let room = area.width() - 4.0 * button - 2.0 * GAP;
        let (has_steps, clock) = match room {
            _ if room - 2.0 * button - widest[0] >= LEAST => (true, 0),
            _ if room - 2.0 * button - widest[1] >= LEAST => (true, 1),
            _ => (false, 1),
        };
        let (mut left, square) = (Row(area), button::HEIGHT);
        let mut step = 0;
        if has_steps {
            let previous = Button::icon(Icon::Left, t.previous_image()).help(t.previous_image_help());
            step -= i32::from(at(ui, left.take(square), "previous image", |ui| ui.add(previous)).clicked());
        }
        let (icon, name) = if is_playing { (Icon::Pause, t.pause()) } else { (Icon::Play, t.play()) };
        let play = at(ui, left.take(square), "play", |ui| ui.add(Button::icon(icon, name).help(t.play_help())));
        if has_steps {
            let next = Button::icon(Icon::Right, t.next_image()).help(t.next_image_help());
            step += i32::from(at(ui, left.take(square), "next image", |ui| ui.add(next)).clicked());
        }
        let right = 3.0 * button + widest[clock];
        let rail = left.take(left.0.width() - right - GAP);
        let words = left.take(widest[clock]);
        let [volume, more, enlarge] = [(); 3].map(|()| left.take(square));
        if play.clicked() {
            videos.play_or_pause();
        }
        if step != 0 {
            videos.step_images(step);
        }
        self.rail(ui, rail);
        let shown = ui.painter().layout_job(theme::small_figures(ui, &clocks[clock], theme::SOFT));
        let start = pos2(words.right() - shown.size().x, words.center().y - shown.size().y / 2.0);
        ui.painter().galley(start, shown, theme::SOFT);
        self.volume_button(ui, volume);
        self.options_button(ui, more);
        let name = if self.studio.is_large { t.reduce() } else { t.enlarge() };
        if at(ui, enlarge, "enlarge", |ui| ui.add(Button::icon(Icon::Enlarge, name))).clicked() {
            self.studio.is_large = !self.studio.is_large;
        }
    }

    /// Where the video is, between its start and its end, with the lines along it.
    fn rail(&mut self, ui: &mut Ui, area: Rect) {
        let videos = &mut self.studio.videos;
        let Some(booth) = &mut videos.booth else { return };
        let (image, last, length) = (booth.image(), booth.last(), booth.facts.length.seconds().max(0.001));
        let response = ui.interact(area, rail_id(), Sense::click_and_drag());
        let words = self.t.time(booth.time_of(image).seconds());
        response.widget_info(|| {
            let value = f64::from(image);
            WidgetInfo { value: Some(value), ..WidgetInfo::labeled(Role::Slider, true, self.t.place_in_the_video()) }
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(last.into());
            node.set_numeric_value(image.into());
            node.set_value(words);
        });
        // From the middle of the knob at one end to its middle at the other one.
        let rail = Rect::from_center_size(area.center(), vec2(area.width() - 2.0 * KNOB, RAIL));
        let along = |seconds: f64| rail.left() + rail.width() * (seconds / length).clamp(0.0, 1.0) as f32;
        let part = |from: f64, to: f64| Rect::from_x_y_ranges(along(from)..=along(to), rail.y_range());
        let painter = ui.painter();
        let read = booth.player.explored() as f64 / booth.facts.rate;
        painter.rect_filled(rail, 2, theme::WALL_TOP);
        // A jump beyond what was read takes longer.
        painter.rect_filled(part(0.0, read), 2, theme::SELECTED);
        for line in videos.reels[videos.current].video.lines() {
            let mark = part(line.from.seconds(), line.to.seconds());
            painter.rect_filled(mark.with_max_x(mark.right().max(mark.left() + 1.5) - 0.5), 1, theme::EDGE);
        }
        let place = booth.time_of(image).seconds();
        painter.rect_filled(part(0.0, place), 2, theme::SOFT);
        let color = if theme::touch(ui, &response).is_some() { theme::CORE } else { theme::TEXT };
        painter.circle_filled(pos2(along(place), rail.center().y), KNOB, color);
        theme::focus_ring(ui, &response, theme::RADIUS);
        if (booth.player.explored() as u32) <= last && !booth.player.is_playing() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }

        let mut wanted = None;
        if response.is_pointer_button_down_on()
            && let Some(mouse) = response.interact_pointer_pos()
        {
            let share = ((mouse.x - rail.left()) / rail.width().max(1.0)).clamp(0.0, 1.0);
            wanted = Some((share * last as f32).round() as u32);
        }
        if response.has_focus() {
            let filter = EventFilter { horizontal_arrows: true, ..EventFilter::default() };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
            let far = (JUMP * booth.facts.rate).round() as i32;
            let keys = [
                (Key::ArrowLeft, -1),
                (Key::ArrowRight, 1),
                (Key::PageUp, -far),
                (Key::PageDown, far),
                (Key::Home, i32::MIN),
                (Key::End, i32::MAX),
            ];
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            if let Some((_, by)) = keys.into_iter().find(|&(key, _)| pressed(key)) {
                wanted = Some(image.saturating_add_signed(by).min(last));
            }
        }
        if let Some(wanted) = wanted.filter(|&wanted| wanted != image) {
            booth.player.pause();
            booth.go_to(wanted);
        }
    }

    /// The keys of the page, wherever the keyboard is.
    pub(in crate::studio) fn video_shortcuts(&mut self, ui: &mut Ui) {
        let is_writing = ui.ctx().text_edit_focused();
        // A button that the keyboard is on takes the space for itself.
        let on = ui.memory(eframe::egui::Memory::focused).filter(|_| theme::is_the_keyboard_used(ui.ctx()));
        let is_free = !is_writing && on.is_none_or(|on| free_places().contains(&on));
        let videos = &self.studio.videos;
        let is_held = videos.is_something_held() || videos.timeline.is_a_line_held();
        if is_held && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.studio.take_back();
        }
        self.keys_of_the_tools(ui, is_writing, is_free);
        self.keys_of_the_playback(ui);
        if is_free && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space)) {
            self.studio.videos.play_or_pause();
        }
        if !self.studio.videos.is_choosing {
            self.line_shortcuts(ui);
        }
    }

    /// Those of the tools that are on the picture. Escape leaves a field or a panel first.
    fn keys_of_the_tools(&mut self, ui: &Ui, is_writing: bool, is_free: bool) {
        let videos = &mut self.studio.videos;
        let was_writing = std::mem::replace(&mut videos.was_writing, is_writing);
        if is_writing || was_writing || Popup::is_any_open(ui.ctx()) || self.studio.is_telling() {
            return;
        }
        let videos = &mut self.studio.videos;
        if videos.picking.is_some() {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
                videos.picking = None;
            }
            return;
        }
        match videos.mode {
            Some(Mode::Drawing(_)) => self.keys_of_the_drawing(ui, is_free),
            Some(Mode::Following(_)) => self.keys_of_the_following(ui, is_free),
            None => {}
        }
    }

    /// Those that nothing else takes.
    pub(super) fn keys_of_the_playback(&mut self, ui: &Ui) {
        let videos = &mut self.studio.videos;
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        if pressed(Modifiers::COMMAND, Key::Space) {
            videos.play_or_pause();
        }
        for (key, by) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
            if pressed(Modifiers::ALT | Modifiers::SHIFT, key) {
                videos.jump(f64::from(by) * JUMP);
            } else if pressed(Modifiers::ALT, key) {
                videos.step_images(by);
            }
        }
    }

    /// Goes to the next line, or to the previous one. Someone who writes goes on in its text.
    pub(in crate::studio) fn step_line(&mut self, ui: &Ui, is_forward: bool) {
        let is_writing = is_in_the_text(ui);
        self.studio.step_line(is_forward);
        self.studio.videos.wants_text |= is_writing;
    }

    /// The keys that change the lines.
    fn line_shortcuts(&mut self, ui: &Ui) {
        let studio = &mut *self.studio;
        // Before the text and its own keys.
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        let (none, ctrl) = (Modifiers::NONE, Modifiers::COMMAND);
        for (key, side) in [(Key::F8, Side::Start), (Key::F9, Side::End)] {
            if pressed(none, key) {
                studio.set_side_here(side);
            }
        }
        if pressed(none, Key::F5) {
            studio.play_line();
        }
        studio.mark_line(ui.input(|input| input.key_down(Key::F7)));
        if pressed(ctrl, Key::D) {
            studio.duplicate_line();
        }
        if pressed(ctrl, Key::K) {
            studio.cut_line();
        }
        if pressed(ctrl, Key::Delete) {
            studio.remove_lines();
        }
        if pressed(ctrl, Key::Enter) {
            studio.accept_lines();
            self.step_line(ui, true);
        }
        self.keys_of_the_changes(ui);
    }

    /// Undoes the last change of the lines, or does it again.
    pub(super) fn keys_of_the_changes(&mut self, ui: &Ui) {
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        // With Shift first: the other one takes them too.
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.studio.go_through_changes(false);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.studio.go_through_changes(true);
        }
    }
}

/// Whether someone writes in the text of the line.
fn is_in_the_text(ui: &Ui) -> bool {
    ui.memory(|memory| memory.has_focus(text_id()))
}

/// Puts a button at its place. What it has opened stays there when the window has no room for the others.
pub(super) fn at<R>(ui: &mut Ui, area: Rect, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().scope_id(Id::unique(("bar of the video", name))).max_rect(area), add).inner
}

/// What is left of a line, to put things from its left to its right.
pub(super) struct Row(pub Rect);

impl Row {
    pub fn take(&mut self, width: f32) -> Rect {
        let (place, rest) = self.0.split_left_right_at_x(self.0.left() + width);
        self.0 = rest.with_min_x(rest.left() + GAP);
        place
    }
}

/// What the keyboard can be on without a use for the space.
fn free_places() -> [Id; 4] {
    [rail_id(), Id::unique("videos"), super::lines::list_id(), super::screen::screen_id()]
}

pub(super) fn rail_id() -> Id {
    Id::unique("place in the video")
}
