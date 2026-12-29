//! The words of the lines on the picture of the video: the mouse and the keyboard move them and turn them there.

use eframe::egui::{
    CursorIcon, EventFilter, Id, Key, Modifiers, Popup, Pos2, Response, Role, Sense, Stroke, Ui, WidgetInfo,
};
use sgp_engine::videos::{self, Line, Show, Spot, Time, What};

use super::Mode;
use super::frame::{Frame, Outline, angle_from, distance_to, half, is_far, straightened, stretches, turned};
use super::place::{Point, on_the_screen};
use super::reel::About;
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;

/// How far a place attracts the words, across and down, in pixels of the screen of the game.
const PULL: [f64; 2] = [16.0, 14.0];
/// Around the words, inside of their outline.
const AROUND: [f32; 2] = [7.0, 3.0];
/// How close the mouse is to an edge of the box when it catches it.
const NEAR: f32 = 5.0;
/// The smallest side of a box.
const SMALLEST: f64 = 4.0;

/// The words of a line, with their box, as they are on the window.
struct Words {
    line: usize,
    outline: Outline,
    /// The box behind them, if there is one.
    back: Option<Outline>,
}

impl Words {
    /// The edge of the box that is under the mouse: left, top, right or bottom.
    fn edge(&self, mouse: Pos2) -> Option<usize> {
        let sides = sides(&self.back?).map(|side| distance_to(mouse, side));
        let side = (0..4).min_by(|&a, &b| sides[a].total_cmp(&sides[b]))?;
        (sides[side] <= NEAR).then_some(side)
    }
}

/// The two ends of the edges of a box.
fn sides(back: &Outline) -> [[Pos2; 2]; 4] {
    let [a, b, c, d] = back.0;
    [[d, a], [a, b], [b, c], [c, d]]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    Words,
    Handle,
    /// One of the edges of the box behind the words.
    Edge(usize),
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
    /// The words of the line as they were.
    state: videos::Key,
    /// Where the words of the line before are.
    before: Option<Point>,
    has_moved: bool,
    /// Which places attract the words now, across and down.
    guides: [Option<f64>; 2],
}

impl View<'_> {
    /// What the mouse and the keyboard do on the picture.
    pub(super) fn over_the_picture(&mut self, ui: &mut Ui, frame: Frame) {
        let t = self.t;
        let videos = &mut self.studio.videos;
        let (has_texts, has_tools) = (videos.has_texts, videos.mode.is_some());
        let Some((_, at)) = videos.here() else { return };
        let is_ready = has_texts && videos.current().current().is_some();
        // Nothing can be moved with the keyboard without a line.
        let sense = if is_ready { Sense::click_and_drag() } else { Sense::CLICK | Sense::DRAG };
        let response = ui.interact(frame.seen, screen_id(), sense);
        let place = videos.current().current().map(|line| videos.place_of(line));
        let name = match videos.mode {
            Some(Mode::Drawing(_)) => t.drawing_on_the_screen(),
            Some(Mode::Following(_)) => t.tracking_on_the_screen(),
            None => t.words_on_the_screen(),
        };
        response.widget_info(|| WidgetInfo::labeled(Role::GraphicsObject, is_ready, name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(t.words_on_the_screen_help());
            node.set_value(place.filter(|_| !has_tools).map_or_default(|place| t.coordinates(place)));
        });
        // While someone uses the tools, the picture has the keyboard when nothing else does.
        let is_free = !self.is_behind && !Popup::is_any_open(ui.ctx());
        if has_tools && is_free && ui.memory(|memory| memory.focused().is_none()) {
            response.request_focus();
        }
        let zoom = &self.studio.videos.zoom;
        if zoom.is_close() {
            // What goes out of the picture stays out of the page.
            ui.shrink_clip_rect(frame.seen);
        }
        let button = zoom.way_back(frame.seen);
        let is_on_the_button = button.zip(ui.input(|input| input.pointer.latest_pos()));
        let is_on_the_button = is_on_the_button.is_some_and(|(button, mouse)| button.contains(mouse));
        if !is_on_the_button || self.studio.videos.is_something_held() {
            self.use_the_picture(ui, &response, (frame, at), has_texts);
            self.move_the_video(ui, &response, frame);
        }
        self.way_back(ui, frame.seen);
    }

    fn use_the_picture(&mut self, ui: &mut Ui, response: &Response, (frame, at): (Frame, Time), has_texts: bool) {
        if let Some(what) = self.studio.videos.picking {
            self.studio.let_go();
            return self.pick(ui, response, frame, what);
        }
        match &self.studio.videos.mode {
            Some(Mode::Drawing(_)) => self.draw(ui, response, frame, at),
            Some(Mode::Following(_)) => self.follow(ui, response, frame, at),
            None if has_texts => self.words_of_the_screen(ui, response, frame, at),
            None => self.studio.videos.held = None,
        }
    }

    fn words_of_the_screen(&mut self, ui: &Ui, response: &Response, frame: Frame, at: Time) {
        let picture = frame.seen;
        self.keys_of_the_words(ui, response);
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let is_down = ui.input(|input| input.pointer.primary_down());
        if let (Some(mouse), true, Some(_)) = (mouse, is_down, &self.studio.videos.held) {
            let modifiers = ui.input(|input| input.modifiers);
            self.studio.pull(frame, at, mouse, modifiers);
        } else {
            self.studio.let_go();
        }
        let is_shown = response.hovered() || theme::has_keyboard(response) || self.studio.videos.held.is_some();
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

        if response.double_clicked()
            && let Some((line, Grip::Shape)) = over
            && let Some(mouse) = response.interact_pointer_pos()
            && let Some(What::Shape(shape)) = highest(&spots, frame.on_the_screen(mouse), line)
        {
            self.studio.start_drawing(Some(shape));
            return;
        }

        let videos = &self.studio.videos;
        let reel = videos.current();
        let held = videos.held.as_ref();
        let cursor = match (held.filter(|held| held.grip != Grip::Shape), over) {
            (Some(_), _) => Some(CursorIcon::Grabbing),
            (None, Some((_, Grip::Words | Grip::Handle))) => Some(CursorIcon::Grab),
            _ => None,
        };
        let edge = held.map_or(over, |held| Some((held.line, held.grip)));
        let edge = edge.and_then(|(line, grip)| if let Grip::Edge(side) = grip { Some((line, side)) } else { None });
        let edge = edge.and_then(|(line, side)| {
            let back = words.iter().find(|words| words.line == line)?.back?;
            Some((side, sides(&back)[side]))
        });
        let cursor = edge.map(|(_, [start, end])| stretches((end - start).rot90())).or(cursor);
        if let Some(cursor) = cursor {
            ui.ctx().set_cursor_icon(cursor);
        }
        let has_keyboard = theme::has_keyboard(response);
        for words in &words {
            let is_current = reel.current() == Some(words.line);
            let is_over = held.map_or(over.map(|(line, _)| line), |held| Some(held.line)) == Some(words.line);
            let is_moving = held.is_some_and(|held| held.has_moved) && reel.chosen().contains(&words.line);
            if !is_over && !is_moving && !(is_current && has_keyboard) {
                continue;
            }
            let color = if is_current || is_moving { theme::HOT } else { theme::CORE.gamma_multiply(0.5) };
            words.outline.draw(ui, color);
            if is_current && !held.is_some_and(|held| held.has_moved && held.grip == Grip::Words) {
                words.outline.draw_the_handle(ui, picture);
            }
            if is_current && let Some(back) = &words.back {
                for (number, [start, end]) in sides(back).into_iter().enumerate() {
                    draw_an_edge(ui, [start, end], edge.is_some_and(|(side, _)| side == number));
                }
            }
            let place = show.state(words.line, at).and_then(|state| state.pos);
            if is_current && let Some(place) = place.and_then(|place| show.on_screen(words.line, at, place)) {
                ui.painter().circle_filled(frame.on_the_window(place), 3.5, theme::HOT);
            }
        }
        theme::focus_ring_inside(ui, response, 7);
        self.guides(ui, frame);
    }

    /// What attracts the words that move, and where they are.
    fn guides(&mut self, ui: &Ui, frame: Frame) {
        let shown = self.studio.shown();
        let Some(held) = self.studio.videos.held.as_ref().filter(|held| held.has_moved) else { return };
        let stroke = Stroke::new(1.0, theme::HOT.gamma_multiply(0.85));
        let picture = frame.seen;
        if let Some(x) = held.guides[0] {
            ui.painter().vline(frame.on_the_window([x, 0.0]).x, picture.y_range(), stroke);
        }
        if let Some(y) = held.guides[1] {
            ui.painter().hline(picture.x_range(), frame.on_the_window([0.0, y]).y, stroke);
        }
        let words = match held.grip {
            Grip::Handle => self.t.degrees(half(shown.turn.unwrap_or_default().round())),
            Grip::Edge(side) => {
                let at = shown.bounds.unwrap_or_default()[side];
                format!("{} {at:.0}", self.t.each_side_of_the_box()[side])
            }
            _ => self.t.coordinates(shown.pos.unwrap_or_default()),
        };
        frame.tell(ui, &words);
    }

    /// The arrows move the words by one pixel, or by ten with Shift.
    fn keys_of_the_words(&mut self, ui: &Ui, response: &Response) {
        let by = arrows(ui, response);
        if by != [0.0; 2] {
            let videos = &mut self.studio.videos;
            let places = videos.current().chosen().clone().into_iter();
            let places: Vec<_> = places.map(|line| (line, videos.place_of(line))).collect();
            self.studio.move_lines(About::typing("place"), &places, by);
        }
    }
}

impl Studio {
    /// Puts lines somewhere on the screen.
    pub(super) fn put_lines(&mut self, about: About, places: &[(usize, Point)]) {
        let key = |place| videos::Key { pos: Some(place), ..Default::default() };
        self.give_each(about, places.iter().map(|&(line, place)| (line, key(place))).collect());
    }

    /// Moves lines from these places. They keep what is between them.
    fn move_lines(&mut self, about: About, lines: &[(usize, Point)], by: Point) {
        let places: Vec<_> = lines.iter().map(|(_, place)| *place).collect();
        let by = on_the_screen(&places, by);
        let moved = |&(line, [x, y]): &(usize, Point)| (line, [x + by[0], y + by[1]]);
        self.put_lines(about, &lines.iter().map(moved).collect::<Vec<_>>());
    }

    /// The lines of the video, as they are drawn.
    pub(super) fn show(&mut self) -> std::sync::Arc<Show> {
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
        let is_all_of_it = matches!(grip, Grip::Words | Grip::Shape);
        if modifiers.shift && is_all_of_it {
            self.choose_line(|reel| reel.choose_up_to(line));
        } else if modifiers.command && is_all_of_it {
            self.choose_line(|reel| reel.choose_too(line));
        } else if !is_chosen {
            self.choose_line(|reel| reel.choose(Some(line)));
        }
        let videos = &mut self.videos;
        videos.work_on_the_lines();
        videos.reels[videos.current].settle();
        let in_line = |point| show.in_line(line, at, point).unwrap_or(point);
        let corners = show.spots(at).into_iter().rfind(|spot| spot.line == line && spot.what == What::Text);
        let state = show.state(line, at).unwrap_or_default();
        // A box without words turns around the place where they would be.
        let middle = corners.map_or(state.pos.unwrap_or_default(), |spot| {
            let [left, top, right, bottom] = spot.bounds();
            in_line([(left + right) / 2.0, (top + bottom) / 2.0])
        });
        let chosen = videos.current().chosen().clone().into_iter();
        let lines = chosen.map(|number| (number, videos.place_of(number), videos.turn_of(number))).collect();
        let before = videos.current().before(line).map(|before| videos.place_of(before));
        videos.held = Some(Held {
            line,
            grip,
            from: mouse,
            start: in_line(frame.on_the_screen(mouse)),
            middle,
            lines,
            state,
            before,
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
        held.has_moved |= is_far(mouse, held.from);
        if !held.has_moved || held.grip == Grip::Shape {
            return;
        }
        let Some(now) = show.in_line(held.line, at, frame.on_the_screen(mouse)) else { return };
        let Some(&(_, place, turn)) = held.lines.iter().find(|(line, ..)| *line == held.line) else { return };
        if held.grip == Grip::Handle {
            let line = reel.video.line(held.line);
            let share = share_of(line, at, reel.facts.map_or(0.0, |facts| 1.0 / facts.rate));
            let before = turn[0] + (turn[1] - turn[0]) * share;
            let wanted =
                straightened(before + angle_from(held.middle, now) - angle_from(held.middle, held.start), modifiers);
            let by = half(wanted - before);
            let turned = |[first, last]: [f64; 2]| {
                let turn = [first + by, last + by];
                if first == last { turn.map(half) } else { turn }
            };
            let angles = held.lines.iter().map(|&(line, _, turn)| (line, turned(turn))).collect();
            return self.turn_each(About::Held("angle"), angles);
        }
        if let Grip::Edge(side) = held.grip {
            let Some(mut sides) = held.state.bounds else { return };
            // As it was before the words turned.
            let straight = |point| turned(point, held.middle, -held.state.turn.unwrap_or_default());
            let axis = side % 2;
            let at = (sides[side] + straight(now)[axis] - straight(held.start)[axis]).round();
            let other = sides[(side + 2) % 4];
            sides[side] = if side < 2 { at.min(other - SMALLEST) } else { at.max(other + SMALLEST) };
            return self.put_the_box(About::Held("box"), sides);
        }
        let mut wanted = [place[0] + now[0] - held.start[0], place[1] + now[1] - held.start[1]];
        held.guides = [None; 2];
        // Where a line that follows something is on the screen has nothing to do with these places.
        let line = reel.video.line(held.line);
        if !modifiers.alt && line.track.is_none() && line.surface.is_none() {
            let usual = reel.video.place();
            let before = held.before;
            let known = [&[960.0][..], &[usual[1], 1000.0, 540.0, 120.0]];
            for axis in 0..2 {
                let mut places = known[axis].iter().copied().chain(before.map(|before| before[axis]));
                held.guides[axis] = places.find(|place| (place - wanted[axis]).abs() < PULL[axis]);
                wanted[axis] = held.guides[axis].unwrap_or(wanted[axis]);
            }
        }
        let by = [wanted[0].round() - place[0], wanted[1].round() - place[1]];
        let lines: Vec<_> = held.lines.iter().map(|&(line, place, _)| (line, place)).collect();
        self.move_lines(About::Held("place"), &lines, by);
    }
}

fn words(spots: &[Spot], frame: Frame) -> Vec<Words> {
    let mut found: Vec<Words> = Vec::new();
    // The box of a line comes before its words, and is around them.
    for &Spot { line, what, corners } in spots {
        if !matches!(what, What::Shape(_)) && !found.iter().any(|words| words.line == line) {
            let place = Outline(corners.map(|corner| frame.on_the_window(corner)));
            found.push(Words { line, outline: place.around(AROUND), back: (what == What::Box).then_some(place) });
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
    let [is_on_the_handle, is_on_the_stem] =
        known.map_or([false; 2], |words| words.outline.has_the_handle(frame.seen, mouse));
    if let Some(words) = known.filter(|_| is_on_the_handle) {
        return Some((words.line, Grip::Handle));
    }
    if let Some((words, side)) = known.and_then(|words| Some((words, words.edge(mouse)?))) {
        return Some((words.line, Grip::Edge(side)));
    }
    let point = frame.on_the_screen(mouse);
    let is_shape = |spot: &&Spot| matches!(spot.what, What::Shape(_));
    let mut over = spots.iter().rev().filter(|spot| spot.holds(point));
    let stem = known.filter(|_| is_on_the_stem).map(|words| (words.line, Grip::Words));
    let words = over.clone().find(|spot| !is_shape(spot)).map(|spot| (spot.line, Grip::Words)).or(stem);
    words.or_else(|| over.find(is_shape).map(|spot| (spot.line, Grip::Shape)))
}

/// The middle of an edge, where the mouse can take it. All of the edge can be taken too.
fn draw_an_edge(ui: &Ui, [start, end]: [Pos2; 2], is_current: bool) {
    let along = (end - start).normalized() * 6.0;
    let middle = start.lerp(end, 0.5);
    let color = if is_current { theme::HOT } else { theme::TEXT };
    for (width, color) in [(7.0, theme::WALL_TOP), (4.0, color)] {
        ui.painter().line_segment([middle - along, middle + along], Stroke::new(width, color));
    }
}

/// The highest shape of a line at a place of the screen.
fn highest(spots: &[Spot], place: Point, line: usize) -> Option<What> {
    let is_it = |spot: &&Spot| spot.line == line && matches!(spot.what, What::Shape(_)) && spot.holds(place);
    spots.iter().rev().find(is_it).map(|spot| spot.what)
}

/// How far a line is between its first image and its last one.
fn share_of(line: &Line, at: Time, image: f64) -> f64 {
    let length = line.to.seconds() - line.from.seconds() - image;
    if length <= 0.0 { 0.0 } else { ((at.seconds() - line.from.seconds()) / length).clamp(0.0, 1.0) }
}

/// How far the arrows go on the picture that has the keyboard: by one pixel, or by ten with Shift.
pub(super) fn arrows(ui: &Ui, response: &Response) -> Point {
    if !response.has_focus() {
        return [0.0; 2];
    }
    let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    let by = |back, forward| {
        let pressed = |modifiers, key| ui.input_mut(|input| input.count_and_consume_key(modifiers, key)) as f64;
        // With Shift first: the other one takes them too.
        let far = pressed(Modifiers::SHIFT, forward) - pressed(Modifiers::SHIFT, back);
        10.0 * far + pressed(Modifiers::NONE, forward) - pressed(Modifiers::NONE, back)
    };
    [by(Key::ArrowLeft, Key::ArrowRight), by(Key::ArrowUp, Key::ArrowDown)]
}

pub(super) fn screen_id() -> Id {
    Id::unique("screen of the video")
}
