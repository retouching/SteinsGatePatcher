//! Moves, turns and leans what is flat.

/// Where the points of a plane go on another one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane(pub(super) [f64; 9]);

type Point = [f64; 2];

impl Plane {
    pub const SAME: Self = Self::scaled([1.0; 2]);

    pub const fn scaled([x, y]: Point) -> Self {
        Self([x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 1.0])
    }

    pub const fn shifted([x, y]: Point) -> Self {
        Self([1.0, 0.0, x, 0.0, 1.0, y, 0.0, 0.0, 1.0])
    }

    /// Clockwise, in degrees.
    pub fn turned(angle: f64, [x, y]: Point) -> Self {
        if angle == 0.0 {
            return Self::SAME;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        let turn = Self([cos, -sin, 0.0, sin, cos, 0.0, 0.0, 0.0, 1.0]);
        Self::shifted([-x, -y]).then(turn).then(Self::shifted([x, y]))
    }

    /// Takes four corners to four others. Nothing if one of them has no surface.
    pub fn between(from: &[Point; 4], to: &[Point; 4]) -> Option<Self> {
        side(from).zip(side(to))?;
        Some(Self::of_square(from).inverse()?.then(Self::of_square(to)))
    }

    /// Takes the corners of a square of side 1 to four others.
    fn of_square([a, b, c, d]: &[Point; 4]) -> Self {
        let along = |axis: usize| [b[axis] - c[axis], d[axis] - c[axis], a[axis] - b[axis] + c[axis] - d[axis]];
        let ([x1, x2, x], [y1, y2, y]) = (along(0), along(1));
        let all = x1 * y2 - x2 * y1;
        let (g, h) = ((x * y2 - x2 * y) / all, (x1 * y - x * y1) / all);
        let row = |axis: usize| [b[axis] - a[axis] + g * b[axis], d[axis] - a[axis] + h * d[axis], a[axis]];
        let ([p, q, r], [s, t, u]) = (row(0), row(1));
        Self([p, q, r, s, t, u, g, h, 1.0])
    }

    /// This one, then another.
    pub fn then(self, next: Self) -> Self {
        let (Self(first), Self(next)) = (self, next);
        Self(std::array::from_fn(|at| {
            let (row, column) = (at / 3 * 3, at % 3);
            (0..3).map(|middle| next[row + middle] * first[middle * 3 + column]).sum()
        }))
    }

    pub fn inverse(self) -> Option<Self> {
        let Self([a, b, c, d, e, f, g, h, i]) = self;
        let parts = [
            e * i - f * h,
            c * h - b * i,
            b * f - c * e,
            f * g - d * i,
            a * i - c * g,
            c * d - a * f,
            d * h - e * g,
            b * g - a * h,
            a * e - b * d,
        ];
        let all = a * parts[0] + b * parts[3] + c * parts[6];
        (all.abs() > 1e-12).then(|| Self(parts.map(|part| part / all)))
    }

    /// Where a point goes. Nothing if it is behind the one who looks.
    pub fn place(&self, [x, y]: Point) -> Option<Point> {
        /// Points that are nearly at the horizon are too far to be drawn.
        const NEAREST: f64 = 0.02;
        let Self([a, b, c, d, e, f, g, h, i]) = self;
        let far = g * x + h * y + i;
        (far > NEAREST).then(|| [(a * x + b * y + c) / far, (d * x + e * y + f) / far])
    }

    /// Where some points go, or nothing if one of them cannot be seen.
    pub fn places<'p>(&self, points: impl IntoIterator<Item = &'p Point>) -> Option<Vec<Point>> {
        points.into_iter().map(|&point| self.place(point)).collect()
    }

    /// How much larger things get around a point.
    pub fn scale(&self, [x, y]: Point) -> f64 {
        let Self([a, b, c, d, e, f, g, h, i]) = self;
        let far = g * x + h * y + i;
        let ([x, y], far) = ([(a * x + b * y + c) / far, (d * x + e * y + f) / far], far.abs());
        let all = (a - g * x) * (e - h * y) - (b - h * x) * (d - g * y);
        all.abs().sqrt() / far
    }
}

/// Which side of four corners shows: whether they go clockwise. Nothing if one of them is between the others, or if
/// there is nearly nothing between them.
pub fn side(corners: &[Point; 4]) -> Option<bool> {
    /// In square pixels, for half of the corners.
    const LEAST: f64 = 1.0;
    let turns: [f64; 4] = std::array::from_fn(|at| {
        let [a, b, c] = [0, 1, 2].map(|next| corners[(at + next) % 4]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    });
    if turns.iter().all(|&turn| turn > LEAST) {
        Some(true)
    } else {
        turns.iter().all(|&turn| turn < -LEAST).then_some(false)
    }
}

/// The corners of a rectangle, from its left, top, right and bottom.
pub fn corners([left, top, right, bottom]: [f64; 4]) -> [Point; 4] {
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}

/// The left, top, right and bottom of some points.
pub fn bounds<'p>(points: impl IntoIterator<Item = &'p Point>) -> [f64; 4] {
    let start = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    points
        .into_iter()
        .fold(start, |[left, top, right, bottom], &[x, y]| [left.min(x), top.min(y), right.max(x), bottom.max(y)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: Point) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
    }

    #[test]
    fn takes_corners_to_others() {
        let from = corners([100.0, 100.0, 500.0, 300.0]);
        let to = [[800.0, 400.0], [1200.0, 380.0], [1150.0, 700.0], [820.0, 600.0]];
        let plane = Plane::between(&from, &to).unwrap();
        for (from, to) in from.into_iter().zip(to) {
            assert!(near(plane.place(from).unwrap(), to));
            assert!(near(plane.inverse().unwrap().place(to).unwrap(), from));
        }
        // The middle is where the diagonals meet.
        let [x, y] = plane.place([300.0, 200.0]).unwrap();
        let across = |a: Point, b: Point| ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])).abs();
        assert!(across(to[0], to[2]) < 1e-6 && across(to[1], to[3]) < 1e-6);
        assert!(Plane::between(&from, &[[0.0; 2]; 4]).is_none());
    }

    #[test]
    fn moves_and_turns() {
        let turn = Plane::turned(90.0, [10.0, 10.0]);
        assert!(near(turn.place([20.0, 10.0]).unwrap(), [10.0, 20.0]), "clockwise");
        let plane = Plane::scaled([2.0, 2.0]).then(Plane::shifted([5.0, 0.0]));
        assert!(near(plane.place([1.0, 1.0]).unwrap(), [7.0, 2.0]));
        assert!((plane.then(turn).scale([3.0, 3.0]) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn nothing_is_behind_the_horizon() {
        let floor = [[900.0, 500.0], [1000.0, 500.0], [1900.0, 1000.0], [0.0, 1000.0]];
        let plane = Plane::between(&corners([0.0, 0.0, 1000.0, 1000.0]), &floor).unwrap();
        assert!(plane.place([500.0, 0.0]).is_some());
        assert!(plane.place([500.0, -5000.0]).is_some_and(|[_, y]| y > 400.0));
        assert_eq!(plane.place([500.0, 5000.0]), None);
        assert!(plane.scale([500.0, 1000.0]) > plane.scale([500.0, 0.0]));
    }

    #[test]
    fn a_surface_has_a_side() {
        let square = corners([0.0, 0.0, 10.0, 10.0]);
        let [a, b, c, d] = square;
        assert_eq!(side(&square), Some(true));
        assert_eq!(side(&[b, a, d, c]), Some(false), "as in a mirror");
        assert_eq!(side(&[a, c, b, d]), None, "crossed");
        assert_eq!(side(&[a, b, [4.0, 4.0], d]), None, "a corner between the others");
        assert_eq!(side(&[a; 4]), None);
    }
}
