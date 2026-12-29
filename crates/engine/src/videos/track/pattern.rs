//! What is followed, as it was on one image, and where it is on another.
//!
//! The first image is blurred as much as the other one, and put on it. How the pixels differ then tells how to move,
//! turn, enlarge and lean the corners. This is done on images that are more and more sharp: a very blurred one shows the
//! way from far away, and a sharp one gives the exact place.

use std::collections::VecDeque;
use std::sync::Arc;

use super::field::{Field, HEIGHT, Small, WIDTH};
use crate::image::Area;
use crate::videos::plane::{Plane, bounds, side};

pub type Point = [f64; 2];
pub type Corners = [Point; 4];

/// The corners of what is followed, before anything puts them on an image.
pub const SQUARE: Corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
/// What is just around counts too: an edge says more than a plain side.
const AROUND: f64 = 1.07;
/// The blurs of the image where it is searched, from far away to the exact place.
const LEVELS: [f64; 3] = [7.0, 3.5, 1.75];
/// How far from where it should be it is searched, in steps of 6 pixels.
const STEPS: [i32; 2] = [5, 3];
/// The blurs that are tried, in pixels.
const BLURS: [f64; 11] = [0.0, 0.75, 1.5, 2.25, 3.0, 4.0, 5.0, 6.5, 8.5, 11.0, 14.0];

/// Where a pattern is on an image.
#[derive(Debug, Clone, Copy)]
pub struct Match {
    pub corners: Corners,
    /// How much more blurred than the first image it is, in pixels of the first image.
    pub blur: Point,
    /// From 0 to 1.
    pub likeness: f64,
}

#[derive(Clone)]
pub struct Pattern {
    image: Arc<Small>,
    /// Around a point, the corners stay those of a square: there is not enough to see how it leans.
    is_point: bool,
    /// From `SQUARE` to the corners on the first image.
    plane: Plane,
    area: f64,
    /// By their blur, in quarters of a pixel. The last ones are the most recent.
    models: VecDeque<([u32; 2], Arc<Model>)>,
    sight: Sight,
}

/// The first image, blurred, at each point of a pattern.
struct Model {
    values: Vec<f32>,
    /// How the values change with each number of a plane.
    slopes: Vec<[f32; 8]>,
}

/// The points of a pattern, and how an image is there.
#[derive(Clone)]
struct Sight {
    points: Vec<[f32; 2]>,
    values: Vec<f32>,
    /// How far from the model the values are, once they have its light and its contrast.
    gaps: Vec<f32>,
    /// How much each point counts. Those that are out of the image do not.
    weights: Vec<f32>,
    /// Fewer points than that on the screen say nothing.
    least: usize,
}

/// How well a model fits an image.
struct Fit {
    /// Mean of the squares of the gaps.
    error: f64,
    likeness: f64,
}

/// What can change when a pattern is put on an image.
#[derive(Clone, Copy)]
enum Freedom {
    Place,
    PlaceSizeAngle,
    AllButPerspective,
    All,
}

pub fn area([a, b, c, d]: &Corners) -> f64 {
    ((c[0] - a[0]) * (d[1] - b[1]) - (d[0] - b[0]) * (c[1] - a[1])).abs() / 2.0
}

/// Whether an image has something at a place.
fn is_seen(x: f64, y: f64) -> bool {
    x >= 0.0 && y >= 0.0 && x < WIDTH as f64 - 1.01 && y < HEIGHT as f64 - 1.01
}

/// Where a plane puts the corners. Nothing if they are not around a surface.
fn corners(plane: &Plane) -> Option<Corners> {
    let [a, b, c, d] = SQUARE.map(|corner| plane.place(corner));
    let corners = [a?, b?, c?, d?];
    side(&corners).map(|_| corners)
}

impl Pattern {
    /// Nothing if the corners are not around a surface, or if too little of it is on the screen.
    pub fn new(image: Arc<Small>, at: &Corners, is_point: bool) -> Option<Self> {
        /// Points on a side.
        const SIDES: [usize; 2] = [44, 26];
        /// The part of the points that has to be on the screen.
        const LEAST: usize = 8;
        let plane = Plane::between(&SQUARE, at)?;
        let count = SIDES[usize::from(is_point)];
        let along = |number: usize| (number as f64 / (count - 1) as f64 * 2.0 - 1.0) * AROUND;
        let is_on_screen =
            |[x, y]: Point| (1.0..WIDTH as f64 - 2.0).contains(&x) && (1.0..HEIGHT as f64 - 2.0).contains(&y);
        let points: Vec<_> = (0..count * count)
            .map(|number| [along(number % count), along(number / count)])
            .filter(|&point| plane.place(point).is_some_and(is_on_screen))
            .map(|point| point.map(|value| value as f32))
            .collect();
        let (empty, least) = (vec![0.0; points.len()], points.len());
        let has_enough = points.len() * LEAST >= count * count;
        let sight = Sight { points, values: empty.clone(), gaps: empty.clone(), weights: empty, least };
        has_enough.then(|| Self { image, is_point, plane, area: area(at), models: VecDeque::new(), sight })
    }

    pub fn is_of(&self, image: &Arc<Small>) -> bool {
        Arc::ptr_eq(&self.image, image)
    }

    /// How far from their mean the pixels are, on average. When it is nearly nothing, no place looks better than
    /// another.
    pub fn contrast(&mut self) -> f64 {
        let model = self.model([LEVELS[2]; 2]);
        let count = model.values.len() as f64;
        let mean = model.values.iter().map(|&value| f64::from(value)).sum::<f64>() / count;
        model.values.iter().map(|&value| (f64::from(value) - mean).abs()).sum::<f64>() / count
    }

    /// Looks for the pattern on an image, around the places where it should be. The first one is the most likely.
    pub fn find(&mut self, image: &Small, starts: &[Corners], blur: Point) -> Option<Match> {
        self.sight.expect(&starts.iter().find_map(|start| Plane::between(&SQUARE, start))?);
        let fields = LEVELS.map(|level| Field::new(image, Field::WHOLE, [level; 2]));
        let mut plane = self.approach(&fields, starts, blur)?;
        let (mut blur, field, level) = (blur, &fields[2], LEVELS[2]);
        for _ in 0..2 {
            let scale = self.scale(&corners(&plane)?);
            blur = self.blur(field, &plane, scale, blur);
            let model = self.model(softness(level * scale, blur));
            let settled = self.sight.settle(field, plane, &model, self.freedom(Freedom::All), 10);
            plane = settled.filter(|plane| corners(plane).is_some()).unwrap_or(plane);
        }
        let corners = corners(&plane)?;
        let model = self.model(softness(level * self.scale(&corners), blur));
        let likeness = self.sight.look(field, &plane, &model)?.likeness;
        Some(Match { corners, blur, likeness })
    }

    /// The best place on blurred images.
    fn approach(&mut self, fields: &[Field; 3], starts: &[Corners], blur: Point) -> Option<Plane> {
        /// How many places are looked at more closely.
        const CLOSER: usize = 3;
        let [far, near, _] = fields;
        let mut places = Vec::new();
        for (number, start) in starts.iter().enumerate() {
            let is_near = |(a, b): (&Point, &Point)| (a[0] - b[0]).hypot(a[1] - b[1]) < 3.0;
            if number > 0 && start.iter().zip(&starts[0]).all(is_near) {
                continue;
            }
            let Some(plane) = Plane::between(&SQUARE, start) else { continue };
            let model = self.model(softness(LEVELS[1] * self.scale(start), blur));
            let [across, down] = STEPS;
            for by in (-down..=down).flat_map(|y| (-across..=across).map(move |x| [x, y])) {
                let plane = plane.then(Plane::shifted(by.map(|step| f64::from(step) * 6.0)));
                places.extend(self.sight.look(near, &plane, &model).map(|fit| (fit.likeness, plane)));
            }
        }
        places.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        let mut best: Option<(f64, Plane)> = None;
        for &(_, mut plane) in places.iter().take(CLOSER) {
            for (field, level, freedom) in [
                (far, LEVELS[0], Freedom::Place),
                (far, LEVELS[0], Freedom::AllButPerspective),
                (near, LEVELS[1], Freedom::AllButPerspective),
                (near, LEVELS[1], Freedom::All),
            ] {
                let Some(corners) = corners(&plane) else { break };
                let model = self.model(softness(level * self.scale(&corners), blur));
                let Some(next) = self.sight.settle(field, plane, &model, self.freedom(freedom), 12) else { break };
                plane = next;
            }
            let Some(corners) = corners(&plane) else { continue };
            let model = self.model(softness(LEVELS[1] * self.scale(&corners), blur));
            if let Some(fit) = self.sight.look(near, &plane, &model)
                && best.is_none_or(|(likeness, _)| fit.likeness > likeness)
            {
                best = Some((fit.likeness, plane));
            }
        }
        best.map(|(_, plane)| plane)
    }

    /// The blur of the pattern on an image where its place is known, from the one that it had just before.
    fn blur(&mut self, field: &Field, plane: &Plane, scale: f64, blur: Point) -> Point {
        let mut error = |blur: Point| {
            let model = self.model(softness(LEVELS[2] * scale, blur));
            let fit = self.sight.look(field, plane, &model);
            // Between two that are as good, the sharpest.
            fit.map_or(f64::INFINITY, |fit| fit.error * (1.0 + 0.004 * (blur[0] + blur[1])))
        };
        let (mut best, mut least) = (blur, error(blur));
        for axis in [0, 1, 0, 1] {
            for value in BLURS {
                let mut blur = best;
                blur[axis] = value;
                let error = error(blur);
                if error < least {
                    (best, least) = (blur, error);
                }
            }
        }
        best
    }

    fn freedom(&self, freedom: Freedom) -> Freedom {
        let has_little = self.is_point || self.sight.is_short();
        if has_little && !matches!(freedom, Freedom::Place) { Freedom::PlaceSizeAngle } else { freedom }
    }

    /// How much smaller than on the first image it is.
    fn scale(&self, corners: &Corners) -> f64 {
        (self.area / area(corners).max(1.0)).sqrt()
    }

    /// The first image, with this blur.
    fn model(&mut self, blur: Point) -> Arc<Model> {
        const MOST: usize = 90;
        /// Nothing can be seen any more.
        const LARGEST: f64 = 100.0;
        let key = blur.map(|blur| (blur.min(LARGEST) * 4.0).round() as u32);
        if let Some((_, model)) = self.models.iter().find(|(known, _)| *known == key) {
            return model.clone();
        }
        let model = Arc::new(Model::new(self, key.map(|quarters| f64::from(quarters) / 4.0)));
        if self.models.len() == MOST {
            self.models.pop_front();
        }
        self.models.push_back((key, model.clone()));
        model
    }
}

/// The blur of the first image that makes it like another one: the blur of this one, and the one that it already had.
fn softness(level: f64, blur: Point) -> Point {
    blur.map(|blur| level.hypot(blur))
}

impl Model {
    fn new(pattern: &Pattern, blur: Point) -> Self {
        let plane = pattern.plane;
        // The slopes are taken between two points, further away when everything is blurred.
        let step = (blur[0].min(blur[1]) * 0.7).max(1.0) / (pattern.area.sqrt() / 2.0);
        let part = plane.places(&SQUARE.map(|corner| corner.map(|side| side * (AROUND + step))));
        let part = part.map_or(Field::WHOLE, |points| {
            let [left, top, right, bottom] = bounds(&points);
            Area(left.floor() as i32, top.floor() as i32, right.ceil() as i32 + 2, bottom.ceil() as i32 + 2)
                .shared(Field::WHOLE)
        });
        let field = Field::new(&pattern.image, part, blur);
        let within = |value: f64, from: i32, to: i32| value.clamp(f64::from(from), f64::from(to) - 1.01) as f32;
        let at = |u: f64, v: f64| {
            // A step can go behind the horizon, and a point cannot.
            let [x, y] = plane.place([u, v]).unwrap_or_default();
            field.at(within(x, part.0, part.2), within(y, part.1, part.3))
        };
        let (mut values, mut slopes) = (Vec::new(), Vec::new());
        for [u, v] in pattern.sight.points.iter().map(|point| point.map(f64::from)) {
            values.push(at(u, v));
            let along = |a: f32, b: f32| f64::from(a - b) / (2.0 * step);
            let (x, y) = (along(at(u + step, v), at(u - step, v)), along(at(u, v + step), at(u, v - step)));
            let far = u * x + v * y;
            slopes.push([u * x, v * x, x, u * y, v * y, y, -u * far, -v * far].map(|slope| slope as f32));
        }
        Self { values, slopes }
    }
}

impl Sight {
    /// One point out of so many is always enough.
    const ENOUGH: usize = 4;

    /// Gets ready to look at a surface around a place. When it leaves the screen, a small part of it can be enough, and
    /// is not much smaller than what is expected there: a few points alone look like anything.
    fn expect(&mut self, plane: &Plane) {
        /// Nothing is found with fewer points than one out of so many.
        const NOTHING: usize = 32;
        let is_seen = |&&point: &&[f32; 2]| plane.place(point.map(f64::from)).is_some_and(|[x, y]| is_seen(x, y));
        let expected = self.points.iter().filter(is_seen).count() * 2 / 3;
        self.least = expected.clamp(self.points.len() / NOTHING, self.points.len() / Self::ENOUGH);
    }

    /// Whether too little is expected on the screen to see how the surface leans.
    fn is_short(&self) -> bool {
        self.least < self.points.len() / Self::ENOUGH
    }

    /// Compares an image with a model that a plane puts on it. Nothing if too little of it is on the screen.
    fn look(&mut self, field: &Field, plane: &Plane, model: &Model) -> Option<Fit> {
        let [a, b, c, d, e, f, g, h, i] = plane.0.map(|number| number as f32);
        let mut seen = 0;
        for ((&[u, v], value), weight) in self.points.iter().zip(&mut self.values).zip(&mut self.weights) {
            let far = g * u + h * v + i;
            let (x, y) = ((a * u + b * v + c) / far, (d * u + e * v + f) / far);
            let is_seen = far > 0.0 && is_seen(x.into(), y.into());
            *weight = f32::from(u8::from(is_seen));
            if is_seen {
                *value = field.at(x, y);
                seen += 1;
            }
        }
        if seen == 0 || seen < self.least {
            return None;
        }
        let mut fit = Fit { error: 0.0, likeness: 0.0 };
        for _ in 0..4 {
            fit = self.compare(model, seen);
        }
        Some(fit)
    }

    /// Finds the light and the contrast of the image, then the gaps. The points with the largest ones count less: a
    /// reflection, or someone in front.
    fn compare(&mut self, model: &Model, seen: usize) -> Fit {
        let points = || model.values.iter().zip(&self.values).zip(&self.weights);
        let mut sums = [0.0; 6];
        for ((&wanted, &value), &weight) in points() {
            let [wanted, value, weight] = [wanted, value, weight].map(f64::from);
            let (a, b) = (weight * wanted, weight * value);
            let terms = [weight, a, b, a * wanted, a * value, b * value];
            sums.iter_mut().zip(terms).for_each(|(sum, term)| *sum += term);
        }
        let [all, a, b, aa, ab, bb] = sums;
        let (wanted, value) = (a / all, b / all);
        let (spread, other, shared) = (aa / all - wanted * wanted, bb / all - value * value, ab / all - wanted * value);
        let contrast = if spread > 1e-6 { (shared / spread).max(0.2) } else { 1.0 };
        let light = value - contrast * wanted;

        let (scale, light) = ((1.0 / contrast) as f32, light as f32);
        let mut total = 0.0;
        for (gap, ((wanted, value), weight)) in self.gaps.iter_mut().zip(points()) {
            *gap = (value - light) * scale - wanted;
            total += if *weight > 0.0 { gap.abs() } else { 0.0 };
        }
        let usual = 2.2 * total / seen as f32 + 0.5;
        let mut error = 0.0;
        for (gap, weight) in self.gaps.iter().zip(&mut self.weights) {
            if *weight > 0.0 {
                let far = gap / usual;
                *weight = 1.0 / (1.0 + far * far);
                error += f64::from(*weight * gap * gap);
            }
        }
        Fit { error: error / all, likeness: shared / (spread * other).max(1e-9).sqrt() }
    }

    /// Moves a plane until the model fits the image. Nothing if it leaves the screen.
    fn settle(&mut self, field: &Field, mut plane: Plane, model: &Model, free: Freedom, turns: usize) -> Option<Plane> {
        for _ in 0..turns {
            self.look(field, &plane, model)?;
            let change = match free {
                Freedom::Place => {
                    let [x, y] = self.solve(model, |slopes| [slopes[2], slopes[5]])?;
                    [0.0, 0.0, x, 0.0, 0.0, y, 0.0, 0.0]
                }
                Freedom::PlaceSizeAngle => {
                    let of = |s: &[f32; 8]| [s[0] + s[4], s[3] - s[1], s[2], s[5]];
                    let [size, angle, x, y] = self.solve(model, of)?;
                    [size, -angle, x, angle, size, y, 0.0, 0.0]
                }
                Freedom::AllButPerspective => {
                    let [a, b, x, c, d, y] = self.solve(model, |s| [s[0], s[1], s[2], s[3], s[4], s[5]])?;
                    [a, b, x, c, d, y, 0.0, 0.0]
                }
                Freedom::All => self.solve(model, |slopes| *slopes)?,
            };
            let [a, b, x, c, d, y, g, h] = change;
            let back = Plane([1.0 + a, b, x, c, 1.0 + d, y, g, h, 1.0]).inverse()?;
            plane = back.then(plane);
            if change.iter().all(|change| change.abs() < 3e-4) {
                break;
            }
        }
        Some(plane)
    }

    /// The change that makes the gaps the smallest, when the values change with it as `of` says. It never is large: a
    /// slope is only right around its point.
    fn solve<const N: usize>(&self, model: &Model, of: impl Fn(&[f32; 8]) -> [f32; N]) -> Option<[f64; N]> {
        const LARGEST: f64 = 0.3;
        let (mut matrix, mut gaps) = ([[0.0; N]; N], [0.0; N]);
        for ((slopes, &gap), &weight) in model.slopes.iter().zip(&self.gaps).zip(&self.weights) {
            if weight > 0.0 {
                let slopes = of(slopes).map(f64::from);
                for row in 0..N {
                    let slope = slopes[row] * f64::from(weight);
                    gaps[row] += slope * f64::from(gap);
                    matrix[row].iter_mut().zip(&slopes).for_each(|(sum, other)| *sum += slope * other);
                }
            }
        }
        for (row, sums) in matrix.iter_mut().enumerate() {
            // The perspective is only seen when it is large.
            sums[row] = sums[row] * if row > 5 { 1.02 } else { 1.001 } + 1e-6;
        }
        Some(solve(matrix, gaps)?.map(|change| change.clamp(-LARGEST, LARGEST)))
    }
}

/// Solves some equations. Nothing if they have no single answer.
fn solve<const N: usize>(mut matrix: [[f64; N]; N], mut values: [f64; N]) -> Option<[f64; N]> {
    for column in 0..N {
        let largest = (column..N).max_by(|&a, &b| matrix[a][column].abs().total_cmp(&matrix[b][column].abs()))?;
        matrix.swap(column, largest);
        values.swap(column, largest);
        let row = matrix[column];
        if row[column].abs() < 1e-12 {
            return None;
        }
        for below in column + 1..N {
            let share = matrix[below][column] / row[column];
            matrix[below].iter_mut().zip(&row).for_each(|(value, above)| *value -= share * above);
            values[below] -= share * values[column];
        }
    }
    for row in (0..N).rev() {
        let known: f64 = (row + 1..N).map(|column| matrix[row][column] * values[column]).sum();
        values[row] = (values[row] - known) / matrix[row][row];
    }
    Some(values)
}
