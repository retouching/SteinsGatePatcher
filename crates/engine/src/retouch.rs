//! Takes words out of a picture, and writes others in their place.

use ab_glyph::{Font, FontArc, GlyphId, OutlineCurve, OutlinedGlyph, Point, PxScale, ScaleFont, point};
use serde::Deserialize;

use crate::image::{Area, Image, blend};

/// The fonts closest to those of the pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Face {
    Serif,
    SerifLight,
    SerifBold,
    SerifItalic,
    Sans,
    SansBold,
    SansBlackItalic,
}

impl Face {
    pub fn font(self) -> FontArc {
        let data: &[u8] = match self {
            Self::Serif => include_bytes!("../assets/fonts/serif.ttf"),
            Self::SerifLight => include_bytes!("../assets/fonts/serif-light.ttf"),
            Self::SerifBold => include_bytes!("../assets/fonts/serif-bold.ttf"),
            Self::SerifItalic => include_bytes!("../assets/fonts/serif-italic.ttf"),
            Self::Sans => include_bytes!("../assets/fonts/sans.ttf"),
            Self::SansBold => include_bytes!("../assets/fonts/sans-bold.ttf"),
            Self::SansBlackItalic => include_bytes!("../assets/fonts/sans-black-italic.ttf"),
        };
        FontArc::try_from_slice(data).expect("the fonts of the program are valid")
    }
}

/// How some words look.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub face: Face,
    pub color: [u8; 3],
    /// Color of the bottom of the letters, when it is not the same.
    pub bottom: Option<[u8; 3]>,
    pub halo: Option<Halo>,
    /// Width of the letters, compared with those of the font.
    #[serde(default = "natural")]
    pub stretch: f32,
    /// The letters stand on a line of the picture, which stays.
    #[serde(default)]
    pub on_line: bool,
    /// What is under the letters changes from one row to the next, much more than along a row.
    #[serde(default)]
    pub in_rows: bool,
}

fn natural() -> f32 {
    1.0
}

impl Look {
    /// How far the words can go around their room, with what surrounds them.
    pub fn reach(&self) -> i32 {
        /// The sides of the letters rarely fall on whole pixels.
        const MARGIN: i32 = 4;
        self.halo.as_ref().map_or(0, Halo::reach) + MARGIN
    }
}

/// A glow or a shadow under the letters.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Halo {
    pub color: [u8; 3],
    /// How far it spreads, in pixels.
    pub blur: usize,
    #[serde(default)]
    pub shift: [i32; 2],
    /// 1 for a shadow as opaque as the letters.
    pub strength: f32,
}

impl Halo {
    /// How far it goes around the letters.
    fn reach(&self) -> i32 {
        self.blur as i32 * 2 + self.shift[0].abs().max(self.shift[1].abs())
    }

    /// How far it is easily seen.
    fn edge(&self) -> usize {
        self.blur + self.shift[0].abs().max(self.shift[1].abs()) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Place of some words in a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// The capitals of the official words. The letters stand on its bottom.
    pub at: Area,
    /// What to erase: the same, unless the official words are not in the Latin alphabet. There may be nothing.
    pub ink: Option<Area>,
    /// Where the words can go.
    pub room: Area,
    pub align: Align,
}

/// Fills each row of an area with what is at its two ends.
fn erase_rows(picture: &mut Image, area: Area) {
    /// Width of the ends, in pixels: the letters are a bit further.
    const END: usize = 4;
    let (left, length) = (area.0 as usize * 4, area.width() * 4);
    let ends = END.min(area.width() / 2);
    for row in picture.pixels.chunks_exact_mut(picture.width * 4).take(area.3 as usize).skip(area.1 as usize) {
        let row = &mut row[left..left + length];
        let mean = |pixels: &[u8], channel: usize| {
            pixels.iter().skip(channel).step_by(4).map(|&value| f32::from(value)).sum::<f32>() / ends as f32
        };
        let sides = [&row[..ends * 4], &row[length - ends * 4..]].map(|side| [0, 1, 2, 3].map(|at| mean(side, at)));
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let share = x as f32 / (area.width() - 1) as f32;
            *pixel = std::array::from_fn(|at| (sides[0][at] + (sides[1][at] - sides[0][at]) * share).round() as u8);
        }
    }
}

/// Takes the official words away. What was under the letters is worked out from what is around them. The image is a
/// part of the picture that has all the room of the words, and `corner` is the place of this part.
pub fn erase(picture: &mut Image, corner: (i32, i32), place: &Place, look: &Look) {
    let Some(old) = place.ink else { return };
    let [old, room] = [old, place.room].map(|area| area.moved(-corner.0, -corner.1));
    let margin = look.halo.as_ref().map_or(0, Halo::edge) + 2;
    let mut words = old.grown(margin as i32 + 3);
    if look.on_line {
        words.3 = old.3;
    } else {
        // The tails of some letters.
        words.3 += old.height() as i32 / 2;
    }
    let area = words.shared(room).shared(picture.area());
    let size @ (width, height) = (area.width(), area.height());
    if width < 3 || height < 3 {
        return;
    }
    let part = picture.part(area);
    let pixels = part.pixels.as_chunks::<4>().0;
    let on_edge =
        |at: usize| at.is_multiple_of(width) || at % width == width - 1 || at < width || at >= width * (height - 1);
    let edge: Vec<_> = (0..pixels.len()).filter(|&at| on_edge(at)).collect();
    if look.in_rows {
        erase_rows(picture, area);
        return;
    }
    let is_transparent = edge.iter().filter(|&&at| pixels[at][3] < 8).count() * 10 > edge.len() * 9;
    let erased = if is_transparent {
        vec![0; pixels.len() * 4]
    } else {
        let letters = ink(pixels, size, look, old.moved(-area.0, -area.1));
        // In a small room, the halo leaves nothing to start from: a part of it stays.
        let holes = (0..=margin).rev().map(|margin| spread(&letters, size, margin, f32::max));
        let enough = pixels.len() as f32 * 0.9;
        let holes = holes.into_iter().find(|holes| holes.iter().sum::<f32>() < enough).unwrap_or(letters.clone());
        fill(pixels, &holes.iter().map(|&hole| hole > 0.5).collect::<Vec<_>>(), size)
    };
    for (y, row) in erased.chunks_exact(width * 4).enumerate() {
        let at = ((area.1 as usize + y) * picture.width + area.0 as usize) * 4;
        picture.pixels[at..at + row.len()].copy_from_slice(row);
    }
}

/// The pixels that belong to the letters: 1 there, 0 elsewhere.
fn ink(pixels: &[[u8; 4]], size @ (width, height): (usize, usize), look: &Look, letters: Area) -> Vec<f32> {
    let radius = (letters.height() / 5).max(3);
    let channel = |at: usize| -> Vec<f32> { pixels.iter().map(|pixel| f32::from(pixel[at]) / 255.0).collect() };
    // Whatever is thinner than the radius disappears: what is left is the background.
    let without_light = |values: &[f32]| spread(&spread(values, size, radius, f32::min), size, radius, f32::max);
    let without_dark = |values: &[f32]| spread(&spread(values, size, radius, f32::max), size, radius, f32::min);
    let bottom = look.bottom.unwrap_or(look.color);
    let behind: [Vec<f32>; 3] = std::array::from_fn(|at| {
        let values = channel(at);
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        let ink = (f32::from(look.color[at]) + f32::from(bottom[at])) / 510.0;
        if ink > mean { without_light(&values) } else { without_dark(&values) }
    });
    let opacity = without_light(&channel(3));
    // How much of each pixel is covered by the letters.
    let covered = |(at, pixel): (usize, &[u8; 4])| {
        let down = (((at / width) as f32 - letters.1 as f32) / letters.height() as f32).clamp(0.0, 1.0);
        let (mut along, mut whole) = (0.0, 0.0);
        for channel in 0..3 {
            let ink = f32::from(look.color[channel]) * (1.0 - down) + f32::from(bottom[channel]) * down;
            let way = ink / 255.0 - behind[channel][at];
            along += (f32::from(pixel[channel]) / 255.0 - behind[channel][at]) * way;
            whole += way * way;
        }
        let color = if whole < 0.02 { 0.0 } else { along / whole };
        let way = 1.0 - opacity[at];
        color.max(if way < 0.1 { 0.0 } else { (f32::from(pixel[3]) / 255.0 - opacity[at]) / way })
    };
    let covered: Vec<_> = pixels.iter().enumerate().map(covered).collect();
    // The thin strokes of a letter are paler, and touch the others. Elsewhere, it is the background.
    let sure: Vec<_> = covered.iter().map(|&covered| if covered > 0.6 { 1.0 } else { 0.0 }).collect();
    let near = spread(&sure, size, radius, f32::max);
    let mut ink: Vec<_> = covered.iter().zip(near).map(|(&covered, near)| covered > 0.25 && near > 0.5).collect();
    // Some letters go a bit above the capitals.
    let above = (letters.height() as i32 / 8).max(2);
    let is_beside = |at: usize| {
        let (x, y) = ((at % width) as i32, (at / width) as i32);
        y >= letters.1 - above && (letters.0 - 2..letters.2 + 2).contains(&x)
    };
    (0..ink.len()).for_each(|at| ink[at] &= is_beside(at));
    // Under the line, only what comes from a letter belongs to it.
    for y in (letters.3 + 2).max(1) as usize..height {
        let row = y * width;
        let mut tails: Vec<_> = (0..width)
            .map(|x| {
                ink[row + x] && ink[row - width + x.saturating_sub(1)..(row - width + x + 2).min(row)].contains(&true)
            })
            .collect();
        (1..width).for_each(|x| tails[x] |= tails[x - 1] && ink[row + x]);
        (1..width).rev().for_each(|x| tails[x - 1] |= tails[x] && ink[row + x - 1]);
        ink[row..row + width].copy_from_slice(&tails);
    }
    ink.into_iter().map(|ink| if ink { 1.0 } else { 0.0 }).collect()
}

/// The lowest or highest value around each pixel, up to a distance.
fn spread(values: &[f32], (width, height): (usize, usize), radius: usize, pick: fn(f32, f32) -> f32) -> Vec<f32> {
    let line = |values: &[f32], start: usize, step: usize, length: usize, out: &mut [f32]| {
        for at in 0..length {
            let near = at.saturating_sub(radius)..(at + radius + 1).min(length);
            out[start + at * step] =
                near.map(|near| values[start + near * step]).reduce(pick).unwrap_or(values[start + at * step]);
        }
    };
    let mut across = values.to_vec();
    (0..height).for_each(|y| line(values, y * width, 1, width, &mut across));
    let mut out = across.clone();
    (0..width).for_each(|x| line(&across, x, width, height, &mut out));
    out
}

/// Fills the holes with what is around them.
fn fill(pixels: &[[u8; 4]], holes: &[bool], (width, height): (usize, usize)) -> Vec<u8> {
    const ROUNDS: usize = 60;
    /// Each round goes a bit further than the mean of what is around: it takes fewer of them.
    const PUSH: f32 = 1.6;
    // Colors count as much as they are opaque.
    let mut values: Vec<[f32; 4]> = pixels
        .iter()
        .map(|&[r, g, b, a]| {
            let alpha = f32::from(a) / 255.0;
            [f32::from(r) * alpha, f32::from(g) * alpha, f32::from(b) * alpha, f32::from(a)]
        })
        .collect();
    let sides = sides(&values, holes, width);

    // First what is found by going straight to each side, the closest counting the most.
    let mut found = vec![([0f32; 4], 0f32); holes.len()];
    let mut look = |line: &mut dyn Iterator<Item = usize>, weight: f32| {
        let mut last = None;
        for at in line {
            if !holes[at] {
                last = Some((values[at], 1.0));
            } else if let Some((value, distance)) = &mut last {
                let share = weight / *distance;
                (0..4).for_each(|channel| found[at].0[channel] += value[channel] * share);
                found[at].1 += share;
                *distance += 1.0;
            }
        }
    };
    for y in 0..height {
        look(&mut (y * width..(y + 1) * width), sides);
        look(&mut (y * width..(y + 1) * width).rev(), sides);
    }
    for x in 0..width {
        look(&mut (0..height).map(|y| y * width + x), 1.0);
        look(&mut (0..height).rev().map(|y| y * width + x), 1.0);
    }
    let list: Vec<_> = (0..holes.len()).filter(|&at| holes[at]).collect();
    for &at in &list {
        let (sum, weight) = found[at];
        values[at] = sum.map(|sum| sum / weight.max(f32::MIN_POSITIVE));
    }

    // Then each pixel comes closer to its neighbors.
    for _ in 0..ROUNDS {
        for &at in &list {
            // What is outside of the area is taken for the same as the edge.
            let (x, y) = (at % width, at / width);
            let before = values[if x > 0 { at - 1 } else { at + 1 }];
            let after = values[if x + 1 < width { at + 1 } else { at - 1 }];
            let above = values[if y > 0 { at - width } else { at + width }];
            let below = values[if y + 1 < height { at + width } else { at - width }];
            for (channel, value) in values[at].iter_mut().enumerate() {
                let mean = ((before[channel] + after[channel]) * sides + above[channel] + below[channel])
                    / (2.0 * sides + 2.0);
                *value += (mean - *value) * PUSH;
            }
        }
    }
    let back = |(at, value): (usize, &[f32; 4])| {
        if !holes[at] {
            return pixels[at];
        }
        let alpha = value[3].clamp(0.0, 255.0);
        let color = |channel: usize| (value[channel] * 255.0 / alpha.max(1.0)).round().clamp(0.0, 255.0) as u8;
        [color(0), color(1), color(2), alpha.round() as u8]
    };
    values.iter().enumerate().flat_map(back).collect()
}

/// How much more a pixel looks like those beside it than like those above and below. Many backgrounds
/// have lines from one side to the other.
fn sides(values: &[[f32; 4]], holes: &[bool], width: usize) -> f32 {
    let change = |step: usize| {
        let pairs = (step..values.len()).filter(|&at| !holes[at] && !holes[at - step]);
        let pairs = pairs.filter(|at| step > 1 || at % width != 0);
        let (sum, count) = pairs.fold((0.0, 0.0), |(sum, count): (f32, f32), at| {
            let change: f32 = values[at].iter().zip(values[at - step]).map(|(a, b)| (a - b).abs()).sum();
            (sum + change, count + 1.0)
        });
        sum / count.max(1.0) + 0.05
    };
    (change(width) / change(1)).clamp(1.0, 1000.0)
}

/// Letters narrower than this are hard to read: below, they get smaller instead.
const NARROWEST: f32 = 0.72;
/// The same for the height of the accents of the capitals, and of the tails under the line.
const FLATTEST: [f32; 2] = [0.65, 0.4];

/// Writes words, as large as the official ones if there is room for them. The image is a part of the picture, and
/// `corner` is its place.
pub fn write(picture: &mut Image, corner: (i32, i32), place: &Place, look: &Look, text: &str, font: &FontArc) {
    let line = Line::fitted(place, look, text, font);
    let ink = line.ink(font);
    line.draw(font, picture, corner, ink.start(place), look);
}

/// Where the words go, as high as the official ones.
pub fn area(place: &Place, look: &Look, text: &str, font: &FontArc) -> Area {
    let line = Line::fitted(place, look, text, font);
    let ink = line.ink(font);
    let (start, bottom) = ink.start(place);
    let (left, top) = (start + ink.left, bottom - line.scale.y * capital_height(font));
    let [left, right, top, bottom] = [left, left + ink.width, top, bottom].map(|side| side.round() as i32);
    Area(left, top, right, bottom)
}

/// Height of the letters once they fit in their room, compared with the official ones.
pub fn height(place: &Place, look: &Look, text: &str, font: &FontArc) -> f32 {
    Line::fitted(place, look, text, font).scale.y / (place.at.height() as f32 / capital_height(font))
}

/// Height of the capitals, for a font one pixel high.
fn capital_height(font: &FontArc) -> f32 {
    crate::drawing::capital_height(font).unwrap_or(1.0).max(1.0) / font.height_unscaled()
}

/// A line of letters, each with its place.
struct Line {
    letters: Vec<(GlyphId, f32)>,
    scale: PxScale,
    /// Height of what is above the capitals and of what is under the line, compared with those of the font.
    flat: [f32; 2],
}

/// Room that a line takes around the point where it starts, in pixels.
struct Ink {
    left: f32,
    width: f32,
    above: f32,
    below: f32,
}

impl Ink {
    /// Where the line starts: its left, and the height that the letters stand at. It is that of the official words,
    /// so that the words of a menu stay on their lines.
    fn start(&self, place: &Place) -> (f32, f32) {
        let left = match place.align {
            Align::Left => place.at.0 as f32,
            Align::Center => (place.at.0 + place.at.2) as f32 / 2.0 - self.width / 2.0,
            Align::Right => place.at.2 as f32 - self.width,
        };
        let left = left.min(place.room.2 as f32 - self.width).max(place.room.0 as f32);
        (left - self.left, (place.at.3 as f32).min(place.room.3 as f32 - self.below))
    }
}

impl Line {
    fn new(font: &FontArc, text: &str, height: f32, narrow: f32) -> Self {
        let scale = PxScale { x: height * narrow, y: height };
        let scaled = font.as_scaled(scale);
        let mut x = 0.0;
        let mut before = None;
        let mut letters = Vec::new();
        for id in text.chars().map(|c| font.glyph_id(c)).filter(|id| id.0 != 0) {
            x += before.map_or(0.0, |before| scaled.kern(before, id));
            letters.push((id, x));
            x += scaled.h_advance(id);
            before = Some(id);
        }
        Self { letters, scale, flat: [1.0; 2] }
    }

    /// As high as the official words, or less when there is no room. The accents and the tails get flatter first: a
    /// word that is not as high as those around it is what the eye sees.
    fn fitted(place: &Place, look: &Look, text: &str, font: &FontArc) -> Self {
        let tall = place.at.height() as f32;
        let full = tall / capital_height(font);
        let ink = Self::new(font, text, full, 1.0).ink(font);
        let (over, under) = ((ink.above - tall).max(0.0), ink.below);
        let room = [place.at.1 - place.room.1, place.room.3 - place.at.3].map(|room| room as f32);
        let flat = [(over, 0), (under, 1)]
            .map(|(needed, side)| if needed > room[side] { (room[side] / needed).max(FLATTEST[side]) } else { 1.0 });
        let mut height = ((tall + room[0]) / (tall + over * flat[0])).min(1.0);
        let narrow = (place.room.width() as f32 / (ink.width * height)).min(look.stretch);
        height *= (narrow / NARROWEST).min(1.0);
        Self { flat, ..Self::new(font, text, full * height, narrow.max(NARROWEST)) }
    }

    /// The shape of a letter of the line.
    fn outline(&self, font: &FontArc, id: GlyphId, position: Point) -> Option<OutlinedGlyph> {
        let mut outline = font.outline(id)?;
        let capital = capital_height(font) * font.height_unscaled();
        let flatten = |point: &mut Point| {
            point.y = match point.y {
                over if over > capital => capital + (over - capital) * self.flat[0],
                under if under < 0.0 => under * self.flat[1],
                between => between,
            };
        };
        let points = outline.curves.iter_mut().flat_map(|curve| match curve {
            OutlineCurve::Line(a, b) => vec![a, b],
            OutlineCurve::Quad(a, b, c) => vec![a, b, c],
            OutlineCurve::Cubic(a, b, c, d) => vec![a, b, c, d],
        });
        points.chain([&mut outline.bounds.min, &mut outline.bounds.max]).for_each(flatten);
        let factor = font.as_scaled(self.scale).scale_factor();
        Some(OutlinedGlyph::new(id.with_scale_and_position(self.scale, position), outline, factor))
    }

    fn ink(&self, font: &FontArc) -> Ink {
        let mut edges = [f32::MAX, f32::MIN, 0.0, 0.0];
        for &(id, x) in &self.letters {
            if let Some(outline) = self.outline(font, id, point(x, 0.0)) {
                let bounds = outline.px_bounds();
                edges = [
                    edges[0].min(bounds.min.x),
                    edges[1].max(bounds.max.x),
                    edges[2].max(-bounds.min.y),
                    edges[3].max(bounds.max.y),
                ];
            }
        }
        if edges[0] > edges[1] {
            return Ink { left: 0.0, width: 1.0, above: 0.0, below: 0.0 };
        }
        Ink { left: edges[0], width: (edges[1] - edges[0]).max(1.0), above: edges[2], below: edges[3] }
    }

    fn draw(&self, font: &FontArc, picture: &mut Image, corner: (i32, i32), (left, bottom): (f32, f32), look: &Look) {
        let ink = self.ink(font);
        let reach = look.halo.as_ref().map_or(0, Halo::reach) + 2;
        let area = Area(
            (left + ink.left) as i32,
            (bottom - ink.above) as i32,
            (left + ink.left + ink.width) as i32 + 1,
            (bottom + ink.below) as i32 + 1,
        )
        .grown(reach);
        let (width, height) = (area.width(), area.height());
        let mut coverage = vec![0f32; width * height];
        for &(id, x) in &self.letters {
            let position = point(left + x - area.0 as f32, bottom - area.1 as f32);
            let Some(outline) = self.outline(font, id, position) else { continue };
            let corner = outline.px_bounds().min;
            outline.draw(|x, y, covered| {
                let (x, y) = (corner.x as i32 + x as i32, corner.y as i32 + y as i32);
                if (0..width as i32).contains(&x) && (0..height as i32).contains(&y) {
                    let pixel = &mut coverage[y as usize * width + x as usize];
                    *pixel = (*pixel + covered).min(1.0);
                }
            });
        }
        let mut paint = |values: &[f32], shift: [i32; 2], color: &dyn Fn(i32) -> [u8; 3]| {
            for (at, &value) in values.iter().enumerate().filter(|(_, value)| **value > 0.002) {
                let (x, y) = (area.0 + shift[0] + (at % width) as i32, area.1 + shift[1] + (at / width) as i32);
                let [r, g, b] = color(y);
                let (x, y) = (x - corner.0, y - corner.1);
                if (0..picture.width as i32).contains(&x) && (0..picture.height as i32).contains(&y) {
                    let under = (y as usize * picture.width + x as usize) * 4;
                    let under: &mut [u8; 4] =
                        picture.pixels[under..].first_chunk_mut().expect("four channels per pixel");
                    blend(under, [r, g, b, (value.min(1.0) * 255.0).round() as u8]);
                }
            }
        };
        if let Some(halo) = &look.halo {
            let mut soft = coverage.clone();
            (0..2).for_each(|_| soft = blurred(&soft, (width, height), halo.blur));
            soft.iter_mut().for_each(|value| *value *= halo.strength);
            paint(&soft, halo.shift, &|_| halo.color);
        }
        let (top, tall) = (bottom - ink.above, ink.above.max(1.0));
        paint(&coverage, [0, 0], &|y| {
            let part = ((y as f32 - top) / tall).clamp(0.0, 1.0);
            let bottom = look.bottom.unwrap_or(look.color);
            std::array::from_fn(|channel| {
                (f32::from(look.color[channel]) * (1.0 - part) + f32::from(bottom[channel]) * part) as u8
            })
        });
    }
}

/// The mean of what is around each pixel.
fn blurred(values: &[f32], (width, height): (usize, usize), radius: usize) -> Vec<f32> {
    let mut out = values.to_vec();
    let full = (2 * radius + 1) as f32;
    for y in 0..height {
        for x in 0..width {
            let near = x.saturating_sub(radius)..(x + radius + 1).min(width);
            out[y * width + x] = near.map(|x| values[y * width + x]).sum::<f32>() / full;
        }
    }
    let across = out.clone();
    for y in 0..height {
        let near = y.saturating_sub(radius)..(y + radius + 1).min(height);
        for x in 0..width {
            out[y * width + x] = near.clone().map(|y| across[y * width + x]).sum::<f32>() / full;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (400, 90);
    const ROOM: Area = Area(10, 20, 390, 70);

    /// Place of official words, as the table of the captions says it.
    fn place(text: &str) -> Place {
        let font = look().face.font();
        let width = Line::new(&font, text, 24.0 / capital_height(&font), 1.0).ink(&font).width;
        let at = Area(20, 30, 21 + width as i32, 54);
        Place { at, ink: Some(at), room: ROOM, align: Align::Left }
    }

    fn look() -> Look {
        Look {
            face: Face::SansBold,
            color: [255; 3],
            bottom: None,
            halo: None,
            stretch: 1.0,
            on_line: false,
            in_rows: false,
        }
    }

    /// A picture whose rows each have their own color.
    fn striped() -> Image {
        let row = |y: usize| [40 + y as u8 % 4 * 10, 60, 90 + y as u8, 255].repeat(SIZE.0);
        Image { width: SIZE.0, height: SIZE.1, pixels: (0..SIZE.1).flat_map(row).collect() }
    }

    fn written(picture: &Image, place: &Place, look: &Look, text: &str) -> Image {
        let mut picture = picture.clone();
        write(&mut picture, (0, 0), place, look, text, &look.face.font());
        picture
    }

    /// The area where two pictures are not the same, give or take some noise.
    fn difference(a: &Image, b: &Image, noise: u8) -> Option<Area> {
        let pairs = a.pixels.as_chunks::<4>().0.iter().zip(b.pixels.as_chunks::<4>().0);
        let differs = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > noise);
        let spots = pairs.enumerate().filter(|(_, pair)| differs(*pair));
        let spots = spots.map(|(at, _)| ((at % a.width) as i32, (at / a.width) as i32));
        spots.fold(None, |area: Option<Area>, (x, y)| {
            let area = area.unwrap_or(Area(x, y, x, y));
            Some(Area(area.0.min(x), area.1.min(y), area.2.max(x + 1), area.3.max(y + 1)))
        })
    }

    #[test]
    fn words_take_the_place_of_others() {
        let (empty, place) = (striped(), place("QUICKLY"));
        for halo in [None, Some(Halo { color: [0, 0, 0], blur: 2, shift: [1, 1], strength: 0.8 })] {
            let look = Look { halo, ..look() };
            let mut picture = written(&empty, &place, &look, "QUICKLY");
            assert!(difference(&picture, &empty, 40).is_some());
            erase(&mut picture, (0, 0), &place, &look);
            assert_eq!(difference(&picture, &empty, 20), None, "the background comes back");

            let translated = written(&picture, &place, &look, "ÉÇÀ gjp");
            let area = difference(&translated, &picture, 40).unwrap();
            assert_eq!(area.shared(ROOM), area, "it stays in its room");
        }
    }

    #[test]
    fn the_line_under_the_words_stays() {
        let (mut empty, place) = (striped(), place("TITLE"));
        empty.lay(&Image::filled(300, 2, [255; 4]), 5, 54);
        let look = Look { on_line: true, ..look() };
        let mut picture = written(&empty, &place, &look, "TITLE");
        erase(&mut picture, (0, 0), &place, &look);
        assert_eq!(difference(&picture, &empty, 20), None);
    }

    #[test]
    fn letters_with_several_colors_leave_the_rows_under_them() {
        let (empty, place) = (striped(), place("TITLE"));
        let light = written(&empty, &Place { at: place.at.moved(-2, -1), ..place }, &look(), "TITLE");
        let look = Look { color: [12, 30, 66], in_rows: true, ..look() };
        let mut picture = written(&light, &place, &look, "TITLE");
        assert!(difference(&picture, &empty, 20).is_some());
        erase(&mut picture, (0, 0), &Place { ink: Some(place.at.grown(2)), ..place }, &look);
        assert_eq!(difference(&picture, &empty, 1), None);
    }

    #[test]
    fn a_transparent_picture_stays_so() {
        let (empty, place) = (Image::filled(SIZE.0, SIZE.1, [0; 4]), place("WORD"));
        let mut picture = written(&empty, &place, &look(), "WORD");
        assert!(picture.pixels.iter().any(|&value| value > 0));
        erase(&mut picture, (0, 0), &place, &look());
        assert!(picture.pixels == empty.pixels);
    }

    #[test]
    fn a_small_room_does_not_empty_the_picture() {
        let (empty, place) = (striped(), place("WORDS"));
        let halo = Some(Halo { color: [30, 110, 255], blur: 5, shift: [0, 0], strength: 1.5 });
        let look = Look { halo, ..look() };
        let place = Place { room: place.at.grown(3), ..place };
        let mut picture = written(&empty, &place, &look, "WORDS");
        erase(&mut picture, (0, 0), &place, &look);
        assert!(picture.pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    }

    /// The words of a menu have little room above and below them.
    #[test]
    fn the_words_of_a_menu_stay_on_their_line() {
        let place = Place { room: Area(10, 27, 390, 57), ..place("START") };
        // The line where the letters stand, and the top of the capitals, seen from their left half: the leg of the J,
        // the tail of the Q and the accents are elsewhere.
        let sides = |text: &str, look: &Look| {
            let written = written(&striped(), &place, look, text);
            let area = difference(&written, &striped(), 40).unwrap();
            assert_eq!(area.shared(place.room), area, "{text} stays in its room");
            let font = look.face.font();
            let line = Line::fitted(&place, look, text, &font);
            (line.ink(&font).start(&place).1, line.scale.y * capital_height(&font))
        };
        for face in [Face::SansBold, Face::SerifBold, Face::SerifLight] {
            let look = Look { face, ..look() };
            for text in ["START", "JOUER", "MUSIQUES", "FRANÇAIS"] {
                let (line, height) = sides(text, &look);
                assert!((line - 54.0).abs() < 1.5 && height > 23.9, "{text} in {face:?}: {line}, {height}");
            }
            // An accent needs more room than a tail: the word is a little smaller, on the same line.
            let (line, height) = sides("VIDÉOS", &look);
            assert!(line == 54.0 && (20.0..24.0).contains(&height), "{face:?}: {line}, {height}");
        }
    }

    #[test]
    fn long_words_get_narrower_then_smaller() {
        let height = |text: &str, width: usize| {
            let place = Place { room: Area(10, 20, 10 + width as i32, 70), ..place("SHORT") };
            height(&place, &look(), text, &look().face.font())
        };
        let text = "SOME LONGER WORDS";
        let width = place(text).at.width();
        assert!(height(text, width) > 0.99);
        assert!(height(text, width * 4 / 5) > 0.99, "the letters get narrower");
        assert!((0.6..0.8).contains(&height(text, width / 2)), "then smaller");

        let ends = |align| {
            let written = written(&striped(), &Place { align, ..place("SHORT") }, &look(), "WIDER WORDS");
            let area = difference(&written, &striped(), 40).unwrap();
            (area.0, area.2)
        };
        let (left, right) = (ends(Align::Left), ends(Align::Right));
        assert!((19..=21).contains(&left.0) && left.1 > place("SHORT").at.2, "{left:?}");
        assert!((ROOM.0..=ROOM.0 + 1).contains(&right.0), "it goes on where there is room: {right:?}");
    }
}
