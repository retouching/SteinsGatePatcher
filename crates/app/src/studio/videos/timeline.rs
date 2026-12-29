//! The sound of the video along its lines, on the same axis: the mouse moves them there, and goes through the video.

use std::ops::Range;

use eframe::egui::emath::GuiRounding;
use eframe::egui::{
    Color32, CursorIcon, Id, Mesh, Modifiers, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind,
    Ui, WidgetInfo, pos2, vec2,
};
use sgp_engine::videos::{Line, Time};

use super::Unit;
use super::follow::placed_by_hand;
use super::keys::{self, diamond};
use super::lines::what_it_says;
use super::reel::{About, Reel, Side};
use super::scout::Facts;
use crate::card::Silence;
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;
use crate::widgets;

/// Heights, from the top: the moments, the images when there is room for each of them, the wave, the spectrum, and the
/// lines, on several rows when they show together.
const RULER: f32 = 20.0;
const IMAGES: f32 = 38.0;
const WAVE: f32 = 50.0;
const SPECTRUM: f32 = 58.0;
/// The wave or the spectrum alone.
const ALONE: f32 = 104.0;
const LINE: f32 = 26.0;
const GAP: f32 = 3.0;
/// Between the sound and the lines.
const APART: f32 = 6.0;
const MOST_ROWS: usize = 3;
/// What is said about a sound that does not show.
const WORDS: f32 = 26.0;
/// Under this height, the sound tells nothing.
const LEAST: f32 = 48.0;

/// Points of the window for a second, when a video opens.
const USUAL: f64 = 80.0;
/// Points for an image: when each of them shows, when someone asks for them, and at most.
const NEAR: f64 = 34.0;
const CLOSE: f64 = 64.0;
const CLOSEST: f64 = 110.0;
/// How far the mouse is from what it catches, and how far it goes before it moves something.
const CATCH: f32 = 6.0;
/// How high the keys of a line are over its bottom.
const FOOT: f32 = 5.0;
const STILL: f32 = 3.0;
/// How far a moment attracts the end of a line, in points.
const PULL: f64 = 8.0;

const BACK: Color32 = Color32::from_rgb(14, 11, 9);
const WAVES: [Color32; 2] = [Color32::from_rgb(128, 104, 85), Color32::from_rgb(255, 168, 98)];
/// A line, one that is chosen, and the one that is open.
const LINES: [Color32; 3] = [theme::CASE_TOP, Color32::from_rgb(78, 48, 28), Color32::from_rgb(104, 54, 22)];
const WHITE: Color32 = Color32::from_rgb(255, 240, 214);

/// How the sound shows.
pub struct Timeline {
    /// The moment at the left, in seconds.
    left: f64,
    /// Points for a second. Nothing before the first picture.
    zoom: f64,
    /// Where someone comes back to from the images.
    far: f64,
    /// It shows on the page.
    pub is_there: bool,
    /// It moves with the video that plays.
    pub follows: bool,
    pub has_wave: bool,
    pub has_spectrum: bool,
    width: f64,
    /// The video that shows, and the image where it was.
    shown: Option<(usize, u32)>,
    pulled: Option<Pulled>,
    /// The moment that attracts what the mouse holds.
    guide: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    /// The place in the video, which plays again after if it was playing.
    Place(bool),
    Side(Side),
    /// All the lines that are chosen.
    Lines,
    /// What the line that is open does from one of its images.
    Key(Time),
}

/// What the mouse holds.
struct Pulled {
    grip: Grip,
    line: usize,
    from: Pos2,
    at: f64,
    /// The chosen lines as they were.
    lines: Vec<(usize, Line)>,
    has_moved: bool,
}

/// What is under the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Under {
    Time,
    Side(usize, Side),
    Line(usize),
    Key(usize, Time),
}

/// The parts of the page that it takes.
struct Parts {
    area: Rect,
    images: Option<Rect>,
    wave: Rect,
    spectrum: Rect,
    /// Where the first row of lines is.
    lines: f32,
}

/// From a moment to a place of the window.
#[derive(Clone, Copy)]
struct Scale {
    start: f32,
    left: f64,
    zoom: f64,
}

impl Scale {
    fn place(self, seconds: f64) -> f32 {
        self.start + ((seconds - self.left) * self.zoom) as f32
    }

    fn moment(self, place: f32) -> f64 {
        self.left + f64::from(place - self.start) / self.zoom
    }
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            left: 0.0,
            zoom: 0.0,
            far: USUAL,
            is_there: false,
            follows: true,
            has_wave: true,
            has_spectrum: true,
            width: 1.0,
            shown: None,
            pulled: None,
            guide: None,
        }
    }
}

impl Timeline {
    pub(super) fn let_go(&mut self) {
        (self.pulled, self.guide) = (None, None);
    }

    /// Whether the mouse holds lines, or something of them.
    pub(super) fn is_a_line_held(&self) -> bool {
        self.pulled.as_ref().is_some_and(|pulled| !matches!(pulled.grip, Grip::Place(_)))
    }

    /// Whether each image has its own column.
    fn is_near(&self, facts: Facts) -> bool {
        self.zoom / facts.rate >= NEAR
    }

    /// The least zoom, which shows all of the video, and the most.
    fn limits(&self, facts: Facts) -> Range<f64> {
        let whole = self.width / facts.length.seconds().max(0.1);
        whole..(CLOSEST * facts.rate).max(whole)
    }

    /// Changes the zoom around a moment, which stays where it is.
    fn zoom_to(&mut self, zoom: f64, around: f64, facts: Facts) {
        let limits = self.limits(facts);
        let zoom = zoom.clamp(limits.start, limits.end);
        self.left = around - (around - self.left) * self.zoom / zoom;
        self.zoom = zoom;
    }

    /// Goes from the time to the images and back.
    pub(super) fn count_in(&mut self, unit: Unit, facts: Facts, now: f64) {
        if (unit == Unit::Images) == self.is_near(facts) {
            return;
        }
        if unit == Unit::Images {
            (self.far, self.zoom) = (self.zoom, CLOSE * facts.rate);
        } else {
            self.zoom = self.far;
        }
        self.left = now - 0.4 * self.width / self.zoom;
    }

    /// Where the zoom is between all of the video and its images, from 0 to 1.
    pub(super) fn share(&self, facts: Facts) -> f64 {
        let [low, high] = [self.limits(facts).start, CLOSE * facts.rate].map(f64::ln);
        ((self.zoom.max(0.1).ln() - low) / (high - low).max(0.001)).clamp(0.0, 1.0)
    }

    pub(super) fn set_share(&mut self, share: f64, facts: Facts, now: f64) {
        let [low, high] = [self.limits(facts).start, CLOSE * facts.rate].map(f64::ln);
        let seen = self.left..self.left + self.width / self.zoom;
        let around = if seen.contains(&now) { now } else { f64::midpoint(seen.start, seen.end) };
        self.zoom_to((low + share * (high - low)).exp(), around, facts);
    }

    /// Follows the video: `now` is where it is.
    fn follow(&mut self, (number, facts): (usize, Facts), width: f32, now: f64, (image, is_playing): (u32, bool)) {
        let former = self.shown.filter(|(video, _)| *video == number);
        self.width = width.max(1.0).into();
        if former.is_none() {
            (self.zoom, self.left, self.pulled) = (USUAL, 0.0, None);
            (self.far, self.guide) = (USUAL, None);
        }
        let limits = self.limits(facts);
        self.zoom = self.zoom.clamp(limits.start, limits.end);
        let seen = self.width / self.zoom;
        let is_away = !(self.left..self.left + seen).contains(&now);
        if is_playing {
            // It goes by whole screens: what is there stays still while someone looks at it.
            if self.follows && self.pulled.is_none() && (is_away || now > self.left + 0.86 * seen) {
                self.left = now - 0.14 * seen;
            }
        } else if is_away && former.is_none_or(|(_, last)| last != image) {
            self.left = now - 0.25 * seen;
        }
        self.left = self.left.clamp(0.0, (facts.length.seconds() - seen).max(0.0));
        self.shown = Some((number, image));
    }

    /// The closest image to a moment, or the one of something that is near on the window. Neighbours and the image of
    /// the screen come before the words that are heard.
    fn attract(&mut self, at: f64, reel: &Reel, (now, starts): (Option<Time>, &[f64]), modifiers: Modifiers) -> Time {
        self.guide = None;
        let time = |seconds: f64| Time::new(seconds.max(0.0)).unwrap_or_default();
        if modifiers.alt {
            return reel.on_an_image(time(at));
        }
        let rate = reel.facts.map_or(1.0, |facts| facts.rate);
        let here = now.into_iter().flat_map(|now| [now, Time::of_image(now.first_image(rate) + 1, rate)]);
        let others = reel.video.lines().enumerate().filter(|(number, _)| !reel.chosen().contains(number));
        let strong = here.chain(others.flat_map(|(_, line)| [line.from, line.to])).map(|at| (at.seconds(), 0.2));
        let all = strong.chain(starts.iter().map(|&start| (start, 1.0)));
        let near = all.filter(|(place, _)| (place - at).abs() < PULL / self.zoom);
        let best = near.min_by(|a, b| ((a.0 - at).abs() * a.1).total_cmp(&((b.0 - at).abs() * b.1)));
        self.guide = best.map(|(place, _)| place);
        reel.on_an_image(time(self.guide.unwrap_or(at)))
    }
}

/// On which row each line goes, for those that show together, and how many rows there are.
fn rows(reel: &Reel) -> (Vec<(usize, usize)>, usize) {
    let mut ends: Vec<Time> = Vec::new();
    let mut place = |number: usize| {
        let line = reel.video.line(number);
        let row = ends.iter().position(|&end| end <= line.from).unwrap_or(ends.len().min(MOST_ROWS - 1));
        if row == ends.len() {
            ends.push(line.to);
        }
        ends[row] = line.to;
        (number, row)
    };
    let rows = reel.order().into_iter().map(&mut place).collect();
    (rows, ends.len().max(1))
}

impl View<'_> {
    /// How much of a height the sound takes. The picture has the rest, and most of it.
    pub(super) fn height_of_the_sound(&self, width: f32, room: f32) -> f32 {
        /// The picture never gets smaller for it, nor smaller than this for the wave and the spectrum.
        const PICTURE: f32 = 150.0;
        const COMFORT: f32 = 210.0;
        let videos = &self.studio.videos;
        let reel = videos.current();
        if videos.booth.is_none() || reel.facts.is_none() || reel.video.broken().is_some() {
            return 0.0;
        }
        let least = RULER + APART + GAP + rows(reel).1 as f32 * (LINE + GAP);
        let whole = match (videos.has_sound(), videos.timeline.has_wave, videos.timeline.has_spectrum) {
            (false, ..) => return if room - least - WORDS >= PICTURE { least + WORDS } else { 0.0 },
            (true, true, true) => WAVE + SPECTRUM,
            _ => ALONE,
        };
        let share = (room / 3.0).max(room - width * 9.0 / 16.0).min(least + whole);
        let height = match least + LEAST {
            enough if share >= enough => share.round(),
            enough if room - enough >= COMFORT => enough,
            _ => least,
        };
        if room - height >= PICTURE { height } else { 0.0 }
    }

    pub(super) fn sound(&mut self, ui: &mut Ui, area: Rect) {
        let studio = &mut *self.studio;
        let videos = &mut studio.videos;
        let Some(booth) = &mut videos.booth else { return };
        let (facts, image, is_playing) = (booth.facts, booth.image(), booth.player.is_playing());
        let now = if is_playing { booth.player.place().as_secs_f64() } else { booth.time_of(image).seconds() };
        videos.timeline.follow((booth.number, facts), area.width(), now, (image, is_playing));

        let id = Id::unique("sound of the video");
        let response = ui.interact(area, id, Sense::CLICK | Sense::DRAG);
        response.widget_info(|| WidgetInfo::labeled(Role::GraphicsObject, true, self.t.sound_of_the_video()));
        self.wheel(ui, &response, facts);
        let (rows, count) = rows(self.studio.videos.current());
        let parts = self.parts_of_the_sound(area, count, facts);
        self.mouse_on_the_sound(ui, &response, &parts, &rows);

        let videos = &mut self.studio.videos;
        let timeline = &videos.timeline;
        let scale = Scale { start: area.left(), left: timeline.left, zoom: timeline.zoom };
        let seen = scale.left..scale.moment(area.right()).min(facts.length.seconds());
        let Some(booth) = &mut videos.booth else { return };
        let image = booth.image();
        let now = if is_playing { now } else { booth.time_of(image).seconds() };
        booth.look_at_the_sound(ui.ctx(), &seen);
        if let Some(strip) = parts.images {
            let images = Time::new(seen.start).unwrap_or_default().image(facts.rate)
                ..Time::new(seen.end).unwrap_or_default().first_image(facts.rate).min(facts.count);
            let side = |length: f32| (length * ui.pixels_per_point()).round() as usize;
            // The images of a video that plays would come too late.
            if !is_playing {
                let room = (side(CLOSE as f32), side(strip.height() - 2.0));
                booth.strip(ui.ctx(), &videos.reels[booth.number].movie).look(ui.ctx(), images, room);
            }
        }
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        painter.rect_filled(area, theme::INSIDE, BACK);
        self.paint_the_sound(ui, &painter, &parts, scale, &seen);
        self.paint_the_moments(ui, &painter, &parts, scale, (&seen, image));
        let on_the_screen = [image, image + 1].map(|image| Time::of_image(image, facts.rate).seconds());
        self.paint_the_lines(ui, &painter, &parts, (scale, &(on_the_screen[0]..on_the_screen[1])), &rows);

        let videos = &self.studio.videos;
        if let Some(from) = videos.marked {
            let range = scale.place(from.seconds())..=scale.place(now);
            painter.rect_filled(Rect::from_x_y_ranges(range, area.y_range()), 0, theme::HOT.gamma_multiply(0.2));
        }
        if let Some(guide) = videos.timeline.guide {
            let x = scale.place(guide);
            let ends = [pos2(x, area.top()), pos2(x, area.bottom())];
            painter.extend(Shape::dashed_line(&ends, Stroke::new(1.0, WHITE), 3.0, 3.0));
        }
        if parts.images.is_none() || is_playing {
            let x = scale.place(now);
            painter.vline(x, area.y_range(), Stroke::new(1.5, WHITE));
            let top = area.top();
            let head = vec![pos2(x - 5.0, top), pos2(x + 5.0, top), pos2(x, top + 7.0)];
            painter.add(Shape::convex_polygon(head, WHITE, Stroke::NONE));
        }
    }

    /// Cuts the height between the parts that show.
    fn parts_of_the_sound(&self, area: Rect, rows: usize, facts: Facts) -> Parts {
        let timeline = &self.studio.videos.timeline;
        let bottom = area.bottom() - GAP - rows as f32 * (LINE + GAP) - APART;
        let sound = area.with_min_y(area.top() + RULER).with_max_y(bottom);
        let has_images = timeline.is_near(facts) && sound.height() >= IMAGES;
        let (images, sound) = sound.split_top_bottom_at_y(sound.top() + if has_images { IMAGES } else { 0.0 });
        let share = match (timeline.has_wave, timeline.has_spectrum) {
            (true, true) => WAVE / (WAVE + SPECTRUM),
            (true, false) => 1.0,
            (false, _) => 0.0,
        };
        let (wave, spectrum) = sound.split_top_bottom_at_fraction(share);
        Parts { area, images: has_images.then_some(images), wave, spectrum, lines: bottom + APART }
    }

    /// The wheel goes along the sound, and changes the zoom with Ctrl.
    fn wheel(&mut self, ui: &Ui, response: &Response, facts: Facts) {
        let Some(mouse) = response.hover_pos() else { return };
        let (scroll, zoom) = ui.input(|input| (input.smooth_scroll_delta(), input.zoom_delta()));
        let timeline = &mut self.studio.videos.timeline;
        let around = timeline.left + f64::from(mouse.x - response.rect.left()) / timeline.zoom;
        if zoom != 1.0 {
            timeline.zoom_to(timeline.zoom * f64::from(zoom), around, facts);
        }
        timeline.left -= f64::from(scroll.x + scroll.y) / timeline.zoom;
        let most = facts.length.seconds() - timeline.width / timeline.zoom;
        timeline.left = timeline.left.clamp(0.0, most.max(0.0));
    }

    fn mouse_on_the_sound(&mut self, ui: &Ui, response: &Response, parts: &Parts, rows: &[(usize, usize)]) {
        let timeline = &self.studio.videos.timeline;
        let scale = Scale { start: parts.area.left(), left: timeline.left, zoom: timeline.zoom };
        let reel = self.studio.videos.current();
        let under = |mouse: Pos2| under(reel, parts, scale, rows, mouse);
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let hovered = response.hover_pos().map(under);
        let (is_pressed, is_down) = ui.input(|input| (input.pointer.primary_pressed(), input.pointer.primary_down()));
        let modifiers = ui.input(|input| input.modifiers);
        let held = timeline.pulled.as_ref().map(|pulled| pulled.grip);
        let cursor = match (held, hovered) {
            (Some(Grip::Side(_)), _) | (None, Some(Under::Side(..))) => Some(CursorIcon::ResizeHorizontal),
            (Some(Grip::Lines | Grip::Key(_)), _) => Some(CursorIcon::Grabbing),
            (None, Some(Under::Line(_) | Under::Key(..))) => Some(CursorIcon::Grab),
            _ => None,
        };
        if let Some(cursor) = cursor {
            ui.ctx().set_cursor_icon(cursor);
        }
        match (hovered, mouse) {
            (Some(under), Some(mouse)) if response.contains_pointer() && is_pressed => {
                self.studio.take_from_the_sound(under, (mouse, scale.moment(mouse.x)), modifiers);
            }
            (_, Some(mouse)) if is_down => self.studio.pull_the_sound(mouse, scale.moment(mouse.x), modifiers),
            _ => self.studio.leave_the_sound(),
        }
        match hovered {
            Some(Under::Line(line) | Under::Side(line, _) | Under::Key(line, _)) if response.secondary_clicked() => {
                self.click_a_line(ui, line, true);
            }
            Some(Under::Time) if response.double_clicked() => {
                let at = response.hover_pos().map(|mouse| scale.moment(mouse.x));
                let from = at.and_then(Time::new).map(|at| self.studio.videos.current().start_of_the_image(at));
                self.studio.add_line(from, None);
            }
            _ => {}
        }
    }

    fn paint_the_sound(&self, ui: &Ui, painter: &Painter, parts: &Parts, scale: Scale, seen: &Range<f64>) {
        let videos = &self.studio.videos;
        let Some(booth) = &videos.booth else { return };
        let place = parts.wave.union(parts.spectrum);
        let (Some(trace), Some(sound)) = (&booth.trace, booth.player.sound()) else {
            let words = match booth.player.silence() {
                _ if !booth.player.header().has_sound() => self.t.no_sound(),
                Some(Silence::Unreadable) => self.t.silence(Silence::Unreadable),
                _ => self.t.reading_the_sound(),
            };
            let words = theme::small(words).color(theme::FAINT);
            let width = widgets::width_of(ui, words.clone()).min(place.width() - 16.0);
            if place.height() >= WORDS - 1.0 {
                widgets::line_of(ui, words, place.center() - vec2(width / 2.0, 0.0), width + 1.0);
            }
            return;
        };
        if place.height() < 1.0 {
            return;
        }
        for (range, texture) in trace.tiles().filter(|(range, _)| range.start < seen.end && range.end > seen.start) {
            let tile =
                Rect::from_x_y_ranges(scale.place(range.start)..=scale.place(range.end), parts.spectrum.y_range());
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(texture, tile, whole, Color32::WHITE);
        }
        let current = videos.current().current_line();
        if parts.wave.height() >= 1.0 {
            let step = 1.0 / ui.pixels_per_point();
            let (middle, height) = (parts.wave.center().y, parts.wave.height() / 2.0 - 3.0);
            let mut mesh = Mesh::default();
            let count = (parts.wave.width() / step) as usize;
            for column in 0..count {
                let x = parts.wave.left() + column as f32 * step;
                let (from, to) = (scale.moment(x), scale.moment(x + step));
                let Some([low, high]) = trace.wave(sound, from, to) else { continue };
                let is_lit = current.is_some_and(|line| (line.from.seconds()..line.to.seconds()).contains(&from));
                let (top, bottom) = (middle - high * height - 0.5, middle - low * height + 0.5);
                mesh.add_colored_rect(Rect::from_x_y_ranges(x..=x + step, top..=bottom), WAVES[usize::from(is_lit)]);
            }
            painter.add(mesh);
        }
    }

    /// The moments along the top, or the images.
    fn paint_the_moments(
        &self,
        ui: &Ui,
        painter: &Painter,
        parts: &Parts,
        scale: Scale,
        (seen, current): (&Range<f64>, u32),
    ) {
        let videos = &self.studio.videos;
        let Some(booth) = &videos.booth else { return };
        let (area, facts) = (parts.area, booth.facts);
        let write = |words: String, color, middle: Option<Rect>, left: f32| {
            let words = ui.painter().layout_job(theme::small_figures(ui, &words, color));
            let left = middle.map_or(left, |column| column.center().x - words.size().x / 2.0);
            let room = middle.unwrap_or(area).intersect(area);
            // A number that is cut says another one.
            if left >= room.left() && left + words.size().x <= room.right() {
                painter.galley(pos2(left, area.top() + (RULER - words.size().y) / 2.0), words, color);
            }
        };
        if let Some(strip) = parts.images {
            let first = Time::new(seen.start).unwrap_or_default().image(facts.rate);
            let last = Time::new(seen.end).unwrap_or_default().first_image(facts.rate).min(facts.count);
            let line = theme::EDGE.gamma_multiply(0.35);
            let ends = |number: u32| scale.place(Time::of_image(number, facts.rate).seconds());
            for number in first..last {
                let column = Rect::from_x_y_ranges(ends(number)..=ends(number + 1), area.y_range());
                let place = column.with_min_y(strip.top()).with_max_y(strip.bottom() - 2.0);
                painter.rect_filled(place, 0, Color32::BLACK);
                if let Some(image) = booth.strip.as_ref().and_then(|strip| strip.image(number)) {
                    let width = (place.height() * 16.0 / 9.0).min(place.width() - 1.0);
                    let small = Rect::from_center_size(place.center(), vec2(width, width * 9.0 / 16.0));
                    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    painter.image(image, small, whole, Color32::WHITE);
                }
                painter.vline(column.left(), strip.top()..=area.bottom(), Stroke::new(1.0, line));
                let is_here = number == current;
                if is_here {
                    let under = column.with_min_y(strip.bottom());
                    painter.rect_filled(under, 0, WHITE.gamma_multiply(0.13));
                    let edge = Stroke::new(1.5, WHITE);
                    painter.rect_stroke(place.shrink2(vec2(1.0, 0.0)), 0, edge, StrokeKind::Inside);
                }
                let words = match videos.unit {
                    Unit::Images => number.to_string(),
                    Unit::Time => self.t.decimal_of_a_second(Time::of_image(number, facts.rate).seconds()),
                };
                write(words, if is_here { WHITE } else { theme::FAINT }, Some(column), 0.0);
            }
            return;
        }
        let step = step_of_the_ruler(videos.unit, scale.zoom, facts.rate);
        let first = (seen.start / step).floor() as u32;
        for number in first.. {
            let at = f64::from(number) * step;
            if at >= seen.end {
                break;
            }
            let words = match videos.unit {
                Unit::Images => ((at * facts.rate).round() as u32).to_string(),
                Unit::Time if step < 1.0 => self.t.time(at),
                Unit::Time => self.t.minutes(at),
            };
            write(words, theme::FAINT, None, scale.place(at) + 1.0);
        }
        if scale.zoom >= USUAL * 3.0 {
            let first = Time::new(seen.start).unwrap_or_default().image(facts.rate);
            let places = (first..).map(|number| scale.place(Time::of_image(number, facts.rate).seconds()));
            for x in places.take_while(|&x| x < area.right()) {
                painter.vline(x, area.top() + RULER - 3.0..=area.top() + RULER, Stroke::new(1.0, theme::LINE));
            }
        }
    }

    fn paint_the_lines(
        &self,
        ui: &Ui,
        painter: &Painter,
        parts: &Parts,
        (scale, now): (Scale, &Range<f64>),
        rows: &[(usize, usize)],
    ) {
        let (t, reel, area) = (self.t, self.studio.videos.current(), parts.area);
        if let Some(line) = reel.current_line() {
            let [start, end] = [line.from, line.to].map(|at| scale.place(at.seconds()));
            let sound = parts.wave.union(parts.spectrum);
            painter.rect_filled(
                Rect::from_x_y_ranges(start..=end, sound.y_range()),
                0,
                theme::HOT.gamma_multiply(0.16),
            );
            for x in [start, end] {
                painter.vline(x, sound.top()..=area.bottom(), Stroke::new(2.0, theme::HOT));
                if sound.height() >= LEAST {
                    let handle = Rect::from_center_size(pos2(x, sound.center().y), vec2(6.0, 20.0));
                    painter.rect_filled(handle, 3, theme::HOT);
                }
            }
        }
        for &(number, row) in rows {
            let line = reel.video.line(number);
            let [start, end] = [line.from, line.to].map(|at| scale.place(at.seconds()));
            if end < area.left() - 4.0 || start > area.right() + 4.0 {
                continue;
            }
            let top = parts.lines + row as f32 * (LINE + GAP);
            let place = Rect::from_min_max(pos2(start + 0.5, top), pos2((end - 0.5).max(start + 3.5), top + LINE));
            let is_current = reel.current() == Some(number);
            let color = LINES[if is_current { 2 } else { usize::from(reel.chosen().contains(&number)) }];
            let place = place.round_to_pixels(ui.pixels_per_point());
            painter.rect_filled(place, 5, color);
            paint_the_fades(painter, place, line, scale.zoom);
            let mut left = place.left().max(area.left()) + 8.0;
            if line.review && place.width() > 18.0 {
                painter.circle_filled(pos2(place.left() + 9.0, place.center().y), 3.0, theme::HOT);
                left = left.max(place.left() + 17.0);
            }
            let room = place.right().min(area.right()) - 6.0 - left;
            if room > 14.0 {
                let color = if is_current { Color32::from_rgb(255, 226, 190) } else { theme::FAINT };
                let words = theme::small(what_it_says(line, t.only_a_drawing())).color(color);
                widgets::line_of(ui, words, pos2(left, place.center().y), room);
            }
            if is_current {
                paint_the_keys(painter, place, line, scale, now);
                for at in placed_by_hand(line) {
                    paint_a_flag(painter, pos2(scale.place(at.seconds()), place.bottom()));
                }
            }
        }
    }
}

impl Studio {
    fn take_from_the_sound(&mut self, under: Under, (from, at): (Pos2, f64), modifiers: Modifiers) {
        let videos = &mut self.videos;
        let (line, grip) = match under {
            Under::Time => {
                let was_playing = videos.booth.as_mut().is_some_and(|booth| booth.player.is_playing());
                videos.seek(at);
                (0, Grip::Place(was_playing))
            }
            Under::Line(line) => (line, Grip::Lines),
            Under::Side(line, side) => (line, Grip::Side(side)),
            Under::Key(line, at) => {
                videos.seek(at.seconds());
                (line, Grip::Key(at))
            }
        };
        let reel = &mut videos.reels[videos.current];
        if !matches!(grip, Grip::Place(_)) {
            match () {
                () if modifiers.shift => reel.choose_up_to(line),
                () if modifiers.command => reel.choose_too(line),
                // Those that are chosen move together.
                () if reel.chosen().contains(&line) => reel.open(line),
                () => reel.choose(Some(line)),
            }
            reel.settle();
            videos.work_on_the_lines();
            self.is_away = true;
        }
        let videos = &mut self.videos;
        let reel = &videos.reels[videos.current];
        let lines = reel.chosen().iter().map(|&number| (number, reel.video.line(number).clone())).collect();
        videos.timeline.pulled = Some(Pulled { grip, line, from, at, lines, has_moved: false });
    }

    fn pull_the_sound(&mut self, mouse: Pos2, at: f64, modifiers: Modifiers) {
        let videos = &mut self.videos;
        let Some(mut pulled) = videos.timeline.pulled.take() else { return };
        if let Grip::Place(_) = pulled.grip {
            if mouse.x != pulled.from.x {
                pulled.from = mouse;
                videos.seek(at);
            }
            videos.timeline.pulled = Some(pulled);
            return;
        }
        pulled.has_moved |= (mouse.x - pulled.from.x).abs() >= STILL;
        let now = videos.here().map(|(_, now)| now);
        let reel = &videos.reels[videos.current];
        let starts =
            videos.booth.as_ref().and_then(|booth| booth.trace.as_ref()).map_or(&[][..], |trace| trace.starts());
        let held = pulled.lines.iter().find(|(number, _)| *number == pulled.line);
        if let Some((number, line)) = held.filter(|_| pulled.has_moved) {
            let by = at - pulled.at;
            let mut attract = |at: Time| videos.timeline.attract(at.seconds() + by, reel, (now, starts), modifiers);
            let (number, about) = (*number, About::Held("time"));
            let image = reel.facts.map_or(0.1, |facts| 1.0 / facts.rate);
            let shift = |at: Time, by: f64| Time::new((at.seconds() + by).max(0.0)).unwrap_or(at);
            match pulled.grip {
                Grip::Side(side) => {
                    let (from, to) = match side {
                        Side::Start => (attract(line.from).min(reel.on_an_image(shift(line.to, -image))), line.to),
                        Side::End => (line.from, attract(line.to).max(reel.on_an_image(shift(line.from, image)))),
                    };
                    let mut line = line.clone();
                    keys::set_times(&mut line, from, to);
                    self.change_lines(about, |reel| reel.video.set(number, line));
                }
                Grip::Key(was) => {
                    let last = reel.start_of_the_image(Time::new(line.to.seconds() - 0.0015).unwrap_or(line.from));
                    let at = reel.start_of_the_image(shift(was, by)).clamp(line.from, last.max(line.from));
                    let line = keys::with_the_key_at(line.clone(), was, at);
                    videos.seek(at.seconds());
                    self.change_lines(about, |reel| reel.video.set(number, line));
                }
                _ => {
                    let mut start = attract(line.from).seconds();
                    let length = line.to.seconds() - line.from.seconds();
                    if videos.timeline.guide.is_none() && !modifiers.alt {
                        let end = videos.timeline.attract(line.to.seconds() + by, reel, (now, starts), modifiers);
                        if videos.timeline.guide.is_some() {
                            start = end.seconds() - length;
                        }
                    }
                    // The lines stay together: none of them goes out of the video.
                    let ends = pulled.lines.iter().map(|(_, line)| [line.from, line.to].map(Time::seconds));
                    let [first, last] = ends.fold([f64::INFINITY, 0.0], |[first, last], [from, to]| {
                        [f64::min(first, from), f64::max(last, to)]
                    });
                    let left = (reel.end().seconds() - last).max(0.0);
                    let by = (start - line.from.seconds()).clamp(-first, left);
                    self.change_lines(about, |reel| {
                        for (number, line) in &pulled.lines {
                            let from = reel.on_an_image(shift(line.from, by));
                            let to = reel.on_an_image(shift(line.to, by)).max(shift(from, image));
                            reel.video.set(*number, reel.moved(line.clone(), from, to));
                        }
                    });
                }
            }
        }
        self.videos.timeline.pulled = Some(pulled);
    }

    fn leave_the_sound(&mut self) {
        let timeline = &mut self.videos.timeline;
        timeline.guide = None;
        let Some(pulled) = timeline.pulled.take() else { return };
        let videos = &mut self.videos;
        videos.reels[videos.current].settle();
        match pulled.grip {
            Grip::Place(true) => videos.play_or_pause(),
            Grip::Place(false) | Grip::Key(_) => {}
            // A click that moves nothing shows the line.
            _ => videos.comes |= !pulled.has_moved,
        }
    }
}

/// What is under the mouse. The line that is open comes before the others.
fn under(reel: &Reel, parts: &Parts, scale: Scale, rows: &[(usize, usize)], mouse: Pos2) -> Under {
    let ends = |number: usize| {
        let line = reel.video.line(number);
        [line.from, line.to].map(|at| scale.place(at.seconds()))
    };
    let near = |number: usize, room: f32| {
        let [start, end] = ends(number);
        let [start, end] = [start, end].map(|x| (mouse.x - x).abs());
        let side = if start <= end { Side::Start } else { Side::End };
        (start.min(end) <= room).then_some(Under::Side(number, side))
    };
    if mouse.y < parts.lines - 2.0 {
        let is_on_the_sound = mouse.y > parts.area.top() + RULER;
        return reel.current().filter(|_| is_on_the_sound).and_then(|line| near(line, CATCH)).unwrap_or(Under::Time);
    }
    let is_there = |&&(number, row): &&(usize, usize)| {
        let top = parts.lines + row as f32 * (LINE + GAP);
        let [start, end] = ends(number);
        (top..top + LINE).contains(&mouse.y) && (start - CATCH..end + CATCH).contains(&mouse.x)
    };
    let key = |number: usize, row: usize| {
        let is_low = mouse.y >= parts.lines + row as f32 * (LINE + GAP) + LINE - 2.0 * FOOT;
        let away = |at: Time| (scale.place(at.seconds()) - mouse.x).abs();
        let keys = reel.video.line(number).keys.iter().map(|key| key.at);
        let near = keys.filter(|&at| is_low && away(at) <= FOOT).min_by(|&a, &b| away(a).total_cmp(&away(b)));
        near.filter(|_| reel.current() == Some(number)).map(|at| Under::Key(number, at))
    };
    let current = rows.iter().filter(|(number, _)| Some(*number) == reel.current());
    let mut found = current.chain(rows).filter(is_there).filter_map(|&(number, row)| {
        let [start, end] = ends(number);
        // A short line can still be caught by its middle.
        let side = near(number, CATCH.min((end - start) / 4.0) + 1.0);
        let side = side.or_else(|| key(number, row));
        side.or_else(|| (start..end).contains(&mouse.x).then_some(Under::Line(number)))
    });
    found.next().unwrap_or(Under::Time)
}

/// Where the line starts to do something else. A value that is held has a square.
fn paint_the_keys(painter: &Painter, place: Rect, line: &Line, scale: Scale, now: &Range<f64>) {
    for key in &line.keys {
        let x = scale.place(key.at.seconds());
        let area = Rect::from_center_size(pos2(x, place.bottom() - FOOT), vec2(0.0, 0.0));
        let is_here = now.contains(&key.at.seconds());
        let color = if is_here { WHITE } else { theme::HOT };
        if key.hold {
            painter.rect_filled(area.expand(3.0), 1, color);
        } else {
            diamond(painter, area.center(), 4.0, color, true);
        }
    }
}

/// Where someone has placed what the line follows.
fn paint_a_flag(painter: &Painter, foot: Pos2) {
    let corners = [vec2(-5.0, 2.0), vec2(0.0, -4.0), vec2(5.0, 2.0)].map(|by| foot + by);
    painter.add(Shape::convex_polygon(corners.to_vec(), theme::CORE, Stroke::new(1.0, BACK)));
}

/// The corners that a fade cuts.
fn paint_the_fades(painter: &Painter, place: Rect, line: &Line, zoom: f64) {
    let shade = BACK.gamma_multiply(0.62);
    let [first, last] = line.fade.map(|fade| ((fade.seconds() * zoom) as f32).min(place.width()));
    let corners = [
        (first, [place.left_top(), place.left_top() + vec2(first, 0.0), place.left_bottom()]),
        (last, [place.right_top(), place.right_bottom(), place.right_top() - vec2(last, 0.0)]),
    ];
    for (_, corner) in corners.into_iter().filter(|(width, _)| *width >= 1.0) {
        painter.add(Shape::convex_polygon(corner.to_vec(), shade, Stroke::NONE));
    }
}

/// How far two moments of the ruler are, in seconds, so that their words do not touch.
fn step_of_the_ruler(unit: Unit, zoom: f64, rate: f64) -> f64 {
    const SECONDS: [f64; 11] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0, 120.0];
    const IMAGES: [f64; 10] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0];
    match unit {
        Unit::Time => SECONDS.into_iter().find(|step| step * zoom >= 74.0).unwrap_or(300.0),
        Unit::Images => IMAGES.into_iter().find(|step| step / rate * zoom >= 62.0).unwrap_or(5000.0) / rate,
    }
}
