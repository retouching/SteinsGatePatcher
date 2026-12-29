//! How the words of a line look: their letters, what is around them, and how they come and go.

use std::ops::Range;

use eframe::egui::{Color32, Id, Label, Rect, ScrollArea, Ui, vec2};
use sgp_engine::videos::{Color, Edge, FAR, Key, LARGEST_BLUR, Line, Look, SIZES, Setting, Time};

use super::Unit;
use super::bar::Row;
use super::keys::MARKS;
use super::panel::{Asked, PLACE, Settings, apart, value};
use super::pick::Picking;
use super::reel::About;
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;
use crate::widgets;

const USUAL: [f64; 4] = [40.0, 54.0, 72.0, 96.0];
const BLACK: Color = Color([0, 0, 0, 255]);
/// The colors that are offered for the letters, and for what is behind them.
const LETTERS: [Color; 7] = [
    Color::WHITE,
    Color([255, 210, 74, 255]),
    Color([255, 122, 26, 255]),
    Color([216, 24, 24, 255]),
    Color([106, 200, 255, 255]),
    Color([143, 224, 138, 255]),
    BLACK,
];
const BACKS: [Color; 5] =
    [BLACK, Color::WHITE, Color([27, 21, 17, 255]), Color([43, 79, 168, 255]), Color([216, 24, 24, 255])];
/// The images that the words of a line take to come. A file can ask for more.
const LONGEST: u32 = 30;
/// Width of the line where they are chosen, and of their number.
const RAIL: f32 = 116.0;
const NUMBER: f32 = 76.0;
/// Width of the fields that are alone or two on a line, and of the four edges of a box.
const FIELD: f32 = 74.0;
const SIDE: f32 = 72.0;
/// Between two fields.
const GAP: f32 = 6.0;
/// Between two settings on the same line.
const APART: f32 = 20.0;
/// What counts the images of a video that cannot be read.
const RATE: f64 = 30.0;

impl View<'_> {
    pub(super) fn style(&mut self, ui: &mut Ui) {
        /// What a high panel leaves of the window.
        const AROUND: f32 = 40.0;
        self.change_keys(ui);
        ui.set_max_height(ui.ctx().content_rect().height() - AROUND);
        ScrollArea::vertical().show(ui, |ui| self.look_of_the_words(ui));
    }

    fn look_of_the_words(&mut self, ui: &mut Ui) {
        let t = self.t;
        let shown = self.studio.shown();
        let videos = &self.studio.videos;
        let Some(line) = videos.current().current_line().cloned() else { return };
        let (unit, rate) = (videos.unit, videos.current().facts.map_or(RATE, |facts| facts.rate));
        let part = self.chosen_words(&line);
        let styles = line.styles(part.clone());
        let first = styles[0];
        let sides = shown.bounds.filter(|_| line.back().is_some());
        let names = [
            t.size_of_the_letters(),
            t.color(),
            t.edge(),
            t.background(),
            t.sides_of_the_box(),
            t.letters(),
            t.opacity(),
            t.blur(),
            t.fade_in(),
            t.fade_out(),
        ];
        let sizes = USUAL.map(|size| (Some(size), t.decimal(size)));
        let sizes = sizes.each_ref().map(|(size, words)| (*size, words.as_str()));
        let of_the_sizes = widgets::width_of_a_choice(ui, &sizes);
        let controls =
            [of_the_sizes + APART + FIELD, PLACE * 9.0, if sides.is_some() { 4.0 * SIDE + 3.0 * GAP } else { 0.0 }];
        let controls = controls.into_iter().fold(0.0, f32::max).ceil();
        let settings = Settings::new(ui, &names, controls + MARKS);
        // The marks are in a column.
        let with_marks = |ui: &mut Ui, name: &str| {
            let line = settings.line(ui, name, controls + MARKS);
            let (controls, marks) = line.split_left_right_at_x(line.right() - MARKS);
            (Row(controls), marks)
        };

        let is_whole = part.is_empty();
        let has_keys = line.keys_of(Setting::Size).next().is_some();
        let size = Some(first.size).filter(|&size| styles.iter().all(|style| style.size == size));
        let size = if is_whole && has_keys { shown.size } else { size };
        let (mut row, marks) = with_marks(ui, t.size_of_the_letters());
        let place = row.take(of_the_sizes);
        let name = t.size_of_the_letters();
        let chosen = apart(ui, place, name, |ui| widgets::choice(ui, place, name, size, &sizes)).flatten();
        let place = row.0.with_max_x(row.0.left() + APART - GAP + FIELD).with_min_x(row.0.left() + APART - GAP);
        let written = self.number(ui, place, (Id::unique("size of the letters"), name, t.number_help()), (size, ""));
        let chosen = chosen.map(|size| (size, About::Alone)).or(written);
        if let Some((size, about)) = chosen.map(|(size, about)| (size.clamp(*SIZES.start(), *SIZES.end()), about)) {
            if is_whole {
                self.studio.give(about, |_, _| Key { size: Some(size), ..Key::default() });
            } else {
                self.set_look(part.clone(), Look::Size(size));
            }
        }
        if is_whole {
            self.marks(ui, marks, name, &[Setting::Size]);
        }

        let color = Some(first.color).filter(|&color| styles.iter().all(|style| style.color == color));
        let (place, color) = self.colors(ui, &settings, t.color(), &LETTERS, color.map(Some), false);
        if let Some(Some(color)) = color {
            self.set_look(part.clone(), Look::Color(color));
        }
        self.small_dropper(ui, place, Picking::Letters);

        let edge = edge_of(&line);
        let other = if let Edge::Of(color) = edge { color.to_string() } else { String::new() };
        let mut edges = vec![(Edge::Usual, t.black()), (Edge::Of(Color::WHITE), t.white()), (Edge::None, t.none())];
        if edges.iter().all(|(known, _)| *known != edge) {
            edges.push((edge, &other));
        }
        if let Some(edge) = settings.choice(ui, t.edge(), edge, &edges) {
            self.studio.change_lines(About::Alone, |reel| reel.each(|line| set_edge(line, edge)));
        }

        let (place, back) = self.colors(ui, &settings, t.background(), &BACKS, Some(line.back()), true);
        if let Some(back) = back {
            self.studio.change_lines(About::Alone, |reel| reel.each(|line| set_background(line, back)));
        }
        self.small_dropper(ui, place, Picking::Background);
        if let Some(sides) = sides {
            let (mut row, marks) = with_marks(ui, t.sides_of_the_box());
            for (side, name) in t.each_side_of_the_box().into_iter().enumerate() {
                self.side_of_the_box(ui, row.take(SIDE), (side, name), sides);
            }
            self.marks(ui, marks, t.background(), &[Setting::Box]);
        }

        let (is_bold, is_italic) =
            (styles.iter().all(|style| style.is_bold), styles.iter().all(|style| style.is_italic));
        let widths = [t.bold(), t.italic()].map(|name| widgets::width_of_a_switch(ui, name).ceil() + 1.0);
        let place = settings.line(ui, t.letters(), widths[0] + APART + widths[1]);
        let second = place.with_min_x(place.right() - widths[1]);
        for (place, name, is_on, look) in [
            (place.with_max_x(place.left() + widths[0]), t.bold(), is_bold, Look::Bold(!is_bold)),
            (second, t.italic(), is_italic, Look::Italic(!is_italic)),
        ] {
            if apart(ui, place, name, |ui| widgets::switch(ui, true, name, is_on)).clicked() {
                self.set_look(part.clone(), look);
            }
        }

        let (mut row, marks) = with_marks(ui, t.opacity());
        let opacity = 100.0 * shown.opacity.unwrap_or(1.0);
        let id = Id::unique("opacity of the words");
        let slid = widgets::slider(
            ui,
            row.take(RAIL),
            (id, t.opacity()),
            (opacity.round() as u32, 100),
            &t.percent(opacity / 100.0),
        );
        let slid = slid.map(|opacity| (f64::from(opacity), About::Typing(id)));
        let written =
            self.number(ui, row.take(FIELD), (id.with("number"), t.opacity(), t.number_help()), (Some(opacity), "%"));
        if let Some((opacity, about)) = slid.or(written) {
            let opacity = Some(opacity.clamp(0.0, 100.0) / 100.0);
            self.studio.give(about, |_, _| Key { opacity, ..Key::default() });
        }
        self.marks(ui, marks, t.opacity(), &[Setting::Opacity]);

        let (mut row, marks) = with_marks(ui, t.blur());
        let blur = shown.blur.unwrap_or_default();
        for (axis, name) in [t.blur_across(), t.blur_down()].into_iter().enumerate() {
            let id = Id::unique(("blur of the words", axis));
            if let Some((radius, about)) =
                self.number(ui, row.take(FIELD), (id, name, t.number_help()), (Some(blur[axis]), ""))
            {
                let mut blur = blur;
                blur[axis] = radius.clamp(0.0, LARGEST_BLUR);
                self.studio.give(about, |_, _| Key { blur: Some(blur), ..Key::default() });
            }
        }
        self.marks(ui, marks, t.blur(), &[Setting::Blur]);

        for (side, name) in [t.fade_in(), t.fade_out()].into_iter().enumerate() {
            let images = (line.fade[side].seconds() * rate).round() as u32;
            let most = LONGEST.max(images.next_multiple_of(LONGEST));
            let words = if unit == Unit::Images { t.images(images) } else { t.seconds(f64::from(images) / rate) };
            let place = settings.line(ui, name, RAIL + NUMBER);
            let rail = place.with_max_x(place.left() + RAIL);
            let shown = theme::small_figures(ui, &words, theme::SOFT);
            widgets::line_of(ui, shown, rail.right_center() + vec2(10.0, 0.0), NUMBER - 10.0);
            let id = Id::unique(("fade of a line", side));
            if let Some(images) = widgets::slider(ui, rail, (id, name), (images, most), &words) {
                let fade = Time::of_image(images, rate);
                self.studio.change_lines(About::Typing(id), |reel| reel.each(|line| line.fade[side] = fade));
            }
        }
        let is_fading = line.fade != [Time::default(); 2];
        let width = widgets::width_of_a_switch(ui, t.fade_the_box()).ceil() + 1.0;
        let place = settings.line(ui, "", width);
        let switch = |ui: &mut Ui| widgets::switch(ui, is_fading, t.fade_the_box(), line.fade_box);
        if apart(ui, place, "fade the box", switch).clicked() {
            let fades = !line.fade_box;
            self.studio.change_lines(About::Alone, |reel| reel.each(|line| line.fade_box = fades));
        }
        if !part.is_empty() {
            ui.add(Label::new(theme::small(t.only_the_chosen_words())));
        }
        self.way_through_the_keys(ui, &[Setting::Size, Setting::Box, Setting::Opacity, Setting::Blur]);
    }

    /// Where one of the sides of the box is. Without a number, the box goes around the words again.
    fn side_of_the_box(&mut self, ui: &mut Ui, area: Rect, (side, name): (usize, &str), sides: [f64; 4]) {
        let t = self.t;
        let shown = t.decimal((sides[side] * 100.0).round() / 100.0 + 0.0);
        let id = Id::unique(("side of the box", side));
        let Some(asked) = value(ui, area, id, [name, t.side_of_the_box_help()], &shown).1 else { return };
        let (number, about) = match asked {
            Asked::Moved(by) => (Some(sides[side] + f64::from(by)), About::Typing(id)),
            Asked::Written(text) if text.trim().is_empty() => {
                let everywhere = |line: &mut Line| line.take_keys(&[Setting::Box], line.from..line.to);
                return self.studio.change_lines(About::Alone, |reel| reel.edit(everywhere));
            }
            Asked::Written(text) => (t.read_number(&text), About::Alone),
        };
        // The opposite side can be pushed one pixel further.
        if let Some(number) = number.map(|number| number.clamp(1.0 - FAR, FAR - 1.0)) {
            self.studio.put_the_box(about, with_side(sides, side, number));
        }
    }

    /// One of these colors, or the one that the line has. `current` is nothing when its words have several of them.
    /// Returns the place after them too.
    fn colors(
        &self,
        ui: &mut Ui,
        settings: &Settings,
        name: &str,
        colors: &[Color],
        current: Option<Option<Color>>,
        can_be_none: bool,
    ) -> (Rect, Option<Option<Color>>) {
        let t = self.t;
        let mut offered: Vec<_> = can_be_none.then_some(None).into_iter().collect();
        offered.extend(colors.iter().copied().map(Some));
        offered.extend(current.filter(|color| !offered.contains(color)));
        let named = |color: &Option<Color>| {
            let shown =
                color.map(|Color([red, green, blue, alpha])| Color32::from_rgba_unmultiplied(red, green, blue, alpha));
            (shown, color.map_or_else(|| t.none().to_owned(), |color| t.name_of_a_color(color)))
        };
        let shown: Vec<_> = offered.iter().map(named).collect();
        let current = offered.iter().position(|color| Some(*color) == current);
        let (place, chosen) = settings.colors(ui, name, current, &shown);
        let after = Rect::from_min_size(place.right_top(), vec2(PLACE, place.height()));
        (after, chosen.map(|number| offered[number]))
    }

    /// The words that are chosen in the text of the line, even when the keyboard is elsewhere. Nothing stands for all
    /// of them.
    pub(super) fn chosen_words(&self, line: &Line) -> Range<usize> {
        let videos = &self.studio.videos;
        let (number, part) = &videos.words;
        let is_there = videos.current().current() == Some(*number) && videos.current().chosen().len() == 1;
        if is_there && line.text.get(part.clone()).is_some() { part.clone() } else { 0..0 }
    }

    /// Changes how the chosen words look, or all those of the chosen lines.
    pub(super) fn set_look(&mut self, part: Range<usize>, look: Look) {
        if part.is_empty() {
            return self.studio.change_lines(About::Alone, |reel| reel.each(|line| _ = line.set_look(0..0, look)));
        }
        let mut now = part.clone();
        self.studio.change_lines(About::Alone, |reel| reel.edit(|line| now = line.set_look(part, look)));
        // The same words stay chosen, once the tags have moved them.
        self.studio.videos.words.1 = now;
    }
}

impl Studio {
    /// Puts the box of the line that is open somewhere, at the image of the screen.
    pub(super) fn put_the_box(&mut self, about: About, sides: [f64; 4]) {
        let line = self.videos.current().current();
        self.give_each(
            about,
            line.map(|line| (line, Key { bounds: Some(sides), ..Key::default() })).into_iter().collect(),
        );
    }
}

/// A box once one of its sides is somewhere else. It pushes the opposite one.
pub(super) fn with_side(mut sides: [f64; 4], side: usize, at: f64) -> [f64; 4] {
    let other = (side + 2) % 4;
    sides[side] = at;
    sides[other] = if side < other { sides[other].max(at + 1.0) } else { sides[other].min(at - 1.0) };
    sides
}

/// Changes what is behind the words, which keep the edge that they had.
pub(super) fn set_background(line: &mut Line, color: Option<Color>) {
    let edge = edge_of(line);
    line.set_back(color);
    if color.is_none() {
        // Nothing shows them any more.
        line.take_keys(&[Setting::Box], line.from..line.to);
    }
    set_edge(line, edge);
}

/// The edge that shows. Words in a box usually have none.
fn edge_of(line: &Line) -> Edge {
    match line.edge() {
        Edge::Usual if line.back().is_some() => Edge::None,
        Edge::Of(BLACK) => Edge::Usual,
        edge => edge,
    }
}

/// Gives this edge to the words, with the shortest tag.
fn set_edge(line: &mut Line, edge: Edge) {
    line.set_edge(match (edge, line.back()) {
        (Edge::None, Some(_)) => Edge::Usual,
        (Edge::Usual, Some(_)) => Edge::Of(BLACK),
        (edge, _) => edge,
    });
}
