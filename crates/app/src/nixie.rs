//! Pictures of a Nixie tube. They are computed once, then the window only has to stack them.

use eframe::egui::{Color32, ColorImage};

/// Lengths are in widths of the glass, from its top left corner.
pub const HEIGHT: f32 = 2.0;
/// Room left around the glass for its halo.
pub const MARGIN: f32 = 0.5;

/// What the tube can show: the digits, then the decimal point.
pub const SYMBOLS: usize = 11;
pub const POINT: usize = 10;

type Point = [f32; 2];
/// The wire of a symbol, as short straight lines.
type Path = Vec<[Point; 2]>;
/// Red, green and blue multiplied by the opacity, then the opacity. Without opacity, a color adds
/// up with what is behind it, as light does.
type Shade = [f32; 4];

/// Box of the digits.
const DIGIT: [f32; 4] = [0.25, 0.52, 0.5, 1.0];

/// The pictures of a tube, all of the same size.
pub struct Tube {
    /// The glass and the digits that are off.
    pub back: ColorImage,
    /// The light of each symbol.
    pub symbols: Vec<ColorImage>,
    /// Reflections on the glass, and the socket.
    pub front: ColorImage,
    /// Light that a lit symbol sends on the socket.
    pub spill: ColorImage,
    /// A round soft light, for everything around.
    pub light: ColorImage,
}

impl Tube {
    /// `width` is the width of the glass in pixels.
    pub fn draw(width: f32) -> Self {
        let paths: Vec<_> = (0..SYMBOLS).map(path).collect();
        // A few symbols for each thread: the computer keeps some room for the rest.
        let symbols = std::thread::scope(|scope| {
            let draw = |paths: &[Path]| paths.iter().map(|path| paint(width, |p| lit(path, p))).collect::<Vec<_>>();
            let threads: Vec<_> = paths.chunks(3).map(|paths| scope.spawn(move || draw(paths))).collect();
            threads.into_iter().flat_map(|thread| thread.join().expect("drawing does not fail")).collect()
        });
        Self {
            back: paint(width, |p| back(&paths, p)),
            symbols,
            front: paint(width, front),
            spill: paint(width, spill),
            light: light(),
        }
    }
}

fn paint(width: f32, shade: impl Fn(Point) -> Shade) -> ColorImage {
    let size = [1.0 + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN].map(|side| (side * width).round() as usize);
    let position = |pixel: usize| (pixel as f32 + 0.5) / width - MARGIN;
    let pixels = (0..size[0] * size[1])
        .map(|index| {
            let [r, g, b, a] = shade([position(index % size[0]), position(index / size[0])])
                .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8);
            Color32::from_rgba_premultiplied(r, g, b, a)
        })
        .collect();
    ColorImage::new(size, pixels)
}

/// Strength of a light, from its middle to the distance 1 where it ends.
pub fn fade(distance: f32) -> f32 {
    let distance = distance.min(1.0);
    (1.0 - distance).powi(2) * (1.0 + 2.0 * distance)
}

fn light() -> ColorImage {
    const SIDE: usize = 128;
    let position = |pixel: usize| (pixel as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
    let pixels = (0..SIDE * SIDE)
        .map(|index| {
            let distance = length([position(index % SIDE), position(index / SIDE)]);
            Color32::from_additive_luminance((fade(distance) * 255.0).round() as u8)
        })
        .collect();
    ColorImage::new([SIDE, SIDE], pixels)
}

/// The wire of a lit symbol, wrapped in its glow.
fn lit(path: &[[Point; 2]], p: Point) -> Shade {
    let distance = path_distance(path, p);
    let glass = glass_distance(p);
    let wire = step(0.036, 0.014, distance);
    let mesh = 1.0 - 0.32 * anode(p);
    let neon = (-distance / 0.052).exp() * mesh;
    let halo = (-distance / 0.21).exp() * 0.36 * mesh;
    // The glass catches the light on its edges.
    let rim = (-(glass / 0.018).abs()).exp() * (-distance / 0.4).exp() * 0.5;
    let haze = 0.1 / (1.0 + (distance / 0.32).powi(2));
    let through = if glass > 0.0 { 0.55 } else { 1.0 };
    let border = [p[0] + MARGIN, 1.0 + MARGIN - p[0], p[1] + MARGIN, HEIGHT + MARGIN - p[1]];
    let fade = step(0.0, MARGIN * 0.9, border.into_iter().fold(f32::MAX, f32::min));
    let mix = |wire_part: f32, neon_part: f32, soft_part: f32| {
        (wire * wire_part + neon * neon_part + (halo + rim + haze) * soft_part) * through * fade
    };
    [mix(0.6, 1.0, 1.0), mix(0.62, 0.43, 0.36), mix(0.42, 0.12, 0.08), 0.0]
}

/// The tube when it is off.
fn back(paths: &[Path], p: Point) -> Shade {
    let glass = glass_distance(p);
    let inside = step(0.008, -0.008, glass);
    if inside == 0.0 {
        return [0.0; 4];
    }
    let side = ((p[0] - 0.5) * 2.0).abs();
    let mut shade = over([0.0; 4], [0.035, 0.028, 0.024], 0.72 * inside);
    // The glass is seen edge-on at the sides.
    shade = over(shade, [0.86, 0.74, 0.64], (0.10 * side.powi(5) + 0.26 * step(0.035, 0.0, glass.abs())) * inside);
    // Discs that hold the digits, and the digits behind each other.
    for y in [0.44, 1.6] {
        let disc = step(0.01, -0.01, box_distance([p[0] - 0.5, p[1] - y], [0.31, 0.016], 0.016));
        shade = over(shade, [0.36, 0.30, 0.26], 0.5 * disc);
    }
    for (number, path) in paths.iter().enumerate().take(POINT) {
        let depth = (number as f32 - 4.5) * 0.0035;
        let wire = step(0.016, 0.004, path_distance(path, [p[0] - depth, p[1] + depth]));
        shade = over(shade, [0.52, 0.43, 0.37], 0.085 * wire);
    }
    over(shade, [0.6, 0.5, 0.42], 0.06 * anode(p) * inside)
}

/// Top of the socket, and half sizes of its ellipse.
const SOCKET: [f32; 2] = [0.5, 1.80];
const SOCKET_SIZE: [f32; 2] = [0.57, 0.085];
const SOCKET_HEIGHT: f32 = 0.17;

/// Reflections of the room, then the socket in front of the glass.
fn front(p: Point) -> Shade {
    let inside = step(0.0, -0.02, glass_distance(p));
    let streak = |x: f32, width: f32, top: f32, bottom: f32| {
        (-((p[0] - x) / width).powi(2)).exp()
            * step(top - 0.16, top + 0.2, p[1])
            * step(bottom + 0.1, bottom - 0.5, p[1])
    };
    let dome = {
        let ring = (length([(p[0] - 0.5) / 0.36, (p[1] - 0.42) / 0.33]) - 1.0).abs();
        let left = step(0.62, 0.2, p[0]) * step(0.34, 0.12, p[1]);
        step(0.12, 0.0, ring) * left
    };
    let shine = 0.17 * streak(0.15, 0.045, 0.42, 1.6) + 0.07 * streak(0.875, 0.018, 0.5, 1.5) + 0.22 * dome;
    let mut shade = over([0.0; 4], [1.0, 0.93, 0.86], shine * inside);

    let (top, side) = socket(p);
    let across = (p[0] - 0.5) / SOCKET_SIZE[0];
    let curve = 0.35 + 0.65 * (-((across + 0.42) / 0.34).powi(2)).exp();
    shade = over(shade, [0.105 * curve, 0.082 * curve, 0.068 * curve], side);
    shade = over(shade, [0.115, 0.09, 0.075], top);
    // The hole the glass goes into, then its bright edge.
    let hole = length([(p[0] - SOCKET[0]) / 0.49, (p[1] - SOCKET[1]) / 0.062]);
    shade = over(shade, [0.03, 0.024, 0.02], step(1.03, 0.97, hole) * top * step(-0.01, 0.02, p[1] - SOCKET[1]));
    let edge = (length([across, (p[1] - SOCKET[1]) / SOCKET_SIZE[1]]) - 1.0).abs();
    over(shade, [0.5, 0.4, 0.33], 0.35 * step(0.06, 0.0, edge) * step(-0.02, 0.05, p[1] - SOCKET[1]))
}

/// Light of the tube on its socket.
fn spill(p: Point) -> Shade {
    let (top, side) = socket(p);
    let near = (-length([(p[0] - 0.5) / 0.5, (p[1] - SOCKET[1]) / 0.12])).exp();
    let edge = (length([(p[0] - 0.5) / SOCKET_SIZE[0], (p[1] - SOCKET[1]) / SOCKET_SIZE[1]]) - 1.0).abs();
    let edge = step(0.09, 0.0, edge) * step(-0.05, 0.05, p[1] - SOCKET[1]);
    let value = top * (0.18 + 0.5 * near) + side * 0.07 + edge * 0.35;
    [value, value * 0.42, value * 0.1, 0.0]
}

/// Whether a point is on the top of the socket, or on its side.
fn socket(p: Point) -> (f32, f32) {
    let ellipse = |y: f32| length([(p[0] - SOCKET[0]) / SOCKET_SIZE[0], (p[1] - y) / SOCKET_SIZE[1]]);
    let top = step(1.02, 0.98, ellipse(SOCKET[1]));
    let bottom = step(1.02, 0.98, ellipse(SOCKET[1] + SOCKET_HEIGHT));
    let between = step(1.01, 0.99, ((p[0] - SOCKET[0]) / SOCKET_SIZE[0]).abs());
    let body = if (SOCKET[1]..SOCKET[1] + SOCKET_HEIGHT).contains(&p[1]) { between } else { 0.0 };
    (top, body.max(bottom) * (1.0 - top))
}

/// Distance to the glass: a cylinder closed by a dome, with the tip where the air was pumped out.
fn glass_distance(p: Point) -> f32 {
    let radius = if p[1] < HEIGHT / 2.0 { 0.47 } else { 0.06 };
    let body = box_distance([p[0] - 0.5, p[1] - HEIGHT / 2.0], [0.5, HEIGHT / 2.0], radius);
    let tip = length([(p[0] - 0.5) * 1.15, p[1] + 0.005]) - 0.045;
    // Smooth union.
    let blend = (0.5 + 0.5 * (tip - body) / 0.07).clamp(0.0, 1.0);
    tip + (body - tip) * blend - 0.07 * blend * (1.0 - blend)
}

/// The grid of fine hexagons in front of the digits: 1 on its wires.
fn anode(p: Point) -> f32 {
    const SIZE: f32 = 0.062;
    let q = [p[0] / SIZE, p[1] / SIZE];
    let cell = [1.0, 3f32.sqrt()];
    let nearest = |shift: f32| {
        [0, 1].map(|axis| {
            let value = q[axis] - shift * cell[axis] * 0.5;
            value - cell[axis] * (value / cell[axis]).round()
        })
    };
    let (a, b) = (nearest(0.0), nearest(1.0));
    let near = if length(a) < length(b) { a } else { b }.map(f32::abs);
    let edge = 0.5 - near[0].max(near[0] * 0.5 + near[1] * 3f32.sqrt() / 2.0);
    step(0.13, 0.02, edge) * step(0.0, -0.05, box_distance([p[0] - 0.5, p[1] - 1.02], [0.36, 0.58], 0.1))
}

fn path(symbol: usize) -> Path {
    let pen = Pen::default();
    let pen = match symbol {
        0 => pen.arc([0.5, 0.31], [0.5, 0.31], 180.0, 360.0).arc([0.5, 0.69], [0.5, 0.31], 0.0, 180.0).to([0.0, 0.31]),
        1 => pen.to([0.24, 0.17]).to([0.55, 0.0]).to([0.55, 1.0]),
        2 => {
            let pen = pen.arc([0.5, 0.29], [0.5, 0.29], 190.0, 372.0);
            pen.curve([0.90, 0.58], [0.16, 0.72], [0.0, 1.0]).to([1.0, 1.0])
        }
        3 => pen.arc([0.47, 0.25], [0.44, 0.25], 200.0, 450.0).arc([0.47, 0.75], [0.53, 0.25], -90.0, 162.0),
        4 => pen.to([0.76, 1.0]).to([0.76, 0.0]).to([0.0, 0.7]).to([1.0, 0.7]),
        5 => pen.to([0.92, 0.0]).to([0.16, 0.0]).to([0.08, 0.46]).arc([0.47, 0.68], [0.53, 0.32], 222.0, 520.0),
        6 => {
            let pen = pen.to([0.80, 0.0]).curve([0.34, 0.16], [0.0, 0.42], [0.0, 0.69]);
            pen.arc([0.5, 0.69], [0.5, 0.31], 180.0, 540.0)
        }
        7 => pen.to([0.0, 0.0]).to([1.0, 0.0]).curve([0.62, 0.36], [0.36, 0.68], [0.34, 1.0]),
        8 => pen.arc([0.5, 0.24], [0.43, 0.24], 90.0, 450.0).arc([0.5, 0.74], [0.5, 0.26], -90.0, 270.0),
        9 => {
            let pen = pen.to([0.20, 1.0]).curve([0.66, 0.84], [1.0, 0.58], [1.0, 0.31]);
            pen.arc([0.5, 0.31], [0.5, 0.31], 0.0, 360.0)
        }
        _ => pen.to([0.5, 0.985]).to([0.5, 1.0]),
    };
    pen.lines
}

/// Draws in a box one unit wide and one unit high, then moved to the place of the digits.
#[derive(Default)]
struct Pen {
    at: Option<Point>,
    lines: Path,
}

impl Pen {
    fn to(mut self, [x, y]: Point) -> Self {
        let next = [DIGIT[0] + x * DIGIT[2], DIGIT[1] + y * DIGIT[3]];
        if let Some(last) = self.at.replace(next) {
            self.lines.push([last, next]);
        }
        self
    }

    /// Part of an ellipse, clockwise from the right, in degrees.
    fn arc(self, centre: Point, size: Point, from: f32, to: f32) -> Self {
        let steps = ((to - from).abs() / 15.0).ceil() as u16;
        (0..=steps).fold(self, |pen, step| {
            let angle = (from + (to - from) * f32::from(step) / f32::from(steps)).to_radians();
            pen.to([centre[0] + size[0] * angle.cos(), centre[1] + size[1] * angle.sin()])
        })
    }

    /// A Bézier curve from the last point.
    fn curve(self, a: Point, b: Point, end: Point) -> Self {
        const STEPS: u16 = 10;
        let start = self.at.unwrap_or_default();
        let start = [(start[0] - DIGIT[0]) / DIGIT[2], (start[1] - DIGIT[1]) / DIGIT[3]];
        (1..=STEPS).fold(self, |pen, step| {
            let t = f32::from(step) / f32::from(STEPS);
            let weights = [(1.0 - t).powi(3), 3.0 * t * (1.0 - t).powi(2), 3.0 * t * t * (1.0 - t), t.powi(3)];
            let sum = |axis: usize| [start, a, b, end].iter().zip(weights).map(|(p, w)| p[axis] * w).sum();
            pen.to([sum(0), sum(1)])
        })
    }
}

fn path_distance(path: &[[Point; 2]], p: Point) -> f32 {
    let nearest = path.iter().map(|&[a, b]| {
        let (along, to) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let part = (to[0] * along[0] + to[1] * along[1]) / (along[0] * along[0] + along[1] * along[1]);
        let part = part.clamp(0.0, 1.0);
        let (x, y) = (to[0] - along[0] * part, to[1] - along[1] * part);
        x * x + y * y
    });
    nearest.fold(f32::MAX, f32::min).sqrt()
}

/// Distance to a box with round corners, centred on the origin.
fn box_distance(p: Point, half: Point, radius: f32) -> f32 {
    let q = [p[0].abs() - half[0] + radius, p[1].abs() - half[1] + radius];
    q[0].max(q[1]).min(0.0) + length(q.map(|side| side.max(0.0))) - radius
}

fn length(p: Point) -> f32 {
    p[0].hypot(p[1])
}

/// Goes smoothly from 0 at `from` to 1 at `to`.
fn step(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Lays a color over another one.
fn over(under: Shade, [r, g, b]: [f32; 3], opacity: f32) -> Shade {
    let opacity = opacity.clamp(0.0, 1.0);
    let rest = 1.0 - opacity;
    let [red, green, blue, alpha] = under;
    [r * opacity + red * rest, g * opacity + green * rest, b * opacity + blue * rest, opacity + alpha * rest]
}
