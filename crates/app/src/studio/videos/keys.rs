//! What a line does at one image of the video. A setting that has keys changes there alone, and the others change for the
//! whole line.

use std::ops::Range;

use eframe::egui::{Color32, Painter, Pos2, Rect, Role, Sense, Shape as Drawn, Stroke, Ui, WidgetInfo, pos2, vec2};
use sgp_engine::videos::{Aspect, Form, Key, Line, Look, Setting, Shape, ShapeKey, Time};

use super::Videos;
use super::bar::Row;
use super::place::Point;
use super::reel::About;
use crate::button::{self, Button};
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Icon};

/// Room of the marks of a setting, after its control.
pub(super) const MARKS: f32 = 48.0;

/// Whether a line has a value for something without any key. The others are only in keys: one at the start of the line is
/// for all of it.
fn has_its_own(what: Setting) -> bool {
    !matches!(what, Setting::Opacity | Setting::Box | Setting::Blur)
}

/// Whether the only key of something stands for the whole line.
fn is_for_the_whole_line(line: &Line, what: Setting) -> bool {
    let mut keys = line.keys_of(what);
    !has_its_own(what) && keys.next().is_none_or(|key| key.at == line.from) && keys.next().is_none()
}

/// Gives values to a line at an image. `usual` is the place of the lines that have none.
pub(super) fn give(line: &mut Line, image: &Range<Time>, values: &Key, usual: Point) {
    for what in values.settings() {
        let value = values.clone().only(&[what]);
        let is_alone = has_its_own(what) && line.keys_of(what).next().is_none();
        if let (Setting::Place, Some(place)) = (what, value.pos) {
            let from = place_of(line, image.start, usual);
            let moved = if is_alone { line.from..line.to } else { image.clone() };
            move_the_box(line, moved, [place[0] - from[0], place[1] - from[1]]);
        }
        if is_alone {
            set(line, what, &value, usual);
        } else {
            let is_whole = is_for_the_whole_line(line, what);
            let at = if is_whole { line.from } else { image.start };
            put(line, at..image.end.max(at), what, value);
            if is_whole && is_nothing(line, what) {
                line.take_keys(&[what], line.from..line.to);
            }
        }
    }
}

/// Where the words of a line are at a time.
fn place_of(line: &Line, at: Time, usual: Point) -> Point {
    Key::value(&line.keys, at, |key| key.pos).or(line.pos()).unwrap_or(usual)
}

/// The box that someone placed goes with the words.
fn move_the_box(line: &mut Line, when: Range<Time>, [x, y]: Point) {
    let keys = line.keys.iter_mut().filter(|key| when.contains(&key.at));
    for [left, top, right, bottom] in keys.filter_map(|key| key.bounds.as_mut()) {
        (*left, *top, *right, *bottom) = (*left + x, *top + y, *right + x, *bottom + y);
    }
}

/// Whether the only key of something says what shows without it.
fn is_nothing(line: &Line, what: Setting) -> bool {
    let is_sharp = line.surface.as_ref().is_none_or(|surface| !surface.blur);
    line.keys_of(what).all(|key| match what {
        Setting::Opacity => key.opacity == Some(1.0),
        Setting::Blur => key.blur == Some([0.0; 2]) && is_sharp,
        _ => false,
    })
}

/// Puts a key at an image, or changes the one that is there.
fn put(line: &mut Line, image: Range<Time>, what: Setting, value: Key) {
    let there = line.keys_of(what).find(|key| key.at == image.start || image.contains(&key.at));
    let (at, hold) = match there {
        Some(key) => (key.at, key.hold),
        // It goes on as the one before.
        None => (image.start, line.keys_of(what).rfind(|key| key.at < image.start).is_some_and(|key| key.hold)),
    };
    line.put_key(Key { at, hold, ..value });
}

/// Changes the value of the whole line.
fn set(line: &mut Line, what: Setting, value: &Key, usual: Point) {
    match what {
        Setting::Opacity | Setting::Box | Setting::Blur => {}
        Setting::Place => line.set_pos(value.pos.filter(|place| *place != usual)),
        Setting::Size => _ = value.size.map(|size| line.set_look(0..0, Look::Size(size))),
        Setting::Angle => line.set_turn([value.turn.unwrap_or_default(); 2]),
        Setting::Shape(number, _) => {
            let changed = value.shapes.first();
            if let (Some(shape), Some(changed)) = (line.shapes.get_mut(number), changed) {
                change(shape, changed);
            }
        }
    }
}

/// Changes a shape itself.
fn change(shape: &mut Shape, by: &ShapeKey) {
    match &mut shape.form {
        Form::Rect { at, size } | Form::Oval { at, size } => {
            (*at, *size) = (by.at.unwrap_or(*at), by.size.unwrap_or(*size));
        }
        Form::Pen { points, width } => {
            *width = by.width.unwrap_or(*width);
            by.points.iter().for_each(|changed| points.clone_from(changed));
        }
        Form::Polygon { points } => by.points.iter().for_each(|changed| points.clone_from(changed)),
    }
    shape.turn = by.turn.unwrap_or(shape.turn);
    shape.opacity = by.opacity.unwrap_or(shape.opacity);
    shape.color = by.color.unwrap_or(shape.color);
}

/// Everything that keys can change in a shape.
pub(super) fn all_of(number: usize, shape: &Shape) -> ShapeKey {
    let (at, size, points, width) = match &shape.form {
        Form::Rect { at, size } | Form::Oval { at, size } => (Some(*at), Some(*size), None, None),
        Form::Pen { points, width } => (None, None, Some(points.clone()), Some(*width)),
        Form::Polygon { points } => (None, None, Some(points.clone()), None),
    };
    let (turn, opacity, color) = (Some(shape.turn), Some(shape.opacity), Some(shape.color));
    ShapeKey { number, at, size, points, width, turn, opacity, color }
}

/// What is not the same in a shape. Its other settings have no key more after this change.
pub(super) fn difference(number: usize, before: &Shape, after: &Shape) -> Key {
    let (before, after) = (all_of(number, before), all_of(number, after));
    fn new<T: PartialEq>(before: &Option<T>, after: Option<T>) -> Option<T> {
        if after == *before { None } else { after }
    }
    let changed = ShapeKey {
        number,
        at: new(&before.at, after.at),
        size: new(&before.size, after.size),
        points: new(&before.points, after.points),
        width: new(&before.width, after.width),
        turn: new(&before.turn, after.turn),
        opacity: new(&before.opacity, after.opacity),
        color: new(&before.color, after.color),
    };
    Key { shapes: vec![changed], ..Key::default() }
}

/// The key of one of these settings at an image.
fn key_at<'l>(line: &'l Line, image: &Range<Time>, what: &[Setting]) -> Option<&'l Key> {
    line.keys.iter().find(|key| image.contains(&key.at) && what.iter().any(|&what| key.has(what)))
}

/// Puts a key at an image with what shows there, or takes away the one that is there.
fn mark(line: &mut Line, image: &Range<Time>, what: &[Setting], shown: &Key, usual: Point) {
    let is_there = key_at(line, image, what).is_some();
    if is_there {
        line.take_keys(what, image.clone());
    }
    for &what in what {
        let value = shown.clone().only(&[what]);
        if value.settings().is_empty() {
            continue;
        }
        let has_others = line.keys_of(what).next().is_some();
        if !is_there {
            let turn = line.turn();
            if what == Setting::Angle && !has_others && turn[0] != turn[1] {
                // The words went on turning until the end.
                let last = Time::new(line.to.seconds() - 0.001).unwrap_or(line.from).max(line.from);
                for (at, turn) in [line.from, last].into_iter().zip(turn) {
                    line.put_key(Key { at, turn: Some(turn), ..Key::default() });
                }
            }
            put(line, image.clone(), what, value);
        } else if !has_others {
            // What showed stays, without any key.
            set(line, what, &value, usual);
        }
    }
}

/// Whether the values of a key stay until the next one, or go to it little by little.
fn hold(line: &mut Line, image: &Range<Time>, what: &[Setting], is_held: bool) {
    let keys = line.keys.iter().filter(|key| image.contains(&key.at));
    let changed: Vec<_> = keys.map(|key| Key { hold: is_held, ..key.clone().only(what) }).collect();
    changed.into_iter().for_each(|key| line.put_key(key));
}

/// The keys of these settings, by their times.
fn times(line: &Line, what: &[Setting]) -> Vec<Time> {
    let mut times: Vec<_> =
        line.keys.iter().filter(|key| what.iter().any(|&what| key.has(what))).map(|key| key.at).collect();
    times.dedup();
    times
}

/// Changes when a line shows. What only a key at its start gives is still for all of it.
pub(super) fn set_times(line: &mut Line, from: Time, to: Time) {
    let whole: Vec<_> = Setting::WORDS
        .into_iter()
        .filter(|&what| line.keys_of(what).next().is_some() && is_for_the_whole_line(line, what))
        .collect();
    let start = line.from;
    line.set_times(from, to);
    if from < start {
        let keys: Vec<_> = line.keys.iter().filter(|key| key.at == start).map(|key| key.clone().only(&whole)).collect();
        line.take_keys(&whole, from..to);
        keys.into_iter().for_each(|key| line.put_key(Key { at: from, ..key }));
    }
}

/// The same line once what it does from a time starts at another one.
pub(super) fn with_the_key_at(mut line: Line, was: Time, at: Time) -> Line {
    let keys: Vec<_> = line.keys.extract_if(.., |key| key.at == was).collect();
    keys.into_iter().for_each(|key| line.put_key(Key { at, ..key }));
    line
}

impl Videos {
    /// When the image of the screen starts and ends, for a line. It is one of those where the line shows.
    pub(super) fn image_in(&mut self, line: &Line) -> Range<Time> {
        let Some(booth) = &mut self.booth else { return line.from..line.to };
        let rate = booth.facts.rate;
        let (first, last) = (line.from.first_image(rate), line.to.first_image(rate).saturating_sub(1));
        let image = booth.image().clamp(first, last.max(first));
        let start = if image == first { line.from } else { Time::of_image(image, rate) };
        start..Time::of_image(image + 1, rate).max(start)
    }

    /// Where the words of a line are on the screen, at the image that shows.
    pub(super) fn place_of(&mut self, number: usize) -> Point {
        let line = self.current().video.line(number).clone();
        let image = self.image_in(&line);
        place_of(&line, image.start, self.current().video.place())
    }

    /// How much they lean at the first image of the line and at its last one. With keys, it is what shows now.
    pub(super) fn turn_of(&mut self, number: usize) -> [f64; 2] {
        let line = self.current().video.line(number).clone();
        let image = self.image_in(&line);
        Key::value(&line.keys, image.start, |key| key.turn).map_or(line.turn(), |turn| [turn; 2])
    }

    /// When the image of the screen starts and ends in the line that is open.
    pub(super) fn image_in_the_line(&mut self) -> Option<Range<Time>> {
        let line = self.current().current_line()?.clone();
        Some(self.image_in(&line))
    }
}

impl Studio {
    /// Gives values to each of the chosen lines where the video is. `values` tells them from the number of a line, and
    /// from the line as it is.
    pub(super) fn give(&mut self, about: About, values: impl Fn(usize, &Line) -> Key) {
        let reel = self.videos.current();
        let values = reel.chosen().iter().map(|&number| (number, values(number, reel.video.line(number)))).collect();
        self.give_each(about, values);
    }

    /// Gives values to some lines, by their numbers, where the video is.
    pub(super) fn give_each(&mut self, about: About, values: Vec<(usize, Key)>) {
        self.change_each(about, values, |line, image, values, usual| give(line, image, &values, usual));
    }

    /// Leans the words of some lines, at their first image and at their last one. With keys, they lean as much at the
    /// image where the video is.
    pub(super) fn turn_each(&mut self, about: About, angles: Vec<(usize, [f64; 2])>) {
        self.change_each(about, angles, |line, image, turn, usual| {
            if line.keys_of(Setting::Angle).next().is_none() {
                line.set_turn(turn);
            } else {
                give(line, image, &Key { turn: Some(turn[0]), ..Key::default() }, usual);
            }
        });
    }

    /// Changes some lines, each with what is for it. `change` also knows the image where the video is, and the usual
    /// place of the words.
    fn change_each<T>(
        &mut self,
        about: About,
        lines: Vec<(usize, T)>,
        change: impl Fn(&mut Line, &Range<Time>, T, Point),
    ) {
        let videos = &mut self.videos;
        let changed: Vec<_> = lines
            .into_iter()
            .map(|(number, by)| {
                let mut line = videos.current().video.line(number).clone();
                let image = videos.image_in(&line);
                change(&mut line, &image, by, videos.current().video.place());
                (number, line)
            })
            .collect();
        self.change_lines(about, |reel| changed.into_iter().for_each(|(number, line)| reel.video.set(number, line)));
    }

    /// The values that show in the line that is open, at the image of the screen.
    pub(super) fn shown(&mut self) -> Key {
        let image = self.videos.image_in_the_line();
        let (Some(image), Some(number)) = (image, self.videos.current().current()) else { return Key::default() };
        let mut shown = self.show().state(number, image.start).unwrap_or_default();
        let line = self.videos.current().video.line(number);
        shown.shapes =
            (0..line.shapes.len()).map(|number| all_of(number, &line.shape_at(number, image.start))).collect();
        shown
    }

    /// Changes the keys of the line that is open, at the image of the screen.
    fn change_the_keys(&mut self, change: impl FnOnce(&mut Line, &Range<Time>, &Key, Point)) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let (shown, usual) = (self.shown(), self.videos.current().video.place());
        self.change_lines(About::Alone, |reel| reel.edit(|line| change(line, &image, &shown, usual)));
    }
}

impl View<'_> {
    /// The marks of a setting: whether it has a key at the image of the screen, and whether this key is held.
    pub(super) fn marks(&mut self, ui: &mut Ui, area: Rect, name: &str, what: &[Setting]) {
        const SIDE: f32 = 22.0;
        let t = self.t;
        let Some(image) = self.studio.videos.image_in_the_line() else { return };
        let Some(line) = self.studio.videos.current().current_line() else { return };
        let key = key_at(line, &image, what).map(|key| key.hold);
        let has_others = what.iter().any(|&what| line.keys_of(what).next().is_some());
        let mut marks = Row(Rect::from_center_size(area.center(), vec2(MARKS, SIDE)));
        let place = marks.take(SIDE);
        let mark = ui.interact(place, ui.scope_id().with(("key", name)), Sense::click());
        mark.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, key.is_some(), t.key_of(name)));
        let touch = theme::touch(ui, &mark).is_some();
        let color = match (key.is_some(), has_others || touch) {
            (true, _) => theme::HOT,
            (false, true) => theme::SOFT,
            (false, false) => theme::EDGE,
        };
        diamond(ui.painter(), place.center(), 5.5, color, key.is_some());
        theme::focus_ring(ui, &mark, 5);
        if is_one_click(&mark) {
            self.studio.change_the_keys(|line, image, shown, usual| self::mark(line, image, what, shown, usual));
        }
        let help = if key.is_some() { t.take_the_key() } else { t.put_a_key() };
        widgets::say_more(mark, Some(&t.key_of(name)), Some(help));
        let Some(is_held) = key else { return };
        let place = marks.take(SIDE);
        let held = ui.interact(place, ui.scope_id().with(("hold", name)), Sense::click());
        held.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_held, t.hold_of(name)));
        let color = match (is_held, theme::touch(ui, &held).is_some()) {
            (true, _) => theme::HOT,
            (false, true) => theme::TEXT,
            (false, false) => theme::EDGE,
        };
        Icon::Hold.paint(ui.painter(), place.center(), color);
        theme::focus_ring(ui, &held, 5);
        if is_one_click(&held) {
            self.studio.change_the_keys(|line, image, _, _| hold(line, image, what, !is_held));
        }
        widgets::say_more(held, Some(&t.hold_of(name)), Some(t.hold_help()));
    }

    /// The way from a key of these settings to the others. Nothing shows without any.
    pub(super) fn way_through_the_keys(&mut self, ui: &mut Ui, what: &[Setting]) {
        let t = self.t;
        let Some(image) = self.studio.videos.image_in_the_line() else { return };
        let Some(line) = self.studio.videos.current().current_line() else { return };
        let times = times(line, what);
        if times.is_empty() {
            return;
        }
        ui.add_space(4.0);
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), button::HEIGHT));
        let mut row = Row(area);
        let before = times.iter().rfind(|&&at| at < image.start).copied();
        let after = times.iter().find(|&&at| at >= image.end).copied();
        let sides = [(Icon::Left, t.key_before(), before), (Icon::Right, t.key_after(), after)];
        let mut wanted = None;
        for (icon, name, at) in sides {
            let button = Button::icon(icon, name).unless(at.is_none().then(|| t.no_other_key()));
            let place = row.take(button::HEIGHT);
            if super::panel::apart(ui, place, name, |ui| ui.add(button)).clicked() {
                wanted = at;
            }
        }
        let current = times.iter().position(|at| image.contains(at));
        let words = theme::small(t.keys_of_the_line(current, times.len()));
        widgets::caption(ui, words, pos2(row.0.left() + 6.0, row.0.center().y), row.0.width());
        if let Some(at) = wanted {
            self.studio.videos.seek(at.seconds());
        }
    }
}

/// The sign of a key.
pub(super) fn diamond(painter: &Painter, middle: Pos2, half: f32, color: Color32, is_full: bool) {
    let corners = [vec2(0.0, -half), vec2(half, 0.0), vec2(0.0, half), vec2(-half, 0.0)].map(|by| middle + by);
    let fill = if is_full { color } else { Color32::TRANSPARENT };
    painter.add(Drawn::convex_polygon(corners.to_vec(), fill, Stroke::new(1.6, color)));
}

/// What keys can change in a shape of this form.
pub(super) fn aspects_of(form: &Form) -> Vec<Aspect> {
    let shape = Shape::new(form.clone(), sgp_engine::videos::Color::BLACK);
    let key = Key { shapes: vec![all_of(0, &shape)], ..Key::default() };
    let aspect = |what| if let Setting::Shape(_, aspect) = what { Some(aspect) } else { None };
    key.settings().into_iter().filter_map(aspect).collect()
}
