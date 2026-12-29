//! What the keys of a line change, one thing at a time.

use std::ops::Range;

use super::Time;
use super::line::{Key, Line, Shape, ShapeKey};

/// Something that keys can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    /// Of the words.
    Opacity,
    Box,
    Place,
    Size,
    Angle,
    Blur,
    /// Something of a shape, by its number in the line.
    Shape(usize, Aspect),
}

/// Something of a shape that keys can change. A form does not have all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Aspect {
    Place,
    Size,
    Points,
    Width,
    Angle,
    Opacity,
    Color,
}

impl Setting {
    /// Those of the words and of their box.
    pub const WORDS: [Self; 6] = [Self::Opacity, Self::Box, Self::Place, Self::Size, Self::Angle, Self::Blur];
}

impl Aspect {
    pub const ALL: [Self; 7] =
        [Self::Place, Self::Size, Self::Points, Self::Width, Self::Angle, Self::Opacity, Self::Color];
}

impl Key {
    pub fn has(&self, what: Setting) -> bool {
        match what {
            Setting::Opacity => self.opacity.is_some(),
            Setting::Box => self.bounds.is_some(),
            Setting::Place => self.pos.is_some(),
            Setting::Size => self.size.is_some(),
            Setting::Angle => self.turn.is_some(),
            Setting::Blur => self.blur.is_some(),
            Setting::Shape(number, what) => self.shape(number).is_some_and(|shape| match what {
                Aspect::Place => shape.at.is_some(),
                Aspect::Size => shape.size.is_some(),
                Aspect::Points => shape.points.is_some(),
                Aspect::Width => shape.width.is_some(),
                Aspect::Angle => shape.turn.is_some(),
                Aspect::Opacity => shape.opacity.is_some(),
                Aspect::Color => shape.color.is_some(),
            }),
        }
    }

    /// Everything that it changes.
    pub fn settings(&self) -> Vec<Setting> {
        let shapes = self.shapes.iter().flat_map(|shape| Aspect::ALL.map(|what| Setting::Shape(shape.number, what)));
        Setting::WORDS.into_iter().chain(shapes).filter(|&what| self.has(what)).collect()
    }

    /// The same key with these values alone.
    pub fn only(mut self, what: &[Setting]) -> Self {
        let mut key = Self { at: self.at, hold: self.hold, ..Self::default() };
        what.iter().for_each(|&what| self.give(what, &mut key));
        key
    }

    /// Gives a value to another key, and loses it.
    fn give(&mut self, what: Setting, to: &mut Self) {
        fn give<T>(from: &mut Option<T>, to: &mut Option<T>) {
            *to = from.take().or(to.take());
        }
        match what {
            Setting::Opacity => give(&mut self.opacity, &mut to.opacity),
            Setting::Box => give(&mut self.bounds, &mut to.bounds),
            Setting::Place => give(&mut self.pos, &mut to.pos),
            Setting::Size => give(&mut self.size, &mut to.size),
            Setting::Angle => give(&mut self.turn, &mut to.turn),
            Setting::Blur => give(&mut self.blur, &mut to.blur),
            Setting::Shape(number, what) => {
                let Some(from) = self.shapes.iter_mut().find(|shape| shape.number == number) else { return };
                if to.shape(number).is_none() {
                    to.shapes.push(ShapeKey { number, ..ShapeKey::default() });
                }
                let Some(shape) = to.shapes.iter_mut().find(|shape| shape.number == number) else { return };
                match what {
                    Aspect::Place => give(&mut from.at, &mut shape.at),
                    Aspect::Size => give(&mut from.size, &mut shape.size),
                    Aspect::Points => give(&mut from.points, &mut shape.points),
                    Aspect::Width => give(&mut from.width, &mut shape.width),
                    Aspect::Angle => give(&mut from.turn, &mut shape.turn),
                    Aspect::Opacity => give(&mut from.opacity, &mut shape.opacity),
                    Aspect::Color => give(&mut from.color, &mut shape.color),
                }
                for key in [self, to] {
                    key.shapes.retain(|shape| !shape.is_empty());
                }
            }
        }
    }
}

impl Line {
    /// The keys that change something, in their order.
    pub fn keys_of(&self, what: Setting) -> impl DoubleEndedIterator<Item = &Key> {
        self.keys.iter().filter(move |key| key.has(what))
    }

    /// Adds what a key changes. It takes the place of what was there for the same things at this time.
    pub fn put_key(&mut self, mut key: Key) {
        let settings = key.settings();
        self.take_keys(&settings, key.at..key.at.after());
        // Those that are held do not go with the others.
        match self.keys.iter_mut().find(|other| other.at == key.at && other.hold == key.hold) {
            Some(other) => settings.iter().for_each(|&what| key.give(what, other)),
            None if settings.is_empty() => {}
            None => self.keys.insert(self.keys.partition_point(|other| other.at <= key.at), key),
        }
    }

    /// Takes away what the keys say of some things between two times.
    pub fn take_keys(&mut self, what: &[Setting], times: Range<Time>) {
        for key in self.keys.iter_mut().filter(|key| times.contains(&key.at)) {
            what.iter().for_each(|&what| key.give(what, &mut Key::default()));
        }
        self.keys.retain(|key| !key.is_empty());
    }

    /// Changes when the line shows. A key that is out of it leaves, and what it did at the other times stays.
    pub fn set_times(&mut self, from: Time, to: Time) {
        if from < to {
            if self.keys.last().is_some_and(|key| key.at >= to) {
                self.keys = self.keys_before(to);
            }
            if self.keys.first().is_some_and(|key| key.at < from) {
                self.keys = self.keys_from(from);
            }
        }
        (self.from, self.to) = (from, to);
    }

    /// Puts a shape above others, or under them. The keys still change the same ones.
    pub fn move_shape(&mut self, from: usize, to: usize) {
        let shape: Shape = self.shapes.remove(from);
        self.shapes.insert(to, shape);
        for shape in self.keys.iter_mut().flat_map(|key| &mut key.shapes) {
            shape.number = match shape.number {
                number if number == from => to,
                number if (from + 1..=to).contains(&number) => number - 1,
                number if (to..from).contains(&number) => number + 1,
                number => number,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::line::{Color, Form};
    use super::*;

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    fn line(keys: Vec<Key>) -> Line {
        let shape = |x: f64| Shape::new(Form::Rect { at: [x, 0.0], size: [10.0; 2] }, Color::BLACK);
        let shapes = [0.0, 1.0, 2.0].map(shape).to_vec();
        Line { from: seconds(1.0), to: seconds(5.0), text: "{box}a".into(), shapes, keys, ..Line::default() }
    }

    fn shape(number: usize) -> ShapeKey {
        ShapeKey { number, ..ShapeKey::default() }
    }

    /// A key that changes everything.
    fn whole(at: f64) -> Key {
        let all = ShapeKey {
            at: Some([1.0; 2]),
            size: Some([1.0; 2]),
            points: Some(vec![[1.0; 2]]),
            width: Some(1.0),
            turn: Some(1.0),
            opacity: Some(1.0),
            color: Some(Color::WHITE),
            ..shape(1)
        };
        Key {
            at: seconds(at),
            hold: true,
            opacity: Some(1.0),
            bounds: Some([1.0; 4]),
            pos: Some([1.0; 2]),
            size: Some(1.0),
            turn: Some(1.0),
            blur: Some([1.0; 2]),
            shapes: vec![all],
        }
    }

    #[test]
    fn each_setting_is_one_value() {
        let whole = whole(2.0);
        let settings = whole.settings();
        assert_eq!(settings.len(), Setting::WORDS.len() + Aspect::ALL.len());
        let mut line = line(vec![]);
        for &what in &settings {
            let alone = whole.clone().only(&[what]);
            assert_eq!(alone.settings(), [what]);
            line.put_key(alone);
        }
        assert_eq!(line.keys, [whole], "together, they are the same key");
        for &what in &settings {
            line.take_keys(&[what], seconds(1.0)..seconds(3.0));
            assert_eq!(line.keys_of(what).count(), 0, "{what:?}");
        }
        assert_eq!(line.keys, []);
    }

    #[test]
    fn a_key_takes_the_place_of_another_one() {
        let key = |at: f64, hold: bool| Key { at: seconds(at), hold, ..Key::default() };
        let mut line = line(vec![]);
        line.put_key(Key { opacity: Some(0.5), size: Some(40.0), ..key(2.0, false) });
        line.put_key(Key { size: Some(60.0), ..key(1.5, false) });
        line.put_key(Key { opacity: Some(0.8), ..key(2.0, true) });
        assert_eq!(line.keys.len(), 3, "one is held at the same time");
        assert!(line.is_right());
        assert_eq!(
            line.keys_of(Setting::Opacity).map(|key| (key.opacity, key.hold)).collect::<Vec<_>>(),
            [(Some(0.8), true)]
        );
        line.put_key(Key { opacity: Some(0.2), ..key(2.0, false) });
        assert_eq!(
            line.keys,
            [
                Key { size: Some(60.0), ..key(1.5, false) },
                Key { opacity: Some(0.2), size: Some(40.0), ..key(2.0, false) }
            ]
        );
        line.put_key(key(3.0, false));
        assert_eq!(line.keys.len(), 2, "one without a value is nothing");
    }

    #[test]
    fn a_shorter_line_shows_the_same_thing() {
        let key =
            |at: f64, opacity: f64, hold: bool| Key { at: seconds(at), opacity: Some(opacity), hold, ..Key::default() };
        let whole = line(vec![key(1.0, 0.0, false), key(3.0, 1.0, true), key(4.0, 0.2, false), key(4.5, 0.8, false)]);
        for (from, to) in [(1.0, 5.0), (1.5, 4.2), (3.5, 5.0), (1.0, 2.0), (3.2, 3.4), (4.6, 5.0)] {
            let mut short = whole.clone();
            short.set_times(seconds(from), seconds(to));
            assert!(short.is_right(), "{from} {to}: {short:?}");
            for at in ((from * 1000.0) as u32..(to * 1000.0) as u32).step_by(7) {
                let at = seconds(f64::from(at) / 1000.0);
                let [before, after] =
                    [&whole, &short].map(|line| Key::value(&line.keys, at, |key| key.opacity).unwrap());
                assert!((before - after).abs() < 2e-3, "{from} {to}: {before} and {after} at {at:?}");
            }
        }
        let mut longer = whole.clone();
        longer.set_times(seconds(0.5), seconds(9.0));
        assert_eq!(longer.keys, whole.keys);
    }

    #[test]
    fn keys_go_with_their_shape() {
        let key = |number: usize| ShapeKey { opacity: Some(number as f64 / 10.0), ..shape(number) };
        let known = |line: &Line| {
            let mut opacities = [0.0; 3];
            line.keys[0].shapes.iter().for_each(|shape| opacities[shape.number] = shape.opacity.unwrap());
            line.shapes.iter().map(|shape| shape.bounds()[0]).zip(opacities).collect::<Vec<_>>()
        };
        let key = Key { at: seconds(2.0), shapes: (0..3).map(key).collect(), ..Key::default() };
        for (from, to) in [(0, 2), (2, 0), (0, 1), (2, 1), (1, 1)] {
            let mut line = line(vec![key.clone()]);
            let shape = line.shapes[from].bounds()[0];
            line.move_shape(from, to);
            assert_eq!(line.shapes[to].bounds()[0], shape);
            assert!(known(&line).iter().all(|(x, opacity)| *opacity == x / 10.0), "{from} {to}: {:?}", known(&line));
        }
    }
}
