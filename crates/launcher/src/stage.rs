//! What the pages are drawn with: colors, letters, lines and buttons.

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui;
use egui::epaint::{CubicBezierShape, Mesh, PathShape, TextShape, Vertex};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use sgp_engine::Image;

use crate::fonts;

pub const WHITE: Color32 = Color32::WHITE;
pub const INK: Color32 = Color32::from_rgb(43, 48, 120);
pub const ORANGE: Color32 = Color32::from_rgb(255, 154, 31);
pub const PEACH: Color32 = Color32::from_rgb(255, 217, 163);
/// How much is left of what is of no use for now.
pub const DIM: f32 = 0.45;
const UNDER_THE_MOUSE: Color32 = Color32::from_rgb(227, 229, 247);
/// The blue behind everything, from top to bottom.
const SKY: [(f32, [f32; 3]); 3] =
    [(0.0, [79.0, 85.0, 166.0]), (0.7, [94.0, 102.0, 184.0]), (1.0, [101.0, 109.0, 191.0])];
/// The size of the titles of the settings.
pub const TAB: f32 = 68.0;

pub fn pale(color: Color32, part: f32) -> Color32 {
    color.gamma_multiply(part)
}

pub fn texture(ctx: &egui::Context, name: &str, picture: &Image) -> TextureHandle {
    let size = [picture.width, picture.height];
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, &picture.pixels), options)
}

/// What the mouse and the keyboard do to a place.
#[derive(Clone, Copy, Default)]
pub struct Touch {
    pub is_clicked: bool,
    /// The mouse or the keyboard is on it.
    pub is_lit: bool,
    has_focus: bool,
}

impl From<Response> for Touch {
    fn from(response: Response) -> Self {
        let has_focus = response.has_focus();
        Self { is_clicked: response.clicked(), is_lit: response.hovered() || has_focus, has_focus }
    }
}

/// The texts of a picture, and their places.
pub type Written = Vec<(Rect, String)>;

/// The place where a page is drawn.
pub struct Stage<'a> {
    pub ui: &'a Ui,
    origin: Pos2,
    /// In a picture of the window, nothing answers. The texts and their places go here instead.
    written: Option<Rc<RefCell<Written>>>,
}

impl<'a> Stage<'a> {
    pub fn new(ui: &'a Ui, origin: Pos2) -> Self {
        Self { ui, origin, written: None }
    }

    pub fn picture(ui: &'a Ui) -> Self {
        Self { ui, origin: Pos2::ZERO, written: Some(Rc::default()) }
    }

    pub fn written(&self) -> Written {
        self.written.as_ref().map_or_default(|written| written.take())
    }

    pub fn is_a_picture(&self) -> bool {
        self.written.is_some()
    }

    /// The same page, somewhere else.
    pub fn moved(&self, by: Vec2) -> Stage<'a> {
        Stage { ui: self.ui, origin: self.origin + by, written: self.written.clone() }
    }

    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y)
    }

    pub fn placed(&self, place: Pos2) -> Pos2 {
        self.origin + place.to_vec2()
    }

    pub fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(width, height))
    }

    /// The left of a place on the page.
    pub fn x_of(&self, x: f32) -> f32 {
        x - self.origin.x
    }

    pub fn painter(&self) -> &Painter {
        self.ui.painter()
    }

    fn note(&self, place: Rect, text: &str) {
        if let Some(written) = &self.written {
            written.borrow_mut().push((place, text.to_owned()));
        }
    }

    pub fn width(&self, text: &str, font: &FontId) -> f32 {
        self.painter().layout_no_wrap(text.to_owned(), font.clone(), WHITE).size().x
    }

    /// The same font, smaller when a text is too long for its place, as a translation can be.
    pub fn fitting(&self, text: &str, font: FontId, width: f32) -> FontId {
        let long = self.width(text, &font);
        if long <= width { font } else { FontId::new((font.size * width / long).floor(), font.family) }
    }

    /// `side` is 0 when the text is on the right of `at`, and 1 when it is on its left. `tight` goes between the
    /// letters.
    pub fn write_aside(&self, at: Pos2, side: f32, tight: f32, text: &str, font: FontId, color: Color32) -> Rect {
        let format = TextFormat { font_id: font, color, extra_letter_spacing: tight, ..TextFormat::default() };
        let galley = self.painter().layout_job(LayoutJob::single_section(text.to_owned(), format));
        let place = Rect::from_min_size(at - vec2(galley.size().x * side, 0.0), galley.size());
        self.painter().galley(place.min, galley, color);
        self.note(place, text);
        place
    }

    pub fn write(&self, at: Pos2, text: &str, font: FontId, color: Color32) -> Rect {
        self.write_aside(at, 0.0, 0.0, text, font, color)
    }

    pub fn write_centered(&self, center: Pos2, text: &str, font: FontId, color: Color32) {
        let place = self.painter().text(center, Align2::CENTER_CENTER, text, font, color);
        self.note(place, text);
    }

    /// A sentence that ends on the right and goes up from `bottom`, on several lines if it must.
    pub fn write_up(&self, bottom: Pos2, width: f32, text: &str, font: FontId, color: Color32) {
        let mut job = LayoutJob::simple(text.to_owned(), font, color, width);
        job.halign = Align::RIGHT;
        for section in &mut job.sections {
            section.format.line_height = Some(20.0);
        }
        let galley = self.painter().layout_job(job);
        let size = galley.size();
        let place = Rect::from_min_size(bottom - size, size);
        self.painter().galley(bottom - vec2(0.0, size.y), galley, color);
        self.note(place, text);
    }

    /// A text that lies on its side, from bottom to top.
    pub fn write_upright(&self, center: Pos2, text: &str, font: FontId, color: Color32) {
        let galley = self.painter().layout_no_wrap(text.to_owned(), font, color);
        let corner = center + vec2(-galley.size().y, galley.size().x) / 2.0;
        self.painter().add(TextShape::new(corner, galley, color).with_angle(-std::f32::consts::FRAC_PI_2));
    }

    pub fn sky(&self, place: Rect) {
        const BANDS: u32 = 20;
        // It leans by 168 degrees.
        let (down, right) = (-168f32.to_radians().cos(), 168f32.to_radians().sin());
        let long = place.width() * right.abs() + place.height() * down.abs();
        let color = |at: Pos2| {
            let part = ((at - place.center()).dot(vec2(right, down)) / long + 0.5).clamp(0.0, 1.0);
            let (above, below) = if part < SKY[1].0 { (SKY[0], SKY[1]) } else { (SKY[1], SKY[2]) };
            let part = (part - above.0) / (below.0 - above.0);
            let [red, green, blue] = std::array::from_fn(|channel| {
                (above.1[channel] + (below.1[channel] - above.1[channel]) * part).round() as u8
            });
            Color32::from_rgb(red, green, blue)
        };
        let mut mesh = Mesh::default();
        for band in 0..=BANDS {
            let y = place.top() + place.height() * band as f32 / BANDS as f32;
            for x in [place.left(), place.right()] {
                mesh.colored_vertex(pos2(x, y), color(pos2(x, y)));
            }
        }
        strip(&mut mesh, BANDS);
        self.painter().add(mesh);
    }

    /// The blueprint. `opacity` changes along an axis that leans, so that the menu can be read over it.
    pub fn blueprint(&self, texture: &TextureHandle, place: Rect, opacity: impl Fn(f32) -> f32) {
        let (down, right) = (-100f32.to_radians().cos(), 100f32.to_radians().sin());
        let long = place.width() * right + place.height() * down;
        let mut mesh = Mesh::with_texture(texture.id());
        for part in [f32::NEG_INFINITY, 0.30, 0.52, f32::INFINITY] {
            for y in [place.top(), place.bottom()] {
                let x = place.center().x + ((part - 0.5) * long - (y - place.center().y) * down) / right;
                let at = pos2(x.clamp(place.left(), place.right()), y);
                let uv = ((at - place.min) / place.size()).to_pos2();
                mesh.vertices.push(Vertex { pos: at, uv, color: pale(WHITE, opacity(part.clamp(0.0, 1.0))) });
            }
        }
        strip(&mut mesh, 3);
        self.painter().add(mesh);
    }

    pub fn image(&self, texture: &TextureHandle, place: Rect, opacity: f32) {
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        self.painter().image(texture.id(), place, whole, pale(WHITE, opacity));
    }

    pub fn trace(&self, drawing: &str, place: impl Fn(Pos2) -> Pos2, stroke: Stroke) {
        for (points, is_closed) in lines(drawing, place) {
            let line = if is_closed { PathShape::closed_line } else { PathShape::line };
            self.painter().add(line(points, stroke));
        }
    }

    pub fn dashes(&self, from: Pos2, to: Pos2, stroke: Stroke) {
        let line = [self.placed(from), self.placed(to)];
        self.painter().extend(Shape::dashed_line_with_offset(&line, stroke, &[14.0, 3.0], &[5.0, 5.0], 0.0));
    }

    /// Fills the place between two curves.
    pub fn band(&self, above: &[Pos2], below: &[Pos2], color: Color32) {
        const STEPS: usize = 24;
        let mut mesh = Mesh::default();
        for step in 0..=STEPS {
            for line in [above, below] {
                mesh.colored_vertex(line[(step * (line.len() - 1) + STEPS / 2) / STEPS], color);
            }
        }
        strip(&mut mesh, STEPS as u32);
        self.painter().add(mesh);
    }

    /// A place that answers to a click. Screen readers say its name.
    pub fn touch(&self, place: Rect, name: &str, role: Role, selected: Option<bool>) -> Touch {
        if self.is_a_picture() {
            return Touch::default();
        }
        let response = self.ui.interact(place, self.ui.scope_id().with(name), Sense::click());
        response.widget_info(|| match selected {
            Some(is_selected) => WidgetInfo::selected(role, true, is_selected, name),
            None => WidgetInfo::labeled(role, true, name),
        });
        response.into()
    }

    /// Something to know, and not to click.
    pub fn say(&self, place: Rect, info: &WidgetInfo) {
        if self.is_a_picture() {
            return;
        }
        let id = self.ui.scope_id().with(&info.label);
        self.ui.interact(place, id, Sense::empty()).widget_info(|| info.clone());
    }

    fn outline(&self, touch: Touch, place: Rect) {
        if touch.has_focus {
            self.painter().rect_stroke(place.expand(3.0), 0.0, Stroke::new(3.0, ORANGE), StrokeKind::Outside);
        }
    }

    /// A line of a menu, with its bar on the left. Also gives its end.
    pub fn entry(&self, at: Pos2, name: &str, size: f32, width: f32, is_free: bool) -> (Touch, f32) {
        let painter = self.painter();
        let font = self.fitting(name, fonts::title(size), width);
        let written = painter.layout_no_wrap(name.to_owned(), font.clone(), WHITE).size();
        let is_large = size > 60.0;
        let (bar, gap, margin) = if is_large { (9.0, 28.0, 14.0) } else { (5.0, 20.0, 9.0) };
        let height = size * if is_large { 1.036 } else { 1.35 };
        let place = Rect::from_min_size(at, vec2(gap + written.x + 14.0, height));
        let touch = self.touch(place, name, Role::Button, None);
        let is_lit = is_free && touch.is_lit;
        let strength = if is_free { 1.0 } else { 0.55 };
        let color = if is_lit || is_large { ORANGE } else { WHITE };
        let bar = Rect::from_x_y_ranges(at.x..=at.x + bar, place.y_range().shrink(margin));
        painter.rect_filled(bar, 0.0, pale(color, strength));
        let tight = if is_large { -0.02 * size } else { 0.0 };
        let top = place.center().y - written.y / 2.0;
        let color = pale(if is_lit { PEACH } else { WHITE }, strength);
        self.write_aside(pos2(at.x + gap, top), 0.0, tight, name, font, color);
        self.outline(touch, place);
        (touch, place.right())
    }

    pub fn tab(&self, at: Pos2, name: &str, font: FontId, is_open: bool) -> (Touch, f32) {
        let tight = -0.02 * font.size;
        let width = self.width(name, &font) + tight * name.chars().count() as f32;
        let place = Rect::from_min_size(at, vec2(width, 74.8));
        let touch = self.touch(place, name, Role::RadioButton, Some(is_open));
        let strength = if is_open || touch.is_lit { 1.0 } else { 0.68 };
        // A smaller tab stays on the same line.
        let up = 6.0 - (TAB - font.size);
        self.write_aside(at - vec2(0.0, up), 0.0, tight, name, font, pale(WHITE, strength));
        if is_open {
            self.painter().rect_filled(Rect::from_min_size(place.left_bottom(), vec2(width, 5.0)), 0.0, ORANGE);
        }
        self.outline(touch, place);
        (touch, place.right())
    }

    /// A dial that turns while something is waited for.
    pub fn dial(&self, center: Pos2, radius: f32, name: &str) {
        let painter = self.painter();
        let place = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
        self.say(place, &WidgetInfo::labeled(Role::ProgressIndicator, true, name));
        // A small one has fewer lines, to stay sharp.
        let is_large = radius > 20.0;
        let lines: u16 = if is_large { 24 } else { 12 };
        if is_large {
            painter.circle_stroke(center, radius, Stroke::new(1.0, pale(WHITE, 0.55)));
            painter.circle_filled(center, 2.5, WHITE);
        }
        let turn = if self.is_a_picture() { 0.0 } else { (self.ui.input(|input| input.time) / 1.1).fract() as f32 };
        for number in 0..lines {
            let part = f32::from(number) / f32::from(lines);
            // The line that has just lit up is orange, then it fades.
            let glow = (1.0 - (turn - part).rem_euclid(1.0) / 0.7).max(0.0);
            let way = Vec2::angled(std::f32::consts::TAU * (part - 0.25));
            let color = egui::lerp(egui::Rgba::from(pale(WHITE, 0.35))..=egui::Rgba::from(ORANGE), glow);
            let (from, to) = match (is_large, number % 6) {
                (false, _) => (0.5, 1.0),
                (true, 0) => (0.46, 0.86),
                (true, _) => (0.61, 0.86),
            };
            let line = [center + way * radius * from, center + way * radius * to];
            painter.line_segment(line, Stroke::new(2.5f32.min(radius / 5.0), Color32::from(color)));
        }
        if !self.is_a_picture() {
            self.ui.ctx().request_repaint();
        }
    }

    /// A round arrow, to look again.
    pub fn arrow(&self, center: Pos2, name: &str) -> Touch {
        const RADIUS: f32 = 7.0;
        let place = Rect::from_center_size(center, Vec2::splat(30.0));
        let touch = self.touch(place, name, Role::Button, None);
        let color = if touch.is_lit { ORANGE } else { WHITE };
        let on_the_circle = |angle: f32| center + Vec2::angled(angle.to_radians()) * RADIUS;
        let arc = (0..=20).map(|step| on_the_circle(-20.0 + 290.0 * step as f32 / 20.0)).collect();
        self.painter().add(PathShape::line(arc, Stroke::new(2.0, color)));
        // The point is at the end of the circle, to the right.
        let end = on_the_circle(270.0) + vec2(1.0, 0.0);
        let point = vec![end + vec2(5.0, 0.0), end + vec2(-1.0, 4.5), end + vec2(-1.0, -4.5)];
        self.painter().add(PathShape::convex_polygon(point, color, Stroke::NONE));
        self.outline(touch, place);
        touch
    }

    /// A row of choices. Gives the one that was clicked just now. Dim when it is of no use.
    pub fn choices<T: Copy + PartialEq>(
        &self,
        mut at: Pos2,
        font: FontId,
        chosen: T,
        all: &[(&str, T)],
        is_useful: bool,
    ) -> Option<T> {
        const WIDTH: f32 = 470.0;
        const MARGINS: f32 = 34.0;
        let painter = self.painter();
        let together: String = all.iter().map(|(name, _)| *name).collect();
        let font = self.fitting(&together, font, WIDTH - MARGINS * all.len() as f32);
        let mut clicked = None;
        for &(name, value) in all {
            let place = Rect::from_min_size(at, vec2(self.width(name, &font) + MARGINS, 50.0));
            let is_chosen = value == chosen;
            let mut touch = Touch::default();
            let (ground, line, letters) = if is_useful {
                touch = self.touch(place, name, Role::RadioButton, Some(is_chosen));
                let ground = if is_chosen { WHITE } else { pale(WHITE, if touch.is_lit { 0.18 } else { 0.0 }) };
                (ground, WHITE, if is_chosen { INK } else { WHITE })
            } else {
                self.say(place, &WidgetInfo::selected(Role::RadioButton, false, is_chosen, name));
                (pale(WHITE, if is_chosen { 0.12 } else { 0.0 }), pale(WHITE, DIM), pale(WHITE, DIM))
            };
            painter.rect(place, 0.0, ground, Stroke::new(2.0, line), StrokeKind::Inside);
            self.write_centered(place.center(), name, font.clone(), letters);
            if touch.is_clicked {
                clicked = Some(value);
            }
            self.outline(touch, place);
            at.x = place.right() - 2.0;
        }
        clicked
    }

    /// A white sheet over the window, with a list. Someone who clicks elsewhere closes it.
    pub fn list(&self, mut at: Pos2, names: &[&str], chosen: Option<usize>, is_new: bool) -> Pick {
        const LINE: f32 = 26.0;
        let widths = names.iter().map(|name| self.width(name, &fonts::title(20.0)));
        let size = vec2(widths.fold(204.0, f32::max) + 32.0, LINE * names.len() as f32 + 12.0);
        at.x = at.x.min(self.ui.ctx().viewport_rect().right() - 16.0 - size.x);
        let place = Rect::from_min_size(at, size);
        let mut pick = Pick::Nothing;
        let area = egui::Area::new(egui::Id::unique("list")).order(egui::Order::Foreground);
        area.fixed_pos(at).fade_in(false).show(self.ui.ctx(), |ui| {
            ui.allocate_exact_size(size, Sense::click());
            let (stage, painter) = (Stage::new(ui, Pos2::ZERO), ui.painter());
            let color = Color32::from_rgba_unmultiplied(28, 31, 90, 136);
            let shadow = egui::Shadow { offset: [0, 12], blur: 26, spread: 0, color };
            let has_mouse = ui.rect_contains_pointer(place);
            painter.add(shadow.as_shape(place, 0.0));
            painter.rect_filled(place, 0.0, WHITE);
            for (number, name) in names.iter().enumerate() {
                let line = Rect::from_min_size(at + vec2(0.0, 6.0 + LINE * number as f32), vec2(size.x, LINE));
                let is_chosen = chosen == Some(number);
                let response = ui.interact(line, ui.scope_id().with((number, name)), Sense::click());
                response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_chosen, *name));
                if is_new && number == chosen.unwrap_or(names.len() - 1) {
                    response.request_focus();
                }
                if response.hovered() || (response.has_focus() && !has_mouse) {
                    painter.rect_filled(line, 0.0, UNDER_THE_MOUSE);
                }
                if is_chosen {
                    let bar = Rect::from_min_size(line.min + vec2(0.0, 2.0), vec2(6.0, LINE - 4.0));
                    painter.rect_filled(bar, 0.0, ORANGE);
                }
                stage.write(line.min + vec2(16.0, 0.0), name, fonts::title(20.0), INK);
                if response.clicked() {
                    pick = Pick::Line(number);
                }
            }
        });
        let is_outside = |at: Pos2| !place.contains(at);
        let is_elsewhere =
            self.ui.input(|input| input.pointer.any_pressed() && input.pointer.interact_pos().is_some_and(is_outside));
        if !is_new && is_elsewhere { Pick::Close } else { pick }
    }
}

/// What someone does with a list.
pub enum Pick {
    Nothing,
    Line(usize),
    Close,
}

/// Fills the place between two rows of points: they are in the mesh one after the other.
fn strip(mesh: &mut Mesh, steps: u32) {
    for step in 0..steps {
        let first = 2 * step;
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first + 1, first + 2, first + 3);
    }
}

/// Lines written as in an SVG drawing, in capital letters: M, L, H, V, C and Z.
pub fn lines(drawing: &str, place: impl Fn(Pos2) -> Pos2) -> Vec<(Vec<Pos2>, bool)> {
    let mut lines: Vec<(Vec<Pos2>, bool)> = Vec::new();
    let mut at = Pos2::ZERO;
    for (start, letter) in drawing.match_indices(|letter: char| letter.is_ascii_uppercase()) {
        let rest = &drawing[start + 1..];
        let rest = &rest[..rest.find(|letter: char| letter.is_ascii_uppercase()).unwrap_or(rest.len())];
        let numbers: Vec<f32> = rest.split_whitespace().filter_map(|number| number.parse().ok()).collect();
        if letter == "M" {
            lines.push((Vec::new(), false));
        }
        let Some((line, is_closed)) = lines.last_mut() else { continue };
        match (letter, numbers.as_slice()) {
            ("M" | "L", &[x, y]) => at = pos2(x, y),
            ("H", &[x]) => at.x = x,
            ("V", &[y]) => at.y = y,
            ("C", &[a, b, c, d, x, y]) => {
                let points = [at, pos2(a, b), pos2(c, d), pos2(x, y)];
                let curve = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::NONE);
                line.extend((1..16).map(|step| place(curve.sample(step as f32 / 16.0))));
                at = pos2(x, y);
            }
            _ => {
                *is_closed = true;
                continue;
            }
        }
        let point = place(at);
        if line.first() != Some(&point) {
            line.push(point);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_lines_of_a_drawing() {
        let seen = lines("M0 0H4V3L0 0ZM1 1C1 2 3 2 3 1", |at| at + vec2(1.0, 0.0));
        assert_eq!(seen[0], (vec![pos2(1.0, 0.0), pos2(5.0, 0.0), pos2(5.0, 3.0)], true));
        let (curve, is_closed) = &seen[1];
        assert_eq!((curve.len(), curve[0], curve[16], *is_closed), (17, pos2(2.0, 1.0), pos2(4.0, 1.0), false));
    }
}
