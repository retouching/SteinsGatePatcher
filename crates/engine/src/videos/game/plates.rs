//! Puts what shows during the videos on plates, which take the place of backgrounds of the game.
//!
//! A plate has 1920 × 3240 pixels, like many backgrounds. It counts in units of 1.5 pixels, and the screen has 1280 ×
//! 720 of them. A background shows a cell of its plate on the whole screen: a smaller cell is less sharp, and leaves
//! room for others. A line that moves has a larger area, and the cell goes around in it.
//!
//! What shows at the same time is in one cell, except the lines that move or fade: they have a background each. There
//! are four of them, and the next plates have to be loaded in time. When this does not fit, more things share a
//! background, then the cells are smaller, then what changes all the time does it less often.

use std::collections::BTreeSet;

use super::super::show::{Change, Layer, Part, Piece, Show};
use super::super::{Time, show};
use super::follower::{Action, EARLY, OPAQUE, Reel, Row, SLOTS, TICKS};
use crate::image::{Area, Image};

/// Size of a plate, and of a screen, in units.
const PLATE: [i32; 2] = [1280, 2160];
/// Two units are three pixels.
const PIXELS: [i32; 2] = [3, 2];
/// Widths of the cells. Their heights are 9/16 of them, and all these numbers are even: a cell starts on a pixel.
const WIDTHS: [i32; 4] = [1280, 960, 640, 384];
/// The third one was seen in the game, and is sharp enough: smaller ones are for what does not fit.
const SMALL: usize = 2;
/// Entries of `bg.mpk` that no script loads, in any version of the game.
pub const FREE: [usize; 9] = [158, 161, 175, 176, 186, 199, 200, 201, 202];
/// Up to this number of plates, the cells are as large as they can be.
const FEW: usize = FREE.len() + 2;
/// Up to this number of plates, everything that changes does it at each image. They take about 150 megabytes, and their
/// table makes the script that has it 2.5 times as long.
const MOST: usize = 400;

/// How long before it shows a plate has to be loaded, in ticks.
const LEAD: i32 = 24;
/// Between two loads.
const GAP: i32 = 20;
/// How long the first plates take. The video can start before if nothing shows at its start.
const WAIT: i32 = 60;
const LEAST_WAIT: i32 = 10;
/// The backgrounds that can show at once: the last one loads the next plate.
const TOGETHER: usize = SLOTS.len() - 1;
/// How long a drawing that changes all the time stays, at least.
const PATIENCES: [i32; 7] = [0, 4, 6, 8, 12, 20, 30];

/// A video with lines.
#[derive(Debug)]
pub struct Film {
    pub number: usize,
    pub show: Show,
    /// How many images it has each second.
    pub rate: f64,
    pub end: Time,
    /// Whether it starts again when it ends.
    pub loops: bool,
}

/// Everything to put in the game.
#[derive(Debug, Default)]
pub struct Plan {
    pub plates: Vec<Plate>,
    /// The number of each video, and what happens during it. A load has the place of its plate in `plates`.
    pub reels: Vec<(usize, Reel)>,
    /// The videos and their lines that the game would not have the time to show.
    pub left_out: BTreeSet<(usize, usize)>,
}

#[derive(Debug, Clone, Default)]
pub struct Plate {
    /// The place of its video among those of the plan.
    film: usize,
    drawings: Vec<Drawing>,
    /// From the top to the bottom.
    bands: Vec<Band>,
    /// When something of the plate shows, and above how many others.
    uses: Vec<(i32, i32, usize)>,
}

/// Cells next to each other.
#[derive(Debug, Clone)]
struct Band {
    top: i32,
    height: i32,
    width: i32,
    cells: i32,
}

/// What is drawn at some place of a plate.
#[derive(Debug, Clone)]
struct Drawing {
    /// What the screen shows of it, in units.
    width: i32,
    area: Area,
    /// Where the screen starts, from the left and the top of the area.
    start: [i32; 2],
    parts: Vec<Drawn>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    part: (usize, Layer),
    at: Time,
    opacity: f64,
}

/// Some parts of a piece that share a background.
struct Group<'p> {
    parts: Vec<&'p Part>,
    /// One drawing is enough, which goes around in this area.
    moves: Option<Moves>,
}

#[derive(Clone, Copy)]
struct Moves {
    width: i32,
    /// The size of the area, and where the screen is in it before any move.
    size: [i32; 2],
    start: [i32; 2],
}

/// A plate that shows for some time on the same background.
#[derive(Debug, Clone)]
struct Stay {
    from: i32,
    to: i32,
    above: usize,
    plate: usize,
    width: i32,
    looks: Vec<Look>,
    lines: BTreeSet<usize>,
}

/// Where the cell is from some time on, and its opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    at: i32,
    place: [i32; 2],
    opacity: i32,
}

/// How much is given up for everything to fit.
#[derive(Debug, Clone, Copy)]
struct Effort {
    /// Place in `WIDTHS`.
    width: usize,
    /// Everything that shows at the same time is in the same cell.
    is_flat: bool,
    patience: i32,
    /// Leaves out what does not fit.
    gives_up: bool,
}

fn tick(time: Time) -> i32 {
    (time.seconds() * TICKS).round() as i32
}

fn height(width: i32) -> i32 {
    width * 9 / 16
}

fn pixels(units: i32) -> i32 {
    units * PIXELS[0] / PIXELS[1]
}

/// Lays everything out. The widest cells that leave few plates are chosen.
pub fn plan(films: &[Film]) -> Plan {
    let pieces: Vec<_> = films.iter().map(|film| film.show.pieces(film.rate, film.end)).collect();
    let lay_out = |at: usize, least: Least| Layout::of(at, &films[at], &pieces[at], least);
    let mut layouts: Vec<_> = (0..films.len()).map(|at| (Least::default(), lay_out(at, Least::default()))).collect();
    loop {
        let count: usize = layouts.iter().map(|(_, layout)| layout.plates.len()).sum();
        let next = |least: Least| {
            let smaller = (least.width < SMALL && count > FEW).then(|| Least { width: least.width + 1, ..least });
            let is_slow = least.patience + 1 >= PATIENCES.len();
            smaller.or_else(|| (!is_slow && count > MOST).then(|| Least { patience: least.patience + 1, ..least }))
        };
        // The video that takes the most room gives some of it up first.
        let candidates = layouts
            .iter()
            .enumerate()
            .filter_map(|(at, (least, layout))| Some((layout.plates.len(), at, next(*least)?)));
        let Some((_, at, least)) = candidates.max_by_key(|&(plates, ..)| plates) else { break };
        layouts[at] = (least, lay_out(at, least));
    }
    let mut plan = Plan::default();
    for (film, (_, mut layout)) in films.iter().zip(layouts) {
        let first = plan.plates.len() as i32;
        for row in &mut layout.reel.rows {
            if let Action::Load(plate) = &mut row.action {
                *plate += first;
            }
        }
        plan.plates.append(&mut layout.plates);
        plan.left_out.extend(layout.left_out.into_iter().map(|line| (film.number, line)));
        if !layout.reel.rows.is_empty() {
            plan.reels.push((film.number, layout.reel));
        }
    }
    plan
}

/// What a video has to give up at least, by its places in `WIDTHS` and `PATIENCES`.
#[derive(Debug, Clone, Copy, Default)]
struct Least {
    width: usize,
    patience: usize,
}

/// The plates of a video, and when they show.
struct Layout {
    plates: Vec<Plate>,
    reel: Reel,
    left_out: BTreeSet<usize>,
}

impl Layout {
    fn of(at: usize, film: &Film, pieces: &[Piece], least: Least) -> Self {
        let tries = PATIENCES.into_iter().skip(least.patience).flat_map(|patience| {
            let last = if patience >= PATIENCES[3] { WIDTHS.len() } else { SMALL + 1 };
            let widths = move |is_flat: bool| {
                (least.width..last).map(move |width| Effort { width, is_flat, patience, gives_up: false })
            };
            widths(false).chain(widths(true))
        });
        let most = PATIENCES[PATIENCES.len() - 1];
        let last = Effort { width: WIDTHS.len() - 1, is_flat: true, patience: most, gives_up: true };
        let mut tries = tries.chain([last]);
        tries.find_map(|effort| Self::with(at, film, pieces, effort)).expect("the last one leaves out what is too much")
    }

    fn with(at: usize, film: &Film, pieces: &[Piece], effort: Effort) -> Option<Self> {
        let mut plates =
            Plates { film: at, show: &film.show, loops: film.loops, plates: Vec::new(), drawn: Vec::new() };
        let mut stays = Vec::new();
        for piece in pieces {
            for (above, group) in groups(piece, effort).into_iter().enumerate() {
                plates.lay(piece, &group, above, effort, &mut stays);
            }
        }
        // The last images are not shown: when the game stops the video, its last one would stay.
        let seconds = film.end.seconds();
        let (turns, end) = if film.loops {
            turns(seconds)
        } else {
            (1, (((seconds - 2.0 / film.rate) * TICKS).round() as i32 + EARLY).max(1))
        };
        let bound = |turn: i32| (f64::from(turn) * seconds * TICKS).round() as i32;
        let during = |turn: i32| stays.iter().filter_map(move |stay| stay.during(bound(turn), bound(turn + 1)));
        let stays: Vec<_> = (0..turns).flat_map(during).collect();
        let (rows, left_out) = schedule(&stays, film.loops, effort.gives_up)?;
        let first = stays.iter().map(|stay| stay.from).min().unwrap_or_default();
        let loads = rows.iter().take_while(|row| matches!(row.action, Action::Load(_))).count();
        let reel = Reel {
            rows,
            end,
            again: film.loops.then_some(loads),
            wait: if film.loops { 0 } else { (WAIT - first).clamp(LEAST_WAIT, WAIT) },
        };
        Some(Self { plates: plates.plates, reel, left_out })
    }
}

/// How many times a video plays before its length is a whole number of ticks, or almost, and this length.
fn turns(seconds: f64) -> (i32, i32) {
    let length = |turns: i32| f64::from(turns) * seconds * TICKS;
    let error = |turns: i32| (length(turns) - length(turns).round()).abs() / f64::from(turns);
    // The table has all of these turns.
    let cost = |turns: &i32| error(*turns) + 1e-3 * f64::from(*turns);
    let best = (1..=8).min_by(|one, other| cost(one).total_cmp(&cost(other))).unwrap_or(1);
    (best, (length(best).round() as i32).max(1))
}

/// What shares a background during a piece, from the lowest to the highest.
fn groups(piece: &Piece, effort: Effort) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = Vec::new();
    if !effort.is_flat {
        for part in &piece.parts {
            let moves = (part.change == Change::Glides).then(|| moves(part, effort.width)).flatten();
            if let Some(last) = groups.last_mut()
                && match (&last.moves, &moves) {
                    (Some(_), Some(_)) => last.parts[0].steps == part.steps,
                    (None, None) => true,
                    _ => false,
                }
            {
                last.parts.push(part);
            } else {
                groups.push(Group { parts: vec![part], moves });
            }
        }
    }
    if effort.is_flat || groups.len() > TOGETHER {
        groups = vec![Group { parts: piece.parts.iter().collect(), moves: None }];
    }
    groups
}

/// The area that a part needs to move, with the widest cell for which there is one.
fn moves(part: &Part, width: usize) -> Option<Moves> {
    WIDTHS[width..].iter().take_while(|&&small| small >= WIDTHS[SMALL.max(width)]).find_map(|&width| {
        let shifts = || part.steps.iter().map(|step| shift(step, width));
        let [left, top] = [0, 1].map(|axis| shifts().map(|shift| shift[axis]).min().unwrap_or(0));
        let [right, bottom] = [0, 1].map(|axis| shifts().map(|shift| shift[axis]).max().unwrap_or(0));
        // Even, for the drawing to start on a pixel.
        let start = [right, bottom].map(|most| most + most.rem_euclid(2));
        let size = [start[0] - left + width, start[1] - top + height(width)].map(|size| size + size.rem_euclid(2));
        (size[0] <= PLATE[0] && size[1] <= PLATE[1]).then_some(Moves { width, size, start })
    })
}

/// How far a part is from its place, in units of a cell of this width.
fn shift(step: &show::Step, width: i32) -> [i32; 2] {
    step.shift.map(|shift| (shift * f64::from(width) / show::SCREEN[0]).round() as i32)
}

/// How a part is at some time.
fn step_at(part: &Part, at: Time) -> &show::Step {
    part.steps.iter().rfind(|step| step.at <= at).unwrap_or(&part.steps[0])
}

fn opacity(share: f64) -> i32 {
    (share * f64::from(OPAQUE)).round() as i32
}

/// The plates of a video, while they are filled.
struct Plates<'s> {
    film: usize,
    show: &'s Show,
    loops: bool,
    plates: Vec<Plate>,
    /// The drawings that are in a cell, with their plates and their places.
    drawn: Vec<(i32, Vec<Drawn>, usize, [i32; 2])>,
}

impl Plates<'_> {
    /// Gives a place to a group, and tells when it shows.
    fn lay(&mut self, piece: &Piece, group: &Group, above: usize, effort: Effort, stays: &mut Vec<Stay>) {
        // What is at 0 happens before a video that plays once, and it would show before it.
        let first = i32::from(!self.loops);
        let tick = |time: Time| tick(time).max(first);
        let (from, to) = (tick(piece.from), tick(piece.to));
        if from >= to {
            return;
        }
        let lines = group.parts.iter().map(|part| part.line).collect::<BTreeSet<_>>();
        if let Some(Moves { width, size, start }) = group.moves {
            let steps = &group.parts[0].steps;
            let drawn = |part: &&Part| Drawn { part: (part.line, part.layer), at: part.steps[0].at, opacity: 1.0 };
            let parts = group.parts.iter().map(drawn).collect();
            let (plate, [left, top]) = if size == [width, height(width)] {
                self.cell(width, parts, (from, to, above))
            } else {
                self.area(width, size, start, parts, (from, to, above))
            };
            let mut looks: Vec<Look> = Vec::new();
            for step in steps {
                let [right, down] = shift(step, width);
                let place = [left + start[0] - right, top + start[1] - down];
                let look = Look { at: tick(step.at), place, opacity: opacity(step.opacity) };
                match looks.last_mut() {
                    Some(last) if last.at == look.at => *last = look,
                    Some(last) if (last.place, last.opacity) == (look.place, look.opacity) => {}
                    _ => looks.push(look),
                }
            }
            stays.push(Stay { from, to, above, plate, width, looks, lines });
            return;
        }
        let width = WIDTHS[effort.width];
        let mut times: Vec<_> = group.parts.iter().flat_map(|part| &part.steps).map(|step| step.at).collect();
        times.sort_unstable();
        times.dedup();
        let mut last = i32::MIN;
        times.retain(|&time| {
            let is_kept = tick(time) >= last.saturating_add(effort.patience.max(1));
            last = if is_kept { tick(time) } else { last };
            is_kept
        });
        let ends = times.iter().skip(1).map(|&time| tick(time)).chain([to]);
        for (&time, end) in times.iter().zip(ends) {
            let drawn = |part: &&Part| {
                let step = step_at(part, time);
                let at = if part.change == Change::Still { step.at } else { time };
                Drawn { part: (part.line, part.layer), at, opacity: step.opacity }
            };
            let parts = group.parts.iter().map(drawn).collect();
            let start = tick(time);
            let (plate, place) = self.cell(width, parts, (start, end, above));
            let look = Look { at: start, place, opacity: OPAQUE };
            match stays.iter_mut().rfind(|stay| stay.above == above) {
                Some(stay) if stay.to == start && (stay.plate, stay.width) == (plate, width) => {
                    stay.looks.push(look);
                    stay.to = end;
                    stay.lines.extend(&lines);
                }
                _ => stays.push(Stay {
                    from: start,
                    to: end,
                    above,
                    plate,
                    width,
                    looks: vec![look],
                    lines: lines.clone(),
                }),
            }
        }
    }

    /// A cell with some drawings: one that has them already, if its plate can still be there, or a new one.
    fn cell(&mut self, width: i32, parts: Vec<Drawn>, stay: (i32, i32, usize)) -> (usize, [i32; 2]) {
        let is_near = |plate: usize| self.loops || plate + TOGETHER > self.plates.len();
        let looks_the_same = |one: &[Drawn]| {
            one.len() == parts.len()
                && one.iter().zip(&parts).all(|(one, other)| {
                    let is_alike = (one.opacity - other.opacity).abs() < 1e-3 && one.part == other.part;
                    is_alike && self.show.looks_the_same(one.part, one.at, other.at)
                })
        };
        let known = self.drawn.iter().rev().find(|(wide, drawn, plate, _)| {
            *wide == width && is_near(*plate) && self.plates[*plate].is_free(stay) && looks_the_same(drawn)
        });
        if let Some(&(_, _, plate, place)) = known {
            self.plates[plate].uses.push(stay);
            return (plate, place);
        }
        let size = [width, height(width)];
        let (plate, place) = self.room(size, width, stay);
        let area = Area::sized(place[0], place[1], size[0], size[1]);
        self.plates[plate].drawings.push(Drawing { width, area, start: [0; 2], parts: parts.clone() });
        self.drawn.push((width, parts, plate, place));
        (plate, place)
    }

    fn area(
        &mut self,
        width: i32,
        size: [i32; 2],
        start: [i32; 2],
        parts: Vec<Drawn>,
        stay: (i32, i32, usize),
    ) -> (usize, [i32; 2]) {
        let (plate, place) = self.room(size, PLATE[0], stay);
        let area = Area::sized(place[0], place[1], size[0], size[1]);
        self.plates[plate].drawings.push(Drawing { width, area, start, parts });
        (plate, place)
    }

    /// Free room on one of the last plates, or on a new one. Two backgrounds cannot show the same plate at once: it
    /// would be loaded twice.
    fn room(&mut self, size: [i32; 2], width: i32, stay: (i32, i32, usize)) -> (usize, [i32; 2]) {
        let first = if self.loops { 0 } else { self.plates.len().saturating_sub(TOGETHER) };
        for (number, plate) in self.plates.iter_mut().enumerate().skip(first) {
            if plate.is_free(stay)
                && let Some(place) = plate.room(size, width)
            {
                plate.uses.push(stay);
                return (number, place);
            }
        }
        let mut plate = Plate { film: self.film, uses: vec![stay], ..Plate::default() };
        let place = plate.room(size, width).unwrap_or_default();
        self.plates.push(plate);
        (self.plates.len() - 1, place)
    }
}

impl Plate {
    fn is_free(&self, (from, to, above): (i32, i32, usize)) -> bool {
        self.uses.iter().all(|&(start, end, other)| other == above || end <= from || to <= start)
    }

    fn room(&mut self, [_, height]: [i32; 2], width: i32) -> Option<[i32; 2]> {
        let is_open = |band: &&mut Band| {
            (band.width, band.height) == (width, height) && (band.cells + 1) * band.width <= PLATE[0]
        };
        if let Some(band) = self.bands.iter_mut().find(is_open) {
            band.cells += 1;
            return Some([(band.cells - 1) * width, band.top]);
        }
        let top = self.bands.last().map_or(0, |band| band.top + band.height);
        if top + height > PLATE[1] {
            return None;
        }
        self.bands.push(Band { top, height, width, cells: 1 });
        Some([0, top])
    }

    /// Draws the plate.
    pub fn draw(&self, films: &[Film]) -> Image {
        let [width, height] = PLATE.map(|units| pixels(units) as usize);
        let mut image = Image::filled(width, height, [0; 4]);
        let show = &films[self.film].show;
        for Drawing { width, area, start, parts } in &self.drawings {
            let size = (pixels(*width) as usize, pixels(self::height(*width)) as usize);
            let place = Area(pixels(area.0), pixels(area.1), pixels(area.2), pixels(area.3));
            let (left, top) = (place.0 + pixels(start[0]), place.1 + pixels(start[1]));
            // What the screen shows of it at some time.
            let seen = place.moved(-left, -top);
            for drawn in parts {
                if let Some((part, [right, down])) = show.draw_part(drawn.part, drawn.at, size, seen) {
                    lay(&mut image, place, &part, [left + right, top + down], drawn.opacity);
                }
            }
        }
        image
    }
}

/// Lays an image over a part of another one. What it does not cover gets its color, still without any opacity.
fn lay(image: &mut Image, place: Area, over: &Image, [left, top]: [i32; 2], opacity: f64) {
    let share = opacity.clamp(0.0, 1.0);
    let part = over.area().shared(place.moved(-left, -top));
    if part.is_empty() {
        return;
    }
    for y in part.1..part.3 {
        let source = &over.row(y as usize)[part.0 as usize..part.2 as usize];
        let first = (y + top) as usize * image.width + (part.0 + left) as usize;
        for (under, &over) in image.pixels.as_chunks_mut::<4>().0[first..].iter_mut().zip(source) {
            let [red, green, blue, alpha] = over;
            let alpha = (f64::from(alpha) * share).round() as u8;
            if alpha > 0 {
                crate::image::blend(under, [red, green, blue, alpha]);
            } else if *under == [0; 4] {
                *under = [red, green, blue, 0];
            }
        }
    }
}

impl Stay {
    /// The same when the video starts at some time, and ends at another one.
    fn during(&self, start: i32, end: i32) -> Option<Self> {
        let mut later = self.clone();
        later.from += start;
        later.to = (later.to + start).min(end);
        later.looks.iter_mut().for_each(|look| look.at += start);
        later.looks.retain(|look| look.at < later.to);
        (later.from < later.to).then_some(later)
    }
}

/// What a background shows, while the table is written.
#[derive(Debug, Clone, Default)]
struct Slot {
    plate: Option<usize>,
    /// When it stops showing what it shows.
    free: i32,
}

/// Gives a background to each stay, and loads its plate before. Fails when there is no time for it, or gives the lines
/// that are left out.
fn schedule(stays: &[Stay], loops: bool, gives_up: bool) -> Option<(Vec<Row>, BTreeSet<usize>)> {
    let mut order: Vec<_> = stays.iter().collect();
    order.sort_by_key(|stay| (stay.from, stay.above));
    let mut slots: [Slot; SLOTS.len()] = Default::default();
    let mut shown: [Vec<&Stay>; SLOTS.len()] = Default::default();
    let mut loads: Vec<(i32, usize, usize)> = Vec::new();
    let mut left_out = BTreeSet::new();
    for (at, stay) in order.iter().enumerate() {
        let has_it = |slot: &Slot| slot.plate == Some(stay.plate) && slot.free <= stay.from;
        let there = (0..slots.len()).filter(|&slot| has_it(&slots[slot])).max_by_key(|&slot| slots[slot].free);
        let slot = there.or_else(|| {
            let next = |plate: usize| order[at..].iter().find(|stay| stay.plate == plate).map_or(i32::MAX, |s| s.from);
            let load = |slot: &Slot| -> Option<i32> {
                if slot.plate.is_none() {
                    return Some(0);
                }
                // The game hides the last cell at the next picture.
                let mut time = slot.free + 2;
                let mut taken: Vec<_> = loads.iter().map(|load| load.0).collect();
                taken.sort_unstable();
                for other in taken {
                    if (other - time).abs() < GAP {
                        time = other + GAP;
                    }
                }
                (!loops && time + LEAD <= stay.from).then_some(time)
            };
            let ready = slots.iter().enumerate().filter_map(|(at, slot)| Some((at, load(slot)?)));
            let (slot, time) =
                ready.max_by_key(|&(slot, time)| (slots[slot].plate.map_or(i32::MAX, next), -time, -(slot as i32)))?;
            loads.push((time, slot, stay.plate));
            slots[slot].plate = Some(stay.plate);
            Some(slot)
        });
        if let Some(slot) = slot {
            slots[slot].free = stay.to;
            shown[slot].push(stay);
        } else if gives_up {
            left_out.extend(&stay.lines);
        } else {
            return None;
        }
    }
    let load = |&(at, slot, plate): &(i32, usize, usize)| Row { at, slot, action: Action::Load(plate as i32) };
    let mut rows: Vec<_> = loads.iter().map(load).collect();
    for (slot, stays) in shown.iter().enumerate() {
        let mut stays = stays.iter().peekable();
        while let Some(stay) = stays.next() {
            let mut row = |at: i32, action: Action| rows.push(Row { at, slot, action });
            row(stay.from, Action::Size(stay.width, stay.above as i32 + 1));
            let mut last: Option<&Look> = None;
            for look in &stay.looks {
                if last.is_none_or(|last| last.opacity != look.opacity) {
                    row(look.at, Action::Opacity(look.opacity));
                }
                if last.is_none_or(|last| last.place != look.place) {
                    row(look.at, Action::Show(look.place[0], look.place[1]));
                }
                last = Some(look);
            }
            if stays.peek().is_none_or(|next| next.from > stay.to) {
                row(stay.to, Action::Hide);
            }
        }
    }
    let order = |action: Action| match action {
        Action::Hide => 0,
        Action::Load(_) => 1,
        Action::Size(..) => 2,
        Action::Opacity(_) => 3,
        Action::Show(..) => 4,
    };
    rows.sort_by_key(|row| (row.at, order(row.action), row.slot));
    Some((rows, left_out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stay(plate: usize, from: i32, to: i32) -> Stay {
        let look = Look { at: from, place: [0, 0], opacity: OPAQUE };
        Stay { from, to, above: 0, plate, width: 1280, looks: vec![look], lines: BTreeSet::from([plate]) }
    }

    /// When each plate is loaded, and in which slot.
    fn loads(rows: &[Row]) -> Vec<(i32, i32, usize)> {
        let load = |row: &Row| match row.action {
            Action::Load(plate) => Some((plate, row.at, row.slot)),
            _ => None,
        };
        rows.iter().filter_map(load).collect()
    }

    #[test]
    fn plates_are_loaded_in_time() {
        // One after another: the first ones are there before the video, and each of the others waits for a free slot.
        let stays: Vec<_> = (0..7).map(|plate| stay(plate, 60 * plate as i32, 60 * plate as i32 + 60)).collect();
        let (rows, left_out) = schedule(&stays, false, false).unwrap();
        assert!(left_out.is_empty() && rows.is_sorted_by_key(|row| row.at));
        assert_eq!(loads(&rows)[..4], [(0, 0, 0), (1, 0, 1), (2, 0, 2), (3, 0, 3)]);
        let mut last = 0;
        for (plate, at, slot) in loads(&rows).split_off(4) {
            assert!(at >= last + GAP && at + LEAD <= 60 * plate, "{plate} at {at}");
            let hidden = rows.iter().rfind(|row| row.slot == slot && row.action == Action::Hide && row.at <= at);
            assert!(hidden.is_some_and(|row| row.at < at), "a slot shows something while it loads");
            last = at;
        }
        // The plate that shows again is still there.
        let again = [stay(0, 0, 60), stay(1, 60, 120), stay(0, 120, 180)];
        assert_eq!(loads(&schedule(&again, false, false).unwrap().0).len(), 2);
    }

    #[test]
    fn what_has_no_time_to_load_is_left_out() {
        let stays: Vec<_> = (0..7).map(|plate| stay(plate, 10 * plate as i32, 10 * plate as i32 + 10)).collect();
        assert!(schedule(&stays, false, false).is_none());
        let (rows, left_out) = schedule(&stays, false, true).unwrap();
        assert_eq!((left_out, loads(&rows).len()), (BTreeSet::from([4, 6]), 5));
        // Nothing is loaded during a loop, which can be very short.
        let stays: Vec<_> = (0..5).map(|plate| stay(plate, 300 * plate as i32, 300 * plate as i32 + 50)).collect();
        assert!(schedule(&stays, true, false).is_none());
        assert_eq!(schedule(&stays, true, true).unwrap().1, BTreeSet::from([4]));
    }

    #[test]
    fn a_loop_counts_in_whole_ticks() {
        assert_eq!(turns(4.0), (1, 240));
        assert_eq!(turns(2.0), (1, 120));
        let (count, length) = turns(4.004);
        assert!((f64::from(length) - f64::from(count) * 240.24).abs() < 0.1, "{count} times in {length}");
    }
}
