//! Follows a pattern from an image to the next one.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use super::field::Small;
use super::pattern::{Corners, Match, Pattern, Point, SQUARE, area};
use crate::videos::plane::{Plane, side};

/// Surfaces that have fewer pixels are too small to be found.
const SMALLEST: f64 = 60.0;

/// Likeness of an image where the surface is found, with the first image and with the last one.
const LIKE_THE_FIRST: f64 = 0.9;
const LIKE_THE_LAST: f64 = 0.8;
/// Once it was lost, something else could be taken for it.
const LIKE_BEFORE: f64 = 0.975;
/// Enough when it was there just before, and is where it should be.
const LIKE_ENOUGH: f64 = 0.7;

/// Where a surface is on an image, on the small screen of the search.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub corners: Corners,
    /// How much it turned since the first image, clockwise. It can be more than a turn.
    pub angle: f64,
    /// In pixels of the first image.
    pub blur: Point,
    /// From 0 to 1.
    pub likeness: f64,
}

/// What is known of a surface after the images that were looked at.
#[derive(Clone)]
pub struct Follower {
    pattern: Pattern,
    /// How blurred the image of the pattern already was, and the size of its pixels in those of the first image. It is
    /// another image when the surface has changed too much since the first one.
    base: Point,
    scale: f64,
    is_point: bool,
    first: Corners,
    /// The last image where the surface was searched and found.
    last: Arc<Small>,
    /// A pattern made from the last image, as long as the surface is lost.
    spare: Option<Pattern>,
    /// Where the surface was on the last two images.
    before: [Corners; 2],
    /// Its blur on the last image, for the pattern.
    blur: Point,
    /// What is told: the same place until the surface moves.
    told: Place,
    lost: u32,
}

impl Follower {
    /// Nothing if there is no surface there, or if it is too small or out of the screen.
    pub fn new(image: Arc<Small>, at: Corners, is_point: bool) -> Option<Self> {
        let pattern = Pattern::new(image.clone(), &at, is_point).filter(|_| area(&at) >= SMALLEST)?;
        Some(Self {
            pattern,
            base: [0.0; 2],
            scale: 1.0,
            is_point,
            first: at,
            last: image,
            spare: None,
            before: [at; 2],
            blur: [0.0; 2],
            told: Place { corners: at, angle: 0.0, blur: [0.0; 2], likeness: 1.0 },
            lost: 0,
        })
    }

    pub fn contrast(&mut self) -> f64 {
        self.pattern.contrast()
    }

    pub fn told(&self) -> Place {
        self.told
    }

    /// Images since the surface is lost.
    pub fn lost(&self) -> u32 {
        self.lost
    }

    /// Looks for the surface on the next image, which can be empty. Nothing if it is lost.
    pub fn next(&mut self, image: Option<Arc<Small>>) -> Option<Place> {
        let place = image.and_then(|image| self.search(image));
        if place.is_none() {
            self.before = [self.before[0]; 2];
            self.lost += 1;
        }
        place
    }

    fn search(&mut self, image: Arc<Small>) -> Option<Place> {
        let [last, former] = self.before;
        if self.lost == 0 && self.is_still(&image) {
            self.before = [last; 2];
            return Some(self.told);
        }
        // It goes on as it did.
        let ahead = std::array::from_fn(|corner| {
            std::array::from_fn(|axis| last[corner][axis] + (last[corner][axis] - former[corner][axis]) * 0.9)
        });
        let starts = [ahead, last];
        let mut found = self.pattern.find(&image, &starts, self.blur).filter(|found| self.is_possible(found));
        let least = |usual: f64| if self.lost > 0 { LIKE_BEFORE } else { usual };
        let mut is_right = found.is_some_and(|found| found.likeness >= least(LIKE_THE_FIRST));
        if !is_right && !self.pattern.is_of(&self.last) {
            // The surface changed since the image of the pattern, but not much since the last one.
            let spare = self.spare.take().or_else(|| Pattern::new(self.last.clone(), &last, self.is_point));
            if let Some(mut spare) = spare {
                let again = spare.find(&image, &starts, [0.0; 2]).filter(|again| self.is_possible(again));
                let is_better = |again: &Match| {
                    let other = found.map_or(0.0, |found| found.likeness);
                    again.likeness >= least(LIKE_THE_LAST) && again.likeness > other
                };
                if let Some(again) = again.filter(is_better) {
                    self.pattern = spare;
                    self.base = self.told.blur;
                    self.scale = (area(&self.first) / area(&last)).sqrt();
                    (found, is_right) = (Some(again), true);
                } else {
                    self.spare = Some(spare);
                }
            }
        }
        is_right |= self.lost == 0 && found.is_some_and(|found| found.likeness >= LIKE_ENOUGH);
        let found = found.filter(|_| is_right)?;
        self.lost = 0;
        self.spare = None;
        self.last = image;
        self.before = [found.corners, last];
        self.blur = found.blur;
        // Less than that is not seen, and a line that trembles is.
        let moved = |(a, b): (&Point, &Point)| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.45;
        if found.corners.iter().zip(&self.told.corners).any(moved) {
            self.told.corners = found.corners;
            self.told.angle += turn(angle(&self.first) + self.told.angle, angle(&found.corners));
        }
        self.told.blur = [0, 1].map(|axis| (found.blur[axis] * self.scale).hypot(self.base[axis]));
        self.told.likeness = found.likeness;
        Some(self.told)
    }

    /// Whether nothing changed on the surface since the last image where it was found.
    fn is_still(&self, image: &Small) -> bool {
        const STEPS: i32 = 20;
        const LEAST: u32 = 200;
        /// Mean of the differences between two images that show the same thing.
        const NOISE: f64 = 0.7;
        let Some(plane) = Plane::between(&SQUARE, &self.told.corners) else { return false };
        let (mut total, mut count) = (0, 0);
        for point in (-STEPS..=STEPS).flat_map(|v| (-STEPS..=STEPS).map(move |u| [u, v])) {
            let place = plane.place(point.map(|step| f64::from(step) / f64::from(STEPS)));
            if let Some((a, b)) = place.and_then(|place| image.pixel(place).zip(self.last.pixel(place))) {
                total += u32::from(a.abs_diff(b));
                count += 1;
            }
        }
        count > LEAST && f64::from(total) / f64::from(count) < NOISE
    }

    /// Whether the surface can be there so soon after the last image. It does not change its size by a third, jump or
    /// turn at once.
    fn is_possible(&self, found: &Match) -> bool {
        let (new, old) = (&found.corners, &self.before[0]);
        let room = 1.0 + f64::from(self.lost) * 0.15;
        let size = (area(new) / area(old)).sqrt();
        let middle = |corners: &Corners| [0, 1].map(|axis| (corners[0][axis] + corners[2][axis]) / 2.0);
        let ([x, y], [old_x, old_y]) = (middle(new), middle(old));
        area(new) >= SMALLEST
            && side(new) == side(&self.first)
            && (1.0 / (1.3 * room)..1.3 * room).contains(&size)
            && (x - old_x).hypot(y - old_y) < 60.0 * room
            && turn(angle(old), angle(new)).abs() < 0.35 * room
    }
}

/// The angle of the top side, clockwise.
fn angle([a, b, ..]: &Corners) -> f64 {
    (b[1] - a[1]).atan2(b[0] - a[0])
}

/// The shortest way from an angle to another.
fn turn(from: f64, to: f64) -> f64 {
    (to - from + PI).rem_euclid(TAU) - PI
}
