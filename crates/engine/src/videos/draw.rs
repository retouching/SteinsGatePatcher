//! Draws a line as it is at some time.

use super::ink::{Canvas, Group, Mask};
use super::line::{Form, Shape};
use super::plane::{Plane, bounds, corners};
use super::show::{Layer, Pose, turn_of};
use crate::image::Area;

type Point = [f64; 2];

/// How far the edge goes around the letters, for letters of size 1.
const EDGE: f64 = 0.08;
/// How far from a circle its drawing can be, in pixels.
const PRECISION: f64 = 0.05;

/// The pixels that some places touch.
fn pixels([left, top, right, bottom]: [f64; 4], reach: f64) -> Area {
    // Far from any screen, and still a number of pixels.
    let near = |value: f64| value.clamp(-1e6, 1e6);
    Area(
        near(left - reach).floor() as i32,
        near(top - reach).floor() as i32,
        near(right + reach).ceil() as i32,
        near(bottom + reach).ceil() as i32,
    )
}

fn middle([left, top, right, bottom]: [f64; 4]) -> Point {
    [(left + right) / 2.0, (top + bottom) / 2.0]
}

/// The outline of a shape, or the line of a pen with its width, on the image. Nothing if a part of it is behind the
/// horizon.
fn outline(shape: &Shape, plane: Plane) -> Option<(Vec<Point>, Option<f64>)> {
    let around = shape.bounds();
    let scale = plane.scale(middle(around));
    let points = match &shape.form {
        Form::Rect { .. } => corners(around).to_vec(),
        Form::Oval { size: [width, height], .. } => {
            let radius = (width.max(*height) / 2.0 * scale).max(1.0);
            let sides = (std::f64::consts::PI / (1.0 - PRECISION / radius).acos()).ceil().clamp(16.0, 720.0);
            let [x, y] = middle(around);
            let point = |side: usize| {
                let (sin, cos) = (std::f64::consts::TAU * side as f64 / sides).sin_cos();
                [x + width / 2.0 * cos, y + height / 2.0 * sin]
            };
            (0..sides as usize).map(point).collect()
        }
        Form::Pen { points, .. } | Form::Polygon { points } => points.clone(),
    };
    let width = if let Form::Pen { width, .. } = shape.form { Some(width * scale) } else { None };
    Some((plane.places(&points)?, width))
}

/// The shapes and the box.
pub fn under(canvas: &mut Canvas, pose: &Pose, view: Plane, opacity: f64) {
    let plane = pose.plane.then(view);
    for shape in &pose.shapes {
        let Some((points, width)) = outline(shape, turn_of(shape).then(plane)) else { continue };
        let area = pixels(bounds(&points), width.unwrap_or(0.0) / 2.0 + 1.0).shared(canvas.area);
        let mask = if let Some(width) = width {
            let mut mask = Mask::empty(area);
            let alone = points.first().map(|&point| (point, point)).filter(|_| points.len() == 1);
            let sides = points.windows(2).map(|side| (side[0], side[1]));
            sides.chain(alone).for_each(|(from, to)| mask.stroke(from, to, width / 2.0));
            mask
        } else {
            Mask::inside([points.as_slice()], area)
        };
        canvas.paint(&mask, shape.color, shape.opacity * opacity);
    }
    if let Some((around, turn, color)) = pose.back
        && let Some(points) = turn.then(plane).places(&corners(around))
    {
        let mask = Mask::inside([points.as_slice()], pixels(bounds(&points), 0.0).shared(canvas.area));
        canvas.paint(&mask, color, opacity);
    }
}

/// The words, as opaque as they are written. Those that get blurred fill all of the limits.
fn group(pose: &Pose, plane: Plane, limits: Area) -> Option<Group> {
    let mut runs = Vec::new();
    for run in &pose.block.runs {
        let contours: Vec<_> = run.contours.iter().map(|contour| plane.places(contour)).collect::<Option<_>>()?;
        runs.push((run, contours));
    }
    let contours = || runs.iter().flat_map(|(_, contours)| contours);
    let around = bounds(contours().flatten());
    // The scale is not the same everywhere on something that leans.
    let height = pose.block.height;
    let scale = [-0.5, 0.0, 0.5].map(|side| plane.scale([pose.block.width * side, -height / 2.0]));
    let reach =
        if pose.edge.is_some() { pose.block.largest() * EDGE * scale.into_iter().fold(0.0, f64::max) } else { 0.0 };
    let area = if pose.blur.is_some() { limits } else { pixels(around, reach + 1.0).shared(limits) };
    if around[0] > around[2] || area.is_empty() {
        return None;
    }
    let mut group = Group::empty(area);
    if let Some(color) = pose.edge {
        let mut mask = Mask::empty(area);
        for (run, contours) in &runs {
            for (contour, points) in run.contours.iter().zip(contours) {
                let radius = plane.scale(middle(bounds(contour))) * run.size * EDGE;
                points.windows(2).for_each(|side| mask.stroke(side[0], side[1], radius));
            }
        }
        group.paint(&mask, color);
    }
    for (run, contours) in &runs {
        group.paint(&Mask::inside(contours.iter().map(Vec::as_slice), area), run.color);
    }
    Some(group)
}

pub fn words(canvas: &mut Canvas, pose: &Pose, view: Plane, opacity: f64) {
    if pose.block.runs.is_empty() || opacity <= 0.0 {
        return;
    }
    let plane = pose.plane.then(view);
    let Some(blur) = pose.blur else {
        if let Some(group) = group(pose, pose.words.then(plane), canvas.area) {
            canvas.lay(&group, opacity);
        }
        return;
    };

    // The blur is along the surface: the words are drawn flat, blurred, then put on it.
    let Some(flat) = pose.words.places(&block(pose)) else { return };
    let around = bounds(&flat);
    let mut scale = plane.scale(middle(around)).clamp(0.05, 4.0);
    /// Side of the largest image that is blurred. It is much larger than a screen.
    const LARGEST: f64 = 4096.0;
    let reach = blur.map(|blur| blur * 3.5 + pose.block.largest() * 0.3 + 2.0);
    let grown =
        |[left, top, right, bottom]: [f64; 4]| [left - reach[0], top - reach[1], right + reach[0], bottom + reach[1]];
    let mut around = grown(around);
    // Letters far out of the image do not have to be blurred.
    let Area(left, top, right, bottom) = canvas.area;
    let seen = corners([left, top, right, bottom].map(f64::from));
    if let Some(seen) = plane.inverse().and_then(|back| back.places(&seen)) {
        let seen = grown(bounds(&seen));
        around = [around[0].max(seen[0]), around[1].max(seen[1]), around[2].min(seen[2]), around[3].min(seen[3])];
        if around[0] >= around[2] || around[1] >= around[3] {
            return;
        }
    }
    let largest = (around[2] - around[0]).max(around[3] - around[1]);
    scale = scale.min(LARGEST / largest);
    let flatten = Plane::scaled([scale; 2]);
    let limits = pixels(around.map(|side| side * scale), 0.0);
    let Some(mut soft) = group(pose, pose.words.then(flatten), limits) else { return };
    soft.blur(blur.map(|blur| blur * scale));
    let place = flatten.inverse().map(|back| back.then(plane));
    let Some((place, back)) = place.and_then(|place| Some((place, place.inverse()?))) else { return };
    let limits = [limits.0, limits.1, limits.2, limits.3].map(f64::from);
    let area = match place.places(&corners(limits)) {
        Some(points) => pixels(bounds(&points), 1.0).shared(canvas.area),
        // The blur goes behind the horizon.
        None => canvas.area,
    };
    let sees = |point: Point| back.place(point).filter(|&point| place.place(point).is_some());
    canvas.lay_from(&soft, opacity, area, sees);
}

fn block(pose: &Pose) -> [Point; 4] {
    let half = pose.block.width / 2.0;
    corners([-half, -pose.block.height, half, 0.0])
}

/// The place of a part on the image, without the edge of the letters.
pub fn area(pose: &Pose, layer: Layer, view: Plane) -> Option<[f64; 4]> {
    let plane = pose.plane.then(view);
    let mut points = Vec::new();
    let mut reach = 0.0;
    match layer {
        Layer::Under => {
            for shape in &pose.shapes {
                if let Some((outline, width)) = outline(shape, turn_of(shape).then(plane)) {
                    let [left, top, right, bottom] = bounds(&outline);
                    let half = width.unwrap_or(0.0) / 2.0;
                    points.extend([[left - half, top - half], [right + half, bottom + half]]);
                }
            }
            if let Some((around, turn, _)) = pose.back {
                points.extend(turn.then(plane).places(&corners(around)).into_iter().flatten());
            }
        }
        Layer::Text => {
            let place = pose.words.then(plane);
            points = place.places(&block(pose))?;
            let scale =
                |plane: Plane, points: [Point; 4]| points.iter().map(|&point| plane.scale(point)).fold(0.0, f64::max);
            // Letters that lean, or with an edge, go out of their block.
            reach = pose.block.largest() * 0.3 * scale(place, block(pose));
            if let Some([x, y]) = pose.blur {
                let flat = pose.words.places(&block(pose))?.try_into().ok()?;
                reach += x.max(y) * 3.5 * scale(plane, flat);
            }
        }
    }
    let [left, top, right, bottom] = bounds(&points);
    (left <= right).then_some([left - reach, top - reach, right + reach, bottom + reach])
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use super::super::line::{Color, Key, Line, Row, ShapeKey, Surface};
    use super::super::{Show, Time};
    use super::*;
    use crate::drawing::Fonts;
    use crate::image::{Image, Pixel, blend};

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    fn line(text: &str) -> Line {
        Line { from: seconds(0.0), to: seconds(4.0), text: text.into(), ..Line::default() }
    }

    fn show(lines: &[Line]) -> Show {
        Show::new([960.0, 1000.0], lines.iter().enumerate(), &Fonts::default())
    }

    fn draw(line: &Line, at: f64) -> Image {
        show(std::slice::from_ref(line)).draw(seconds(at), (1920, 1080))
    }

    fn at(image: &Image, x: usize, y: usize) -> Pixel {
        image.row(y)[x]
    }

    /// Left, top, right and bottom of the pixels that are at least as opaque.
    fn ink(image: &Image, least: u8) -> [usize; 4] {
        let inked = |x: usize, y: usize| at(image, x, y)[3] >= least;
        let rows: Vec<_> = (0..image.height).filter(|&y| (0..image.width).any(|x| inked(x, y))).collect();
        let columns: Vec<_> = (0..image.width).filter(|&x| (0..image.height).any(|y| inked(x, y))).collect();
        [columns[0], rows[0], columns[columns.len() - 1] + 1, rows[rows.len() - 1] + 1]
    }

    fn rect(at: Point, size: Point, color: &str) -> Shape {
        Shape::new(Form::Rect { at, size }, Color::read(color).unwrap())
    }

    #[test]
    fn letters_have_an_edge() {
        let image = draw(&line("{pos 960 540}H"), 1.0);
        let row: Vec<_> = (0..1920).map(|x| at(&image, x, 510)).filter(|pixel| pixel[3] > 0).collect();
        assert!(row.contains(&[255; 4]), "the letter");
        assert!(row.contains(&[0, 0, 0, 224]), "its edge");
        let [left, top, right, bottom] = ink(&image, 10);
        let bare = ink(&draw(&line("{pos 960 540}{edge none}H"), 1.0), 10);
        for (wide, narrow) in [(bare[0], left), (bare[1], top), (right, bare[2]), (bottom, bare[3])] {
            assert!((4..=6).contains(&(wide - narrow)), "{wide} {narrow}");
        }
        let colored = draw(&line("{pos 960 540}{edge #ff0000}{color #00ff00}H"), 1.0);
        assert!(colored.row(510).contains(&[255, 0, 0, 255]) && colored.row(510).contains(&[0, 255, 0, 255]));
        let in_box = draw(&line("{pos 960 540}{box #ffffff}{color #ff0000}H"), 1.0);
        assert!(in_box.row(510).iter().all(|pixel| pixel[0] >= 254 || pixel[3] == 0), "no edge in a box");
    }

    #[test]
    fn what_is_under_the_words() {
        let mut line = line("{pos 960 540}{box #0000ff}H");
        line.shapes = vec![
            rect([800.0, 300.0], [320.0, 300.0], "#ff0000"),
            rect([800.0, 300.0], [160.0, 300.0], "#00ff00"),
            Shape::new(Form::Oval { at: [100.0, 100.0], size: [200.0, 100.0] }, Color::WHITE),
            Shape::new(Form::Polygon { points: vec![[400.0, 100.0], [500.0, 100.0], [400.0, 200.0]] }, Color::WHITE),
            Shape {
                opacity: 0.5,
                ..Shape::new(
                    Form::Pen { points: vec![[600.0, 150.0], [700.0, 150.0], [600.0, 151.0]], width: 20.0 },
                    Color::WHITE,
                )
            },
        ];
        let image = draw(&line, 1.0);
        assert_eq!((at(&image, 850, 320), at(&image, 1050, 320)), ([0, 255, 0, 255], [255, 0, 0, 255]));
        assert_eq!(at(&image, 930, 510), [0, 0, 255, 255], "the box is above the shapes");
        assert_eq!([at(&image, 200, 150)[3], at(&image, 105, 105)[3], at(&image, 101, 150)[3]], [255, 0, 255]);
        assert_eq!([at(&image, 410, 110)[3], at(&image, 490, 190)[3]], [255, 0]);
        assert_eq!([at(&image, 650, 150)[3], at(&image, 592, 150)[3], at(&image, 650, 165)[3]], [128, 128, 0]);
    }

    #[test]
    fn only_the_words_fade() {
        let mut line = line("{pos 960 540}{box #0000ff}{color #ff0000}H");
        line.fade = [seconds(2.0), seconds(0.0)];
        let red = |image: &Image| image.row(510).iter().map(|pixel| pixel[0]).max().unwrap();
        assert_eq!([red(&draw(&line, 0.0)), red(&draw(&line, 1.0)), red(&draw(&line, 2.0))], [0, 128, 255]);
        assert!(draw(&line, 0.5).row(510).iter().all(|pixel| matches!(pixel[3], 0 | 255) || pixel[2] == 255));
        line.fade_box = true;
        let image = draw(&line, 0.5);
        assert_eq!(
            image.pixels.as_chunks::<4>().0.iter().map(|pixel| pixel[3]).max(),
            Some(112),
            "64, then 64 over it"
        );
        assert_eq!(draw(&line, 0.0).pixels.iter().step_by(4).skip(3).max(), Some(&0));
        line.keys = vec![Key { at: seconds(2.0), opacity: Some(0.5), ..Key::default() }];
        assert_eq!(red(&draw(&line, 3.0)), 128);
    }

    #[test]
    fn turns_and_leans() {
        let straight = ink(&draw(&line("{pos 960 540}Some words"), 1.0), 128);
        let turned = ink(&draw(&line("{pos 960 540}{rot 90}Some words"), 1.0), 128);
        let size = |[left, top, right, bottom]: [usize; 4]| [right - left, bottom - top];
        let ([wide, tall], [turned_wide, turned_tall]) = (size(straight), size(turned));
        assert!(wide.abs_diff(turned_tall) <= 1 && tall.abs_diff(turned_wide) <= 1);

        let mut line = line("{pos 960 500}{box #ffffff}{color #000000}Some words");
        let to = [[900.0, 400.0], [1100.0, 450.0], [1100.0, 550.0], [900.0, 600.0]];
        let path = vec![
            Row::of_surface(seconds(0.0), corners([800.0, 400.0, 1120.0, 600.0]), [0.0; 2]),
            Row::of_surface(seconds(2.0), to, [0.0; 2]),
        ];
        line.surface = Some(Surface { path, ..Surface::default() });
        line.keys = vec![Key { at: seconds(0.0), bounds: Some([800.0, 400.0, 1120.0, 600.0]), ..Key::default() }];
        let image = draw(&line, 2.0);
        assert_eq!(ink(&image, 128), [900, 400, 1100, 600]);
        assert_eq!([at(&image, 905, 408)[3], at(&image, 1095, 420)[3], at(&image, 1095, 460)[3]], [255, 0, 255]);
    }

    #[test]
    fn the_words_are_blurred_and_not_their_box() {
        let mut line = line("{pos 960 540}{box #ffffff}{color #000000}H");
        line.keys = vec![Key { at: seconds(0.0), blur: Some([8.0, 0.0]), ..Key::default() }];
        let image = draw(&line, 1.0);
        let row: Vec<_> = image.row(500).iter().filter(|pixel| pixel[3] > 0).collect();
        let shades = |least: u8, most: u8| row.iter().filter(|pixel| (least..most).contains(&pixel[0])).count();
        assert!(shades(0, 60) == 0 && shades(100, 250) > 40, "the letter");
        assert!(row.iter().filter(|pixel| pixel[3] < 255).count() <= 2, "its box");
        // The ink is only moved around.
        let sum = |image: &Image| {
            image.row(500).iter().map(|pixel| if pixel[3] > 0 { 255.0 - f64::from(pixel[0]) } else { 0.0 }).sum::<f64>()
        };
        line.keys.clear();
        let sharp = sum(&draw(&line, 1.0));
        assert!((sum(&image) / sharp - 1.0).abs() < 0.03, "{} {sharp}", sum(&image));
    }

    #[test]
    fn a_smaller_image_shows_the_same() {
        let mut line = line("{pos 960 540}{box #d01010}Some words");
        line.shapes =
            vec![Shape::new(Form::Pen { points: vec![[200.0, 200.0], [600.0, 300.0]], width: 30.0 }, Color::WHITE)];
        let show = show(&[line]);
        let (large, small) = (show.draw(seconds(1.0), (1920, 1080)), show.draw(seconds(1.0), (640, 360)));
        let mut far = 0u64;
        for (index, pixel) in small.pixels.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (index % 640 * 3, index / 640 * 3);
            let near = (0..9).map(|part| u32::from(at(&large, x + part % 3, y + part / 3)[3])).sum::<u32>() / 9;
            far = far.max(u64::from(near.abs_diff(u32::from(pixel[3]))));
        }
        assert!(far < 40, "{far}");
    }

    /// What a graphics card does: each channel is mixed by itself, transparent or not.
    fn enlarged(image: &Image, area: Area, times: usize) -> Image {
        let (width, height) = (area.width() * times, area.height() * times);
        let mut large = Image::filled(width, height, [0; 4]);
        for (index, pixel) in large.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let place = |at: usize, start: i32| (at as f64 + 0.5) / times as f64 - 0.5 + f64::from(start);
            let (x, y) = (place(index % width, area.0), place(index / width, area.1));
            let (left, top) = (x.floor(), y.floor());
            let (right, down) = (x - left, y - top);
            *pixel = std::array::from_fn(|channel| {
                let part = |dx: usize, dy: usize, weight: f64| {
                    f64::from(at(image, left as usize + dx, top as usize + dy)[channel]) * weight
                };
                let above = part(0, 0, (1.0 - right) * (1.0 - down)) + part(1, 0, right * (1.0 - down));
                (above + part(0, 1, (1.0 - right) * down) + part(1, 1, right * down)).round() as u8
            });
        }
        large
    }

    #[test]
    fn an_enlarged_drawing_has_no_dark_fringe() {
        let mut line = line("{pos 960 300}{edge none}{color #ffffff}{rot 7}Some words");
        line.shapes = vec![Shape { turn: 3.0, ..rect([850.0, 400.0], [220.0, 60.0], "#ffffff") }];
        let image = draw(&line, 1.0);
        let area = Area(760, 200, 1160, 500);
        // White on white: nothing shows, unless the edges are mixed with another color.
        let darkest = |image: &Image| {
            let mut over = Image::filled(area.width() * 3, area.height() * 3, [255; 4]);
            over.lay(&enlarged(image, area, 3), 0, 0);
            *over.pixels.iter().min().unwrap()
        };
        assert_eq!(darkest(&image), 255);
        // Without the color around the drawing, there would be a fringe.
        let mut bare = image.clone();
        bare.pixels.as_chunks_mut::<4>().0.iter_mut().filter(|pixel| pixel[3] == 0).for_each(|pixel| *pixel = [0; 4]);
        assert!(darkest(&bare) < 220);
    }

    /// Something like a picture, dark in a corner and light in the other.
    fn over_a_picture(image: &Image) -> Image {
        let (width, height) = (image.width, image.height);
        let mut out = Image::filled(width, height, [0, 0, 0, 255]);
        for (index, pixel) in out.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((index % width) as f64 / width as f64, (index / width) as f64 / height as f64);
            let wave = ((x * 40.0).sin() * (y * 23.0).cos() + 1.0) * 14.0;
            *pixel = [40.0 + 170.0 * x, 60.0 + 110.0 * y, 90.0 + 60.0 * (1.0 - x)]
                .map(|value| (value + wave) as u8)
                .to_vec()
                .into_iter()
                .chain([255])
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            blend(pixel, image.pixels.as_chunks::<4>().0[index]);
        }
        out
    }

    fn examples() -> Vec<(&'static str, Vec<Line>, Vec<f64>)> {
        let words = [
            line("Voilà ce que dit la première ligne.\nEt voici la seconde, un peu plus longue."),
            line(
                "{pos 960 200}{b}Gras{/b}, {i}italique{/i}, {b}{i}les deux{/i}{/b}, {size 90}grand{/size}, {size 30}petit{/size} et {color #ffd24a}jaune{/color}.",
            ),
            line("{pos 480 420}{edge #d01010}Contour rouge"),
            line("{pos 1440 420}{edge none}Sans contour"),
            line("{pos 480 640}{rot -12}{box #203040}Penché, sur un fond"),
            line(
                "{pos 1440 700}{rot 25}{box #ffffff}{color #d01010}{b}Envoi du mail…{/b}\n{size 36}deux tailles{/size}",
            ),
        ];
        let mut shapes = line("{pos 960 540}{box #000000c0}Des formes");
        let color = |text: &str| Color::read(text).unwrap();
        shapes.shapes = vec![
            rect([200.0, 150.0], [400.0, 200.0], "#ffffff"),
            Shape { turn: 20.0, opacity: 0.7, ..rect([800.0, 150.0], [300.0, 160.0], "#3a8fd0") },
            Shape {
                turn: -30.0,
                ..Shape::new(Form::Oval { at: [1300.0, 120.0], size: [400.0, 200.0] }, color("#ffd24a"))
            },
            Shape {
                opacity: 0.6,
                ..Shape::new(
                    Form::Pen {
                        points: vec![[250.0, 700.0], [450.0, 820.0], [600.0, 650.0], [780.0, 900.0]],
                        width: 34.0,
                    },
                    color("#ff7a1a"),
                )
            },
            Shape::new(Form::Pen { points: vec![[900.0, 800.0]], width: 60.0 }, color("#ff7a1a")),
            Shape::new(Form::Pen { points: vec![[950.0, 700.0], [1150.0, 710.0]], width: 0.6 }, color("#ffffff")),
            Shape::new(
                Form::Polygon { points: vec![[1300.0, 900.0], [1500.0, 620.0], [1700.0, 900.0], [1500.0, 820.0]] },
                color("#40a060"),
            ),
        ];
        let from = corners([660.0, 380.0, 1260.0, 640.0]);
        let mut surface = line("{pos 960 545}{box #ffffff}{color #d01010}{size 80}Envoi du mail…");
        surface.shapes = vec![rect([680.0, 400.0], [560.0, 30.0], "#304050")];
        surface.surface = Some(Surface {
            path: vec![
                Row::of_surface(seconds(0.0), from, [0.0; 2]),
                Row::of_surface(
                    seconds(1.0),
                    [[500.0, 300.0], [1200.0, 420.0], [1180.0, 700.0], [520.0, 780.0]],
                    [6.0, 0.0],
                ),
                Row::of_surface(
                    seconds(2.0),
                    [[900.0, 200.0], [1700.0, 100.0], [1750.0, 700.0], [860.0, 520.0]],
                    [2.0, 9.0],
                ),
            ],
            ..Surface::default()
        });
        let mut keys = line("{pos 960 540}{box #203040}{rot 0 30}Des réglages");
        keys.fade = [seconds(1.0), seconds(1.0)];
        keys.shapes = vec![Shape::new(Form::Oval { at: [300.0, 300.0], size: [120.0, 120.0] }, color("#ffd24a"))];
        keys.keys = vec![
            Key {
                at: seconds(0.0),
                size: Some(40.0),
                shapes: vec![ShapeKey { at: Some([300.0, 300.0]), ..ShapeKey::default() }],
                ..Key::default()
            },
            Key {
                at: seconds(3.0),
                size: Some(120.0),
                blur: Some([0.0; 2]),
                shapes: vec![ShapeKey {
                    at: Some([1500.0, 700.0]),
                    color: Some(color("#d01010")),
                    ..ShapeKey::default()
                }],
                ..Key::default()
            },
            Key { at: seconds(3.9), blur: Some([20.0; 2]), ..Key::default() },
        ];
        vec![
            ("words", words.to_vec(), vec![1.0]),
            ("shapes", vec![shapes], vec![1.0]),
            ("surface", vec![surface], vec![0.0, 0.5, 1.0, 2.0]),
            ("keys", vec![keys], vec![0.5, 2.0, 3.5]),
        ]
    }

    /// Writes pictures of lines of all kinds in `$SGP_PICTURES`, over something that is not from the game, and tells
    /// how long they take to draw.
    #[test]
    #[ignore = "pictures to look at"]
    fn pictures_of_the_lines() {
        const TIMES: u32 = 20;
        let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
        for (name, lines, times) in examples() {
            let show = show(&lines);
            for at in times.into_iter().map(seconds) {
                let start = Instant::now();
                (0..TIMES).for_each(|_| _ = show.draw(at, (1280, 720)));
                println!("{name} at {}: {:?} at 1280 × 720", at.seconds(), start.elapsed() / TIMES);
                let picture = over_a_picture(&show.draw(at, (1920, 1080)));
                let file = format!("line-{name}-{}.png", at.seconds());
                std::fs::write(folder.join(file), picture.to_png()).unwrap();
            }
        }
        // The edge of a drawing that the game enlarges.
        let image = draw(&line("{pos 960 540}{rot 5}{color #ffd24a}Aé"), 1.0);
        let large = enlarged(&image, Area(900, 460, 1020, 560), 10);
        std::fs::write(folder.join("line-enlarged.png"), over_a_picture(&large).to_png()).unwrap();
        // The others do not show at the same time.
        let mut simple = vec![line("Une ligne simple, comme il y en a presque partout.")];
        for number in 1..200 {
            let from = seconds(5.0 * f64::from(number));
            simple.push(Line { from, to: Time::new(from.seconds() + 4.0).unwrap(), ..simple[0].clone() });
        }
        let start = Instant::now();
        (0..TIMES).for_each(|_| _ = show(&simple).draw(seconds(1.0), (1280, 720)));
        println!("A simple line among 200, prepared again each time: {:?} at 1280 × 720", start.elapsed() / TIMES);
    }
}
