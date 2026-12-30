//! What shows at each moment: where everything is, how it looks, and when it changes.

use std::ops::Range;
use std::sync::{Arc, OnceLock};

use super::block::{Block, missing};
use super::draw;
use super::ink::Canvas;
use super::line::{Color, Form, Key, Line, Mix, Row, Shape, share};
use super::plane::{Plane, bounds, corners};
use super::words::{Edge, Words};
use super::{Mistake, Time};
use crate::captions::Seal;
use crate::drawing::Fonts;
use crate::image::{Area, Image};
use crate::report::ProblemKind;

type Point = [f64; 2];

/// The screen on which everything is placed.
pub const SCREEN: Point = [1920.0, 1080.0];
/// What the box adds on the sides of the words and above them, for letters of size 1.
const AROUND: Point = [0.35, 0.12];
/// The words are blurred like the video, and the box is not: it is wider by this share of the blur, for the words to
/// stay in it.
const BLUR_AROUND: f64 = 1.5;
/// Less blur than this does not show.
const LEAST_BLUR: f64 = 0.6;
/// The usual edge of the letters.
const EDGE: Color = Color([0, 0, 0, 224]);
/// Things that are nearer than this are at the same place.
const SAME: f64 = 0.05;

/// Some lines, ready to be drawn at any time.
#[derive(Debug, Clone)]
pub struct Show {
    lines: Vec<Shown>,
}

#[derive(Debug, Clone)]
struct Shown {
    /// The number of the line in its video.
    number: usize,
    line: Line,
    /// Where the words go when the line does not tell it.
    usual: Point,
    fonts: Arc<Fonts>,
    /// Made when the line shows for the first time: few of them do at once. Nothing if it cannot be drawn.
    ready: OnceLock<Option<Ready>>,
}

#[derive(Debug, Clone)]
struct Ready {
    place: Point,
    turn: Point,
    block: Block,
    back: Option<Color>,
    edge: Option<Color>,
}

/// How a line is at some time.
#[derive(Debug, Clone)]
pub(super) struct Pose<'s> {
    pub block: &'s Block,
    pub edge: Option<Color>,
    /// From the place of the line in its file to the screen.
    pub plane: Plane,
    /// From the block of its words to the place of the line.
    pub words: Plane,
    pub blur: Option<Point>,
    /// Opacity of the words.
    pub opacity: f64,
    /// Opacity of the box and of the shapes.
    pub under: f64,
    pub shapes: Vec<Shape>,
    /// The box, and what turns it.
    pub back: Option<([f64; 4], Plane, Color)>,
}

/// What can be caught on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Text,
    Box,
    /// The number of the shape in its line, from 0.
    Shape(usize),
}

/// Where something is, on a screen of 1920 × 1080.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    /// The number of the line in its video.
    pub line: usize,
    pub what: What,
    /// Top left, top right, bottom right and bottom left, before it turned.
    pub corners: [Point; 4],
}

impl Spot {
    /// Left, top, right and bottom.
    pub fn bounds(&self) -> [f64; 4] {
        bounds(&self.corners)
    }

    pub fn holds(&self, [x, y]: Point) -> bool {
        let turns: [f64; 4] = std::array::from_fn(|at| {
            let ([ax, ay], [bx, by]) = (self.corners[at], self.corners[(at + 1) % 4]);
            (bx - ax) * (y - ay) - (by - ay) * (x - ax)
        });
        turns.iter().all(|&turn| turn >= 0.0) || turns.iter().all(|&turn| turn <= 0.0)
    }
}

/// The two parts of a line. The first one of all the lines is under the second one of all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// The shapes, then the box.
    Under,
    Text,
}

/// A time of the video when the same things show, and nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub from: Time,
    pub to: Time,
    /// From the lowest to the highest.
    pub parts: Vec<Part>,
}

/// What a part of a line does during a piece.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The number of the line in its video.
    pub line: usize,
    pub layer: Layer,
    pub change: Change,
    /// The first one is at the start of the piece. The others are each time that something changes.
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It has one step.
    Still,
    /// The drawing of the first step is enough: it only moves, or gets more or less transparent.
    Glides,
    /// Each step has its drawing.
    Redrawn,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub at: Time,
    /// How far the drawing goes from its place, on a screen of 1920 × 1080. Nothing when it is made for this step.
    pub shift: Point,
    /// What the drawing, which is as opaque as it can be, is multiplied by.
    pub opacity: f64,
}

/// What tells a drawing from another one.
#[derive(Debug, Clone)]
struct Look {
    /// Everything that has a place, on the screen.
    points: Vec<Point>,
    /// The rest.
    style: Vec<f64>,
    opacity: f64,
}

impl Look {
    fn shift(&self, other: &Self) -> Point {
        match (self.points.first(), other.points.first()) {
            (Some(from), Some(to)) => [to[0] - from[0], to[1] - from[1]],
            _ => [0.0; 2],
        }
    }

    /// Whether the same drawing can be used, moved or more transparent.
    fn is_like(&self, other: &Self) -> bool {
        let [x, y] = self.shift(other);
        self.style == other.style
            && self.points.len() == other.points.len()
            && self
                .points
                .iter()
                .zip(&other.points)
                .all(|(from, to)| (to[0] - from[0] - x).abs() < SAME && (to[1] - from[1] - y).abs() < SAME)
    }

    /// Whether the drawing can be used where it is.
    fn is_the_same(&self, other: &Self) -> bool {
        self.is_like(other) && self.shift(other).iter().all(|shift| shift.abs() < SAME)
    }
}

/// What shows at a time, to know whether it is the same thing at another one.
#[derive(Debug)]
pub(super) struct Scene(Vec<(usize, Layer, Look)>);

impl Scene {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether both have the same drawing.
    pub fn is_like(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().zip(&other.0).all(|((line, layer, look), (other_line, other_layer, other))| {
                (line, layer) == (other_line, other_layer) && look.is_the_same(other) && look.opacity == other.opacity
            })
    }
}

impl Shown {
    fn new(number: usize, line: &Line, usual: Point, fonts: Arc<Fonts>) -> Self {
        Self { number, line: line.clone(), usual, fonts, ready: OnceLock::new() }
    }

    fn ready(&self) -> Option<&Ready> {
        let make = || {
            let words = Words::read(&self.line.text).0;
            let edge = match words.edge {
                Edge::Usual => words.back.is_none().then_some(EDGE),
                Edge::None => None,
                Edge::Of(color) => Some(color),
            };
            Ready {
                place: words.pos.unwrap_or(self.usual),
                turn: words.turn.unwrap_or_default(),
                block: Block::new(&words, &self.fonts),
                back: words.back,
                edge,
            }
        };
        self.ready.get_or_init(|| self.line.can_be_drawn().then(make)).as_ref()
    }

    /// Where the line goes on the screen. Nothing if it cannot be seen.
    fn plane(&self, at: Time) -> Option<Plane> {
        if let Some(surface) = &self.line.surface {
            let (from, to) = (surface.at(surface.start).0, surface.at(at).0);
            let is_still = from.as_flattened().iter().zip(to.as_flattened()).all(|(from, to)| (to - from).abs() < SAME);
            return if is_still { Some(Plane::SAME) } else { Plane::between(&from, &to) };
        }
        let Some(track) = &self.line.track else { return Some(Plane::SAME) };
        let ([x, y, before], [to_x, to_y, after]) =
            (Row::between(&track.path, track.start), Row::between(&track.path, at));
        let turn = if track.turn { Plane::turned(after - before, [x, y]) } else { Plane::SAME };
        Some(turn.then(Plane::shifted([to_x - x, to_y - y])))
    }

    fn fade(&self, at: Time) -> f64 {
        let Line { from, to, fade: [first, last], .. } = &self.line;
        let part = |length: Time, spent: f64| if length.0 > 0 { spent / length.seconds() } else { 1.0 };
        let [first, last] = [part(*first, at.seconds() - from.seconds()), part(*last, to.seconds() - at.seconds())];
        first.min(last).clamp(0.0, 1.0)
    }

    /// All that keys can change, as it is at a time, but for the opacity that the fades give. A line whose words have no
    /// box has none.
    fn state(&self, ready: &Ready, at: Time) -> Key {
        let (line, block) = (&self.line, &ready.block);
        let keys = &line.keys;
        let [x, y] = Key::value(keys, at, |key| key.pos).unwrap_or(ready.place);
        let size = Key::value(keys, at, |key| key.size).unwrap_or(block.size);
        let scale = size / block.size;
        let turn = Key::value(keys, at, |key| key.turn)
            .unwrap_or_else(|| ready.turn[0].mix(&ready.turn[1], share(line.from, line.to, at)));
        let blur = Key::value(keys, at, |key| key.blur)
            .or_else(|| line.surface.as_ref().filter(|surface| surface.blur).map(|surface| surface.at(at).1));
        let blur = blur.unwrap_or_default();
        let [wide, tall] =
            std::array::from_fn(|axis| AROUND[axis] * block.size * scale + BLUR_AROUND * seen(blur[axis]));
        let half = block.width * scale / 2.0 + wide;
        let around = [x - half, y - block.height * scale - tall, x + half, y + tall];
        // A box without words only shows where a key puts it.
        let around = (!block.runs.is_empty()).then_some(around);
        let bounds = Key::value(keys, at, |key| key.bounds).or(around);
        Key {
            at,
            hold: false,
            opacity: Some(Key::value(keys, at, |key| key.opacity).unwrap_or(1.0)),
            bounds: bounds.filter(|_| ready.back.is_some()),
            pos: Some([x, y]),
            size: Some(size),
            turn: Some(turn),
            blur: Some(blur),
            shapes: Vec::new(),
        }
    }

    fn pose(&self, at: Time) -> Option<Pose<'_>> {
        let (line, ready) = (&self.line, self.ready()?);
        let block = &ready.block;
        let plane = self.plane(at)?;
        let Key { opacity, bounds, pos, size, turn, blur, .. } = self.state(ready, at);
        let ([x, y], scale) = (pos?, size? / block.size);
        let turn = Plane::turned(turn?, [x, y - block.height * scale / 2.0]);
        let fade = self.fade(at);
        Some(Pose {
            block,
            edge: ready.edge,
            plane,
            words: Plane::scaled([scale; 2]).then(Plane::shifted([x, y])).then(turn),
            blur: blur.filter(|&blur| !is_sharp(blur)).map(|blur| blur.map(seen)),
            opacity: fade * opacity?,
            under: if line.fade_box { fade } else { 1.0 },
            shapes: (0..line.shapes.len()).map(|number| line.shape_at(number, at)).collect(),
            back: ready.back.zip(bounds).map(|(color, bounds)| (bounds, turn, color)),
        })
    }

    fn spots(&self, at: Time) -> [Vec<Spot>; 2] {
        let Some(pose) = self.pose(at) else { return Default::default() };
        let spot = |what: What, turn: Plane, bounds: [f64; 4]| {
            let corners = turn.then(pose.plane).places(&corners(bounds))?.try_into().ok()?;
            Some(Spot { line: self.number, what, corners })
        };
        let shapes = pose.shapes.iter().enumerate();
        let mut under: Vec<_> =
            shapes.filter_map(|(number, shape)| spot(What::Shape(number), turn_of(shape), shape.bounds())).collect();
        under.extend(pose.back.and_then(|(bounds, turn, _)| spot(What::Box, turn, bounds)));
        let Block { width, height, .. } = pose.block;
        let block = [-width / 2.0, -height, width / 2.0, 0.0];
        let text = if pose.block.runs.is_empty() { None } else { spot(What::Text, pose.words, block) };
        [under, text.into_iter().collect()]
    }

    /// How a part looks at a time. Nothing if it shows nothing.
    fn look(&self, layer: Layer, at: Time) -> Option<Look> {
        let pose = self.pose(at)?;
        let channels = |Color(color): Color| color.map(f64::from);
        let mut look = Look { points: Vec::new(), style: Vec::new(), opacity: 1.0 };
        match layer {
            Layer::Text => {
                if pose.block.runs.is_empty() {
                    return None;
                }
                let Block { width, height, .. } = pose.block;
                let block = corners([-width / 2.0, -height, width / 2.0, 0.0]);
                look.points = pose.words.then(pose.plane).places(&block)?;
                look.style = pose.blur.unwrap_or_default().to_vec();
                look.opacity = pose.opacity;
            }
            Layer::Under => {
                for shape in &pose.shapes {
                    let plane = turn_of(shape).then(pose.plane);
                    let [x, y, right, bottom] = shape.bounds();
                    let (points, width) = match &shape.form {
                        Form::Rect { .. } | Form::Oval { .. } => (&corners([x, y, right, bottom])[..], 0.0),
                        Form::Pen { points, width } => (&points[..], *width),
                        Form::Polygon { points } => (&points[..], 0.0),
                    };
                    // What is behind the horizon is not drawn.
                    if let Some(points) = plane.places(points) {
                        look.points.extend(points);
                        look.style.extend(channels(shape.color));
                        look.style.extend([width, shape.opacity]);
                    }
                }
                if let Some((bounds, turn, color)) = pose.back
                    && let Some(points) = turn.then(pose.plane).places(&corners(bounds))
                {
                    look.points.extend(points);
                    look.style.extend(channels(color));
                }
                if look.points.is_empty() {
                    return None;
                }
                look.opacity = pose.under;
                // The opacity of a shape that is alone is the one of the whole.
                if let ([_], None, Some(opacity)) = (&pose.shapes[..], pose.back, look.style.last_mut()) {
                    look.opacity *= std::mem::replace(opacity, 1.0);
                }
            }
        }
        Some(look)
    }
}

/// What shows of a blur along an axis.
fn seen(blur: f64) -> f64 {
    if blur < LEAST_BLUR { 0.0 } else { blur }
}

fn is_sharp(blur: Point) -> bool {
    blur.map(seen) == [0.0; 2]
}

/// What turns a shape around its middle.
pub(super) fn turn_of(shape: &Shape) -> Plane {
    let [left, top, right, bottom] = shape.bounds();
    Plane::turned(shape.turn, [(left + right) / 2.0, (top + bottom) / 2.0])
}

impl Show {
    /// Prepares some lines, each with its number in the video. A line with numbers that cannot be drawn is left out.
    /// `place` is where the words go when their line does not tell it.
    pub(super) fn new<'l>(place: Point, lines: impl IntoIterator<Item = (usize, &'l Line)>, fonts: &Fonts) -> Self {
        let fonts = Arc::new(fonts.clone());
        let ready = |(number, line)| Shown::new(number, line, place, Arc::clone(&fonts));
        Self { lines: lines.into_iter().map(ready).collect() }
    }

    fn at(&self, at: Time) -> impl Iterator<Item = &Shown> + Clone {
        self.lines.iter().filter(move |shown| shown.line.shows_at(at))
    }

    fn line(&self, number: usize) -> Option<&Shown> {
        self.lines.iter().find(|shown| shown.number == number)
    }

    /// Everything that shows at a time, on a transparent image. The game and the preview do not have the same size.
    pub fn draw(&self, at: Time, size: (usize, usize)) -> Image {
        self.draw_in(at, [0.0, 0.0, SCREEN[0], SCREEN[1]], size)
    }

    /// The same thing for a part of the screen: its left, top, right and bottom.
    pub fn draw_in(&self, at: Time, [left, top, right, bottom]: [f64; 4], (width, height): (usize, usize)) -> Image {
        let mut canvas = Canvas::new(Area(0, 0, width as i32, height as i32));
        let scale = [width as f64 / (right - left), height as f64 / (bottom - top)];
        let view = Plane::shifted([-left, -top]).then(Plane::scaled(scale));
        let poses: Vec<_> = self.at(at).filter_map(|shown| shown.pose(at)).collect();
        poses.iter().for_each(|pose| draw::under(&mut canvas, pose, view, pose.under));
        poses.iter().for_each(|pose| draw::words(&mut canvas, pose, view, pose.opacity));
        canvas.finish()
    }

    /// A part of a line at a time, as opaque as it can be, and where its left and its top are on a screen of this size.
    /// `seen` is what has to be there: more than the screen for the drawings that move. Nothing if nothing is in it.
    pub fn draw_part(
        &self,
        (line, layer): (usize, Layer),
        at: Time,
        size: (usize, usize),
        seen: Area,
    ) -> Option<(Image, [i32; 2])> {
        let shown = self.line(line).filter(|shown| shown.line.shows_at(at))?;
        let (pose, view) = (shown.pose(at)?, view(size));
        let area = around(draw::area(&pose, layer, view)?).shared(seen);
        if area.is_empty() {
            return None;
        }
        let mut canvas = Canvas::new(area);
        match layer {
            Layer::Under => {
                let alone = matches!((&pose.shapes[..], &pose.back), ([_], None));
                let mut pose = pose;
                if alone {
                    pose.shapes[0].opacity = 1.0;
                }
                draw::under(&mut canvas, &pose, view, 1.0);
            }
            Layer::Text => draw::words(&mut canvas, &pose, view, 1.0),
        }
        Some((canvas.finish(), [area.0, area.1]))
    }

    /// Whether a part of a line has the same drawing at two times, at the same place.
    pub(super) fn looks_the_same(&self, (line, layer): (usize, Layer), one: Time, other: Time) -> bool {
        let look = |at: Time| self.line(line).filter(|shown| shown.line.shows_at(at))?.look(layer, at);
        one == other || look(one).zip(look(other)).is_some_and(|(one, other)| one.is_the_same(&other))
    }

    /// Whether a line shows at a time, even if it is transparent.
    pub(super) fn has_a_line(&self, at: Time) -> bool {
        self.at(at).next().is_some()
    }

    pub(super) fn scene(&self, at: Time) -> Scene {
        let of =
            |layer: Layer| self.at(at).filter_map(move |shown| Some((shown.number, layer, shown.look(layer, at)?)));
        Scene(of(Layer::Under).chain(of(Layer::Text)).filter(|(.., look)| look.opacity > 0.0).collect())
    }

    /// Adds to a seal all that tells what shows during some time from something else.
    pub(super) fn mark(&self, seal: &mut Seal, times: Range<Time>) {
        for (path, size) in self.lines.first().iter().flat_map(|shown| shown.fonts.sizes()) {
            seal.add([path, &size.to_string()]);
        }
        for shown in self.lines.iter().filter(|shown| shown.line.from < times.end && shown.line.to > times.start) {
            seal.add([&format!("{:?}", shown.usual), &shown.line.written()]);
        }
    }

    /// Everything that shows at a time on a screen of this size, without what is empty around it. Also gives its place.
    pub(super) fn draw_all(&self, at: Time, size: (usize, usize)) -> Option<(Image, (usize, usize))> {
        let (view, screen) = (view(size), Area(0, 0, size.0 as i32, size.1 as i32));
        let poses: Vec<_> = self.at(at).filter_map(|shown| shown.pose(at)).collect();
        let layers = [Layer::Under, Layer::Text].into_iter();
        let areas = layers.flat_map(|layer| poses.iter().filter_map(move |pose| draw::area(pose, layer, view)));
        let area = areas.map(around).reduce(Area::with)?.shared(screen);
        if area.is_empty() {
            return None;
        }
        let mut canvas = Canvas::new(area);
        poses.iter().for_each(|pose| draw::under(&mut canvas, pose, view, pose.under));
        poses.iter().for_each(|pose| draw::words(&mut canvas, pose, view, pose.opacity));
        Some((canvas.finish(), (area.0 as usize, area.1 as usize)))
    }

    /// Where everything is at a time, from the lowest to the highest.
    pub fn spots(&self, at: Time) -> Vec<Spot> {
        let spots: Vec<_> = self.at(at).map(|shown| shown.spots(at)).collect();
        let layers = |layer: usize| spots.iter().flat_map(move |spots| spots[layer].iter().cloned());
        layers(0).chain(layers(1)).collect()
    }

    /// The values that keys can change in a line and that show at a time, without those of its shapes. They are for the
    /// file of the line, whatever it follows.
    pub fn state(&self, line: usize, at: Time) -> Option<Key> {
        let shown = self.line(line)?;
        Some(shown.state(shown.ready()?, at))
    }

    fn plane(&self, line: usize, at: Time) -> Option<Plane> {
        let shown = self.line(line)?;
        shown.ready()?;
        shown.plane(at)
    }

    /// Where a point of a line, as its file has it, is on the screen at a time.
    pub fn on_screen(&self, line: usize, at: Time, point: Point) -> Option<Point> {
        self.plane(line, at)?.place(point)
    }

    /// Where a point of the screen is for the file of a line, at a time.
    pub fn in_line(&self, line: usize, at: Time, point: Point) -> Option<Point> {
        self.plane(line, at)?.inverse()?.place(point)
    }

    /// Everything that happens until the end of a video, which has `rate` images each second. The times when nothing
    /// shows are left out.
    pub fn pieces(&self, rate: f64, end: Time) -> Vec<Piece> {
        let last = |to: Time| to.min(end).first_image(rate);
        let mut parts: Vec<Life> = Vec::new();
        for layer in [Layer::Under, Layer::Text] {
            for (number, shown) in self.lines.iter().enumerate() {
                let images = shown.line.from.first_image(rate)..last(shown.line.to);
                let mut looks = images.clone().map(|image| shown.look(layer, Time::of_image(image, rate))).peekable();
                let mut first = images.start;
                // It can go behind the horizon, then come back.
                while looks.peek().is_some() {
                    let gone = std::iter::from_fn(|| looks.next_if(Option::is_none)).count();
                    first += gone as u32;
                    let seen: Vec<_> = std::iter::from_fn(|| looks.next_if(Option::is_some)).flatten().collect();
                    let length = seen.len() as u32;
                    if length > 0 {
                        parts.push(Life { number, layer, first, looks: seen });
                    }
                    first += length;
                }
            }
        }
        let mut cuts: Vec<_> = parts.iter().flat_map(Life::cuts).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let piece = |from: u32, to: u32| {
            let parts: Vec<_> = parts.iter().filter_map(|life| life.part(self, from..to, rate)).collect();
            let [from, to] = [from, to].map(|image| Time::of_image(image, rate));
            (!parts.is_empty()).then_some(Piece { from, to, parts })
        };
        cuts.windows(2).filter_map(|cut| piece(cut[0], cut[1])).collect()
    }
}

/// A part of a line, from an image where it shows to the last one.
struct Life {
    /// Its place among the lines that are shown.
    number: usize,
    layer: Layer,
    first: u32,
    looks: Vec<Look>,
}

impl Life {
    /// The images where it starts, where it starts to do something else, and where it ends.
    fn cuts(&self) -> Vec<u32> {
        /// A drawing that does not stay for as many images is not worth being told apart from those around it.
        const SHORT: usize = 10;
        let mut starts = vec![0];
        let mut first = &self.looks[0];
        for (image, look) in self.looks.iter().enumerate() {
            if !first.is_like(look) {
                starts.push(image);
                first = look;
            }
        }
        let ends = starts.iter().skip(1).copied().chain([self.looks.len()]);
        let runs: Vec<_> = starts.iter().copied().zip(ends).collect();
        let is_short = |(start, end): (usize, usize)| end - start < SHORT;
        let is_cut = |pair: &[(usize, usize)]| !(is_short(pair[0]) && is_short(pair[1]));
        let inside = runs.windows(2).filter(|pair| is_cut(pair)).map(|pair| pair[1].0);
        inside.chain([0, self.looks.len()]).map(|image| self.first + image as u32).collect()
    }

    /// What it does during some images, if it shows.
    fn part(&self, show: &Show, images: std::ops::Range<u32>, rate: f64) -> Option<Part> {
        let start = images.start.checked_sub(self.first)? as usize;
        let looks = self.looks.get(start..start + images.len())?;
        let is_the_same = looks.iter().all(|look| looks[0].is_like(look));
        let mut steps: Vec<Step> = Vec::new();
        let mut drawn = &looks[0];
        for (image, look) in images.zip(looks) {
            let is_new = !is_the_same && !drawn.is_like(look);
            if is_new {
                drawn = look;
            }
            let step = Step { at: Time::of_image(image, rate), shift: drawn.shift(look), opacity: look.opacity };
            let is_like = |last: &Step| {
                let [x, y] = [0, 1].map(|axis| (last.shift[axis] - step.shift[axis]).abs());
                x < SAME && y < SAME && (last.opacity - step.opacity).abs() < 1e-3
            };
            if !steps.last().is_some_and(|last| !is_new && is_like(last)) {
                // A drawing that moves in the middle of others is made again.
                drawn = if is_the_same { drawn } else { look };
                let shift = if is_the_same { step.shift } else { [0.0; 2] };
                steps.push(Step { shift, ..step });
            }
        }
        let change = match (steps.len(), is_the_same) {
            (1, _) => Change::Still,
            (_, true) => Change::Glides,
            (_, false) => Change::Redrawn,
        };
        Some(Part { line: show.lines[self.number].number, layer: self.layer, change, steps })
    }
}

/// The pixels that a drawing takes, with the edge of the letters and the color around.
fn around([left, top, right, bottom]: [f64; 4]) -> Area {
    const MARGIN: f64 = 6.0;
    let [left, top] = [left, top].map(|side| (side - MARGIN).floor() as i32);
    let [right, bottom] = [right, bottom].map(|side| (side + MARGIN).ceil() as i32);
    Area(left, top, right, bottom)
}

/// From the screen where everything is placed to an image of some size.
fn view((width, height): (usize, usize)) -> Plane {
    Plane::scaled([width as f64 / SCREEN[0], height as f64 / SCREEN[1]])
}

/// Tells what does not look right in a line, although it can be drawn.
pub fn check(line: &Line, place: Point, fonts: &Fonts, tell: &mut impl FnMut((&'static str, usize), ProblemKind)) {
    /// What is under and above the letters can be out of the screen.
    const MARGIN: f64 = 4.0;
    if let Some(letter) = missing(&Words::read(&line.text).0, fonts) {
        tell(("text", 0), ProblemKind::MissingCharacter(letter));
    }
    // What follows something in the video can go out of the screen with it.
    if line.from >= line.to || line.track.is_some() || line.surface.is_some() || !line.can_be_drawn() {
        return;
    }
    let shown = Shown::new(0, line, place, Arc::new(fonts.clone()));
    let is_out = |at: Time| {
        shown.spots(at)[1].iter().any(|spot| {
            let [left, top, right, bottom] = spot.bounds();
            left < -MARGIN || top < -MARGIN || right > SCREEN[0] + MARGIN || bottom > SCREEN[1] + MARGIN
        })
    };
    let times = line.keys.iter().map(|key| key.at).filter(|&at| line.shows_at(at));
    if times.chain([line.from, Time(line.to.0 - 1)]).any(is_out) {
        tell(("text", 0), ProblemKind::Video(Mistake::OffScreen));
    }
}

#[cfg(test)]
mod tests {
    use super::super::line::{ShapeKey, Surface, Track};
    use super::*;

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    fn line(from: f64, to: f64, text: &str) -> Line {
        Line { from: seconds(from), to: seconds(to), text: text.into(), ..Line::default() }
    }

    fn show(lines: &[Line]) -> Show {
        Show::new([960.0, 1000.0], lines.iter().enumerate(), &Fonts::default())
    }

    fn rect(at: Point, size: Point) -> Shape {
        Shape::new(Form::Rect { at, size }, Color::WHITE)
    }

    fn track(rows: &[(f64, [f64; 3])], turn: bool) -> Option<Track> {
        let path = rows.iter().map(|&(at, values)| Row { at: seconds(at), values }).collect();
        Some(Track { start: seconds(rows[0].0), turn, path })
    }

    fn surface(rows: &[(f64, Point, f64)], blur: Point) -> Option<Surface> {
        let square = corners([800.0, 400.0, 1200.0, 600.0]);
        let row = |&(at, [x, y], scale): &(f64, Point, f64)| {
            Row::of_surface(seconds(at), square.map(|[left, top]| [left * scale + x, top * scale + y]), blur)
        };
        Some(Surface { start: seconds(rows[0].0), path: rows.iter().map(row).collect(), ..Surface::default() })
    }

    fn near(a: Point, b: Point) -> bool {
        (a[0] - b[0]).abs() < 0.02 && (a[1] - b[1]).abs() < 0.02
    }

    fn of(show: &Show, what: What, at: f64) -> Spot {
        show.spots(seconds(at)).into_iter().find(|spot| spot.what == what).unwrap()
    }

    fn bottom(show: &Show, at: f64) -> Point {
        let [_, _, [right, bottom], [left, _]] = of(show, What::Text, at).corners;
        [(left + right) / 2.0, bottom]
    }

    #[test]
    fn tells_where_everything_is() {
        let mut first = line(1.0, 3.0, "{box}One");
        first.shapes = vec![rect([100.0, 200.0], [300.0, 40.0])];
        first.shapes[0].turn = 90.0;
        let show = show(&[first, line(2.0, 4.0, "{pos 500 300}Two")]);
        let names = |at: f64| show.spots(seconds(at)).iter().map(|spot| (spot.line, spot.what)).collect::<Vec<_>>();
        assert_eq!(names(0.999), []);
        assert_eq!(names(1.0), [(0, What::Shape(0)), (0, What::Box), (0, What::Text)]);
        // The words of all the lines are above what is under them.
        assert_eq!(names(2.0), [(0, What::Shape(0)), (0, What::Box), (0, What::Text), (1, What::Text)]);
        assert_eq!(names(3.0), [(1, What::Text)], "the end is not in the line");

        let turned = of(&show, What::Shape(0), 1.0);
        let [left, top, right, bottom] = turned.bounds();
        assert!(near([left, top], [230.0, 70.0]) && near([right, bottom], [270.0, 370.0]));
        assert!(turned.holds([250.0, 80.0]) && !turned.holds([120.0, 220.0]));
        let (words, back) = (of(&show, What::Text, 1.0).bounds(), of(&show, What::Box, 1.0).bounds());
        assert!(near([words[0] - back[0], back[2] - words[2]], [0.35 * 54.0; 2]));
        assert!(near([words[1] - back[1], back[3] - words[3]], [0.12 * 54.0; 2]));
        assert!(near(self::bottom(&show, 1.0), [960.0, 1000.0]));
    }

    #[test]
    fn a_line_turns_around_the_middle_of_its_words() {
        let show = show(&[line(0.0, 10.0, "{rot 0 90}{box}Words")]);
        let middle = |at: f64| {
            let corners = of(&show, What::Text, at).corners;
            [0, 1].map(|axis| corners.iter().map(|corner| corner[axis]).sum::<f64>() / 4.0)
        };
        assert!([2.5, 5.0, 9.99].iter().all(|&at| near(middle(0.0), middle(at))));
        let [a, b, ..] = of(&show, What::Box, 5.0).corners;
        assert!((b[1] - a[1] - (b[0] - a[0])).abs() < 1e-6 && b[1] > a[1], "45 degrees, clockwise");
    }

    #[test]
    fn follows_a_point_and_a_surface() {
        let mut tracked = line(0.0, 10.0, "{pos 500 500}Words");
        tracked.track = track(&[(1.0, [500.0, 400.0, 10.0]), (3.0, [700.0, 500.0, 100.0])], false);
        let show = self::show(&[tracked.clone()]);
        assert!(near(bottom(&show, 1.0), [500.0, 500.0]));
        assert!(near(bottom(&show, 2.0), [600.0, 550.0]));
        assert!(near(bottom(&show, 9.0), [700.0, 600.0]));
        tracked.track.as_mut().unwrap().turn = true;
        let show = self::show(&[tracked.clone()]);
        // A quarter of a turn: what was under the point is on its left.
        assert_eq!(
            show.on_screen(0, seconds(3.0), [500.0, 500.0]).map(|place| near(place, [600.0, 500.0])),
            Some(true)
        );
        let back = show.in_line(0, seconds(3.0), [600.0, 500.0]).unwrap();
        assert!(near(back, [500.0, 500.0]));

        let mut on_surface = line(0.0, 10.0, "{pos 1000 500}{box}Words");
        on_surface.surface = surface(&[(1.0, [0.0; 2], 1.0), (2.0, [100.0, 0.0], 0.5)], [4.0, 0.0]);
        let show = self::show(&[on_surface.clone()]);
        assert!(near(bottom(&show, 1.0), [1000.0, 500.0]) && near(bottom(&show, 2.0), [600.0, 250.0]));
        // The box is wider when the words are blurred.
        let around = |show: &Show| of(show, What::Text, 1.0).bounds()[0] - of(show, What::Box, 1.0).bounds()[0];
        assert!((around(&show) - 0.35 * 54.0 - 6.0).abs() < 1e-6);
        on_surface.surface.as_mut().unwrap().blur = false;
        assert!((around(&self::show(&[on_surface])) - 0.35 * 54.0).abs() < 1e-6);
    }

    #[test]
    fn keys_change_the_words_and_the_box() {
        let mut keyed = line(0.0, 10.0, "{size 40}{box}Words {size 20}small");
        let key = |at: f64| Key { at: seconds(at), ..Key::default() };
        keyed.keys = vec![
            Key { pos: Some([100.0, 100.0]), size: Some(40.0), ..key(1.0) },
            Key { pos: Some([300.0, 200.0]), size: Some(80.0), ..key(3.0) },
        ];
        let show = self::show(&[keyed.clone()]);
        assert!(near(bottom(&show, 2.0), [200.0, 150.0]));
        let width = |at: f64| {
            let [left, _, right, _] = of(&show, What::Text, at).bounds();
            right - left
        };
        assert!((width(3.0) / width(1.0) - 2.0).abs() < 1e-6, "all the letters get larger");
        keyed.keys = vec![Key { bounds: Some([10.0, 20.0, 30.0, 40.0]), ..key(1.0) }];
        assert_eq!(of(&self::show(&[keyed]), What::Box, 5.0).bounds(), [10.0, 20.0, 30.0, 40.0]);
    }

    #[test]
    fn the_state_of_a_line_is_what_shows() {
        let mut keyed = line(0.0, 10.0, "{size 40}{rot 0 90}{pos 500 400}{box}Words");
        keyed.fade = [seconds(4.0); 2];
        let square = corners([0.0, 0.0, 100.0, 100.0]);
        let path = vec![Row::of_surface(seconds(0.0), square, [6.0, 0.0])];
        keyed.surface = Some(Surface { path, ..Surface::default() });
        let state = show(&[keyed.clone()]).state(0, seconds(5.0)).unwrap();
        let back = of(&show(&[keyed.clone()]), What::Box, 0.0).bounds();
        assert_eq!((state.opacity, state.pos, state.size), (Some(1.0), Some([500.0, 400.0]), Some(40.0)));
        assert_eq!((state.turn, state.blur), (Some(45.0), Some([6.0, 0.0])));
        assert!(near([state.bounds.unwrap()[0], state.bounds.unwrap()[1]], [back[0], back[1]]));

        // Put in a key, it changes nothing.
        let drawn = |line: &Line| show(std::slice::from_ref(line)).draw(seconds(5.0), (480, 270));
        let before = drawn(&keyed);
        keyed.put_key(state);
        assert!(drawn(&keyed) == before && keyed.keys.len() == 1);
        let without_a_box = show(&[line(0.0, 10.0, "Words")]).state(0, seconds(1.0)).unwrap();
        assert_eq!((without_a_box.bounds, without_a_box.blur), (None, Some([0.0; 2])));
    }

    #[test]
    fn a_line_that_cannot_be_drawn_is_left_out() {
        let mut wrong = line(0.0, 10.0, "a");
        wrong.shapes = vec![rect([f64::NAN, 0.0], [1.0; 2])];
        let unknown = line(0.0, 10.0, "{tag}a");
        let show = show(&[wrong, unknown]);
        assert_eq!(show.spots(seconds(1.0)).iter().map(|spot| spot.line).collect::<Vec<_>>(), [1]);
    }

    /// When a piece starts and ends, then the line, the layer, the change and the number of steps of its parts.
    type Told = (f64, f64, Vec<(usize, Layer, Change, usize)>);

    fn pieces(lines: &[Line]) -> Vec<Told> {
        let pieces = show(lines).pieces(30.0, seconds(20.0)).into_iter().map(|piece| {
            let parts = piece.parts.iter().map(|part| (part.line, part.layer, part.change, part.steps.len()));
            (piece.from.seconds(), piece.to.seconds(), parts.collect())
        });
        pieces.collect()
    }

    #[test]
    fn a_video_is_made_of_pieces() {
        use Change::*;
        use Layer::*;
        assert_eq!(pieces(&[]), []);
        let still = |line: usize| (line, Text, Still, 1);
        let lines = [line(1.0, 3.0, "One"), line(2.0, 4.0, "Two"), line(6.0, 7.0, "Three")];
        assert_eq!(
            pieces(&lines),
            [
                (1.0, 2.0, vec![still(0)]),
                (2.0, 3.0, vec![still(0), still(1)]),
                (3.0, 4.0, vec![still(1)]),
                (6.0, 7.0, vec![still(2)]),
            ]
        );
        assert_eq!(pieces(&[line(19.0, 30.0, "One")]), [(19.0, 20.0, vec![still(0)])], "nothing after the end");
        assert_eq!(pieces(&[line(1.001, 1.002, "One")]), [], "between two images");

        // The box stays while the words come: they are two drawings that do not change.
        let mut fading = line(1.0, 3.0, "{box}One");
        fading.fade = [seconds(0.5), Time::default()];
        assert_eq!(pieces(&[fading.clone()]), [(1.0, 3.0, vec![(0, Under, Still, 1), (0, Text, Glides, 16)])]);
        fading.fade_box = true;
        assert_eq!(pieces(&[fading]), [(1.0, 3.0, vec![(0, Under, Glides, 16), (0, Text, Glides, 16)])]);
    }

    #[test]
    fn a_piece_tells_what_moves_from_what_changes() {
        use Change::*;
        use Layer::*;
        let mut moving = line(0.0, 4.0, "One");
        moving.track = track(&[(1.0, [500.0, 400.0, 0.0]), (2.0, [530.0, 400.0, 0.0])], false);
        let show = show(&[moving.clone()]);
        let [piece] = &show.pieces(30.0, seconds(20.0))[..] else { panic!() };
        let part = &piece.parts[0];
        assert_eq!((part.change, part.steps.len()), (Glides, 31));
        assert!(near(part.steps[0].shift, [0.0; 2]) && near(part.steps[30].shift, [30.0, 0.0]));
        assert_eq!((part.steps[1].at, part.steps[30].at), (Time(1033), seconds(2.0)));

        // It turns for a second, and it is still before and after.
        moving.track = track(&[(1.0, [500.0, 400.0, 0.0]), (2.0, [500.0, 400.0, 45.0])], true);
        let turning = pieces(&[moving.clone()]);
        let changes: Vec<_> = turning.iter().map(|(from, to, parts)| (*from, *to, parts[0].2, parts[0].3)).collect();
        assert_eq!(changes, [(0.0, 1.033, Still, 1), (1.033, 2.0, Redrawn, 29), (2.0, 4.0, Still, 1)]);

        // It turns so slowly that two images in a row look the same, but not the first and the last one.
        moving.track = track(&[(0.0, [500.0, 400.0, 0.0]), (4.0, [500.0, 400.0, 1.0])], true);
        assert_eq!(pieces(&[moving])[0].2[0].2, Redrawn);

        // A shape that is alone can fade without another drawing. Two of them cannot.
        let mut drawn = line(0.0, 1.0, "");
        drawn.shapes = vec![rect([0.0; 2], [100.0; 2])];
        let key = |at: f64, opacity: f64| Key {
            at: seconds(at),
            shapes: vec![ShapeKey { opacity: Some(opacity), ..ShapeKey::default() }],
            ..Key::default()
        };
        drawn.keys = vec![key(0.0, 0.0), key(0.5, 1.0)];
        assert_eq!(pieces(&[drawn.clone()]), [(0.0, 1.0, vec![(0, Under, Glides, 16)])]);
        drawn.shapes.push(rect([200.0, 0.0], [100.0; 2]));
        assert_eq!(pieces(&[drawn]).iter().map(|piece| piece.2[0].2).collect::<Vec<_>>(), [Redrawn, Still]);
    }

    /// The parts of a piece, put together like the game does, give the same image as everything drawn at once.
    #[test]
    fn the_parts_make_the_whole() {
        let mut first = line(0.0, 2.0, "{box #203040}One");
        first.shapes = vec![rect([700.0, 800.0], [400.0, 60.0])];
        first.fade = [seconds(0.5); 2];
        let mut second = line(0.5, 1.5, "{pos 960 300}Two\nrows");
        second.track = track(&[(0.5, [0.0, 0.0, 0.0]), (1.5, [-600.0, 60.0, 0.0])], false);
        let mut third = line(0.0, 2.0, "{pos 1000 560}{color #ff0000}Three");
        third.surface = surface(&[(0.0, [0.0; 2], 1.0), (2.0, [100.0, 100.0], 0.8)], [3.0, 0.0]);
        let show = show(&[first, second, third]);
        let size = (960, 540);
        let mut seen = [false; 3];
        for piece in show.pieces(10.0, seconds(5.0)) {
            for image in piece.from.first_image(10.0)..piece.to.first_image(10.0) {
                let at = Time::of_image(image, 10.0);
                let mut made = Image::filled(size.0, size.1, [0; 4]);
                let mut can_compare = true;
                for part in &piece.parts {
                    seen[part.change as usize] = true;
                    let step = part.steps.iter().rfind(|step| step.at <= at).unwrap();
                    let drawn = if part.change == Change::Redrawn { step.at } else { part.steps[0].at };
                    // What moves can come from out of the screen.
                    let around = Area(-960, -540, 1920, 1080);
                    let part_of = (part.line, part.layer);
                    let Some((mut image, [left, top])) = show.draw_part(part_of, drawn, size, around) else {
                        continue;
                    };
                    for pixel in image.pixels.as_chunks_mut::<4>().0 {
                        pixel[3] = (f64::from(pixel[3]) * step.opacity).round() as u8;
                    }
                    let shift = step.shift.map(|shift| shift / 2.0);
                    can_compare &= shift.iter().all(|shift| (shift - shift.round()).abs() < 1e-6);
                    made.lay(&image, left + shift[0].round() as i32, top + shift[1].round() as i32);
                }
                let whole = show.draw(at, size);
                let far = |(a, b): (&[u8; 4], &[u8; 4])| {
                    let [a, b] =
                        [a, b].map(|pixel| [0, 1, 2, 3].map(|at| i32::from(pixel[at]) * i32::from(pixel[3]) / 255));
                    a.iter().zip(b).map(|(a, b)| (a - b).abs()).max().unwrap()
                };
                let pixels = |image: &Image| image.pixels.as_chunks::<4>().0.to_vec();
                let farthest = pixels(&made).iter().zip(&pixels(&whole)).map(far).max().unwrap();
                assert!(!can_compare || farthest <= 3, "{at:?}: {farthest}");
            }
        }
        assert_eq!(seen, [true; 3]);
    }

    #[test]
    fn a_part_of_the_screen_is_drawn_alone() {
        let mut line = line(0.0, 2.0, "{pos 500 300}Some words");
        line.shapes = vec![rect([400.0, 200.0], [90.0, 60.0])];
        let show = show(&[line]);
        let whole = show.draw(seconds(1.0), (1920, 1080));
        let part = show.draw_in(seconds(1.0), [380.0, 190.0, 620.0, 310.0], (240, 120));
        assert_eq!((part.width, part.height), (240, 120));
        for (y, row) in part.pixels.as_chunks::<{ 4 * 240 }>().0.iter().enumerate() {
            let expected = &whole.pixels[4 * ((y + 190) * 1920 + 380)..][..4 * 240];
            assert!(row.iter().zip(expected).all(|(level, expected)| level.abs_diff(*expected) <= 1), "{y}");
        }
        // Three times larger, not made larger.
        let large = show.draw_in(seconds(1.0), [380.0, 190.0, 620.0, 310.0], (720, 360));
        let opacity = |x: usize| large.pixels[4 * (100 * 720 + x) + 3];
        assert_eq!([opacity(59), opacity(60)], [0, 255]);
    }

    #[test]
    fn tells_what_goes_out_of_the_screen() {
        let told = |line: &Line| {
            let mut found = Vec::new();
            check(line, [960.0, 1000.0], &Fonts::default(), &mut |_, kind| found.push(kind));
            found
        };
        let out = [ProblemKind::Video(Mistake::OffScreen)];
        assert_eq!(told(&line(0.0, 1.0, "One")), []);
        assert_eq!(told(&line(0.0, 1.0, "{pos 20 500}One")), out);
        assert_eq!(told(&line(0.0, 1.0, "{pos 1900 100}{rot 0 -90}Many words")), out);
        let mut keyed = line(0.0, 1.0, "One");
        keyed.keys = vec![Key::default(), Key { at: seconds(0.5), pos: Some([960.0, 2000.0]), ..Key::default() }];
        assert_eq!(told(&keyed), out);
        let mut tracked = line(0.0, 1.0, "{pos 20 500}One");
        tracked.track = track(&[(0.0, [0.0; 3])], false);
        assert_eq!(told(&tracked), []);
        assert_eq!(told(&line(0.0, 1.0, "倫")), [ProblemKind::MissingCharacter('倫')]);
    }
}
