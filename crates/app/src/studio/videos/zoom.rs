//! The part of a video that shows, for someone who looks at it closely.

use eframe::egui::{CursorIcon, PointerButton, Rect, Response, Ui, Vec2, vec2};
use sgp_engine::videos::SCREEN;

use super::bar::at;
use super::frame::Frame;
use super::page::GAP;
use super::place::Point;
use crate::button::{self, Button};
use crate::studio::view::View;

/// How many times larger the video can be. A point of the window is then less than half a pixel of the game.
const MOST: f64 = 16.0;

pub(super) struct Zoom {
    /// How many times larger the video is than when all of it shows.
    by: f64,
    /// What is at the top left of the picture, on the screen of the game.
    start: Point,
    /// The mouse holds the video, and not something on it.
    is_held: bool,
}

impl Default for Zoom {
    fn default() -> Self {
        Self { by: 1.0, start: [0.0; 2], is_held: false }
    }
}

impl Zoom {
    pub fn is_close(&self) -> bool {
        self.by > 1.0
    }

    pub fn frame(&self, picture: Rect) -> Frame {
        let scale = f64::from(picture.width()) / SCREEN[0] * self.by;
        let [x, y] = self.start.map(|side| (side * scale) as f32);
        Frame { whole: Rect::from_min_size(picture.min - vec2(x, y), picture.size() * self.by as f32), seen: picture }
    }

    /// The left, the top, the right and the bottom of what shows, on the screen of the game.
    pub fn part(&self) -> [f64; 4] {
        let [x, y] = self.start;
        [x, y, x + SCREEN[0] / self.by, y + SCREEN[1] / self.by]
    }

    /// Where the zoom is between all of the video and the closest, from 0 to 1.
    pub fn share(&self) -> f64 {
        self.by.ln() / MOST.ln()
    }

    /// The middle of what shows stays there.
    pub fn set_share(&mut self, share: f64) {
        let [left, top, right, bottom] = self.part();
        self.zoom_to((share * MOST.ln()).exp(), [(left + right) / 2.0, (top + bottom) / 2.0]);
    }

    /// Changes the zoom around a place, which stays where it is on the window.
    fn zoom_to(&mut self, by: f64, around: Point) {
        /// Closer to all of the video than this is all of it.
        const LEAST: f64 = 1.01;
        let by = if by < LEAST { 1.0 } else { by.min(MOST) };
        let start = [0, 1].map(|axis| around[axis] - (around[axis] - self.start[axis]) * self.by / by);
        self.by = by;
        self.go_to(start);
    }

    /// The video goes with the mouse, by so many points of the window.
    fn slide(&mut self, frame: Frame, by: Vec2) {
        let by = [by.x, by.y].map(|side| f64::from(side) / frame.scale());
        self.go_to([0, 1].map(|axis| self.start[axis] - by[axis]));
    }

    /// Where the button that shows all of the video is, when it is there.
    pub fn way_back(&self, picture: Rect) -> Option<Rect> {
        let size = vec2(button::LEAST, button::HEIGHT);
        self.is_close().then(|| Rect::from_min_size(picture.right_top() + vec2(-GAP - size.x, GAP), size))
    }

    /// Nothing out of the video shows.
    fn go_to(&mut self, start: Point) {
        self.start = [0, 1].map(|axis| start[axis].clamp(0.0, SCREEN[axis] * (1.0 - 1.0 / self.by)));
    }
}

impl View<'_> {
    /// The wheel zooms with Ctrl. Then it goes along the video, like the middle button, and like the other one where
    /// there is nothing to take.
    pub(super) fn move_the_video(&mut self, ui: &Ui, response: &Response, frame: Frame) {
        let is_taken = self.studio.videos.is_something_held();
        let zoom = &mut self.studio.videos.zoom;
        let was = (zoom.by, zoom.start);
        if let Some(mouse) = response.hover_pos() {
            let (scroll, by) = ui.input(|input| (input.smooth_scroll_delta(), f64::from(input.zoom_delta())));
            if by != 1.0 {
                zoom.zoom_to(zoom.by * by, frame.on_the_screen(mouse));
            } else {
                zoom.slide(frame, scroll);
            }
        }
        let (is_pressed, is_down) = ui.input(|input| (input.pointer.primary_pressed(), input.pointer.primary_down()));
        zoom.is_held = is_down && (zoom.is_held || is_pressed && response.contains_pointer()) && !is_taken;
        if response.dragged_by(PointerButton::Middle) || zoom.is_held && response.dragged_by(PointerButton::Primary) {
            zoom.slide(frame, response.drag_delta());
            if zoom.is_close() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
        }
        if (zoom.by, zoom.start) != was {
            ui.ctx().request_repaint();
        }
    }

    /// The button that shows all of the video again. It is over the picture as long as it does something.
    pub(super) fn way_back(&mut self, ui: &mut Ui, picture: Rect) {
        let t = self.t;
        let Some(place) = self.studio.videos.zoom.way_back(picture) else { return };
        let words = t.speed_of((self.studio.videos.zoom.by * 10.0).round() / 10.0);
        let button = Button::new(&words).help(t.all_of_the_video());
        if at(ui, place, "all of the video", |ui| ui.add(button)).clicked() {
            self.studio.videos.zoom = Zoom::default();
        }
    }
}
