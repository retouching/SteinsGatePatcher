//! Measures what is flat.

type Point = [f64; 2];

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
#[cfg(test)]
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
