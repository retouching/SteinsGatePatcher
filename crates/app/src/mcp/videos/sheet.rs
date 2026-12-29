//! The images of a video with the lines on them, alone or several on a sheet, as an agent can look at them.

use std::fmt::Write;

use image::imageops::{self, FilterType};
use sgp_engine::videos::{Color, Form, Line, Shape, Show, Time, Video};
use sgp_engine::{Area, Edition, Image, Project};

use super::{Reel, film, read};
use crate::mcp::texts::ranges;
use crate::mcp::tools::Arguments;
use crate::mcp::{Answer, Content, Refusal, Server};

/// Which lines are drawn.
pub const LINES: &[&str] = &["all", "game", "none"];

/// Images on a sheet, unless the agent asks for another number of them.
const USUAL_IMAGES: usize = 12;
const MOST_IMAGES: usize = 30;
/// Pixels of an image alone, and of a sheet. A model sees no more of them.
const ROOM: (usize, usize) = (1280, 1280);
const SHEET: (usize, usize) = (1536, 1536);
/// Pixels between two images of a sheet, and height of what is written under each of them.
const GAP: usize = 6;
const CAPTION: usize = 22;
/// The screen on which the lines are placed.
const SCREEN: [f64; 2] = [1920.0, 1080.0];

pub fn show_video(server: &mut Server, arguments: &Arguments) -> Answer {
    let progress = server.progress.clone();
    let open = server.open()?;
    let movie = open.movie(arguments.needed("video"))?;
    let mut film = film(&movie)?;
    let reel = Reel::of(film.header());
    let wanted = wanted(arguments, reel)?;
    let images = spread(&wanted, arguments.number("count").unwrap_or(USUAL_IMAGES).min(MOST_IMAGES));
    let size = (film.header().width(), film.header().height());
    let part = Part::of(arguments.numbers("area"), size)?;

    let video = read(&open.project, movie.name)?;
    let (edition, fonts) = (open.project.info().edition, open.project.fonts());
    let show = match arguments.text("lines") {
        Some("none") => None,
        Some("game") => Some(video.in_game(edition, fonts)),
        _ => Some(video.in_studio(edition, fonts)),
    };
    let shift = arguments.shift("shift");
    let points = arguments.points("colors");
    let table = Table::new(images.len(), part.pixels);
    let mut sheet = Image::filled(table.width(), table.height(), [24, 24, 24, 255]);

    let mut out = format!("{}: {reel}.", movie.name);
    if images.len() < wanted.len() {
        let _ = write!(out, " Here are {} of the {} images", images.len(), wanted.len());
        out += if images.len() < MOST_IMAGES { ": `count` shows more of them." } else { "." };
    }
    out.push('\n');
    if open.videos.get(movie.name).is_some_and(|known| known.text().ok() != video.text().ok()) {
        out += "Someone else changed the lines after you read them: `read_lines` gives them again.\n";
    }
    let mut captions = Vec::new();
    for (cell, &image) in images.iter().enumerate() {
        progress.check()?;
        let picture = film.image(image as usize)?;
        // The lines of another image, if there is one, to see how much a shift shows.
        let from = i64::from(image) + shift;
        let time = u32::try_from(from).ok().filter(|&from| from < reel.count).map(|from| reel.time(from));
        let mut drawn = part.cut(&picture, table.cell);
        if let (Some(show), Some(time)) = (&show, time) {
            drawn.lay(&show.draw_in(time, part.screen, table.cell), 0, 0);
        }
        if arguments.flag("grid") {
            mark(&mut drawn, &part.grid(table.cell), &open.project, edition);
        }
        let (left, top) = table.place(cell);
        sheet.lay(&drawn, left as i32, top as i32);

        let _ = write!(out, "image {}", reel.tell(image));
        if shift != 0 {
            let _ = write!(out, ", lines of the image {from}");
        }
        if let (Some(_), Some(time)) = (&show, time) {
            let is_drawn = |line: &Line| {
                line.shows_at(time) && line.is_for(edition) && !(line.review && arguments.text("lines") == Some("game"))
            };
            let shown: Vec<_> = (1..).zip(video.lines()).filter(|(_, line)| is_drawn(line)).collect();
            let numbers: Vec<_> = shown.iter().map(|(number, _)| number.to_string()).collect();
            let _ = match &numbers[..] {
                [] => write!(out, ", no line"),
                numbers => {
                    write!(out, ", {} {}", if numbers.len() == 1 { "line" } else { "lines" }, numbers.join(", "))
                }
            };
        }
        for &[x, y] in points {
            let _ = write!(out, ", [{x}, {y}] is {}", color_at(&picture, [x, y])?);
        }
        out.push('\n');
        captions.push(label(&reel.tell(image), [(left + table.cell.0 / 2) as f64, (top + table.cell.1 + 17) as f64]));
    }
    if images.len() > 1 {
        mark(&mut sheet, &captions, &open.project, edition);
    }
    Ok(vec![Content::Text(out), Content::Picture(sheet)])
}

/// The images that an agent asks for.
fn wanted(arguments: &Arguments, reel: Reel) -> Result<Vec<u32>, Refusal> {
    let found = asked(arguments, reel)?.ok_or("show_video needs `images` or `seconds`.")?;
    Ok(found.into_iter().flat_map(|(first, last)| first..=last).collect())
}

/// The first and the last image of each part of the video that an agent names, if it names some.
pub(super) fn asked(arguments: &Arguments, reel: Reel) -> Result<Option<Vec<(u32, u32)>>, Refusal> {
    let found: Vec<_> = match (arguments.text("images"), arguments.text("seconds")) {
        (Some(images), None) => ranges::<u32>(images).ok_or("`images` must be such as 12, 40-60, from 0.")?,
        (None, Some(seconds)) => {
            let found = ranges::<f64>(seconds).ok_or("`seconds` must be such as 4.2, 6-7.5.")?;
            let image = |seconds: f64| Time::new(seconds).map(|time| time.image(reel.rate));
            let images = found.into_iter().map(|(first, last)| Some((image(first)?, image(last)?)));
            images.collect::<Option<_>>().ok_or("`seconds` must be times of the video.")?
        }
        (Some(_), Some(_)) => return Err("Give `images` or `seconds`, and not both.".into()),
        (None, None) => return Ok(None),
    };
    for image in found.iter().flat_map(|&(first, last)| [first, last]) {
        reel.check(image)?;
    }
    Ok(Some(found))
}

/// Some of the images, at the same distance from each other, with the first and the last one.
fn spread(images: &[u32], most: usize) -> Vec<u32> {
    if images.len() <= most {
        return images.to_vec();
    }
    (0..most).map(|at| images[at * (images.len() - 1) / (most - 1).max(1)]).collect()
}

/// The color of the video at a place of the screen.
fn color_at(picture: &Image, place: [f64; 2]) -> Result<Color, Refusal> {
    let [x, y] = place;
    let size = [picture.width, picture.height];
    let [column, row] = std::array::from_fn(|axis| (place[axis] / SCREEN[axis] * size[axis] as f64).floor());
    if !(0.0..size[0] as f64).contains(&column) || !(0.0..size[1] as f64).contains(&row) {
        return Err(format!("[{x}, {y}] is out of the screen, which is 1920 × 1080.").into());
    }
    Ok(Color(picture.row(row as usize)[column as usize]))
}

/// The part of the screen that is shown.
struct Part {
    pixels: Area,
    /// The same part on the screen: left, top, right and bottom.
    screen: [f64; 4],
}

impl Part {
    /// The pixels of the video that an area touches, or all of them.
    fn of(area: Option<&[f64]>, (width, height): (usize, usize)) -> Result<Self, Refusal> {
        let [across, down] = [width as f64 / SCREEN[0], height as f64 / SCREEN[1]];
        let whole = Area(0, 0, width as i32, height as i32);
        let pixels = match area {
            Some(&[left, top, right, bottom]) if left < right && top < bottom => Area(
                (left * across).floor() as i32,
                (top * down).floor() as i32,
                (right * across).ceil() as i32,
                (bottom * down).ceil() as i32,
            )
            .shared(whole),
            Some(_) => Area(0, 0, 0, 0),
            None => whole,
        };
        if pixels.is_empty() {
            return Err("`area` must be the left, the top, the right and the bottom of a part of the screen, which is 1920 × 1080.".into());
        }
        let Area(left, top, right, bottom) = pixels;
        let [left, right] = [left, right].map(|x| f64::from(x) / across);
        let [top, bottom] = [top, bottom].map(|y| f64::from(y) / down);
        Ok(Self { pixels, screen: [left, top, right, bottom] })
    }

    /// This part of an image, in another size.
    fn cut(&self, picture: &Image, (width, height): (usize, usize)) -> Image {
        let part = picture.part(self.pixels);
        if (part.width, part.height) == (width, height) {
            return part;
        }
        let part = image::RgbaImage::from_raw(part.width as u32, part.height as u32, part.pixels)
            .expect("an image has all its pixels");
        let pixels = imageops::resize(&part, width as u32, height as u32, FilterType::Triangle).into_raw();
        Image { width, height, pixels }
    }

    /// Lines at round places of the screen, with their numbers, for an image of some size.
    fn grid(&self, (width, height): (usize, usize)) -> Vec<Line> {
        /// Pixels between two lines, for their numbers to be read.
        const APART: f64 = 90.0;
        const COLOR: Color = Color([0, 255, 255, 150]);
        let [left, top, right, bottom] = self.screen;
        let (width, height) = (width as f64, height as f64);
        let scale = width / (right - left);
        let steps = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0];
        let step = steps.into_iter().find(|step| step * scale >= APART).unwrap_or(1000.0);
        let places = |from: f64, to: f64| {
            let first = (from / step).ceil() as i64;
            (first..).map(move |at| at as f64 * step).take_while(move |&place| place < to)
        };
        let mut lines = vec![Line { to: Time::of_image(1, 1.0), ..Line::default() }];
        let mut rule = |at: [f64; 2], size: [f64; 2]| {
            lines[0].shapes.push(Shape::new(Form::Rect { at, size }, COLOR));
        };
        places(left, right).for_each(|x| rule([(x - left) * scale, 0.0], [1.0, height]));
        places(top, bottom).for_each(|y| rule([0.0, (y - top) * scale], [width, 1.0]));
        lines.extend(places(left, right).map(|x| label(&x.to_string(), [(x - left) * scale, 16.0])));
        // The first row has the other numbers.
        let rows = places(top, bottom).filter(|y| (y - top) * scale > 30.0);
        lines.extend(rows.map(|y| label(&y.to_string(), [18.0, (y - top) * scale + 6.0])));
        lines
    }
}

/// Some words, with the middle of their bottom at a pixel.
pub(super) fn label(words: &str, [x, y]: [f64; 2]) -> Line {
    Line {
        to: Time::of_image(1, 1.0),
        text: format!("{{pos {x} {y}}}{{size 15}}{{box #000000b0}}{words}"),
        ..Line::default()
    }
}

/// Draws marks on an image, whose places are its pixels.
pub(super) fn mark(image: &mut Image, marks: &[Line], project: &Project, edition: Edition) {
    let mut video = Video::new("");
    marks.iter().for_each(|mark| _ = video.add(mark.clone()));
    let show: Show = video.in_studio(edition, project.fonts());
    let (width, height) = (image.width, image.height);
    image.lay(&show.draw_in(Time::default(), [0.0, 0.0, width as f64, height as f64], (width, height)), 0, 0);
}

/// Where the images are on their sheet.
struct Table {
    columns: usize,
    rows: usize,
    /// Pixels of an image.
    cell: (usize, usize),
    is_alone: bool,
}

impl Table {
    /// The arrangement that shows the largest images.
    fn new(count: usize, part: Area) -> Self {
        let fit = |room: (usize, usize)| {
            let scale = (room.0 as f64 / part.width() as f64).min(room.1 as f64 / part.height() as f64);
            let side = |side: usize| ((side as f64 * scale).round() as usize).max(1);
            (side(part.width()), side(part.height()))
        };
        if count == 1 {
            return Self { columns: 1, rows: 1, cell: fit(ROOM), is_alone: true };
        }
        let with = |columns: usize| {
            let rows = count.div_ceil(columns);
            let room = (SHEET.0 / columns - GAP, (SHEET.1 / rows).saturating_sub(GAP + CAPTION).max(1));
            Self { columns, rows, cell: fit(room), is_alone: false }
        };
        (1..=count).map(with).max_by_key(|table| table.cell.0).expect("there is an image")
    }

    fn step(&self) -> (usize, usize) {
        (self.cell.0 + GAP, self.cell.1 + GAP + CAPTION)
    }

    fn width(&self) -> usize {
        if self.is_alone { self.cell.0 } else { self.columns * self.step().0 }
    }

    fn height(&self) -> usize {
        if self.is_alone { self.cell.1 } else { self.rows * self.step().1 }
    }

    fn place(&self, image: usize) -> (usize, usize) {
        let (across, down) = self.step();
        (image % self.columns * across, image / self.columns * down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_spread() {
        let images: Vec<_> = (10..=50).collect();
        assert_eq!(spread(&images, 5), [10, 20, 30, 40, 50]);
        assert_eq!(spread(&images, 1), [10]);
        assert_eq!(spread(&images[..3], 5), [10, 11, 12]);
    }

    #[test]
    fn a_sheet_is_never_larger_than_a_model_sees() {
        for part in [Area(0, 0, 1280, 720), Area(0, 0, 10, 400), Area(3, 5, 900, 12)] {
            for count in 1..=MOST_IMAGES {
                let table = Table::new(count, part);
                assert!(table.columns * table.rows >= count);
                assert!(table.width() <= SHEET.0 && table.height() <= SHEET.1, "{count}: {part:?}");
            }
        }
    }
}
