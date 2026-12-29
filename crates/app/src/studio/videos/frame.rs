//! Where the screen of the game is on the window, and what the tools draw over the picture of a video.

use std::f32::consts::TAU;

use eframe::egui::{
    Color32, CursorIcon, Id, LayerId, Mesh, Modifiers, Order, Pos2, Rect, Shape, Stroke, StrokeKind, TextureId, Ui,
    Vec2, pos2, vec2,
};
use eframe::epaint::Vertex;
use sgp_engine::videos::SCREEN;

use super::place::Point;
use crate::theme;

/// How far the mouse goes before it moves something.
const LEAST: f32 = 4.0;
/// The handle that turns something, and how far it is from it.
const HANDLE: f32 = 6.5;
const STEM: f32 = 24.0;

/// From the picture of the window to the screen of the game.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    /// Where all of the video would be on the window.
    pub whole: Rect,
    /// The part of it that shows.
    pub seen: Rect,
}

impl Frame {
    /// Points of the window for a pixel of the screen of the game.
    pub fn scale(self) -> f64 {
        f64::from(self.whole.width()) / SCREEN[0]
    }

    pub fn on_the_window(self, [x, y]: Point) -> Pos2 {
        self.whole.min + vec2((x * self.scale()) as f32, (y * self.scale()) as f32)
    }

    pub fn on_the_screen(self, place: Pos2) -> Point {
        let from = place - self.whole.min;
        [f64::from(from.x) / self.scale(), f64::from(from.y) / self.scale()]
    }

    /// A few words in a corner of the picture, over it.
    pub fn tell(self, ui: &Ui, words: &str) {
        let words = ui.painter().layout_job(theme::small_figures(ui, words, theme::CORE));
        let place = Rect::from_min_size(self.seen.min + vec2(8.0, 8.0), words.size() + vec2(16.0, 6.0));
        ui.painter().rect_filled(place, 6, theme::WALL_TOP.gamma_multiply(0.86));
        ui.painter().galley(place.min + vec2(8.0, 3.0), words, theme::CORE);
    }

    /// What is around a place of the video, larger, next to the mouse. A cross is on the place.
    pub fn enlarge(self, ui: &Ui, video: TextureId, mouse: Pos2) {
        const RADIUS: f32 = 62.0;
        /// Between the mouse and the glass.
        const AWAY: f32 = 18.0;
        const SIDES: u32 = 64;
        /// Points for a pixel of the screen, at least.
        const LEAST: f64 = 3.0;
        // The video is already as large as in the glass.
        if self.scale() >= LEAST {
            return;
        }
        let [x, y] = self.on_the_screen(mouse);
        let by = LEAST.max(3.0 * self.scale());
        // On the side where there is room for it.
        let side = |place: f32, end: f32| if place + AWAY + 2.0 * RADIUS > end { -1.0 } else { 1.0 };
        let window = ui.ctx().content_rect();
        let away = vec2(side(mouse.x, window.right()), -side(-mouse.y, -window.top())) * (AWAY + RADIUS);
        let middle = mouse + away;
        let mut glass = Mesh::with_texture(video);
        let mut corner = |by_x: f32, by_y: f32| {
            let uv = [x + f64::from(by_x) / by, y + f64::from(by_y) / by];
            let uv = pos2((uv[0] / SCREEN[0]) as f32, (uv[1] / SCREEN[1]) as f32);
            glass.vertices.push(Vertex { pos: middle + vec2(by_x, by_y), uv, color: Color32::WHITE });
        };
        corner(0.0, 0.0);
        for side in 0..SIDES {
            let (sin, cos) = (TAU * side as f32 / SIDES as f32).sin_cos();
            corner(RADIUS * cos, RADIUS * sin);
        }
        (0..SIDES).for_each(|side| glass.add_triangle(0, 1 + side, 1 + (side + 1) % SIDES));
        // Over the panels too: the place can be close to an edge of the picture.
        let painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("glass")));
        painter.circle_filled(middle, RADIUS, Color32::BLACK);
        painter.add(Shape::mesh(glass));
        for (width, color) in [(3.0, theme::WALL_TOP), (1.0, theme::CORE)] {
            for way in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
                for (from, to) in [(-14.0, -3.0), (3.0, 14.0)] {
                    painter.line_segment([middle + way * from, middle + way * to], Stroke::new(width, color));
                }
            }
        }
        painter.circle_stroke(middle, RADIUS, Stroke::new(4.0, theme::WALL_TOP));
        painter.circle_stroke(middle, RADIUS, Stroke::new(2.0, theme::HOT));
    }
}

/// Something of a line as it is on the window: top left, top right, bottom right and bottom left, before it turned.
#[derive(Clone, Copy)]
pub(super) struct Outline(pub [Pos2; 4]);

impl Outline {
    /// The same with some room around it.
    pub fn around(self, [across, down]: [f32; 2]) -> Self {
        let [a, b, c, d] = self.0;
        let along = (b - a).normalized() * across;
        let side = (d - a).normalized() * down;
        Self([a - along - side, b + along - side, c + along + side, d - along + side])
    }

    /// Whether a place of the window is inside.
    pub fn holds(&self, place: Pos2) -> bool {
        let turns: [f32; 4] = std::array::from_fn(|at| {
            let (from, to) = (self.0[at], self.0[(at + 1) % 4]);
            (to - from).x * (place - from).y - (to - from).y * (place - from).x
        });
        turns.iter().all(|&turn| turn >= 0.0) || turns.iter().all(|&turn| turn <= 0.0)
    }

    pub fn draw(&self, ui: &Ui, color: Color32) {
        let [a, b, c, d] = self.0;
        ui.painter().extend(Shape::dashed_line(&[a, b, c, d, a], Stroke::new(1.0, color), 5.0, 4.0));
    }

    /// Where the handle is, and where its stem starts. It goes under what has no room above.
    pub fn end_of_the_handle(&self, picture: Rect) -> [Pos2; 2] {
        let [a, b, c, d] = self.0;
        let up = (a - d).normalized() * (STEM + HANDLE);
        let (above, under) = (a.lerp(b, 0.5), d.lerp(c, 0.5));
        if picture.shrink(HANDLE).contains(above + up) { [above + up, above] } else { [under - up, under] }
    }

    pub fn draw_the_handle(&self, ui: &Ui, picture: Rect) {
        let [end, start] = self.end_of_the_handle(picture);
        ui.painter().line_segment([start, end], Stroke::new(1.0, theme::HOT));
        ui.painter().circle(end, HANDLE, theme::TEXT, Stroke::new(1.5, theme::WALL_TOP));
    }

    /// Whether a place of the window is on the handle, or between it and the rest.
    pub fn has_the_handle(&self, picture: Rect, mouse: Pos2) -> [bool; 2] {
        let [end, start] = self.end_of_the_handle(picture);
        [mouse.distance(end) < 2.0 * HANDLE, distance_to(mouse, [start, end]) < 2.0 * HANDLE]
    }
}

/// Whether the mouse has moved what it took at a place. A click moves nothing.
pub(super) fn is_far(mouse: Pos2, from: Pos2) -> bool {
    mouse.distance(from) >= LEAST
}

/// How far a place is from a line between two others.
pub(super) fn distance_to(place: Pos2, [start, end]: [Pos2; 2]) -> f32 {
    let along = (end - start).length_sq().max(1e-6);
    let share = ((place - start).dot(end - start) / along).clamp(0.0, 1.0);
    place.distance(start.lerp(end, share))
}

/// A small square that the mouse can take.
pub(super) fn grip(ui: &Ui, place: Pos2, is_current: bool) {
    let color = if is_current { theme::HOT } else { theme::TEXT };
    let square = Rect::from_center_size(place, Vec2::splat(10.0));
    ui.painter().rect(square, 3, color, Stroke::new(1.5, theme::WALL_TOP), StrokeKind::Middle);
}

/// The cursor that stretches something along a direction of the window.
pub(super) fn stretches(along: Vec2) -> CursorIcon {
    let quarter = (along.angle().to_degrees().rem_euclid(180.0) / 45.0).round() as i32 % 4;
    [CursorIcon::ResizeHorizontal, CursorIcon::ResizeNwSe, CursorIcon::ResizeVertical, CursorIcon::ResizeNeSw]
        [quarter as usize]
}

/// The angle of a place seen from another one. Straight up is 0, and it goes clockwise.
pub(super) fn angle_from(middle: Point, [x, y]: Point) -> f64 {
    (y - middle[1]).atan2(x - middle[0]).to_degrees() + 90.0
}

/// A place once it has turned around another one.
pub(super) fn turned([x, y]: Point, middle: Point, angle: f64) -> Point {
    let (sin, cos) = angle.to_radians().sin_cos();
    let [x, y] = [x - middle[0], y - middle[1]];
    [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos]
}

/// The same angle between -180 and 180 degrees.
pub(super) fn half(angle: f64) -> f64 {
    let angle = (angle + 180.0).rem_euclid(360.0) - 180.0;
    if angle == -180.0 { 180.0 } else { angle }
}

/// A whole number of degrees. What is nearly straight becomes straight, and Shift goes 15 degrees at a time.
pub(super) fn straightened(angle: f64, modifiers: Modifiers) -> f64 {
    const CLOSE: f64 = 2.5;
    let quarter = (angle / 90.0).round() * 90.0;
    match modifiers {
        _ if modifiers.shift => (angle / 15.0).round() * 15.0,
        _ if !modifiers.alt && (angle - quarter).abs() < CLOSE => quarter,
        _ => angle.round(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_become_whole() {
        let none = Modifiers::NONE;
        assert_eq!([1.0, 3.4, 88.0, -178.2].map(|angle| straightened(angle, none)), [0.0, 3.0, 90.0, -180.0]);
        assert_eq!(straightened(1.2, Modifiers::ALT), 1.0);
        assert_eq!(straightened(20.0, Modifiers::SHIFT), 15.0);
        assert_eq!([190.0, -180.0, 360.0].map(half), [-170.0, 180.0, 0.0]);
    }

    #[test]
    fn places_turn_clockwise() {
        let [x, y] = turned([10.0, 0.0], [0.0, 0.0], 90.0);
        assert!(x.abs() < 1e-9 && (y - 10.0).abs() < 1e-9, "{x} {y}");
        assert_eq!([[0.0, -5.0], [5.0, 0.0], [0.0, 5.0]].map(|place| angle_from([0.0; 2], place)), [0.0, 90.0, 180.0]);
    }

    #[test]
    fn the_window_and_the_screen_agree() {
        let picture = Rect::from_min_size(pos2(10.0, 20.0), vec2(480.0, 270.0));
        let frame = Frame { whole: picture, seen: picture };
        assert_eq!(frame.on_the_window([960.0, 540.0]), pos2(250.0, 155.0));
        assert_eq!(frame.on_the_screen(pos2(250.0, 155.0)), [960.0, 540.0]);
    }

    #[test]
    fn the_cursor_goes_along_what_it_stretches() {
        let ways = [vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, -1.0), vec2(-1.0, 1.0), vec2(-1.0, 0.05)];
        assert_eq!(
            ways.map(stretches),
            [
                CursorIcon::ResizeHorizontal,
                CursorIcon::ResizeNwSe,
                CursorIcon::ResizeVertical,
                CursorIcon::ResizeNeSw,
                CursorIcon::ResizeHorizontal
            ]
        );
    }
}
