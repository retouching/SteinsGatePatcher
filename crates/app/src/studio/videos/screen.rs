//! The words of the lines on the picture of the video: the mouse and the keyboard move them and turn them there.

use eframe::egui::{
    CursorIcon, EventFilter, Id, Key, Modifiers, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, WidgetInfo, vec2,
};
use sgp_engine::videos::{Line, SCREEN, Show, Spot, Time, What};

use super::place::Point;
use super::reel::About;
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;

/// How far the mouse goes before it moves something.
const LEAST: f32 = 4.0;
/// How far a place attracts the words, across and down, in pixels of the screen of the game.
const PULL: [f64; 2] = [16.0, 14.0];
/// The handle that turns the words, and how far it is from them.
const HANDLE: f32 = 6.5;
const STEM: f32 = 24.0;
/// Around the words, inside of their outline.
const AROUND: [f32; 2] = [7.0, 3.0];

/// The words of a line, with their box, as they are on the window.
struct Words {
    line: usize,
    /// Top left, top right, bottom right and bottom left, before they turned.
    corners: [Pos2; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    Words,
    Handle,
    /// A shape only opens its line.
    Shape,
}

/// What the mouse holds on the picture.
pub(super) struct Held {
    line: usize,
    grip: Grip,
    from: Pos2,
    /// The same place for the line, which can follow something on the screen.
    start: Point,
    /// The middle of the words.
    middle: Point,
    /// The lines that go together, with their places and their angles before.
    lines: Vec<(usize, Point, [f64; 2])>,
    has_moved: bool,
    /// Which places attract the words now, across and down.
    guides: [Option<f64>; 2],
}

/// From the picture of the window to the screen of the game.
#[derive(Clone, Copy)]
struct Frame(Rect);

impl Frame {
    fn scale(self) -> f64 {
        f64::from(self.0.width()) / SCREEN[0]
    }

    fn on_the_window(self, [x, y]: Point) -> Pos2 {
        self.0.min + vec2((x * self.scale()) as f32, (y * self.scale()) as f32)
    }

    fn on_the_screen(self, place: Pos2) -> Point {
        let from = place - self.0.min;
        [f64::from(from.x) / self.scale(), f64::from(from.y) / self.scale()]
    }
}

impl View<'_> {
    pub(super) fn words_of_the_screen(&mut self, ui: &mut Ui, picture: Rect) {
        let t = self.t;
        let videos = &mut self.studio.videos;
        let has_texts = videos.has_texts;
        let Some((_, at)) = videos.here() else { return };
        let is_ready = has_texts && videos.current().current().is_some();
        // Nothing can be moved with the keyboard without a line.
        let sense = if is_ready { Sense::click_and_drag() } else { Sense::CLICK | Sense::DRAG };
        let response = ui.interact(picture, screen_id(), sense);
        let place = videos.current().current_line().map(|line| line.pos().unwrap_or(videos.current().video.place()));
        response.widget_info(|| WidgetInfo::labeled(Role::GraphicsObject, is_ready, t.words_on_the_screen()));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(t.words_on_the_screen_help());
            node.set_value(place.map_or_default(|place| t.coordinates(place)));
        });
        if !has_texts {
            videos.held = None;
            return;
        }
        self.keys_of_the_words(ui, &response);
        let frame = Frame(picture);
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let is_down = ui.input(|input| input.pointer.primary_down());
        if let (Some(mouse), true, Some(_)) = (mouse, is_down, &self.studio.videos.held) {
            let modifiers = ui.input(|input| input.modifiers);
            self.studio.pull(frame, at, mouse, modifiers);
        } else {
            self.studio.let_go();
        }
        let is_shown = response.hovered() || theme::has_keyboard(&response) || self.studio.videos.held.is_some();
        if !is_shown {
            return;
        }
        let show = self.studio.show();
        let spots = show.spots(at);
        let words = words(&spots, frame);
        let current = self.studio.videos.current().current();
        let over = response.hover_pos().and_then(|mouse| find(&spots, &words, (frame, mouse), current));
        if let Some((line, grip)) = over
            && response.contains_pointer()
            && ui.input(|input| input.pointer.primary_pressed())
        {
            let mouse = response.hover_pos().unwrap_or_default();
            response.request_focus();
            self.studio.take(&show, at, (line, grip), (frame, mouse), ui.input(|input| input.modifiers));
        }

        let videos = &self.studio.videos;
        let reel = videos.current();
        let held = videos.held.as_ref();
        let cursor = match (held.filter(|held| held.grip != Grip::Shape), over) {
            (Some(_), _) => Some(CursorIcon::Grabbing),
            (None, Some((_, Grip::Words | Grip::Handle))) => Some(CursorIcon::Grab),
            _ => None,
        };
        if let Some(cursor) = cursor {
            ui.ctx().set_cursor_icon(cursor);
        }
        let has_keyboard = theme::has_keyboard(&response);
        for words in &words {
            let is_current = reel.current() == Some(words.line);
            let is_over = held.map_or(over.map(|(line, _)| line), |held| Some(held.line)) == Some(words.line);
            let is_moving = held.is_some_and(|held| held.has_moved) && reel.chosen().contains(&words.line);
            if !is_over && !is_moving && !(is_current && has_keyboard) {
                continue;
            }
            let color = if is_current || is_moving { theme::HOT } else { theme::CORE.gamma_multiply(0.5) };
            words.outline(ui, color);
            if is_current && !held.is_some_and(|held| held.has_moved && held.grip == Grip::Words) {
                words.handle(ui, picture);
            }
            let place = reel.video.line(words.line).pos().unwrap_or(reel.video.place());
            if is_current && let Some(place) = show.on_screen(words.line, at, place) {
                ui.painter().circle_filled(frame.on_the_window(place), 3.5, theme::HOT);
            }
        }
        theme::focus_ring_inside(ui, &response, 7);
        self.guides(ui, frame);
    }

    /// What attracts the words that move, and where they are.
    fn guides(&self, ui: &Ui, frame: Frame) {
        let videos = &self.studio.videos;
        let Some(held) = videos.held.as_ref().filter(|held| held.has_moved) else { return };
        let Some(line) = videos.current().current_line() else { return };
        let stroke = Stroke::new(1.0, theme::HOT.gamma_multiply(0.85));
        let picture = frame.0;
        if let Some(x) = held.guides[0] {
            ui.painter().vline(frame.on_the_window([x, 0.0]).x, picture.y_range(), stroke);
        }
        if let Some(y) = held.guides[1] {
            ui.painter().hline(picture.x_range(), frame.on_the_window([0.0, y]).y, stroke);
        }
        let words = match held.grip {
            Grip::Handle => self.t.degrees(line.turn()[0]),
            _ => self.t.coordinates(line.pos().unwrap_or(videos.current().video.place())),
        };
        let words = ui.painter().layout_job(theme::small_figures(ui, &words, theme::CORE));
        let place = Rect::from_min_size(picture.min + vec2(8.0, 8.0), words.size() + vec2(16.0, 6.0));
        ui.painter().rect_filled(place, 6, theme::SHADE);
        ui.painter().galley(place.min + vec2(8.0, 3.0), words, theme::CORE);
    }

    /// The arrows move the words by one pixel, or by ten with Shift.
    fn keys_of_the_words(&mut self, ui: &Ui, response: &Response) {
        if !response.has_focus() {
            return;
        }
        let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
        let by = |back, forward| {
            let pressed = |modifiers, key| ui.input_mut(|input| input.count_and_consume_key(modifiers, key)) as f64;
            // With Shift first: the other one takes them too.
            let far = pressed(Modifiers::SHIFT, forward) - pressed(Modifiers::SHIFT, back);
            10.0 * far + pressed(Modifiers::NONE, forward) - pressed(Modifiers::NONE, back)
        };
        let [x, y] = [by(Key::ArrowLeft, Key::ArrowRight), by(Key::ArrowUp, Key::ArrowDown)];
        if [x, y] != [0.0; 2] {
            let reel = self.studio.videos.current();
            let place = |line: usize| reel.video.line(line).pos().unwrap_or(reel.video.place());
            let moved = |&line: &usize| (line, [place(line)[0] + x, place(line)[1] + y]);
            let places: Vec<_> = reel.chosen().iter().map(moved).collect();
            self.studio.put_lines(About::Typing("place"), &places);
        }
    }
}

impl Studio {
    /// Puts lines somewhere on the screen. One that is at the usual place of the video needs no tag.
    pub(super) fn put_lines(&mut self, about: About, places: &[(usize, Point)]) {
        self.change_lines(about, |reel| {
            let usual = reel.video.place();
            for &(number, [x, y]) in places {
                let place = [x.round().clamp(0.0, SCREEN[0]), y.round().clamp(0.0, SCREEN[1])];
                let mut line = reel.video.line(number).clone();
                line.set_pos(Some(place).filter(|place| *place != usual));
                reel.video.set(number, line);
            }
        });
    }

    /// The lines of the video, as they are drawn.
    fn show(&mut self) -> std::sync::Arc<Show> {
        let videos = &mut self.videos;
        let reel = &videos.reels[videos.current];
        match &mut videos.booth {
            Some(booth) => booth.overlay.show(&self.project, &reel.video, reel.revision),
            None => std::sync::Arc::new(reel.video.in_studio(self.project.info().edition, self.project.fonts())),
        }
    }

    /// The mouse takes the words of a line, or something else of it.
    fn take(
        &mut self,
        show: &Show,
        at: Time,
        (line, grip): (usize, Grip),
        (frame, mouse): (Frame, Pos2),
        modifiers: Modifiers,
    ) {
        if let Some(booth) = &mut self.videos.booth {
            booth.player.pause();
        }
        let is_chosen = self.videos.current().chosen().contains(&line);
        if modifiers.shift && grip != Grip::Handle {
            self.choose_line(|reel| reel.choose_up_to(line));
        } else if modifiers.command && grip != Grip::Handle {
            self.choose_line(|reel| reel.choose_too(line));
        } else if !is_chosen {
            self.choose_line(|reel| reel.choose(Some(line)));
        }
        let videos = &mut self.videos;
        let reel = &mut videos.reels[videos.current];
        reel.settle();
        let in_line = |point| show.in_line(line, at, point).unwrap_or(point);
        let corners = show.spots(at).into_iter().rfind(|spot| spot.line == line && spot.what == What::Text);
        let middle = corners.map_or(SCREEN, |spot| {
            let [left, top, right, bottom] = spot.bounds();
            [(left + right) / 2.0, (top + bottom) / 2.0]
        });
        let known = |&number: &usize| {
            let line = reel.video.line(number);
            (number, line.pos().unwrap_or(reel.video.place()), line.turn())
        };
        videos.held = Some(Held {
            line,
            grip,
            from: mouse,
            start: in_line(frame.on_the_screen(mouse)),
            middle: in_line(middle),
            lines: reel.chosen().iter().map(known).collect(),
            has_moved: false,
            guides: [None; 2],
        });
    }

    fn let_go(&mut self) {
        if self.videos.held.take().is_some() {
            self.videos.reels[self.videos.current].settle();
        }
    }

    /// The mouse has moved with what it holds.
    fn pull(&mut self, frame: Frame, at: Time, mouse: Pos2, modifiers: Modifiers) {
        let show = self.show();
        let videos = &mut self.videos;
        let reel = &videos.reels[videos.current];
        let Some(held) = videos.held.as_mut() else { return };
        held.has_moved |= mouse.distance(held.from) >= LEAST;
        if !held.has_moved || held.grip == Grip::Shape {
            return;
        }
        let Some(now) = show.in_line(held.line, at, frame.on_the_screen(mouse)) else { return };
        let Some(&(_, place, turn)) = held.lines.iter().find(|(line, ..)| *line == held.line) else { return };
        if held.grip == Grip::Handle {
            let angle = |[x, y]: Point| (y - held.middle[1]).atan2(x - held.middle[0]).to_degrees() + 90.0;
            let line = reel.video.line(held.line);
            let share = share_of(line, at, reel.facts.map_or(0.0, |facts| 1.0 / facts.rate));
            let before = turn[0] + (turn[1] - turn[0]) * share;
            let wanted = straightened(before + angle(now) - angle(held.start), modifiers);
            let by = half(wanted - before);
            let angles: Vec<_> = held.lines.iter().map(|&(line, _, turn)| (line, turn.map(|turn| turn + by))).collect();
            self.change_lines(About::Held("angle"), |reel| {
                for (number, turn) in angles {
                    let mut line = reel.video.line(number).clone();
                    line.set_turn(if turn[0] == turn[1] { turn.map(half) } else { turn });
                    reel.video.set(number, line);
                }
            });
            return;
        }
        let mut wanted = [place[0] + now[0] - held.start[0], place[1] + now[1] - held.start[1]];
        held.guides = [None; 2];
        if !modifiers.alt {
            let usual = reel.video.place();
            let before = reel.before(held.line).map(|line| reel.video.line(line).pos().unwrap_or(usual));
            let known = [&[960.0][..], &[usual[1], 1000.0, 540.0, 120.0]];
            for axis in 0..2 {
                let mut places = known[axis].iter().copied().chain(before.map(|before| before[axis]));
                held.guides[axis] = places.find(|place| (place - wanted[axis]).abs() < PULL[axis]);
                wanted[axis] = held.guides[axis].unwrap_or(wanted[axis]);
            }
        }
        let by = [wanted[0] - place[0], wanted[1] - place[1]];
        // Where a line that follows something is on the screen has nothing to do with these places.
        let line = reel.video.line(held.line);
        if line.track.is_some() || line.surface.is_some() {
            held.guides = [None; 2];
        }
        let places: Vec<_> =
            held.lines.iter().map(|&(line, place, _)| (line, [place[0] + by[0], place[1] + by[1]])).collect();
        self.put_lines(About::Held("place"), &places);
    }
}

impl Words {
    /// The same with some room around them.
    fn around(&self, [across, down]: [f32; 2]) -> [Pos2; 4] {
        let [a, b, c, d] = self.corners;
        let along = (b - a).normalized() * across;
        let side = (d - a).normalized() * down;
        [a - along - side, b + along - side, c + along + side, d - along + side]
    }

    fn outline(&self, ui: &Ui, color: eframe::egui::Color32) {
        let [a, b, c, d] = self.around(AROUND);
        ui.painter().extend(Shape::dashed_line(&[a, b, c, d, a], Stroke::new(1.0, color), 5.0, 4.0));
    }

    /// Where the handle is, and where its stem starts. It goes under the words that have no room above.
    fn end_of_the_handle(&self, picture: Rect) -> [Pos2; 2] {
        let [a, b, c, d] = self.around(AROUND);
        let up = (a - d).normalized() * (STEM + HANDLE);
        let (above, under) = (a.lerp(b, 0.5), d.lerp(c, 0.5));
        if picture.shrink(HANDLE).contains(above + up) { [above + up, above] } else { [under - up, under] }
    }

    fn handle(&self, ui: &Ui, picture: Rect) {
        let [end, start] = self.end_of_the_handle(picture);
        ui.painter().line_segment([start, end], Stroke::new(1.0, theme::HOT));
        ui.painter().circle(end, HANDLE, theme::TEXT, Stroke::new(1.5, theme::WALL_TOP));
    }

    /// Whether a place of the window is on the handle, or between it and the words.
    fn has_the_handle(&self, picture: Rect, mouse: Pos2) -> [bool; 2] {
        let [end, start] = self.end_of_the_handle(picture);
        let along = (end - start).length_sq().max(1.0);
        let share = ((mouse - start).dot(end - start) / along).clamp(0.0, 1.0);
        [mouse.distance(end) < 2.0 * HANDLE, mouse.distance(start.lerp(end, share)) < 2.0 * HANDLE]
    }
}

fn words(spots: &[Spot], frame: Frame) -> Vec<Words> {
    let mut found: Vec<Words> = Vec::new();
    // The box of a line comes before its words, and is around them.
    for &Spot { line, what, corners } in spots {
        if !matches!(what, What::Shape(_)) && !found.iter().any(|words| words.line == line) {
            found.push(Words { line, corners: corners.map(|corner| frame.on_the_window(corner)) });
        }
    }
    found
}

/// What is under the mouse, from the highest.
fn find(
    spots: &[Spot],
    words: &[Words],
    (frame, mouse): (Frame, Pos2),
    current: Option<usize>,
) -> Option<(usize, Grip)> {
    let known = words.iter().find(|words| Some(words.line) == current);
    let [is_on_the_handle, is_on_the_stem] = known.map_or([false; 2], |words| words.has_the_handle(frame.0, mouse));
    if let Some(words) = known.filter(|_| is_on_the_handle) {
        return Some((words.line, Grip::Handle));
    }
    let point = frame.on_the_screen(mouse);
    let is_shape = |spot: &&Spot| matches!(spot.what, What::Shape(_));
    let mut over = spots.iter().rev().filter(|spot| spot.holds(point));
    let stem = known.filter(|_| is_on_the_stem).map(|words| (words.line, Grip::Words));
    let words = over.clone().find(|spot| !is_shape(spot)).map(|spot| (spot.line, Grip::Words)).or(stem);
    words.or_else(|| over.find(is_shape).map(|spot| (spot.line, Grip::Shape)))
}

/// How far a line is between its first image and its last one.
fn share_of(line: &Line, at: Time, image: f64) -> f64 {
    let length = line.to.seconds() - line.from.seconds() - image;
    if length <= 0.0 { 0.0 } else { ((at.seconds() - line.from.seconds()) / length).clamp(0.0, 1.0) }
}

/// The same angle between -180 and 180 degrees.
fn half(angle: f64) -> f64 {
    let angle = (angle + 180.0).rem_euclid(360.0) - 180.0;
    if angle == -180.0 { 180.0 } else { angle }
}

/// A whole number of degrees. Words that are nearly straight become straight, and Shift goes 15 degrees at a time.
fn straightened(angle: f64, modifiers: Modifiers) -> f64 {
    const CLOSE: f64 = 2.5;
    let quarter = (angle / 90.0).round() * 90.0;
    match modifiers {
        _ if modifiers.shift => (angle / 15.0).round() * 15.0,
        _ if !modifiers.alt && (angle - quarter).abs() < CLOSE => quarter,
        _ => angle.round(),
    }
}

pub(super) fn screen_id() -> Id {
    Id::unique("screen of the video")
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    #[test]
    fn angles_become_whole() {
        let none = Modifiers::NONE;
        assert_eq!([1.0, 3.4, 88.0, -178.2].map(|angle| straightened(angle, none)), [0.0, 3.0, 90.0, -180.0]);
        assert_eq!(straightened(1.2, Modifiers::ALT), 1.0);
        assert_eq!(straightened(20.0, Modifiers::SHIFT), 15.0);
        assert_eq!([190.0, -180.0, 360.0].map(half), [-170.0, 180.0, 0.0]);
    }

    #[test]
    fn the_window_and_the_screen_agree() {
        let frame = Frame(Rect::from_min_size(pos2(10.0, 20.0), vec2(480.0, 270.0)));
        assert_eq!(frame.on_the_window([960.0, 540.0]), pos2(250.0, 155.0));
        assert_eq!(frame.on_the_screen(pos2(250.0, 155.0)), [960.0, 540.0]);
    }
}
