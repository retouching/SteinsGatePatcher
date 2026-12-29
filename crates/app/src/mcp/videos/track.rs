//! The tool that makes a line follow something of its video.

use std::fmt::Write;

use sgp_engine::Progress;
use sgp_engine::bink::Film;
use sgp_engine::videos::{
    End, Followed, Images, Line, Refusal as NotFollowed, Seen, Span, Surface, Track, Video, follow_point,
    follow_surface,
};

use super::lines::{Written, check, place_of};
use super::{Reel, counted, film, write_problems};
use crate::mcp::tools::Arguments;
use crate::mcp::{Answer, ENGLISH, Refusal, Server, said};

/// The images that are searched, from the one where the search starts.
pub const SIDES: &[&str] = &["both", "before", "after"];

pub fn track_video(server: &mut Server, arguments: &Arguments) -> Answer {
    let progress = server.progress.clone();
    let open = server.open()?;
    let movie = open.movie(arguments.needed("video"))?;
    let mut film = film(&movie)?;
    let reel = Reel::of(film.header());
    let mut video = open.known_lines(&movie)?;
    let place = place_of(&video, arguments.number("line").unwrap_or(1))?;
    let image = arguments.number("image").unwrap_or(0) as u32;
    reel.check(image)?;
    let mut line = video.line(place).clone();
    let (first, last) = reel.of_line(&line).ok_or("This line shows on no image: change its times first.")?;
    let last = last.min(reel.count - 1);
    if !(first..=last).contains(&image) {
        return Err(
            format!("Line {} does not show on the image {image}: it goes from {first} to {last}.", place + 1).into()
        );
    }

    let corners = arguments.points("corners").try_into().ok();
    let point = arguments.numbers("point").map(|point| [point[0], point[1]]);
    let mut out = String::new();
    match (point, corners) {
        (None, corners) if arguments.flag("by_hand") => {
            let surface = line.surface.as_mut().ok_or(
                "This line follows no surface yet: `by_hand` corrects one that was followed. Call track_video without it \
                 first, or write a surface with `write_lines`.",
            )?;
            correct(&mut out, surface, corners, image, (first, last), reel);
        }
        (Some(_), None) if arguments.flag("by_hand") => {
            return Err(
                "`by_hand` is for the corners of a surface. For a point, search again from this image, on one side."
                    .into(),
            );
        }
        (None, Some(corners)) => {
            let span = span(&line, image, arguments, reel);
            go_to(&mut film, image, &progress)?;
            let found =
                follow_surface(&mut film, span, corners, &progress).map_err(|reason| refused(reason, "surface"))?;
            if line.track.take().is_some() {
                out += "The line does not follow its point any more: it cannot follow both.\n";
            }
            line.surface.get_or_insert_with(Surface::default).renew(&found);
            tell(&mut out, &found, span, reel);
        }
        (Some(point), None) => {
            let span = span(&line, image, arguments, reel);
            go_to(&mut film, image, &progress)?;
            let found = follow_point(&mut film, span, point, &progress).map_err(|reason| refused(reason, "point"))?;
            if line.surface.take().is_some() {
                out += "The line does not follow its surface any more: it cannot follow both.\n";
            }
            let track = line.track.get_or_insert_with(Track::default);
            track.renew(&found);
            track.turn = arguments.flag("turn");
            tell(&mut out, &found, span, reel);
        }
        _ => return Err("track_video needs `point` or `corners`, and not both.".into()),
    }
    let former = video.clone();
    video.set(place, line);
    let written = Written { name: format!("line {}", place + 1), place, former: Some(place) };
    check(&former, &video, &[written], reel, &open.project)?;
    let video = open.save_lines(&movie, reel, video)?;
    let _ = writeln!(out, "It is written in the line {} of {}.", place + 1, Video::path_of(movie.name));
    write_problems(&mut out, &video.problems(Some(reel.end), open.project.fonts()));
    said(out)
}

/// Puts the corners where the agent wants them on an image, or keeps them where they are.
fn correct(
    out: &mut String,
    surface: &mut Surface,
    corners: Option<[[f64; 2]; 4]>,
    image: u32,
    (first, last): (u32, u32),
    reel: Reel,
) {
    let at = reel.time(image);
    let Some(corners) = corners else {
        surface.correct(at, surface.at(at).0);
        let _ =
            writeln!(out, "What you correct on other images does not move the image {} any more.", reel.tell(image));
        return;
    };
    surface.correct(at, corners);
    let known = || surface.fix.iter().map(|row| row.at).chain([surface.start]);
    let from = known().filter(|&time| time < at).max().map_or(first, |time| time.image(reel.rate).max(first));
    let to = known().filter(|&time| time > at).min().map_or(last, |time| time.image(reel.rate).min(last));
    let _ = writeln!(
        out,
        "The corners are where you put them on the image {}. This also moves those between the images {from} and {to}.",
        reel.tell(image)
    );
}

/// The images of a line on the sides that the agent wants.
fn span(line: &Line, image: u32, arguments: &Arguments, reel: Reel) -> Span {
    let mut span = Span::of(line, image, reel.rate);
    span.last = span.last.min(reel.count - 1);
    match arguments.text("side") {
        Some("before") => span.last = image,
        Some("after") => span.first = image,
        _ => {}
    }
    span
}

/// Goes to the image where the search starts. It can be minutes after the last one that needs nothing before it, and
/// the agent can give up meanwhile.
fn go_to(film: &mut Film, image: u32, progress: &Progress) -> Result<(), Refusal> {
    /// Images read before looking at whether someone still waits.
    const STEP: usize = 256;
    let key = (0..=image).rev().find(|&key| film.header().is_key(key as usize)).unwrap_or(0);
    for number in (key..=image).step_by(STEP) {
        film.gray(number)?;
        progress.check()?;
    }
    Ok(())
}

fn refused(reason: NotFollowed, what: &str) -> Refusal {
    match reason {
        NotFollowed::Plain => format!(
            "Nothing can be followed there: each place looks like those around it. Give a {what} with more to see in it, \
             or write the path yourself with `write_lines`. What does not move needs none."
        )
        .into(),
        NotFollowed::BadStart if what == "point" => "`point` must be on the screen, which is 1920 × 1080.".into(),
        NotFollowed::BadStart => "`corners` must be around a surface of the screen, which is 1920 × 1080: top left, top \
            right, bottom right, bottom left."
            .into(),
        NotFollowed::Error(error) => error.into(),
    }
}

/// Tells what was found, and what to look at.
fn tell<const N: usize>(out: &mut String, found: &Followed<N>, span: Span, reel: Reel) {
    /// Groups of images whose likeness is told.
    const GROUPS: usize = 8;
    let there: Vec<_> = found.images.iter().filter(|seen| (found.first..=found.last).contains(&seen.image)).collect();
    let lost = there.iter().filter(|seen| seen.quality.is_none()).count();
    let [first, last] = [found.first, found.last].map(|image| reel.tell(image));
    let _ = writeln!(out, "Found on the images {first} to {last}.");
    if lost > 0 {
        let runs = there.chunk_by(|a, b| a.quality.is_some() == b.quality.is_some());
        let runs = runs.filter(|run| run[0].quality.is_none()).map(|run| range(run[0].image, run[run.len() - 1].image));
        let _ = writeln!(
            out,
            "Lost on {} between them ({}): it goes straight from the image before to the one after.",
            counted(lost, "image"),
            runs.collect::<Vec<_>>().join(", ")
        );
    }
    let worst = |group: &[&Seen]| {
        let known = group.iter().filter_map(|seen| Some((seen.quality?, seen.image)));
        known.min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let groups: Vec<_> = there
        .chunks(there.len().div_ceil(GROUPS).max(1))
        .filter_map(|group| Some((group[0].image, group[group.len() - 1].image, format!("{:.2}", worst(group)?.0))))
        .collect();
    let groups = groups.chunk_by(|a, b| a.2 == b.2).map(|same| {
        let (first, last, quality) = (same[0].0, same[same.len() - 1].1, &same[0].2);
        format!("{} {quality}", range(first, last))
    });
    let _ = write!(
        out,
        "How much it looks like the image {}, at worst: {}.",
        span.start,
        groups.collect::<Vec<_>>().join(", ")
    );
    let _ = match worst(&there) {
        Some((least, image)) if least < 0.995 => writeln!(out, " The least sure is the image {image}."),
        _ => writeln!(out),
    };

    // The place of the corners, or of the point, comes first in a row.
    let places = if N == 3 { 2 } else { 8 };
    if let Some(start) = found.path.iter().find(|row| row.at == found.start) {
        let far = found.path.iter().flat_map(|row| row.values[..places].iter().zip(&start.values));
        let farthest = far.map(|(value, start)| (value - start).abs()).fold(0.0, f64::max);
        let _ = writeln!(out, "It moves by up to {farthest:.1} pixels from there.");
    }
    let sides = [("from", "before", "comes", found.first, span.first), ("to", "after", "goes", found.last, span.last)];
    for ((name, side, moves, reached, wanted), end) in sides.into_iter().zip(&found.ends) {
        let error = match end {
            Some(End::Unreadable(error)) => format!(" ({})", ENGLISH.error_in_the_studio(error)),
            Some(_) if reached != wanted => String::new(),
            _ => continue,
        };
        let _ = writeln!(
            out,
            "Nothing is found {side} the image {reached}{error}: the line does not move between it and the image {wanted}. \
             If what it follows {moves} there, write its `{name}` with `write_lines`: {}.",
            reel.tell(reached)
        );
    }
}

fn range(first: u32, last: u32) -> String {
    if first == last { first.to_string() } else { format!("{first}-{last}") }
}
