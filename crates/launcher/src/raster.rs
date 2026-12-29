//! Draws what egui gives to a graphics card, without one: the studio also makes pictures for programs that have no
//! window.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui;
use egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Mesh, Primitive, Vertex};
use egui::{Color32, ColorImage, TextureId, TexturesDelta};
use sgp_engine::Image;

/// The pictures and the letters that the shapes are filled with.
#[derive(Default)]
pub struct Textures(HashMap<TextureId, ColorImage>);

impl Textures {
    /// What egui frees stays: it is only the pictures, which last as long as this.
    pub fn follow(&mut self, mut delta: TexturesDelta) {
        let set = std::mem::take(&mut delta.set);
        delta.clear();
        let changes = set.into_iter().flat_map(|(id, changes)| changes.into_iter().map(move |change| (id, change)));
        for (id, ImageDelta { image: ImageData::Color(image), pos, .. }) in changes {
            match (pos, self.0.get_mut(&id)) {
                (Some([left, top]), Some(known)) => {
                    let (width, columns) = (known.width(), image.width());
                    for (row, line) in image.pixels().chunks_exact(columns).enumerate() {
                        known.pixels_mut()[(top + row) * width + left..][..columns].copy_from_slice(line);
                    }
                }
                _ => _ = self.0.insert(id, Arc::unwrap_or_clone(image)),
            }
        }
    }
}

/// Draws over a picture. Pixels are premultiplied, and mixed like egui does: as they are written, without going through
/// real light.
pub fn draw(primitives: &[ClippedPrimitive], textures: &Textures, image: &mut Image, zoom: f32) {
    let size = (image.width, image.height);
    let mut picture = Picture { width: size.0, pixels: image.pixels.as_chunks_mut().0 };
    for ClippedPrimitive { clip_rect, primitive } in primitives {
        let Primitive::Mesh(mesh) = primitive else { continue };
        let Some(texture) = textures.0.get(&mesh.texture_id) else { continue };
        let side = |at: f32, limit: usize| (at * zoom).round().clamp(0.0, limit as f32) as i64;
        let [left, right] = [clip_rect.min.x, clip_rect.max.x].map(|at| side(at, size.0));
        let [top, bottom] = [clip_rect.min.y, clip_rect.max.y].map(|at| side(at, size.1));
        picture.mesh(mesh, texture, [left, top, right, bottom], zoom);
    }
}

struct Picture<'a> {
    width: usize,
    pixels: &'a mut [[u8; 4]],
}

/// Parts of a pixel: triangles that share a side then never share a pixel, and never leave a gap.
const PARTS: f32 = 256.0;

/// What changes along a triangle: its color, then the place in the texture.
type Values = [f32; 6];

impl Picture<'_> {
    fn mesh(&mut self, mesh: &Mesh, texture: &ColorImage, clip: [i64; 4], zoom: f32) {
        for corners in mesh.indices.as_chunks::<3>().0 {
            let corners = corners.map(|corner| mesh.vertices[corner as usize]);
            self.triangle(&corners, texture, clip, zoom);
        }
    }

    fn triangle(&mut self, corners: &[Vertex; 3], texture: &ColorImage, clip: [i64; 4], zoom: f32) {
        let mut at =
            corners.map(|corner| [corner.pos.x, corner.pos.y].map(|side| (side * zoom * PARTS).round() as i64));
        let mut values = corners.map(|Vertex { color, uv, .. }| {
            let [r, g, b, a] = color.to_array().map(f32::from);
            [r, g, b, a, uv.x * texture.width() as f32 - 0.5, uv.y * texture.height() as f32 - 0.5]
        });
        let across =
            |a: [i64; 2], b: [i64; 2], c: [i64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let mut size = across(at[0], at[1], at[2]);
        if size == 0 {
            return;
        }
        if size < 0 {
            at.swap(1, 2);
            values.swap(1, 2);
            size = -size;
        }
        let parts = PARTS as i64;
        let ys = at.map(|corner| corner[1]);
        let first = (ys.into_iter().min().unwrap_or(0).div_euclid(parts)).max(clip[1]);
        let last = (ys.into_iter().max().unwrap_or(0).div_euclid(parts) + 1).min(clip[3]);
        // A pixel belongs to the triangle when its middle does. A middle on a side belongs to only one of the two.
        let sides = [(1, 2), (2, 0), (0, 1)].map(|(from, to)| {
            let ([x, y], [right, down]) = (at[from], [at[to][0] - at[from][0], at[to][1] - at[from][1]]);
            let has_its_side = down < 0 || (down == 0 && right > 0);
            (x, y, right, down, i64::from(!has_its_side))
        });
        let shade = Shade::new(&values, texture);
        for row in first..last {
            let y = row * parts + parts / 2;
            let (mut start, mut end) = (clip[0], clip[2]);
            for (from_x, from_y, right, down, least) in sides {
                // What is on the good side of this one: `base - down * x >= least`, for the middle of each pixel.
                let base = right * (y - from_y) + down * from_x - down * (parts / 2) - least;
                let step = down * parts;
                match step.signum() {
                    0 if base < 0 => end = start,
                    0 => {}
                    1 => end = end.min(base.div_euclid(step) + 1),
                    _ => start = start.max(-base.div_euclid(-step)),
                }
            }
            if start >= end {
                continue;
            }
            // The share of each corner in a pixel, then in the next one.
            let share = |side: usize, x: i64| {
                let (from_x, from_y, right, down, _) = sides[side];
                (right * (y - from_y) - down * (x * parts + parts / 2 - from_x)) as f32 / size as f32
            };
            let mix = |shares: [f32; 3]| -> Values {
                std::array::from_fn(|value| (0..3).map(|corner| shares[corner] * values[corner][value]).sum())
            };
            let begin = mix([0, 1, 2].map(|side| share(side, start)));
            let step = mix(sides.map(|(_, _, _, down, _)| (-down * parts) as f32 / size as f32));
            let line = &mut self.pixels[row as usize * self.width..][start as usize..end as usize];
            shade.fill(line, begin, step);
        }
    }
}

/// How the pixels of a triangle are colored.
enum Shade<'a> {
    /// All of them are the same.
    Plain([f32; 4]),
    /// The texture has a single color there.
    Color([f32; 4]),
    /// The texture, faded.
    Texture(&'a ColorImage, [f32; 4]),
    All(&'a ColorImage),
}

impl<'a> Shade<'a> {
    fn new(values: &[Values; 3], texture: &'a ColorImage) -> Self {
        let [one, two, three] = values;
        let is_same = |range: std::ops::Range<usize>| {
            one[range.clone()] == two[range.clone()] && one[range.clone()] == three[range]
        };
        let color = [one[0], one[1], one[2], one[3]];
        match (is_same(0..4), is_same(4..6)) {
            (true, true) => {
                let dot = pick(texture, one[4], one[5]);
                Self::Plain(std::array::from_fn(|channel| color[channel] * dot[channel] / 255.0))
            }
            (false, true) => Self::Color(pick(texture, one[4], one[5])),
            (true, false) => Self::Texture(texture, color),
            (false, false) => Self::All(texture),
        }
    }

    fn fill(&self, line: &mut [[u8; 4]], begin: Values, step: Values) {
        let mut values = begin;
        let mut next = || {
            let now = values;
            values.iter_mut().zip(step).for_each(|(value, step)| *value += step);
            now
        };
        let tint =
            |color: [f32; 4], dot: [f32; 4]| std::array::from_fn(|channel| color[channel] * dot[channel] / 255.0);
        match self {
            Self::Plain(color) => line.iter_mut().for_each(|pixel| lay(pixel, *color)),
            Self::Color(dot) => line.iter_mut().for_each(|pixel| {
                let [r, g, b, a, ..] = next();
                lay(pixel, tint([r, g, b, a], *dot));
            }),
            Self::Texture(texture, color) => line.iter_mut().for_each(|pixel| {
                let [.., x, y] = next();
                lay(pixel, tint(*color, pick(texture, x, y)));
            }),
            Self::All(texture) => line.iter_mut().for_each(|pixel| {
                let [r, g, b, a, x, y] = next();
                lay(pixel, tint([r, g, b, a], pick(texture, x, y)));
            }),
        }
    }
}

/// The color of a texture between the middles of its pixels.
fn pick(texture: &ColorImage, x: f32, y: f32) -> [f32; 4] {
    let [width, height] = texture.resolution();
    let (x, y) = (x.clamp(0.0, (width - 1) as f32), y.clamp(0.0, (height - 1) as f32));
    let (left, top) = (x as usize, y as usize);
    let (across, down) = (x - left as f32, y - top as f32);
    let dot = |x: usize, y: usize| texture.pixels()[y * width + x];
    let first = dot(left, top);
    if across == 0.0 && down == 0.0 {
        return first.to_array().map(f32::from);
    }
    let (right, below) = ((left + 1).min(width - 1), (top + 1).min(height - 1));
    let [second, third, fourth] = [dot(right, top), dot(left, below), dot(right, below)];
    if [second, third, fourth] == [first; 3] {
        return first.to_array().map(f32::from);
    }
    let [a, b, c, d] = [first, second, third, fourth].map(|dot: Color32| dot.to_array().map(f32::from));
    std::array::from_fn(|channel| {
        let above = a[channel] + (b[channel] - a[channel]) * across;
        let under = c[channel] + (d[channel] - c[channel]) * across;
        above + (under - above) * down
    })
}

fn lay(under: &mut [u8; 4], over: [f32; 4]) {
    if over[3] <= 0.0 && over[0] <= 0.0 {
        return;
    }
    let left = 1.0 - over[3] / 255.0;
    for (under, over) in under.iter_mut().zip(over) {
        *under = (over + f32::from(*under) * left + 0.5) as u8;
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, pos2};

    use super::*;

    fn drawn(mesh: Mesh, texture: ColorImage) -> Vec<[u8; 4]> {
        let mut textures = Textures::default();
        textures.0.insert(mesh.texture_id, texture);
        let clip_rect = Rect::from_min_max(Pos2::ZERO, pos2(8.0, 8.0));
        let primitives = [ClippedPrimitive { clip_rect, primitive: Primitive::Mesh(mesh) }];
        let mut image = Image::filled(8, 8, [0; 4]);
        draw(&primitives, &textures, &mut image, 1.0);
        image.pixels.as_chunks::<4>().0.to_vec()
    }

    /// Two triangles that share a side make a square: no pixel is drawn twice or left out.
    #[test]
    fn a_side_belongs_to_one_triangle() {
        let half = Color32::from_rgba_premultiplied(100, 0, 0, 128);
        for shift in [0.0, 0.3, 0.5] {
            let mut mesh = Mesh::default();
            for (x, y) in [(1.0, 1.0), (6.0, 1.5), (0.5, 6.0), (7.0, 7.0)] {
                mesh.colored_vertex(pos2(x + shift, y), half);
            }
            mesh.add_triangle(0, 1, 2);
            // The other way around.
            mesh.add_triangle(3, 1, 2);
            let pixels = drawn(mesh, ColorImage::filled([1, 1], Color32::WHITE));
            assert!(pixels.iter().all(|pixel| [[0; 4], [100, 0, 0, 128]].contains(pixel)), "{pixels:?}");
            assert!(pixels[8 * 4 + 4][0] == 100 && pixels[0][0] == 0);
        }
    }

    #[test]
    fn a_picture_keeps_its_pixels() {
        let color = |at: usize| Color32::from_rgb(at as u8 * 3, 40, 255 - at as u8);
        let texture = ColorImage::new([8, 8], (0..64).map(color).collect());
        let mut mesh = Mesh::default();
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        mesh.add_rect_with_uv(Rect::from_min_max(Pos2::ZERO, pos2(8.0, 8.0)), whole, Color32::WHITE);
        let pixels = drawn(mesh, texture);
        assert!(pixels.iter().enumerate().all(|(at, pixel)| *pixel == color(at).to_array()), "{pixels:?}");
    }
}
