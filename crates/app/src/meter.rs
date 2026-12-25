//! The divergence meter: eight tubes that show how much of the game is translated.
//!
//! It only asks for new frames while something changes.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui::emath::GuiRounding;
use eframe::egui::epaint::{PathShape, PathStroke, RectShape};
use eframe::egui::{
    Color32, ColorImage, Context, CornerRadius, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2, pos2,
    vec2,
};

use crate::nixie::{self, Tube};
use crate::theme;

const TUBES: usize = 8;
/// Distance between two tubes, in widths of the glass.
const PITCH: f32 = 1.3;
const SMALLEST: f32 = 24.0;
const LARGEST: f32 = 140.0;
/// Room above the tubes, and on both sides.
const ABOVE: f32 = 8.0;
const SIDES: f32 = 12.0;
/// Light of the tubes when they are weak.
const WEAK: f32 = 0.4;

/// Time a digit stays lit while the meter looks for its value.
const FLICKER: f64 = 0.075;
/// The tubes find their digit one after the other.
const FIRST: f64 = 0.35;
const NEXT: f64 = 0.11;
/// A value that is nearly the same, after a text or two: the digits take the place of the others in this time.
const NEAR: f64 = 0.001;
const FADE: f64 = 0.15;

/// The world line where the story ends well, for the complete translations.
const STEINS_GATE: &str = "1.048596";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// Only the decimal point is on, to show that the meter waits.
    Standby,
    /// Translated part of the game, from 0 to 1.
    Value(f64),
    /// Work in progress: the digits run.
    Running,
}

impl Reading {
    /// Symbol of each tube.
    fn symbols(self) -> [Option<usize>; TUBES] {
        let text = match self {
            Self::Standby => return std::array::from_fn(|tube| (tube == 1).then_some(nixie::POINT)),
            Self::Running => return std::array::from_fn(|tube| Some(if tube == 1 { nixie::POINT } else { 0 })),
            Self::Value(share) if share >= 1.0 => STEINS_GATE.to_owned(),
            Self::Value(share) => format!("{:.6}", share.clamp(0.0, 0.999_999)),
        };
        let mut symbols =
            text.bytes().map(|byte| Some(if byte == b'.' { nixie::POINT } else { usize::from(byte - b'0') }));
        std::array::from_fn(|_| symbols.next().flatten())
    }
}

pub struct Meter {
    pictures: Option<Pictures>,
    /// Pictures being drawn, and their width.
    drawing: Option<(f32, Receiver<Tube>)>,
    reading: Reading,
    /// What the tubes showed before the last change.
    previous: Reading,
    changed: f64,
    /// Light of all the tubes, from 0 to 1.
    power: f32,
    /// The digits change at once, without looking for their value.
    is_calm: bool,
}

struct Pictures {
    width: f32,
    back: TextureHandle,
    symbols: Vec<TextureHandle>,
    front: TextureHandle,
    spill: TextureHandle,
    light: TextureHandle,
}

/// Symbols lit in a tube and their brightness: the new one, and the one that fades.
type Lit = [Option<(usize, f32)>; 2];

impl Meter {
    pub fn new() -> Self {
        let (reading, previous) = (Reading::Standby, Reading::Standby);
        Self { pictures: None, drawing: None, reading, previous, changed: f64::MIN, power: 1.0, is_calm: false }
    }

    /// Part of a socket that stands above the front of the case, in widths of the glass.
    pub const STAND: f32 = 0.34;

    /// Width of the glass of a tube, for a meter that takes at most this room.
    pub fn glass(width: f32, height: f32) -> f32 {
        let across = (width - 2.0 * SIDES) / (PITCH * (TUBES - 1) as f32 + 1.0);
        let high = (height - ABOVE) / (nixie::HEIGHT + Self::STAND);
        across.min(high).clamp(SMALLEST, LARGEST)
    }

    /// Height of the meter: the tubes and the top of the case.
    pub fn height(glass: f32) -> f32 {
        glass * (nixie::HEIGHT + Self::STAND) + ABOVE
    }

    /// Width of all the tubes.
    pub fn width(glass: f32) -> f32 {
        (PITCH * (TUBES - 1) as f32 + 1.0) * glass
    }

    /// Draws the tubes standing on the case, whose front starts at the bottom of `rect`.
    pub fn show(&mut self, painter: &Painter, rect: Rect, glass: f32, reading: Reading, is_weak: bool) {
        let ctx = painter.ctx().clone();
        let now = ctx.input(|input| input.time);
        self.is_calm = theme::is_calm(&ctx);
        // Digits that stand still would look like a value.
        let reading = if self.is_calm && reading == Reading::Running { Reading::Standby } else { reading };
        // They leave the light at once to what comes in front of them, and take it back slowly.
        let time = if is_weak { 0.0 } else { theme::time(&ctx, 0.15) };
        self.power = ctx.animate_value_with_time(Id::unique("tubes"), if is_weak { WEAK } else { 1.0 }, time);
        if reading != self.reading {
            self.previous = std::mem::replace(&mut self.reading, reading);
            self.changed = now;
        }
        self.update_pictures(&ctx, glass * ctx.pixels_per_point());
        let Some(pictures) = &self.pictures else { return };
        if self.is_moving(now) {
            // An installation leaves the computer to the work: half the pictures are enough.
            let is_running = self.reading == Reading::Running && now > self.changed + 1.0;
            ctx.request_repaint_after(if is_running { Duration::from_millis(33) } else { Duration::ZERO });
        }

        let lit: [Lit; TUBES] = std::array::from_fn(|tube| self.lit(tube, now));
        let total = lit.iter().map(brightness).sum::<f32>() / TUBES as f32;
        let left = rect.center().x - Self::width(glass) / 2.0;
        let bottom = rect.bottom() - 0.03 * glass;
        let top = bottom - (nixie::HEIGHT + 0.03) * glass;
        let image = |texture: &TextureHandle, rect: Rect, tint: Color32| {
            painter.image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        };
        let light = |centre, size: Vec2, strength: f32| {
            image(
                &pictures.light,
                Rect::from_center_size(centre, size),
                theme::GLOW.gamma_multiply(strength).additive(),
            );
        };

        // The wall catches the light, then the top of the case.
        light(pos2(rect.center().x, top + glass), vec2(glass * 15.0, glass * 5.0), 0.17 * total);
        let plate = Rect::from_min_max(pos2(rect.left(), rect.bottom() - Self::STAND * glass), rect.max);
        theme::vertical_gradient(painter, plate, theme::PLATE_BACK, theme::PLATE);
        painter.hline(plate.x_range(), plate.top(), (1.0, theme::PLATE_EDGE));
        let on_plate = painter.with_clip_rect(plate);
        for (tube, lit) in lit.iter().enumerate() {
            let centre = pos2(left + (PITCH * tube as f32 + 0.5) * glass, plate.center().y);
            let size = vec2(2.6, 0.62) * glass;
            let tint = theme::GLOW.gamma_multiply(0.42 * brightness(lit) * strength_of(lit)).additive();
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            on_plate.image(pictures.light.id(), Rect::from_center_size(centre, size), uv, tint);
        }

        for (tube, lit) in lit.iter().enumerate() {
            let origin = pos2(left + PITCH * tube as f32 * glass, top);
            let margin = vec2(nixie::MARGIN, nixie::MARGIN) * glass;
            let rect = Rect::from_min_size(origin - margin, vec2(1.0, nixie::HEIGHT) * glass + 2.0 * margin);
            image(&pictures.back, rect, Color32::WHITE);
            // Two digits that replace each other keep the color and the light of the tube: it must not flash.
            let whole = brightness(lit);
            for &(symbol, light) in lit.iter().flatten().filter(|(_, light)| *light > 0.0) {
                image(&pictures.symbols[symbol], rect, tint(whole).gamma_multiply(light / whole));
            }
            image(&pictures.front, rect, Color32::WHITE);
            image(&pictures.spill, rect, Color32::WHITE.gamma_multiply(brightness(lit) * strength_of(lit)));
        }
    }

    /// Whether the pictures of the tubes are there.
    #[cfg(test)]
    pub fn is_drawn(&self) -> bool {
        self.pictures.is_some() && self.drawing.is_none()
    }

    /// Light that falls on the front of the case, from its top edge.
    pub fn light_the_case(&self, painter: &Painter, edge: Rect, glass: f32) {
        let Some(pictures) = &self.pictures else { return };
        let now = painter.ctx().input(|input| input.time);
        let total = (0..TUBES).map(|tube| brightness(&self.lit(tube, now))).sum::<f32>() / TUBES as f32;
        let uv = Rect::from_min_max(pos2(0.0, 0.5), pos2(1.0, 1.0));
        let glow = |height: f32, strength: f32| {
            let rect =
                Rect::from_min_size(edge.min, vec2(edge.width(), height)).expand2(vec2(edge.width() * 0.05, 0.0));
            painter.image(pictures.light.id(), rect, uv, theme::GLOW.gamma_multiply(strength * total).additive());
        };
        glow(glass * 1.33, 0.10);
        glow(3.0, 0.55);
    }

    /// Light that the top of a panel of the case catches, under each of the tubes in the middle of `window`.
    pub fn light_a_panel(&self, painter: &Painter, panel: Rect, window: Rect, glass: f32) {
        const DEEP: f32 = 60.0;
        let Some(pictures) = &self.pictures else { return };
        let now = painter.ctx().input(|input| input.time);
        let lights: [(f32, f32); TUBES] = std::array::from_fn(|tube| {
            let lit = self.lit(tube, now);
            let centre = window.center().x + PITCH * (tube as f32 - (TUBES - 1) as f32 / 2.0) * glass;
            (centre, brightness(&lit) * strength_of(&lit))
        });
        let radius = f32::from(theme::PANEL);
        let corners = CornerRadius { nw: theme::PANEL, ne: theme::PANEL, sw: 0, se: 0 };
        let top = panel.with_max_y(panel.top() + DEEP);
        for (centre, light) in lights {
            // The picture ends in the dark, which goes on over the rest of the panel.
            let across = |x: f32| 0.5 + (x - centre) / (2.6 * glass);
            let uv = Rect::from_min_max(pos2(across(top.left()), 0.5), pos2(across(top.right()), 1.0));
            let tint = theme::GLOW.gamma_multiply(0.13 * light).additive();
            painter.add(RectShape::filled(top, corners, tint).with_texture(pictures.light.id(), uv));
        }

        // The edge, which turns away from the light in the corners. The line is inside of the panel.
        let pixel = 1.0 / painter.pixels_per_point();
        let line = panel.round_to_pixels(painter.pixels_per_point()).shrink(pixel / 2.0);
        let corner = |centre: f32, from: f32| {
            (0..=8).map(move |step| {
                let angle = (from + 90.0 * step as f32 / 8.0).to_radians();
                pos2(centre, line.top() + radius) + radius * vec2(angle.cos(), angle.sin())
            })
        };
        let (left, right) = (line.left() + radius, line.right() - radius);
        let steps = ((right - left) / 12.0).ceil().max(1.0);
        let straight = (1..steps as u32).map(|step| pos2(left + (right - left) * step as f32 / steps, line.top()));
        let points = corner(left, 180.0).chain(straight).chain(corner(right, 270.0)).collect();
        let color = move |_: Rect, at: Pos2| {
            let light =
                lights.iter().map(|(centre, light)| light * nixie::fade((at.x - centre).abs() / (0.85 * glass)));
            let turned = 1.0 - ((at.y - line.top()) / radius).clamp(0.0, 1.0);
            theme::GLOW.gamma_multiply(0.9 * light.sum::<f32>().min(1.0) * turned).additive()
        };
        painter.add(PathShape::line(points, PathStroke::new_uv(pixel, color)));
    }

    /// Whether the meter goes from a value to another one.
    fn is_a_value(&self) -> bool {
        matches!((self.previous, self.reading), (Reading::Value(_), Reading::Value(_)))
    }

    /// Whether it goes so little further that nobody has to see it look for the digits.
    fn is_a_small_step(&self) -> bool {
        matches!((self.previous, self.reading), (Reading::Value(old), Reading::Value(new)) if (new - old).abs() < NEAR)
    }

    fn is_moving(&self, now: f64) -> bool {
        self.reading == Reading::Running || !self.is_calm && now < self.changed + FIRST + NEXT * TUBES as f64
    }

    fn lit(&self, tube: usize, now: f64) -> Lit {
        self.at_full_power(tube, now).map(|lit| lit.map(|(symbol, light)| (symbol, light * self.power)))
    }

    fn at_full_power(&self, tube: usize, now: f64) -> Lit {
        let (from, to) = (self.previous.symbols()[tube], self.reading.symbols()[tube]);
        let since = now - self.changed;
        let settled = since - FIRST - NEXT * tube as f64;
        match (from, to) {
            _ if self.is_calm => [to.map(|symbol| (symbol, 1.0)), None],
            (_, None) => {
                [from.map(|symbol| (symbol, 1.0 - (since / 0.25) as f32)).filter(|(_, light)| *light > 0.0), None]
            }
            // The meter was waiting: each tube lights up with a flicker.
            (None, Some(symbol)) if self.reading != Reading::Running => {
                let since = since - 0.05 * tube as f64;
                let light = match since {
                    ..0.0 => 0.0,
                    ..0.05 => 0.6,
                    ..0.1 => 0.15,
                    ..0.25 => 0.4 + 4.0 * (since - 0.1) as f32,
                    _ => 1.0,
                };
                [Some((symbol, light)), None]
            }
            // The decimal point does not move.
            (Some(nixie::POINT), _) | (_, Some(nixie::POINT)) => [Some((nixie::POINT, 1.0)), None],
            (_, Some(symbol)) if self.reading != Reading::Running && settled >= 0.0 => [Some((symbol, 1.0)), None],
            // Between two values, only the digits that change have to look for the new one.
            (Some(old), Some(new)) if old == new && self.is_a_value() => [Some((new, 1.0)), None],
            // Someone is writing under the tubes: they do not call for the eye at each text.
            (Some(old), Some(new)) if self.is_a_small_step() => {
                let fresh = (since / FADE).clamp(0.0, 1.0) as f32;
                [Some((new, fresh)), Some((old, 1.0 - fresh))]
            }
            _ => {
                let turn = now / FLICKER + tube as f64 * 0.37;
                let fresh = ((turn.fract() / 0.4) as f32).min(1.0);
                let digit = |turn: f64| random(tube as u64, turn as u64);
                [Some((digit(turn), fresh)), Some((digit(turn - 1.0), 1.0 - fresh))]
            }
        }
    }

    /// Draws the pictures again when their size no longer suits, away from the window.
    fn update_pictures(&mut self, ctx: &Context, width: f32) {
        if let Some((width, drawing)) = &self.drawing {
            match drawing.try_recv() {
                Ok(tube) => {
                    self.pictures = Some(Pictures::load(ctx, *width, tube));
                    self.drawing = None;
                    // The tubes light up once they can be seen.
                    if self.previous == Reading::Standby && self.reading != Reading::Standby {
                        self.changed = ctx.input(|input| input.time);
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.drawing = None,
            }
        }
        let fits = |pictures: &Pictures| (0.8..=1.6).contains(&(pictures.width / width));
        if !self.pictures.as_ref().is_some_and(fits) {
            let (sender, receiver) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = sender.send(Tube::draw(width));
                ctx.request_repaint();
            });
            self.drawing = Some((width, receiver));
        }
    }
}

impl Pictures {
    fn load(ctx: &Context, width: f32, tube: Tube) -> Self {
        let load = |name: &str, image: ColorImage| ctx.load_texture(name, image, TextureOptions::LINEAR);
        Self {
            width,
            back: load("tube", tube.back),
            symbols: tube.symbols.into_iter().map(|symbol| load("symbol", symbol)).collect(),
            front: load("glass", tube.front),
            spill: load("socket", tube.spill),
            light: load("light", tube.light),
        }
    }
}

/// Color of the wires of a tube for its light: a weak wire is dark orange. The yellow would become green.
fn tint(light: f32) -> Color32 {
    let [red, green, blue] = [0.36, 1.24, 2.07].map(|fall| (light.powf(fall) * 255.0).round() as u8);
    Color32::from_rgb(red, green, blue)
}

/// How much light a tube gives, from 0 to 1.
fn brightness(lit: &Lit) -> f32 {
    lit.iter().flatten().map(|(_, light)| light).sum::<f32>().min(1.0)
}

/// The decimal point is much smaller than a digit, and so is its light.
fn strength_of(lit: &Lit) -> f32 {
    if matches!(lit[0], Some((nixie::POINT, _))) { 0.25 } else { 1.0 }
}

/// A digit that looks picked at random.
fn random(tube: u64, turn: u64) -> usize {
    let mut value = (turn << 8 | tube).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    value ^= value >> 29;
    (value.wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 40) as usize % 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_like_the_divergence_meter() {
        let read = |reading: Reading| -> String {
            let symbol = |symbol: Option<usize>| match symbol {
                None => ' ',
                Some(nixie::POINT) => '.',
                Some(digit) => char::from(b'0' + digit as u8),
            };
            reading.symbols().into_iter().map(symbol).collect()
        };
        assert_eq!(read(Reading::Standby), " .      ");
        assert_eq!(read(Reading::Value(0.0)), "0.000000");
        assert_eq!(read(Reading::Value(0.571_024_4)), "0.571024");
        assert_eq!(read(Reading::Value(0.999_999_9)), "0.999999");
        assert_eq!(read(Reading::Value(1.0)), "1.048596");
    }

    #[test]
    fn comes_to_rest() {
        let mut meter = Meter::new();
        meter.reading = Reading::Value(0.25);
        meter.previous = Reading::Value(0.0);
        meter.changed = 10.0;
        assert!(meter.is_moving(10.5));
        assert!(!meter.is_moving(12.0));
        assert_eq!(meter.lit(2, 12.0), [Some((2, 1.0)), None]);
        assert_eq!(meter.lit(0, 10.1), [Some((0, 1.0)), None], "this digit does not change");
        meter.reading = Reading::Value(0.000_05);
        assert_eq!(meter.lit(6, 10.2), [Some((5, 1.0)), Some((0, 0.0))], "a text more: the digit is already there");
        meter.reading = Reading::Value(0.25);
        meter.power = WEAK;
        assert_eq!(meter.lit(2, 12.0), [Some((2, WEAK)), None]);
        meter.reading = Reading::Running;
        assert!(meter.is_moving(1e6));
    }

    #[test]
    fn stays_calm() {
        let mut meter = Meter::new();
        (meter.previous, meter.reading, meter.changed) = (Reading::Standby, Reading::Value(0.25), 10.0);
        meter.is_calm = true;
        assert!(!meter.is_moving(10.0));
        assert_eq!(meter.lit(2, 10.0), [Some((2, 1.0)), None], "at once, without a flicker");
    }
}
