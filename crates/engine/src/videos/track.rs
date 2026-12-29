//! Follows a point or a surface of a video, and gives the path that a line needs to stay on it.
//!
//! The image where someone showed the surface is the model for all the others: it is put on each of them, with its blur,
//! until it fits. A mistake on an image does not add up with those of the images before it. When the surface changed too
//! much, the last image where it was found becomes the model.

mod field;
mod follower;
mod pattern;

use std::ops::Range;
use std::sync::Arc;

use super::Time;
use super::line::{LARGEST_BLUR, Line, Row, Surface, Track, hundredth, is_a_place};
use super::plane::{Plane, corners};
use super::show::SCREEN;
use crate::error::{Error, Result};
use crate::progress::Progress;
use field::{Small, WIDTH};
use follower::{Follower, Place};
use pattern::{Corners, area};

/// Images read at once to go back in a video: each jump costs the reading of many others.
const GROUP: u32 = 64;
/// A surface that is lost on more images in a row is gone.
const MOST_LOST: u32 = 20;
/// Pixels of the screen in one of the search.
const SCALE: f64 = SCREEN[0] / WIDTH as f64;
/// A place on the screen counts from the edge of the first pixel, and one of the search from its middle.
const MIDDLE: f64 = 0.5;

/// Gives the images of a video.
///
/// They are asked in an order that a video can be read in: the image where the search starts, those after it one by one,
/// then those before it by groups, each of them in the order of the video.
pub trait Images {
    /// An image, by its number from 0.
    fn gray(&mut self, number: u32) -> Result<Gray<'_>>;
}

/// The light of an image, from its top left. It covers all of the screen, whatever its size is.
#[derive(Debug, Clone, Copy)]
pub struct Gray<'a> {
    pub width: usize,
    pub height: usize,
    /// From a row to the next one, in `pixels`.
    pub pitch: usize,
    pub pixels: &'a [u8],
}

/// Where a search starts, and how far it goes. To keep what was found before the start, `first` is the start too, and
/// so is `last` to keep what was found after it.
#[derive(Debug, Clone, Copy)]
pub struct Span {
    pub start: u32,
    pub first: u32,
    pub last: u32,
    /// Images each second.
    pub rate: f64,
}

/// What was found of a point or a surface.
#[derive(Debug)]
pub struct Followed<const N: usize> {
    pub start: Time,
    /// Only the images where something changes, with the last one before that.
    pub path: Vec<Row<N>>,
    /// The images that were looked at, in the order of the video.
    pub images: Vec<Seen>,
    /// The first and the last image where it was found.
    pub first: u32,
    pub last: u32,
    /// Why nothing more was searched before and after these images. Nothing if the span stops at the start.
    pub ends: [Option<End>; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub image: u32,
    /// How much it looks like what is followed, from 0 to 1. Nothing if it is lost.
    pub quality: Option<f64>,
}

/// Why a search stopped.
#[derive(Debug)]
pub enum End {
    /// There are no more images. It can be lost on the last ones.
    Done,
    /// It is lost for too long.
    Lost,
    /// An image cannot be read.
    Unreadable(Error),
}

/// Why nothing was searched.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// Every place looks like the others.
    #[error("nothing can be followed there")]
    Plain,
    /// Corners that are not around a surface, that are too close or out of the screen, or an image that is not there.
    #[error("nothing is there")]
    BadStart,
    /// The first image cannot be read, or someone cancelled.
    #[error(transparent)]
    Error(#[from] Error),
}

impl Span {
    /// All the images that show a line, from one of them.
    pub fn of(line: &Line, start: u32, rate: f64) -> Self {
        Self { start, first: line.from.first_image(rate), last: line.to.first_image(rate).saturating_sub(1), rate }
    }

    fn is_right(&self) -> bool {
        // Two images never have the same time.
        (1.0..=1000.0).contains(&self.rate)
            && Time::new(f64::from(self.last) / self.rate).is_some()
            && (self.first..=self.last).contains(&self.start)
    }
}

/// Follows a point of the screen. The rows have its place, and how much it turned since the start.
pub fn follow_point(
    images: &mut impl Images,
    span: Span,
    place: [f64; 2],
    progress: &Progress,
) -> Result<Followed<3>, Refusal> {
    /// Half of the side of the square that is followed around the point.
    const AROUND: f64 = 72.0;
    let [x, y] = place;
    let around = corners([x - AROUND, y - AROUND, x + AROUND, y + AROUND]);
    follow(images, span, &around, true, progress, |_, corners, place| {
        let [a, _, c, _] = corners;
        [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0, place.angle.to_degrees()]
    })
}

/// Follows what is between four corners of the screen: top left, top right, bottom right, bottom left. The rows have
/// their place, and the blur in pixels of the surface as it is at the start.
pub fn follow_surface(
    images: &mut impl Images,
    span: Span,
    corners: [[f64; 2]; 4],
    progress: &Progress,
) -> Result<Followed<10>, Refusal> {
    follow(images, span, &corners, false, progress, |at, corners, place| {
        Row::of_surface(at, corners, place.blur.map(|blur| (blur * SCALE).min(LARGEST_BLUR))).values
    })
}

impl<const N: usize> Followed<N> {
    /// Whether a time is on a side of the start that was not searched.
    fn leaves(&self, at: Time) -> bool {
        let [before, after] = &self.ends;
        at < self.start && before.is_none() || at > self.start && after.is_none()
    }
}

impl Track {
    /// Puts what was found in the path, which is empty for a new track. The side of the start that was not searched
    /// stays as it was.
    pub fn renew(&mut self, found: &Followed<3>) {
        let turned = if self.path.is_empty() {
            self.start = found.start;
            0.0
        } else {
            Row::between(&self.path, found.start)[2]
        };
        self.path.retain(|row| found.leaves(row.at));
        let rows =
            found.path.iter().map(|&Row { at, values: [x, y, angle] }| Row { at, values: [x, y, angle + turned] });
        self.path.extend(rows);
        self.path.sort_by_key(|row| row.at);
    }
}

impl Surface {
    /// Puts what was found in the path, which is empty for a new surface. The side of the start that was not searched
    /// stays as it was, with what was added to it by hand.
    pub fn renew(&mut self, found: &Followed<10>) {
        let mut blur = [0.0; 2];
        if self.path.is_empty() {
            self.start = found.start;
        } else {
            blur = self.at(found.start).1;
            let times = self.path.iter().map(|row| row.at).chain(self.fix.iter().map(|row| row.at)).chain([self.start]);
            let mut times: Vec<_> = times.filter(|&at| found.leaves(at)).collect();
            times.sort_unstable();
            times.dedup();
            let row = |at: Time| {
                let (corners, blur) = self.at(at);
                Row::of_surface(at, corners, blur)
            };
            self.path = times.into_iter().map(row).collect();
        }
        self.fix.clear();
        self.path.extend(&found.path);
        self.path.sort_by_key(|row| row.at);
        // What was found is more blurred than the image where the search started, and counts in its pixels.
        let size = |at: Time| area(&self.at(at).0).sqrt();
        let scale = size(self.start) / size(found.start);
        for row in self.path.iter_mut().filter(|row| !found.leaves(row.at)) {
            for (value, blur) in row.values[8..].iter_mut().zip(blur) {
                *value = hundredth((*value * scale).hypot(blur).min(LARGEST_BLUR));
            }
        }
    }
}

impl Surface {
    /// Puts the corners somewhere by hand at a time. Between two times that someone corrected, what was added goes from
    /// one to the other.
    pub fn correct(&mut self, at: Time, corners: [[f64; 2]; 4]) {
        let found = Row::between(&self.path, at);
        let values = std::array::from_fn(|value| corners.as_flattened()[value] - found[value]);
        self.fix.retain(|row| row.at != at);
        self.fix.push(Row { at, values });
        self.fix.sort_by_key(|row| row.at);
    }

    /// Puts the corners somewhere else where the line was written. The line goes on moving as it did: they are only
    /// other points of the same surface.
    pub fn place(&mut self, corners: [[f64; 2]; 4]) {
        let start = self.at(self.start).0;
        let moved = |from: &Corners, to: Corners| {
            let plane = Plane::between(from, &to).and_then(|plane| plane.places(&corners)?.try_into().ok());
            plane.unwrap_or(to)
        };
        let fixed: Vec<_> = self.fix.iter().map(|row| (row.at, moved(&start, self.at(row.at).0))).collect();
        if self.path.iter().all(|row| row.at != self.start) {
            self.path.push(Row { at: self.start, values: Row::between(&self.path, self.start) });
            self.path.sort_by_key(|row| row.at);
        }
        let found = Row { at: self.start, values: Row::between(&self.path, self.start) }.corners();
        for row in &mut self.path {
            let place = if row.at == self.start { corners } else { moved(&found, row.corners()) };
            row.values[..8].copy_from_slice(place.as_flattened());
        }
        self.fix.clear();
        for (at, place) in fixed {
            // Nothing is added there any more.
            if at != self.start {
                self.correct(at, place);
            }
        }
    }
}

fn follow<const N: usize>(
    images: &mut impl Images,
    span: Span,
    at: &Corners,
    is_point: bool,
    progress: &Progress,
    row: impl Fn(Time, Corners, &Place) -> [f64; N],
) -> Result<Followed<N>, Refusal> {
    /// Below this contrast, a place looks like the others.
    const PLAIN: [f64; 2] = [4.0, 3.0];
    if !span.is_right() || !at.iter().copied().all(is_a_place) {
        return Err(Refusal::BadStart);
    }
    progress.check()?;
    let image = Small::new(&images.gray(span.start)?).ok_or(Refusal::BadStart)?;
    let at = at.map(|corner| corner.map(|side| side / SCALE - MIDDLE));
    let mut follower = Follower::new(Arc::new(image), at, is_point).ok_or(Refusal::BadStart)?;
    if follower.contrast() < PLAIN[usize::from(is_point)] {
        return Err(Refusal::Plain);
    }
    let start = (span.start, Some(follower.told()));
    let share = (span.last - span.start) as f32 / (span.last - span.first).max(1) as f32;

    progress.stage(0.0, share, count(span.last - span.start));
    let groups = (span.start..span.last).map(|before| before + 1..before + 2);
    let mut after = Vec::new();
    let last_end = search(images, groups, follower.clone(), progress, &mut after)?;
    progress.stage(share, 1.0, count(span.start - span.first));
    let groups = (span.first..span.start).rev().step_by(GROUP as usize);
    let groups = groups.map(|last| (last + 1).saturating_sub(GROUP).max(span.first)..last + 1);
    let mut before = Vec::new();
    let first_end = search(images, groups, follower, progress, &mut before)?;

    let places: Vec<_> = before.into_iter().rev().chain([start]).chain(after).collect();
    let seen = |&(image, place): &(u32, Option<Place>)| Seen { image, quality: place.map(|place| place.likeness) };
    let rows = places.iter().filter_map(|&(image, place)| {
        let (at, place) = (Time::of_image(image, span.rate), place?);
        let corners = place.corners.map(|corner| corner.map(|side| (side + MIDDLE) * SCALE));
        Some(Row { at, values: row(at, corners, &place).map(hundredth) })
    });
    let start = Time::of_image(span.start, span.rate);
    let mut found = places.iter().filter(|(_, place)| place.is_some()).map(|(image, _)| *image);
    let first = found.next().unwrap_or(span.start);
    Ok(Followed {
        start,
        path: changes(&rows.collect::<Vec<_>>(), start),
        images: places.iter().map(seen).collect(),
        first,
        last: found.next_back().unwrap_or(first),
        ends: [(span.first < span.start).then_some(first_end), (span.start < span.last).then_some(last_end)],
    })
}

/// How many steps some images are: one is done when it is read, and when it was looked at.
fn count(images: u32) -> u64 {
    u64::from(images) * 2
}

/// Looks at groups of images, from the last one of each to its first one.
fn search(
    images: &mut impl Images,
    groups: impl Iterator<Item = Range<u32>>,
    mut follower: Follower,
    progress: &Progress,
    seen: &mut Vec<(u32, Option<Place>)>,
) -> Result<End> {
    for group in groups {
        let (mut read, mut failure) = (Vec::with_capacity(group.len()), None);
        for number in group {
            match images.gray(number) {
                Ok(image) => read.push((number, Small::new(&image).map(Arc::new))),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(error) => {
                    // The search stops there, and those after it come first.
                    read.clear();
                    failure = Some(error);
                }
            }
            progress.advance(1)?;
        }
        for (number, image) in read.into_iter().rev() {
            seen.push((number, follower.next(image)));
            if follower.lost() > MOST_LOST {
                return Ok(End::Lost);
            }
            progress.advance(1)?;
        }
        if let Some(error) = failure {
            return Ok(End::Unreadable(error));
        }
    }
    Ok(End::Done)
}

/// The rows without those that are between two others that are the same.
fn changes<const N: usize>(rows: &[Row<N>], start: Time) -> Vec<Row<N>> {
    let is_kept = |&(number, row): &(usize, &Row<N>)| {
        let is_same = |other: Option<&Row<N>>| other.is_some_and(|other| other.values == row.values);
        let before = number.checked_sub(1).and_then(|before| rows.get(before));
        row.at == start || !is_same(before) || !is_same(rows.get(number + 1))
    };
    rows.iter().enumerate().filter(is_kept).map(|(_, row)| *row).collect()
}

#[cfg(test)]
mod tests;
