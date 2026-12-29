//! How the words of a line look: their letters, what is around them, and how they come and go.

use std::ops::Range;

use eframe::egui::{Color32, Id, Label, Ui, vec2};
use sgp_engine::videos::{Color, Edge, Line, Look, Time};

use super::Unit;
use super::panel::{PLACE, Settings, apart};
use super::reel::About;
use crate::studio::view::View;
use crate::theme;
use crate::widgets;

const SIZES: [f64; 4] = [40.0, 54.0, 72.0, 96.0];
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
/// Between two settings on the same line.
const APART: f32 = 20.0;
/// What counts the images of a video that cannot be read.
const RATE: f64 = 30.0;

impl View<'_> {
    pub(super) fn style(&mut self, ui: &mut Ui) {
        let t = self.t;
        self.change_keys(ui);
        let videos = &self.studio.videos;
        let Some(line) = videos.current().current_line().cloned() else { return };
        let (unit, rate) = (videos.unit, videos.current().facts.map_or(RATE, |facts| facts.rate));
        let part = self.chosen_words(&line);
        let styles = line.styles(part.clone());
        let first = styles[0];
        let names =
            [t.size_of_the_letters(), t.color(), t.edge(), t.background(), t.letters(), t.fade_in(), t.fade_out()];
        let settings = Settings::new(ui, &names, PLACE * (LETTERS.len() + 1) as f32);

        let size = Some(first.size).filter(|&size| styles.iter().all(|style| style.size == size));
        let mut sizes = SIZES.to_vec();
        sizes.extend(size.filter(|size| !sizes.contains(size)));
        sizes.sort_by(f64::total_cmp);
        let sizes: Vec<_> = sizes.into_iter().map(|size| (Some(size), t.decimal(size))).collect();
        let sizes: Vec<_> = sizes.iter().map(|(size, words)| (*size, words.as_str())).collect();
        if let Some(size) = settings.choice(ui, t.size_of_the_letters(), size, &sizes).flatten() {
            self.set_look(part.clone(), Look::Size(size));
        }

        let color = Some(first.color).filter(|&color| styles.iter().all(|style| style.color == color));
        if let Some(Some(color)) = self.colors(ui, &settings, t.color(), &LETTERS, color.map(Some), false) {
            self.set_look(part.clone(), Look::Color(color));
        }

        let edge = edge_of(&line);
        let other = if let Edge::Of(color) = edge { color.to_string() } else { String::new() };
        let mut edges = vec![(Edge::Usual, t.black()), (Edge::Of(Color::WHITE), t.white()), (Edge::None, t.none())];
        if edges.iter().all(|(known, _)| *known != edge) {
            edges.push((edge, &other));
        }
        if let Some(edge) = settings.choice(ui, t.edge(), edge, &edges) {
            self.studio.change_lines(About::Alone, |reel| reel.each(|line| set_edge(line, edge)));
        }

        if let Some(back) = self.colors(ui, &settings, t.background(), &BACKS, Some(line.back()), true) {
            self.studio.change_lines(About::Alone, |reel| {
                reel.each(|line| {
                    // The words keep the edge that they had.
                    let edge = edge_of(line);
                    line.set_back(back);
                    set_edge(line, edge);
                });
            });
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
                let about = About::Typing(if side == 0 { "fade in" } else { "fade out" });
                let fade = Time::of_image(images, rate);
                self.studio.change_lines(about, |reel| reel.each(|line| line.fade[side] = fade));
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
    }

    /// One of these colors, or the one that the line has. `current` is nothing when its words have several of them.
    fn colors(
        &self,
        ui: &mut Ui,
        settings: &Settings,
        name: &str,
        colors: &[Color],
        current: Option<Option<Color>>,
        can_be_none: bool,
    ) -> Option<Option<Color>> {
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
        settings.colors(ui, name, current, &shown).map(|number| offered[number])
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
    fn set_look(&mut self, part: Range<usize>, look: Look) {
        if part.is_empty() {
            return self.studio.change_lines(About::Alone, |reel| reel.each(|line| _ = line.set_look(0..0, look)));
        }
        let mut now = part.clone();
        self.studio.change_lines(About::Alone, |reel| reel.edit(|line| now = line.set_look(part, look)));
        // The same words stay chosen, once the tags have moved them.
        self.studio.videos.words.1 = now;
    }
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
