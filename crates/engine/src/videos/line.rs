//! A line of a video: its words, its shapes, when they show and how they change.

use std::fmt;

use super::plane::{bounds, side};
use super::words::Words;
use super::{Mistake, Time};
use crate::edition::Edition;
use crate::image::Pixel;
use crate::report::ProblemKind;

/// How far from the screen something can be.
pub const FAR: f64 = 10_000.0;
/// No shape drawn by hand has as many points.
pub const MOST_POINTS: usize = 1000;
/// Sizes of the letters.
pub const SIZES: std::ops::RangeInclusive<f64> = 4.0..=600.0;
/// Ten turns.
pub const LARGEST_ANGLE: f64 = 3600.0;
pub const LARGEST_BLUR: f64 = 100.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub from: Time,
    /// The line does not show at this time any more.
    pub to: Time,
    pub text: String,
    /// Someone has to read it again: the game does not show it.
    pub review: bool,
    /// The versions of the game that show it. Without any, all of them do.
    pub only: Vec<Edition>,
    /// Under the words. The last ones are above the others.
    pub shapes: Vec<Shape>,
    /// How long the words take to come, then to go.
    pub fade: [Time; 2],
    /// Whether the box and the shapes fade too.
    pub fade_box: bool,
    pub track: Option<Track>,
    pub surface: Option<Surface>,
    /// In the order of their times.
    pub keys: Vec<Key>,
}

/// A point of the video that the line follows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    /// When the point is where it was when the line was written.
    pub start: Time,
    /// Whether the line turns with the point.
    pub turn: bool,
    /// The place of the point, then its angle.
    pub path: Vec<Row<3>>,
}

/// A surface of the video that has the line on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// When the surface is where it was when the line was written.
    pub start: Time,
    /// The place of the corners (top left, top right, bottom right, bottom left), then the blur along x and y.
    pub path: Vec<Row<10>>,
    /// What was added by hand to the place of the corners.
    pub fix: Vec<Row<8>>,
    /// Whether the words are as blurred as the video.
    pub blur: bool,
}

/// Some numbers at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row<const N: usize> {
    pub at: Time,
    pub values: [f64; N],
}

/// What changes at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Key {
    pub at: Time,
    /// Whether everything stays the same until the next key.
    pub hold: bool,
    /// Opacity of the words.
    pub opacity: Option<f64>,
    /// Left, top, right and bottom of the box.
    pub bounds: Option<[f64; 4]>,
    pub pos: Option<[f64; 2]>,
    pub size: Option<f64>,
    pub turn: Option<f64>,
    pub blur: Option<[f64; 2]>,
    pub shapes: Vec<ShapeKey>,
}

/// What changes in a shape.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShapeKey {
    /// The number of the shape in its line, from 0. The file counts from 1.
    pub number: usize,
    pub at: Option<[f64; 2]>,
    pub size: Option<[f64; 2]>,
    pub points: Option<Vec<[f64; 2]>>,
    pub width: Option<f64>,
    pub turn: Option<f64>,
    pub opacity: Option<f64>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub form: Form,
    pub color: Color,
    pub opacity: f64,
    /// Around its middle.
    pub turn: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    Rect { at: [f64; 2], size: [f64; 2] },
    Oval { at: [f64; 2], size: [f64; 2] },
    Pen { points: Vec<[f64; 2]>, width: f64 },
    Polygon { points: Vec<[f64; 2]> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub Pixel);

impl Color {
    pub const BLACK: Self = Self([0, 0, 0, 255]);
    pub const WHITE: Self = Self([255; 4]);

    /// Reads `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn read(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        let digits: Vec<u8> = digits.chars().map(|c| c.to_digit(16).map(|digit| digit as u8)).collect::<Option<_>>()?;
        let pair = |at: usize| digits[at] * 16 + digits[at + 1];
        match digits.len() {
            3 => Some(Self([digits[0] * 17, digits[1] * 17, digits[2] * 17, 255])),
            6 => Some(Self([pair(0), pair(2), pair(4), 255])),
            8 => Some(Self([pair(0), pair(2), pair(4), pair(6)])),
            _ => None,
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self([r, g, b, a]) = self;
        write!(f, "#{r:02x}{g:02x}{b:02x}")?;
        if *a == 255 { Ok(()) } else { write!(f, "{a:02x}") }
    }
}

/// Places, sizes and angles are kept to the hundredth.
pub fn hundredth(value: f64) -> f64 {
    // Without the sign of a zero.
    (value * 100.0).round() / 100.0 + 0.0
}

fn thousandth(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0 + 0.0
}

impl Default for Surface {
    fn default() -> Self {
        Self { start: Time::default(), path: Vec::new(), fix: Vec::new(), blur: true }
    }
}

impl<const N: usize> Row<N> {
    fn tidy(rows: &mut [Self]) {
        rows.iter_mut().flat_map(|row| &mut row.values).for_each(|value| *value = hundredth(*value));
        rows.sort_by_key(|row| row.at);
    }

    /// Whether they come one after the other, with numbers that can be drawn.
    fn check(rows: &[Self], key: &'static str) -> Result<(), Mistake> {
        if rows.iter().flat_map(|row| row.values).any(|value| !is_near(value)) {
            return Err(Mistake::BadValue(key));
        }
        if rows.is_sorted_by(|a, b| a.at < b.at) { Ok(()) } else { Err(Mistake::Disorder(key)) }
    }

    /// What some rows say at a time. There is at least one.
    pub fn between(rows: &[Self], at: Time) -> [f64; N] {
        let after = rows.partition_point(|row| row.at <= at);
        let (Some(before), Some(next)) = (after.checked_sub(1).map(|before| &rows[before]), rows.get(after)) else {
            return rows[after.saturating_sub(1).min(rows.len() - 1)].values;
        };
        before.values.mix(&next.values, share(before.at, next.at, at))
    }
}

/// How far a time is between two others, from 0 to 1.
pub fn share(from: Time, to: Time, at: Time) -> f64 {
    let length = to.seconds() - from.seconds();
    if length > 0.0 { ((at.seconds() - from.seconds()) / length).clamp(0.0, 1.0) } else { 1.0 }
}

impl Row<10> {
    pub fn corners(&self) -> [[f64; 2]; 4] {
        corners(&self.values)
    }

    /// A row of the path of a surface.
    pub fn of_surface(at: Time, corners: [[f64; 2]; 4], blur: [f64; 2]) -> Self {
        let mut values = [0.0; 10];
        values.iter_mut().zip(corners.iter().chain([&blur]).flatten()).for_each(|(value, &known)| *value = known);
        Self { at, values }
    }
}

fn corners(values: &[f64; 10]) -> [[f64; 2]; 4] {
    std::array::from_fn(|corner| [values[corner * 2], values[corner * 2 + 1]])
}

impl Surface {
    /// The place of the corners and the blur, at a time.
    pub fn at(&self, at: Time) -> ([[f64; 2]; 4], [f64; 2]) {
        let mut values = Row::between(&self.path, at);
        // Nothing is added where the line was written.
        let start = Row { at: self.start, values: [0.0; 8] };
        let after = self.fix.partition_point(|row| row.at <= at);
        let (mut before, mut next) = (self.fix[..after].last().copied(), self.fix.get(after).copied());
        if start.at <= at && before.is_none_or(|row| row.at < start.at) {
            before = Some(start);
        } else if start.at > at && next.is_none_or(|row| row.at > start.at) {
            next = Some(start);
        }
        let added = match (before, next) {
            (Some(before), Some(next)) => before.values.mix(&next.values, share(before.at, next.at, at)),
            (Some(row), None) | (None, Some(row)) => row.values,
            (None, None) => [0.0; 8],
        };
        values.iter_mut().zip(added).for_each(|(value, added)| *value += added);
        (corners(&values), [values[8], values[9]])
    }

    /// Whether someone can put its corners there: they are around something, and show the same side as the others.
    pub fn accepts(&self, corners: &[[f64; 2]; 4]) -> bool {
        side(corners).is_some_and(|shown| side(&self.at(self.start).0) == Some(shown))
    }

    /// Whether it always has four corners around something, and shows the same side.
    fn is_right(&self) -> bool {
        let shown = side(&self.at(self.start).0);
        let mut times = self.path.iter().map(|row| row.at).chain(self.fix.iter().map(|row| row.at));
        shown.is_some() && times.all(|at| side(&self.at(at).0) == shown)
    }
}

/// What can be completed between two keys.
pub trait Mix {
    fn mix(&self, next: &Self, share: f64) -> Self;
}

impl Mix for f64 {
    fn mix(&self, next: &Self, share: f64) -> Self {
        self + (next - self) * share
    }
}

impl<const N: usize> Mix for [f64; N] {
    fn mix(&self, next: &Self, share: f64) -> Self {
        std::array::from_fn(|at| self[at].mix(&next[at], share))
    }
}

impl Mix for Vec<[f64; 2]> {
    fn mix(&self, next: &Self, share: f64) -> Self {
        self.iter().zip(next).map(|(point, next)| point.mix(next, share)).collect()
    }
}

impl Mix for Color {
    fn mix(&self, next: &Self, share: f64) -> Self {
        Self(std::array::from_fn(|at| f64::from(self.0[at]).mix(&f64::from(next.0[at]), share).round() as u8))
    }
}

impl Key {
    /// The keys before and after a time that give a value to something, with this value.
    fn find<T>(keys: &[Self], at: Time, get: impl Fn(&Self) -> Option<T>) -> [Option<(&Self, T)>; 2] {
        let after = keys.partition_point(|key| key.at <= at);
        let value = |key| Some((key, get(key)?));
        [keys[..after].iter().rev().find_map(value), keys[after..].iter().find_map(value)]
    }

    /// The value of something at a time. Nothing if no key has it.
    pub fn value<T: Mix>(keys: &[Self], at: Time, get: impl Fn(&Self) -> Option<T>) -> Option<T> {
        match Self::find(keys, at, get) {
            [Some((before, value)), Some((after, next))] if !before.hold => {
                Some(value.mix(&next, share(before.at, after.at, at)))
            }
            [Some((_, value)), _] | [None, Some((_, value))] => Some(value),
            [None, None] => None,
        }
    }

    /// What the keys have at a time, among what is wanted. `is_wanted` gets the keys before and after it.
    fn all_at(keys: &[Self], at: Time, is_wanted: impl Fn(Option<&Self>, Option<&Self>) -> bool) -> Self {
        /// One of the values, if it is wanted.
        fn one<T: Mix>(
            (keys, at): (&[Key], Time),
            is_wanted: &impl Fn(Option<&Key>, Option<&Key>) -> bool,
            get: impl Fn(&Key) -> Option<T>,
        ) -> Option<T> {
            let [before, after] = Key::find(keys, at, &get).map(|found| found.map(|(key, _)| key));
            is_wanted(before, after).then(|| Key::value(keys, at, get)).flatten()
        }
        let (keys_at, wanted) = ((keys, at), &is_wanted);
        let mut numbers: Vec<_> = keys.iter().flat_map(|key| &key.shapes).map(|shape| shape.number).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let shape = |number: usize| ShapeKey {
            number,
            at: one(keys_at, wanted, |key| key.shape(number)?.at),
            size: one(keys_at, wanted, |key| key.shape(number)?.size),
            points: one(keys_at, wanted, |key| key.shape(number)?.points.clone()),
            width: one(keys_at, wanted, |key| key.shape(number)?.width),
            turn: one(keys_at, wanted, |key| key.shape(number)?.turn),
            opacity: one(keys_at, wanted, |key| key.shape(number)?.opacity),
            color: one(keys_at, wanted, |key| key.shape(number)?.color),
        };
        Self {
            at,
            hold: false,
            opacity: one(keys_at, wanted, |key| key.opacity),
            bounds: one(keys_at, wanted, |key| key.bounds),
            pos: one(keys_at, wanted, |key| key.pos),
            size: one(keys_at, wanted, |key| key.size),
            turn: one(keys_at, wanted, |key| key.turn),
            blur: one(keys_at, wanted, |key| key.blur),
            shapes: numbers.into_iter().map(shape).filter(|shape| !shape.is_empty()).collect(),
        }
    }

    pub(super) fn shape(&self, number: usize) -> Option<&ShapeKey> {
        self.shapes.iter().find(|shape| shape.number == number)
    }

    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self { at: self.at, hold: self.hold, ..Self::default() }
    }

    /// Whether another key gives a value to the same thing.
    fn meets(&self, other: &Self) -> bool {
        let both = |key: &Self| {
            let own = [
                key.opacity.is_some(),
                key.bounds.is_some(),
                key.pos.is_some(),
                key.size.is_some(),
                key.turn.is_some(),
                key.blur.is_some(),
            ];
            let shapes = key.shapes.iter().flat_map(|shape| {
                shape.has().into_iter().enumerate().filter(|(_, has)| *has).map(|(value, _)| (shape.number, value))
            });
            (own, shapes.collect::<Vec<_>>())
        };
        let ((own, shapes), (others, other_shapes)) = (both(self), both(other));
        own.iter().zip(others).any(|(own, other)| *own && other)
            || shapes.iter().any(|value| other_shapes.contains(value))
    }

    fn tidy(&mut self) {
        let numbers = self.bounds.iter_mut().flatten().chain(self.pos.iter_mut().flatten()).chain(&mut self.size);
        let numbers = numbers.chain(&mut self.turn).chain(self.blur.iter_mut().flatten());
        numbers.for_each(|value| *value = hundredth(*value));
        self.opacity = self.opacity.map(thousandth);
        for shape in &mut self.shapes {
            let numbers = shape.at.iter_mut().flatten().chain(shape.size.iter_mut().flatten());
            let numbers = numbers.chain(shape.points.iter_mut().flatten().flatten());
            let numbers = numbers.chain(&mut shape.width).chain(&mut shape.turn);
            numbers.for_each(|value| *value = hundredth(*value));
            shape.opacity = shape.opacity.map(thousandth);
        }
    }

    fn check(&self, shapes: &[Shape]) -> Result<(), Mistake> {
        let right = |is_right: bool, key: &'static str| if is_right { Ok(()) } else { Err(Mistake::BadValue(key)) };
        right(self.opacity.is_none_or(is_opacity), "opacity")?;
        let is_a_box = |[left, top, right, bottom]: [f64; 4]| {
            [left, top, right, bottom].into_iter().all(is_near) && left < right && top < bottom
        };
        right(self.bounds.is_none_or(is_a_box), "box")?;
        right(self.pos.into_iter().flatten().all(is_near), "pos")?;
        right(self.size.is_none_or(|size| SIZES.contains(&size)), "size")?;
        right(self.turn.is_none_or(is_angle), "rot")?;
        right(self.blur.into_iter().flatten().all(is_blur), "blur")?;
        for (at, key) in self.shapes.iter().enumerate() {
            let is_new = self.shapes[..at].iter().all(|other| other.number != key.number);
            let shape = shapes.get(key.number).filter(|_| is_new).ok_or(Mistake::BadValue("number"))?;
            let mut changed = shape.clone();
            key.change(&mut changed)?;
            changed.check()?;
        }
        Ok(())
    }
}

impl ShapeKey {
    fn has(&self) -> [bool; 7] {
        let Self { number: _, at, size, points, width, turn, opacity, color } = self;
        [
            at.is_some(),
            size.is_some(),
            points.is_some(),
            width.is_some(),
            turn.is_some(),
            opacity.is_some(),
            color.is_some(),
        ]
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.has().contains(&true)
    }

    /// Puts what changes in a shape. A form does not have everything.
    fn change(&self, shape: &mut Shape) -> Result<(), Mistake> {
        let wrong = match &mut shape.form {
            Form::Rect { at, size } | Form::Oval { at, size } => {
                (*at, *size) = (self.at.unwrap_or(*at), self.size.unwrap_or(*size));
                [(self.points.is_some(), "points"), (self.width.is_some(), "width")]
            }
            Form::Pen { points, width } => {
                *width = self.width.unwrap_or(*width);
                let is_other = self.points.as_ref().is_some_and(|changed| changed.len() != points.len());
                *points = self.points.clone().unwrap_or_else(|| std::mem::take(points));
                [(is_other, "points"), (self.at.is_some() || self.size.is_some(), "at")]
            }
            Form::Polygon { points } => {
                let is_other = self.points.as_ref().is_some_and(|changed| changed.len() != points.len());
                *points = self.points.clone().unwrap_or_else(|| std::mem::take(points));
                [(is_other, "points"), (self.at.is_some() || self.size.is_some() || self.width.is_some(), "at")]
            }
        };
        shape.turn = self.turn.unwrap_or(shape.turn);
        shape.opacity = self.opacity.unwrap_or(shape.opacity);
        shape.color = self.color.unwrap_or(shape.color);
        wrong.into_iter().find(|(is_wrong, _)| *is_wrong).map_or(Ok(()), |(_, key)| Err(Mistake::BadValue(key)))
    }
}

impl Shape {
    pub fn new(form: Form, color: Color) -> Self {
        Self { form, color, opacity: 1.0, turn: 0.0 }
    }

    /// Left, top, right and bottom, before it turns.
    pub fn bounds(&self) -> [f64; 4] {
        let around = |points: &[[f64; 2]], by: f64| {
            let [left, top, right, bottom] = bounds(points);
            [left - by, top - by, right + by, bottom + by]
        };
        match &self.form {
            Form::Rect { at: [x, y], size: [width, height] } | Form::Oval { at: [x, y], size: [width, height] } => {
                [*x, *y, x + width, y + height]
            }
            Form::Pen { points, width } => around(points, width / 2.0),
            Form::Polygon { points } => around(points, 0.0),
        }
    }

    fn tidy(&mut self) {
        let round = |values: &mut [f64]| values.iter_mut().for_each(|value| *value = hundredth(*value));
        match &mut self.form {
            Form::Rect { at, size } | Form::Oval { at, size } => [at, size].into_iter().for_each(|pair| round(pair)),
            Form::Pen { points, width } => {
                round(points.as_flattened_mut());
                *width = hundredth(*width);
            }
            Form::Polygon { points } => round(points.as_flattened_mut()),
        }
        (self.opacity, self.turn) = (thousandth(self.opacity), hundredth(self.turn));
    }

    fn check(&self) -> Result<(), Mistake> {
        let is_a_size = |value: f64| value > 0.0 && is_near(value);
        let wrong = match &self.form {
            Form::Rect { at, size } | Form::Oval { at, size } => {
                [(!at.iter().copied().all(is_near), "at"), (!size.iter().copied().all(is_a_size), "size")]
            }
            Form::Pen { points, width } => [(!are_points(points, 1), "points"), (!is_a_size(*width), "width")],
            Form::Polygon { points } => [(!are_points(points, 3), "points"), (false, "")],
        };
        let others = [(!is_opacity(self.opacity), "opacity"), (!is_angle(self.turn), "turn")];
        let wrong = wrong.into_iter().chain(others).find(|(is_wrong, _)| *is_wrong);
        wrong.map_or(Ok(()), |(_, key)| Err(Mistake::BadValue(key)))
    }
}

// Something that is not a number is never right.

fn is_near(value: f64) -> bool {
    value.abs() <= FAR
}

fn is_opacity(value: f64) -> bool {
    (0.0..=1.0).contains(&value)
}

pub fn is_angle(value: f64) -> bool {
    value.abs() <= LARGEST_ANGLE
}

fn is_blur(value: f64) -> bool {
    (0.0..=LARGEST_BLUR).contains(&value)
}

pub fn is_a_place(place: [f64; 2]) -> bool {
    place.into_iter().all(is_near)
}

fn are_points(points: &[[f64; 2]], least: usize) -> bool {
    (least..=MOST_POINTS).contains(&points.len()) && points.iter().copied().all(is_a_place)
}

impl Line {
    /// Whether a version of the game shows it.
    pub fn is_for(&self, edition: Edition) -> bool {
        self.only.is_empty() || self.only.contains(&edition)
    }

    pub fn shows_at(&self, at: Time) -> bool {
        (self.from..self.to).contains(&at)
    }

    /// The place that its `{pos}` gives to the words.
    pub fn pos(&self) -> Option<[f64; 2]> {
        Words::read(&self.text).0.pos
    }

    /// Changes `{pos}`, or takes it away.
    pub fn set_pos(&mut self, pos: Option<[f64; 2]>) {
        let tag = pos.map(|place| {
            let [x, y] = place.map(hundredth);
            format!("{{pos {x} {y}}}")
        });
        self.text = Words::with_tag(&self.text, "pos", tag);
    }

    /// The angle of the words when the line starts, and when it ends.
    pub fn turn(&self) -> [f64; 2] {
        Words::read(&self.text).0.turn.unwrap_or_default()
    }

    /// Changes `{rot}`, or takes it away when the words are straight.
    pub fn set_turn(&mut self, turn: [f64; 2]) {
        let tag = match turn.map(hundredth) {
            [0.0, 0.0] => None,
            [first, last] if first == last => Some(format!("{{rot {first}}}")),
            [first, last] => Some(format!("{{rot {first} {last}}}")),
        };
        self.text = Words::with_tag(&self.text, "rot", tag);
    }

    /// Takes a shape away, with what the keys say of it.
    pub fn remove_shape(&mut self, number: usize) -> Shape {
        for key in &mut self.keys {
            key.shapes.retain(|shape| shape.number != number);
            key.shapes.iter_mut().filter(|shape| shape.number > number).for_each(|shape| shape.number -= 1);
        }
        self.keys.retain(|key| !key.is_empty());
        self.shapes.remove(number)
    }

    /// A shape as it is at a time.
    pub fn shape_at(&self, number: usize, at: Time) -> Shape {
        let of = |key: &Key| key.shape(number).cloned();
        let keys = &self.keys;
        let change = ShapeKey {
            number,
            at: Key::value(keys, at, |key| of(key)?.at),
            size: Key::value(keys, at, |key| of(key)?.size),
            points: Key::value(keys, at, |key| of(key)?.points),
            width: Key::value(keys, at, |key| of(key)?.width),
            turn: Key::value(keys, at, |key| of(key)?.turn),
            opacity: Key::value(keys, at, |key| of(key)?.opacity),
            color: Key::value(keys, at, |key| of(key)?.color),
        };
        let mut shape = self.shapes[number].clone();
        // What the form does not have is a problem of the key, and is left out.
        let _ = change.change(&mut shape);
        shape
    }

    /// Rounds everything as the file does, and puts the rows and the keys in order.
    pub(super) fn tidy(mut self) -> Self {
        self.shapes.iter_mut().for_each(Shape::tidy);
        self.keys.iter_mut().for_each(Key::tidy);
        self.keys.sort_by_key(|key| key.at);
        if let Some(track) = &mut self.track {
            Row::tidy(&mut track.path);
        }
        if let Some(surface) = &mut self.surface {
            Row::tidy(&mut surface.path);
            Row::tidy(&mut surface.fix);
        }
        self
    }

    /// Whether the game can show it.
    pub(super) fn is_right(&self) -> bool {
        let mut is_right = true;
        self.check(&mut |_, kind| is_right &= !kind.is_ignored());
        is_right
    }

    /// Whether all its numbers have a meaning, even if something else is wrong: someone may be writing it.
    pub(super) fn can_be_drawn(&self) -> bool {
        let mut is_right = true;
        self.check(&mut |(key, _), kind| {
            let is_drawn = matches!(
                kind,
                ProblemKind::Video(
                    Mistake::Backwards
                        | Mistake::KeyOutside
                        | Mistake::TwoPaths
                        | Mistake::Empty
                        | Mistake::Missing("{box}")
                )
            );
            is_right &= key == "text" || is_drawn;
        });
        is_right
    }

    /// Tells what is wrong, and where: a key of the file, and its number when there are several.
    pub(super) fn check(&self, tell: &mut impl FnMut((&'static str, usize), ProblemKind)) {
        let (words, wrong_tags) = Words::read(&self.text);
        wrong_tags.into_iter().for_each(|kind| tell(("text", 0), kind));
        let mut wrong = |key: &'static str, number: usize, mistake: Mistake| {
            tell((key, number), ProblemKind::Video(mistake));
        };
        if self.from >= self.to {
            wrong("to", 0, Mistake::Backwards);
        }
        if words.is_blank() && words.back.is_none() && self.shapes.is_empty() {
            wrong("text", 0, Mistake::Empty);
        }
        for (number, shape) in self.shapes.iter().enumerate() {
            shape.check().unwrap_or_else(|mistake| wrong("draw", number, mistake));
        }
        if self.track.is_some() && self.surface.is_some() {
            wrong("surface", 0, Mistake::TwoPaths);
        }
        if let Some(track) = &self.track {
            let checked = if track.path.is_empty() { Err(Mistake::Missing("path")) } else { Ok(()) };
            checked.and_then(|()| Row::check(&track.path, "path")).unwrap_or_else(|mistake| wrong("track", 0, mistake));
        }
        if let Some(surface) = &self.surface {
            surface.check().unwrap_or_else(|mistake| wrong("surface", 0, mistake));
        }
        for (number, key) in self.keys.iter().enumerate() {
            let mut checked = key.check(&self.shapes);
            if key.bounds.is_some() && words.back.is_none() {
                checked = checked.and(Err(Mistake::Missing("{box}")));
            }
            if self.from < self.to && !self.shows_at(key.at) {
                checked = checked.and(Err(Mistake::KeyOutside));
            }
            let mut before = self.keys[..number].iter().rev().take_while(|other| other.at >= key.at);
            if before.any(|other| other.at > key.at || other.meets(key)) {
                checked = checked.and(Err(Mistake::Disorder("key")));
            }
            checked.unwrap_or_else(|mistake| wrong("key", number, mistake));
        }
    }

    /// Keys that do the same until a time, which is out of them.
    pub(super) fn keys_before(&self, end: Time) -> Vec<Key> {
        let last = Time(end.0.saturating_sub(1));
        let mut keys: Vec<_> = self.keys.iter().filter(|key| key.at < last).cloned().collect();
        keys.push(Key::all_at(&self.keys, last, |before, after| {
            after.is_some() || before.is_some_and(|before| before.at == last)
        }));
        keys.retain(|key| !key.is_empty());
        keys
    }

    /// Keys that do the same from a time.
    pub(super) fn keys_from(&self, start: Time) -> Vec<Key> {
        // What is held stays so, and the rest goes on to the next keys.
        let there = [false, true].map(|hold| Key {
            hold,
            ..Key::all_at(&self.keys, start, |before, _| before.is_some_and(|before| before.hold == hold))
        });
        let mut keys: Vec<_> =
            there.into_iter().chain(self.keys.iter().filter(|key| key.at > start).cloned()).collect();
        keys.retain(|key| !key.is_empty());
        keys
    }

    /// Two lines that show the same thing as this one, each on its side of a moment. The words are shared between them.
    /// A fade has no other place than an end of a line: cut in the middle of one, it loses what was left of it.
    pub fn cut(&self, at: Time) -> Option<[Self; 2]> {
        if at <= self.from || !self.shows_at(at) {
            return None;
        }
        let share = share(self.from, self.to, at);
        let [mut first, mut second] = Words::cut(&self.text, share).map(|text| Self { text, ..self.clone() });
        (first.to, second.from) = (at, at);
        let [start, end] = self.turn();
        if start != end {
            let middle = start.mix(&end, share);
            first.set_turn([start, middle]);
            second.set_turn([middle, end]);
        }
        (first.fade[1], second.fade[0]) = (Time::default(), Time::default());

        (first.keys, second.keys) = (self.keys_before(at), self.keys_from(at));
        Some([first.tidy(), second.tidy()])
    }
}

impl Surface {
    fn check(&self) -> Result<(), Mistake> {
        if self.path.is_empty() {
            return Err(Mistake::Missing("path"));
        }
        Row::check(&self.path, "path")?;
        Row::check(&self.fix, "fix")?;
        if self.path.iter().any(|row| !row.values[8..].iter().copied().all(is_blur)) {
            return Err(Mistake::BadValue("path"));
        }
        if self.is_right() { Ok(()) } else { Err(Mistake::BadSurface) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    fn line(text: &str) -> Line {
        Line { from: seconds(1.0), to: seconds(5.0), text: text.into(), ..Line::default() }
    }

    fn mistakes(line: &Line) -> Vec<(&'static str, usize, Mistake)> {
        let mut found = Vec::new();
        line.check(&mut |(key, number), kind| match kind {
            ProblemKind::Video(mistake) => found.push((key, number, mistake)),
            other => panic!("{other:?}"),
        });
        found
    }

    fn rect() -> Shape {
        Shape::new(Form::Rect { at: [100.0, 100.0], size: [200.0, 50.0] }, Color::BLACK)
    }

    fn surface(corners: [[f64; 2]; 4]) -> Surface {
        let square = super::super::plane::corners([0.0, 0.0, 100.0, 100.0]);
        let path =
            vec![Row::of_surface(seconds(1.0), square, [0.0; 2]), Row::of_surface(seconds(3.0), corners, [2.0, 0.0])];
        Surface { start: seconds(1.0), path, ..Surface::default() }
    }

    #[test]
    fn colors_are_written_as_they_are_read() {
        for text in ["#d01010", "#ffffff80", "#000000"] {
            assert_eq!(Color::read(text).unwrap().to_string(), text);
        }
        assert_eq!(Color::read("#Fa3"), Color::read("#ffaa33"));
        for text in ["", "#", "fff", "#ffff", "#ggg", "#1234567", "#+12345", "red", "#ééé"] {
            assert_eq!(Color::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_right_line_has_no_mistake() {
        let line = Line {
            shapes: vec![rect()],
            fade: [seconds(1.0); 2],
            surface: Some(surface([[10.0, 0.0], [120.0, 5.0], [110.0, 120.0], [0.0, 90.0]])),
            keys: vec![
                Key { at: seconds(1.0), opacity: Some(0.0), ..Key::default() },
                Key { at: seconds(1.0), size: Some(60.0), ..Key::default() },
                Key { at: seconds(4.999), bounds: Some([1.0, 2.0, 3.0, 4.0]), ..Key::default() },
            ],
            ..line("{box}a")
        };
        assert_eq!(mistakes(&line), []);
        assert!(line.is_right() && line.can_be_drawn());
        assert_eq!(mistakes(&Line { shapes: vec![rect()], ..self::line("") }), [], "a drawing without words");
        assert_eq!(mistakes(&self::line("{box #fff}")), []);
    }

    #[test]
    fn each_mistake_is_told() {
        let check = |change: &dyn Fn(&mut Line)| {
            let mut line = Line { shapes: vec![rect(), rect()], ..line("{box}a") };
            change(&mut line);
            assert!(!line.is_right());
            let [mistake] = &mistakes(&line)[..] else { panic!("{:?}", mistakes(&line)) };
            mistake.clone()
        };
        assert_eq!(check(&|line| line.to = line.from), ("to", 0, Mistake::Backwards));
        assert_eq!(check(&|line| line.to = seconds(0.5)), ("to", 0, Mistake::Backwards));
        assert_eq!(check(&|line| (line.text, line.shapes) = (" {b}".into(), Vec::new())), ("text", 0, Mistake::Empty));

        for wrong in [f64::NAN, f64::INFINITY, 1e300, -1e5] {
            let at = check(&|line| line.shapes[1].form = Form::Oval { at: [wrong, 0.0], size: [1.0; 2] });
            assert_eq!(at, ("draw", 1, Mistake::BadValue("at")));
            let size = check(&|line| line.shapes[0].form = Form::Oval { at: [0.0; 2], size: [1.0, wrong] });
            assert_eq!(size, ("draw", 0, Mistake::BadValue("size")));
            assert_eq!(check(&|line| line.shapes[0].opacity = wrong), ("draw", 0, Mistake::BadValue("opacity")));
            assert_eq!(check(&|line| line.shapes[0].turn = wrong), ("draw", 0, Mistake::BadValue("turn")));
            let pos =
                check(&|line| line.keys = vec![Key { at: seconds(2.0), pos: Some([wrong; 2]), ..Key::default() }]);
            assert_eq!(pos, ("key", 0, Mistake::BadValue("pos")));
            let path = vec![Row { at: seconds(1.0), values: [wrong, 0.0, 0.0] }];
            let track = check(&|line| line.track = Some(Track { path: path.clone(), ..Track::default() }));
            assert_eq!(track, ("track", 0, Mistake::BadValue("path")));
        }
        for form in [
            Form::Pen { points: vec![], width: 3.0 },
            Form::Polygon { points: vec![[0.0; 2]; 2] },
            Form::Polygon { points: vec![[0.0; 2]; MOST_POINTS + 1] },
        ] {
            let form = check(&|line| line.shapes[0].form = form.clone());
            assert_eq!(form, ("draw", 0, Mistake::BadValue("points")));
        }

        let track = || Some(Track { path: vec![Row { at: seconds(1.0), values: [0.0; 3] }], ..Track::default() });
        let still = || Some(surface([[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]));
        assert_eq!(check(&|line| (line.track, line.surface) = (track(), still())), ("surface", 0, Mistake::TwoPaths));
        assert_eq!(check(&|line| line.track = Some(Track::default())), ("track", 0, Mistake::Missing("path")));
        let crossed = surface([[0.0, 0.0], [100.0, 100.0], [100.0, 0.0], [0.0, 100.0]]);
        assert_eq!(check(&|line| line.surface = Some(crossed.clone())), ("surface", 0, Mistake::BadSurface));
        let turned_over = surface([[100.0, 0.0], [0.0, 0.0], [0.0, 100.0], [100.0, 100.0]]);
        assert_eq!(check(&|line| line.surface = Some(turned_over.clone())), ("surface", 0, Mistake::BadSurface));
        let twice = check(&|line| {
            line.track = track();
            line.track.as_mut().unwrap().path.push(Row { at: seconds(1.0), values: [1.0; 3] });
        });
        assert_eq!(twice, ("track", 0, Mistake::Disorder("path")));

        let key = |key: Key| check(&|line| line.keys = vec![Key::default(), key.clone()].split_off(1)).2;
        for at in [0.5, 5.0, 9.0] {
            assert_eq!(key(Key { at: seconds(at), opacity: Some(1.0), ..Key::default() }), Mistake::KeyOutside);
        }
        let at = Key { at: seconds(2.0), ..Key::default() };
        assert_eq!(key(Key { bounds: Some([5.0, 0.0, 1.0, 9.0]), ..at.clone() }), Mistake::BadValue("box"));
        assert_eq!(key(Key { size: Some(0.0), ..at.clone() }), Mistake::BadValue("size"));
        assert_eq!(key(Key { blur: Some([-1.0, 0.0]), ..at.clone() }), Mistake::BadValue("blur"));
        let shape = |shape: ShapeKey| key(Key { shapes: vec![shape], ..at.clone() });
        assert_eq!(shape(ShapeKey { number: 2, ..ShapeKey::default() }), Mistake::BadValue("number"));
        assert_eq!(shape(ShapeKey { width: Some(2.0), ..ShapeKey::default() }), Mistake::BadValue("width"));
        assert_eq!(shape(ShapeKey { size: Some([0.0, 5.0]), ..ShapeKey::default() }), Mistake::BadValue("size"));
        let no_box = Line { keys: vec![Key { bounds: Some([0.0, 0.0, 1.0, 1.0]), ..at.clone() }], ..line("a") };
        assert_eq!(mistakes(&no_box), [("key", 0, Mistake::Missing("{box}"))]);
        let same = Key { opacity: Some(0.5), ..at };
        assert_eq!(check(&|line| line.keys = vec![same.clone(), same.clone()]), ("key", 1, Mistake::Disorder("key")));
    }

    #[test]
    fn keys_are_completed() {
        let key =
            |at: f64, opacity: f64, hold: bool| Key { at: seconds(at), opacity: Some(opacity), hold, ..Key::default() };
        let other = Key { at: seconds(2.5), size: Some(60.0), ..Key::default() };
        let keys = [key(2.0, 0.0, false), other, key(3.0, 1.0, true), key(4.0, 0.5, false)];
        let at = |at: f64| Key::value(&keys, seconds(at), |key| key.opacity).unwrap();
        assert_eq!(
            [at(1.0), at(2.0), at(2.25), at(3.0), at(3.999), at(4.0), at(9.0)],
            [0.0, 0.0, 0.25, 1.0, 1.0, 0.5, 0.5]
        );
        assert_eq!(
            Key::value(&keys, seconds(1.0), |key| key.size),
            Some(60.0),
            "a value that is alone is always there"
        );
        assert_eq!(Key::value(&keys, seconds(1.0), |key| key.turn), None);

        let mut line = Line { shapes: vec![rect()], ..line("") };
        let shape = |at: f64, x: f64, color: Color| Key {
            at: seconds(at),
            shapes: vec![ShapeKey { at: Some([x, 0.0]), color: Some(color), ..ShapeKey::default() }],
            ..Key::default()
        };
        line.keys = vec![shape(2.0, 0.0, Color::BLACK), shape(3.0, 10.0, Color::WHITE)];
        let half = line.shape_at(0, seconds(2.5));
        assert_eq!(half.form, Form::Rect { at: [5.0, 0.0], size: [200.0, 50.0] });
        assert_eq!(half.color, Color([128, 128, 128, 255]));
        assert_eq!(line.remove_shape(0), rect());
        assert_eq!(line.keys, []);
    }

    #[test]
    fn fixes_are_added_to_a_surface() {
        let square = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        let mut surface = surface(square);
        let x = |surface: &Surface, at: f64| surface.at(seconds(at)).0[0][0];
        let fix = |at: f64, x: f64| Row { at: seconds(at), values: [x, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] };
        surface.fix = vec![fix(3.0, 8.0)];
        // Nothing where the line was written, then more and more.
        assert_eq!([x(&surface, 1.0), x(&surface, 2.0), x(&surface, 3.0), x(&surface, 4.0)], [0.0, 4.0, 8.0, 8.0]);
        surface.start = seconds(3.0);
        surface.fix = vec![fix(2.0, 8.0)];
        assert_eq!([x(&surface, 1.0), x(&surface, 2.0), x(&surface, 2.5), x(&surface, 4.0)], [8.0, 8.0, 4.0, 0.0]);
        surface.fix.push(fix(3.0, 2.0));
        assert_eq!([x(&surface, 2.5), x(&surface, 3.0)], [5.0, 2.0], "unless a row says so");
        assert_eq!(surface.at(seconds(2.0)).1, [1.0, 0.0]);
    }

    #[test]
    fn places_and_angles_are_tags() {
        let mut line = line("{b}a");
        assert_eq!((line.pos(), line.turn()), (None, [0.0; 2]));
        line.set_pos(Some([960.0, 200.456]));
        line.set_turn([-20.0, 40.5]);
        assert_eq!((line.pos(), line.turn()), (Some([960.0, 200.46]), [-20.0, 40.5]));
        line.set_turn([12.0; 2]);
        assert_eq!(line.text, "{rot 12}{pos 960 200.46}{b}a");
        line.set_pos(None);
        line.set_turn([0.0; 2]);
        assert_eq!(line.text, "{b}a");
    }

    #[test]
    fn cuts_a_line_in_two() {
        let whole = Line {
            fade: [seconds(0.5), seconds(0.25)],
            shapes: vec![rect()],
            only: vec![Edition::Japanese],
            ..line("{rot 0 40}{b}un deux trois quatre")
        };
        let [first, second] = whole.cut(seconds(2.0)).unwrap();
        assert_eq!([(first.from, first.to), (second.from, second.to)], {
            [(seconds(1.0), seconds(2.0)), (seconds(2.0), seconds(5.0))]
        });
        assert_eq!((first.text.as_str(), second.text.as_str()), {
            ("{rot 0 10}{b}un deux{/b}", "{rot 10 40}{b}trois quatre")
        });
        assert_eq!([first.fade, second.fade], [[seconds(0.5), Time::default()], [Time::default(), seconds(0.25)]]);
        assert!([&first, &second].iter().all(|line| line.shapes == whole.shapes && line.only == whole.only));
        for at in [0.5, 1.0, 5.0, 6.0] {
            assert_eq!(whole.cut(seconds(at)), None);
        }
    }

    #[test]
    fn a_cut_changes_nothing_in_the_keys() {
        let key = |at: f64, opacity: Option<f64>, size: Option<f64>, hold: bool| Key {
            at: seconds(at),
            opacity,
            size,
            hold,
            ..Key::default()
        };
        let whole = Line {
            shapes: vec![rect()],
            keys: vec![
                key(1.5, Some(0.0), None, false),
                key(2.0, None, Some(40.0), true),
                Key {
                    shapes: vec![ShapeKey { opacity: Some(0.5), ..ShapeKey::default() }],
                    ..key(2.5, None, None, false)
                },
                key(3.5, Some(1.0), Some(80.0), false),
                key(4.5, Some(0.5), None, false),
            ],
            ..line("a b")
        };
        for cut in [1.2, 1.5, 2.0, 2.001, 3.0, 3.5, 4.0, 4.999] {
            let halves = whole.cut(seconds(cut)).unwrap();
            assert!(halves.iter().all(Line::is_right), "{cut} {:?}", halves.each_ref().map(mistakes));
            for at in (1000..5000).step_by(7).map(Time) {
                let half = &halves[usize::from(at >= seconds(cut))];
                let see = |line: &Line| {
                    let keys = &line.keys;
                    let values = [Key::value(keys, at, |key| key.opacity), Key::value(keys, at, |key| key.size)];
                    [values[0].unwrap(), values[1].unwrap() / 100.0, line.shape_at(0, at).opacity]
                };
                let (before, after) = (see(&whole), see(half));
                // Values are rounded in a file.
                assert!(
                    before.iter().zip(after).all(|(a, b)| (a - b).abs() < 2e-3),
                    "{cut} {at:?} {before:?} {after:?}"
                );
            }
        }
    }
}
