//! The sound of a video, drawn for an agent that cannot hear it, with the moments where something starts and stops.

use std::ops::Range;

use sgp_engine::bink::Sound;
use sgp_engine::bink::trace::{COLUMNS, LEVELS, ROWS, Spectrum, ends, levels, starts, volumes};
use sgp_engine::videos::{Color, Form, Line, Shape, Time, Video};
use sgp_engine::{Image, Quality};

use super::sheet::{asked, label, mark};
use super::{Reel, film, read};
use crate::mcp::tools::Arguments;
use crate::mcp::{Answer, Content, Server};

/// The picture is as wide as a model sees, and each of its rows shows so many seconds, unless there are too many rows.
const WIDTH: usize = 1536;
const SECONDS: f64 = 15.0;
const MOST_ROWS: usize = 8;
/// Heights in a row, from the top: the moments, the wave, the spectrum and the lines.
const RULER: usize = 20;
const WAVE: usize = 48;
const LINES: usize = 20;
const APART: usize = 8;
const ROW: usize = RULER + WAVE + ROWS + LINES + APART;

const BACK: [u8; 4] = [24, 24, 24, 255];
const WAVES: [u8; 4] = [255, 168, 98, 255];
const STARTS: Color = Color([90, 230, 120, 200]);
const ENDS: Color = Color([90, 170, 255, 200]);
const RULES: Color = Color([255, 255, 255, 50]);
const BOXES: Color = Color([255, 255, 255, 70]);

pub fn show_sound(server: &mut Server, arguments: &Arguments) -> Answer {
    let progress = server.progress.clone();
    let open = server.open()?;
    let movie = open.movie(arguments.needed("video"))?;
    let reel = Reel::of(film(&movie)?.header());
    let asked = asked(arguments, reel)?.unwrap_or_else(|| vec![(0, reel.count - 1)]);
    let first = asked.iter().map(|&(first, _)| first).min().unwrap_or_default();
    let last = asked.iter().map(|&(_, last)| last).max().unwrap_or_default();
    let Some(sound) = movie.sound(Quality::Standard)? else {
        return Err(format!("{} has no sound.", movie.name).into());
    };
    progress.check()?;

    let samples = sound.mono(0..sound.length).unwrap_or_default();
    let volumes = volumes(&samples, sound.rate);
    let seen = reel.time(first).seconds()..reel.time(last + 1).seconds();
    let within = |moments: Vec<f64>| moments.into_iter().filter(|at| seen.contains(at)).collect::<Vec<_>>();
    let (starts, ends) = (within(starts(&volumes)), within(ends(&volumes)));
    progress.check()?;

    let length = seen.end - seen.start;
    // Half a minute has one image more, and still takes two rows.
    let count = ((length / SECONDS - 0.05).ceil() as usize).clamp(1, MOST_ROWS);
    let step = length / count as f64;
    let video = read(&open.project, movie.name)?;
    let mut sheet = Sheet::new(&sound, &samples, count);
    for row in 0..count {
        let from = seen.start + row as f64 * step;
        sheet.draw(row, from..from + step, [&starts, &ends], &video);
    }
    mark(&mut sheet.image, &sheet.marks, &open.project, open.project.info().edition);

    let tell = |moments: &[f64]| match moments {
        [] => "none".into(),
        moments => {
            let image = |&at: &f64| reel.tell(Time::new(at).unwrap_or_default().image(reel.rate));
            moments.iter().map(image).collect::<Vec<_>>().join(", ")
        }
    };
    let text = format!(
        "{}: {reel}.\nIts sound from the image {} to {}, with {:.1} s on each row: the wave, then the sounds from high to low, then the lines with their numbers.\nSomething starts to be heard, in green, on the images: {}.\nIt stops, in blue, on the images: {}.\nMusic and noises are among them.\n",
        movie.name,
        reel.tell(first),
        reel.tell(last),
        step,
        tell(&starts),
        tell(&ends),
    );
    Ok(vec![Content::Text(text), Content::Picture(sheet.image)])
}

struct Sheet<'a> {
    sound: &'a Sound,
    spectrum: Spectrum,
    levels: Vec<[f32; 2]>,
    /// How far the wave goes from the silence.
    highest: f32,
    image: Image,
    /// What goes over the image.
    marks: Vec<Line>,
}

impl<'a> Sheet<'a> {
    fn new(sound: &'a Sound, samples: &[f32], rows: usize) -> Self {
        let levels = levels(samples, sound.rate);
        let highest = levels.iter().flatten().fold(0.05_f32, |highest, level| highest.max(level.abs()));
        let shapes = Line { to: Time::of_image(1, 1.0), ..Line::default() };
        let image = Image::filled(WIDTH, rows * ROW - APART, BACK);
        Self { sound, spectrum: Spectrum::default(), levels, highest, image, marks: vec![shapes] }
    }

    /// Draws what is heard during some seconds.
    fn draw(&mut self, row: usize, seconds: Range<f64>, [starts, ends]: [&[f64]; 2], video: &Video) {
        let scale = WIDTH as f64 / (seconds.end - seconds.start);
        let top = row * ROW + RULER;
        let moment = |x: usize| seconds.start + x as f64 / scale;
        let place = |at: f64| (at - seconds.start) * scale;

        let columns = (seconds.start * COLUMNS as f64) as usize..(seconds.end * COLUMNS as f64).ceil() as usize;
        let spectrum = self.spectrum.draw(self.sound, columns.clone());
        for x in 0..WIDTH {
            let part = [moment(x), moment(x + 1)].map(|at| (at * LEVELS as f64) as usize);
            let heard = self.levels.get(part[0]..part[1].max(part[0] + 1).min(self.levels.len())).unwrap_or_default();
            let [low, high] =
                heard.iter().fold([0.0_f32; 2], |[low, high], part| [low.min(part[0]), high.max(part[1])]);
            let y = |level: f32| top + ((1.0 - level / self.highest) / 2.0 * (WAVE - 1) as f32).round() as usize;
            for y in y(high)..=y(low) {
                self.image.pixels[4 * (y * WIDTH + x)..][..4].copy_from_slice(&WAVES);
            }
            let Some(spectrum) = &spectrum else { continue };
            let column = ((moment(x) * COLUMNS as f64) as usize - columns.start).min(spectrum.width - 1);
            for y in 0..ROWS {
                let to = 4 * ((top + WAVE + y) * WIDTH + x);
                self.image.pixels[to..to + 4].copy_from_slice(&spectrum.row(y)[column]);
            }
        }

        let mut rule = |at: f64, top: usize, size: [f64; 2], color: Color| {
            self.marks[0].shapes.push(Shape::new(Form::Rect { at: [at, top as f64], size }, color));
        };
        let height = (WAVE + ROWS) as f64;
        let apart = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0].into_iter().find(|step| step * scale >= 70.0).unwrap_or(10.0);
        let moments = (seconds.start / apart).ceil() as u32..=(seconds.end / apart) as u32;
        let moments: Vec<_> = moments.map(|number| f64::from(number) * apart).collect();
        moments.iter().for_each(|&at| rule(place(at), top, [1.0, height], RULES));
        for (moments, color) in [(starts, STARTS), (ends, ENDS)] {
            let shown = moments.iter().filter(|at| seconds.contains(at));
            shown.for_each(|&at| rule(place(at), top, [2.0, height], color));
        }
        let mut numbers = Vec::new();
        for (number, line) in (1..).zip(video.lines()) {
            let [from, to] = [line.from, line.to].map(|at| place(at.seconds()).clamp(0.0, WIDTH as f64));
            if from < to {
                rule(from, top + WAVE + ROWS + 2, [(to - from - 1.0).max(1.0), LINES as f64 - 2.0], BOXES);
                numbers.push((number, f64::midpoint(from, to)));
            }
        }

        // What is cut at an end of the row says something else.
        let is_whole = |x: &f64| (24.0..WIDTH as f64 - 24.0).contains(x);
        let above = moments.iter().map(|&at| (format!("{} s", (at * 10.0).round() / 10.0), place(at)));
        self.marks.extend(above.filter(|(_, x)| is_whole(x)).map(|(words, x)| label(&words, [x, top as f64 - 3.0])));
        let under = (top + WAVE + ROWS + LINES - 2) as f64;
        self.marks.extend(numbers.iter().map(|(number, x)| label(&number.to_string(), [*x, under])));
    }
}
