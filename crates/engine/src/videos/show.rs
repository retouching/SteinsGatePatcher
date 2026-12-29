//! What shows at each moment: where everything is, and how it looks.

use std::sync::{Arc, OnceLock};

use super::block::{Block, missing};
use super::draw;
use super::ink::Canvas;
use super::line::{Color, Key, Line, Mix, Row, Shape, share};
use super::plane::{Plane, bounds, corners};
use super::words::{Edge, Words};
use super::{Mistake, Time};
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

    fn pose(&self, at: Time) -> Option<Pose<'_>> {
        let (line, ready) = (&self.line, self.ready()?);
        let (keys, block) = (&line.keys, &ready.block);
        let plane = self.plane(at)?;
        let [x, y] = Key::value(keys, at, |key| key.pos).unwrap_or(ready.place);
        let scale = Key::value(keys, at, |key| key.size).map_or(1.0, |size| size / block.size);
        let angle = Key::value(keys, at, |key| key.turn)
            .unwrap_or_else(|| ready.turn[0].mix(&ready.turn[1], share(line.from, line.to, at)));
        let turn = Plane::turned(angle, [x, y - block.height * scale / 2.0]);
        let blur = Key::value(keys, at, |key| key.blur)
            .or_else(|| line.surface.as_ref().filter(|surface| surface.blur).map(|surface| surface.at(at).1));
        let blur = blur.map(|blur| blur.map(|blur| if blur < LEAST_BLUR { 0.0 } else { blur }));
        let blur = blur.filter(|blur| *blur != [0.0; 2]);

        let [wide, tall] = std::array::from_fn(|axis| {
            AROUND[axis] * block.size * scale + BLUR_AROUND * blur.map_or(0.0, |blur| blur[axis])
        });
        let half = block.width * scale / 2.0 + wide;
        let around = [x - half, y - block.height * scale - tall, x + half, y + tall];
        // A box without words only shows where a key puts it.
        let around = (!block.runs.is_empty()).then_some(around);
        let bounds = Key::value(keys, at, |key| key.bounds).or(around);
        let fade = self.fade(at);
        Some(Pose {
            block,
            edge: ready.edge,
            plane,
            words: Plane::scaled([scale; 2]).then(Plane::shifted([x, y])).then(turn),
            blur,
            opacity: fade * Key::value(keys, at, |key| key.opacity).unwrap_or(1.0),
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
    pub fn draw(&self, at: Time, (width, height): (usize, usize)) -> Image {
        let mut canvas = Canvas::new(Area(0, 0, width as i32, height as i32));
        let view = view((width, height));
        let poses: Vec<_> = self.at(at).filter_map(|shown| shown.pose(at)).collect();
        poses.iter().for_each(|pose| draw::under(&mut canvas, pose, view, pose.under));
        poses.iter().for_each(|pose| draw::words(&mut canvas, pose, view, pose.opacity));
        canvas.finish()
    }

    /// Where everything is at a time, from the lowest to the highest.
    pub fn spots(&self, at: Time) -> Vec<Spot> {
        let spots: Vec<_> = self.at(at).map(|shown| shown.spots(at)).collect();
        let layers = |layer: usize| spots.iter().flat_map(move |spots| spots[layer].iter().cloned());
        layers(0).chain(layers(1)).collect()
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
    use super::super::line::{Form, Surface, Track};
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
    fn a_line_that_cannot_be_drawn_is_left_out() {
        let mut wrong = line(0.0, 10.0, "a");
        wrong.shapes = vec![rect([f64::NAN, 0.0], [1.0; 2])];
        let unknown = line(0.0, 10.0, "{tag}a");
        let show = show(&[wrong, unknown]);
        assert_eq!(show.spots(seconds(1.0)).iter().map(|spot| spot.line).collect::<Vec<_>>(), [1]);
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
