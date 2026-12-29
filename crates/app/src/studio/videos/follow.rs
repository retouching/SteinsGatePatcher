//! What a line follows in its video: a point, or the four corners of a surface. The images are searched in a thread, and
//! someone can correct what was found.

use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui::{
    Context, CursorIcon, Id, InputState, Key, Modifiers, Pos2, Rect, RectAlign, Response, Sense, Stroke, Ui, vec2,
};
use sgp_engine::videos::{
    FAR, Followed, Line, Refusal, Row as Known, SCREEN, Seen, Span, Surface, Time, Track, follow_point, follow_surface,
};
use sgp_engine::{Error, Movie, Progress, Quality};

use super::Mode;
use super::bar::{Row, at};
use super::frame::{self, Frame, Outline, is_far, stretches};
use super::keys::set_times;
use super::panel::Settings;
use super::place::Point;
use super::reel::About;
use super::screen::{arrows, screen_id};
use crate::button::{self, Button};
use crate::language::Language;
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;
use crate::widgets::{self, Icon};

/// Between two lines of tools.
const GAP: f32 = 6.0;
/// How close to a corner the mouse takes it.
const NEAR: f32 = 12.0;
/// The smallest surface that someone can show, in pixels of the screen of the game.
const SMALLEST: f64 = 60.0;

type Corners = [Point; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Subject {
    Point,
    Surface,
}

/// The images to search, from the one of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Those that are left when a part is already found, or all of them.
    Usual,
    Before,
    After,
}

/// What the mouse holds on the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Take {
    /// The place that the line follows.
    Point,
    /// A surface that is not there yet, from one of its corners to the opposite one.
    Frame,
    Corner(usize),
    All,
}

struct Held {
    take: Take,
    from: Point,
    to: Point,
    /// Where the mouse took it on the window.
    mouse: Pos2,
    has_moved: bool,
    surface: Option<Surface>,
}

/// What someone makes a line follow.
pub(super) struct Following {
    pub line: usize,
    subject: Subject,
    /// The corner that the arrows move.
    corner: Option<usize>,
    /// The point that the arrows move, at an image. Nothing was searched from there yet.
    aim: Option<(Time, Point)>,
    held: Option<Held>,
    search: Option<Search>,
    told: Option<Told>,
}

impl Following {
    pub fn is_something_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }
}

/// How the last search ended.
enum Told {
    Found(Report),
    Refused(Refusal),
    /// What the line follows has changed meanwhile.
    Dropped,
}

/// What there is to know about the images that were searched.
#[derive(Debug, PartialEq)]
struct Report {
    images: Vec<Seen>,
    /// The first image where it was found and the last one.
    ends: [u32; 2],
    /// The first image without it, after them or before them.
    gone: Option<u32>,
}

enum Found {
    Point(Followed<3>),
    Surface(Followed<10>),
}

/// What is searched, where it is on the first image.
enum Wanted {
    Point(Point),
    Surface(Corners),
}

/// A search that goes on. It stops with its owner.
struct Search {
    progress: Arc<Progress>,
    answer: Receiver<Result<Found, Refusal>>,
    /// What the line followed: once this has changed, the answer is about something else.
    known: (Option<Track>, Option<Surface>),
    span: Span,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

impl Report {
    fn of<const N: usize>(found: &Followed<N>, span: Span) -> Self {
        let [first, last] = [found.first, found.last];
        let after = (last < span.last && span.start < span.last).then_some(last + 1);
        let before = (first > span.first && span.first < span.start).then(|| first - 1);
        Self { images: found.images.clone(), ends: [first, last], gone: after.or(before) }
    }

    /// How many images have it, and how many do not between the first one and the last one.
    fn count(&self) -> [usize; 2] {
        let [first, last] = self.ends;
        let found = self.images.iter().filter(|seen| seen.quality.is_some()).count();
        [found, (last - first + 1) as usize - found]
    }

    /// The images that someone has to look at first, if they do not all look the same.
    fn least_sure(&self) -> Option<u32> {
        const SURE: f64 = 0.995;
        let known = self.images.iter().filter_map(|seen| Some((seen.quality?, seen.image)));
        known.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(quality, _)| *quality < SURE).map(|(_, image)| image)
    }

    fn has_lost(&self, image: u32) -> bool {
        self.images.iter().any(|seen| seen.image == image && seen.quality.is_none())
    }
}

/// Reads the video in a thread, from the image where the search starts.
fn search(ctx: &Context, movie: Movie, span: Span, line: &Line, wanted: Wanted) -> Search {
    let progress = Arc::new(Progress::default());
    let (sender, answer) = channel();
    let (ctx, for_the_thread) = (ctx.clone(), progress.clone());
    std::thread::spawn(move || {
        let progress = for_the_thread;
        let look = || {
            let mut film = movie.film(Quality::Standard)?.in_a_hurry();
            film.reach(span.start as usize, &progress)?;
            match wanted {
                Wanted::Point(point) => follow_point(&mut film, span, point, &progress).map(Found::Point),
                Wanted::Surface(corners) => follow_surface(&mut film, span, corners, &progress).map(Found::Surface),
            }
        };
        // Nobody waits for it any more when it cannot be sent.
        if sender.send(look()).is_ok() {
            ctx.request_repaint();
        }
    });
    Search { progress, answer, known: (line.track.clone(), line.surface.clone()), span }
}

/// When the image of the screen shows something that someone placed: the start, or a time that they corrected.
fn placed_in(surface: &Surface, image: &Range<Time>) -> Option<Time> {
    let known = [surface.start].into_iter().chain(surface.fix.iter().map(|row| row.at));
    known.into_iter().find(|at| image.contains(at))
}

/// Puts the corners somewhere at an image. The others move with those of the start.
fn put(surface: &mut Surface, image: &Range<Time>, corners: Corners) {
    if !surface.accepts(&corners) {
        return;
    }
    match placed_in(surface, image) {
        Some(at) if at == surface.start => surface.place(corners),
        at => surface.correct(at.unwrap_or(image.start), corners),
    }
}

/// The corners of what is between two places of the screen.
fn corners_between(a: Point, b: Point) -> Corners {
    let [left, right] = [a[0].min(b[0]), a[0].max(b[0])];
    let [top, bottom] = [a[1].min(b[1]), a[1].max(b[1])];
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}

fn on_the_screen(point: Point) -> Point {
    [0, 1].map(|axis| point[axis].clamp(0.0, SCREEN[axis]))
}

impl Studio {
    /// Opens the tools on what the line follows, or on something to follow.
    pub(super) fn start_following(&mut self, subject: Subject) {
        let videos = &mut self.videos;
        let Some(line) = videos.current().current() else { return };
        if let Some(booth) = &mut videos.booth {
            booth.player.pause();
        }
        let following = Following { line, subject, corner: None, aim: None, held: None, search: None, told: None };
        videos.mode = Some(Mode::Following(Box::new(following)));
        (videos.comes, videos.has_texts, videos.picking) = (true, true, None);
        videos.work_on_the_lines();
    }

    fn following(&mut self) -> Option<&mut Following> {
        if let Some(Mode::Following(following)) = &mut self.videos.mode { Some(following) } else { None }
    }

    /// The point that the arrows have moved at the image of the screen.
    fn aim(&mut self) -> Option<Point> {
        let image = self.videos.image_in_the_line()?;
        self.following()?.aim.filter(|(at, _)| image.contains(at)).map(|(_, point)| point)
    }

    pub(super) fn stop_following(&mut self) {
        self.change_lines(About::Alone, |reel| reel.edit(|line| (line.track, line.surface) = (None, None)));
        self.videos.mode = None;
    }

    /// Searches the other images, from the one of the screen. A place is the point to follow.
    fn follow_from_here(&mut self, ctx: &Context, place: Option<Point>, way: Way) {
        let place = place.or(self.aim());
        let Some((image, at)) = self.videos.here().filter(|_| self.is_the_line_there()) else { return };
        let reel = self.videos.current();
        let (Some(line), Some(facts)) = (reel.current_line().cloned(), reel.facts) else { return };
        let Some(subject) = self.following().map(|following| following.subject) else { return };
        let (wanted, start) = match (subject, &line.track, &line.surface) {
            (Subject::Point, track, _) => {
                let known = track.as_ref().map(|track| Known::between(&track.path, at));
                let place = place.or(known.map(|[x, y, _]| [x, y]));
                let Some(place) = place else { return };
                (Wanted::Point(place), track.as_ref().map(|track| track.start))
            }
            (Subject::Surface, _, Some(surface)) => {
                // Corners alone are not a path yet.
                let is_known = surface.path.len() > 1 || !surface.fix.is_empty();
                (Wanted::Surface(surface.at(at).0), is_known.then_some(surface.start))
            }
            (Subject::Surface, _, None) => return,
        };
        let mut span = Span::of(&line, image, facts.rate);
        span.last = span.last.min(facts.count.saturating_sub(1)).max(image);
        let start = start.map(|start| start.image(facts.rate));
        match way {
            Way::Before => span.last = image,
            Way::After => span.first = image,
            // What was found on the side of the start stays.
            Way::Usual if start.is_some_and(|start| image > start) => span.first = image,
            Way::Usual if start.is_some_and(|start| image < start) => span.last = image,
            Way::Usual => {}
        }
        let movie = self.videos.current().movie.clone();
        if let Some(following) = self.following() {
            (following.told, following.held, following.aim) = (None, None, None);
            following.search = Some(search(ctx, movie, span, &line, wanted));
        }
    }

    /// Takes what the search has found.
    pub(super) fn hear_the_search(&mut self) {
        let videos = &mut self.videos;
        let Some(line) = videos.reels[videos.current].current_line() else { return };
        let Some(Mode::Following(following)) = &mut videos.mode else { return };
        let Some(search) = &following.search else { return };
        if (&search.known.0, &search.known.1) != (&line.track, &line.surface) {
            // It was undone, or changed by another program.
            (following.search, following.told) = (None, Some(Told::Dropped));
            return;
        }
        let answer = match search.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(Refusal::Error(Error::Cancelled)),
        };
        let span = search.span;
        following.search = None;
        let found = match answer {
            Ok(found) => found,
            Err(Refusal::Error(Error::Cancelled)) => return,
            Err(refusal) => {
                following.told = Some(Told::Refused(refusal));
                return;
            }
        };
        let told = match &found {
            Found::Point(found) => Report::of(found, span),
            Found::Surface(found) => Report::of(found, span),
        };
        self.change_lines(About::Alone, |reel| {
            reel.edit(|line| match &found {
                Found::Point(found) => {
                    line.surface = None;
                    line.track.get_or_insert_with(Track::default).renew(found);
                }
                Found::Surface(found) => {
                    line.track = None;
                    line.surface.get_or_insert_with(Surface::default).renew(found);
                }
            });
        });
        if let Some(gone) = told.gone {
            self.videos.seek(Time::of_image(gone, span.rate).seconds());
        }
        if let Some(following) = self.following() {
            following.told = Some(Told::Found(told));
        }
    }
}

impl View<'_> {
    /// The keys that work while someone shows what to follow, but in a field.
    pub(super) fn keys_of_the_following(&mut self, ui: &Ui, is_free: bool) {
        let pressed = |key| ui.input_mut(|input: &mut InputState| input.consume_key(Modifiers::NONE, key));
        let has_an_aim = self.studio.aim().is_some();
        let Some(following) = self.studio.following() else { return };
        let is_searching = following.search.is_some();
        if pressed(Key::Escape) {
            if is_searching {
                following.search = None;
            } else {
                self.studio.videos.mode = None;
            }
        } else if is_free && !is_searching && pressed(Key::Enter) {
            if has_an_aim {
                self.studio.follow_from_here(ui.ctx(), None, Way::Usual);
            } else {
                self.studio.videos.mode = None;
            }
        }
    }

    /// What is said, the image and its corners, then what can be done.
    pub(super) fn following_page(&mut self, ui: &mut Ui, area: Rect) {
        let top = area.top() + ((area.height() - 3.0 * button::HEIGHT - 2.0 * GAP) / 2.0).floor().max(0.0);
        let line = |number: f32| {
            let top = top + number * (button::HEIGHT + GAP);
            Rect::from_x_y_ranges(area.x_range(), top..=top + button::HEIGHT)
        };
        if self.studio.following().is_some_and(|following| following.search.is_some()) {
            return self.search_in_progress(ui, [0.0, 2.0].map(line));
        }
        self.end_of_the_search(ui, line(0.0));
        self.image_of_the_path(ui, line(1.0));
        self.end_of_the_following(ui, line(2.0));
    }

    fn search_in_progress(&mut self, ui: &mut Ui, [first, last]: [Rect; 2]) {
        const HEIGHT: f32 = 6.0;
        /// Nothing wakes the window up when it goes on.
        const SOON: Duration = Duration::from_millis(60);
        let t = self.t;
        let Some(Search { progress, span, .. }) =
            self.studio.following().and_then(|following| following.search.as_ref())
        else {
            return;
        };
        let (share, count) = (progress.fraction(), span.last - span.first + 1);
        let words = t.searching((share * count as f32).round() as u32, count);
        let words = theme::small_figures(ui, &words, theme::SOFT);
        let wide = widgets::line_of(ui, words, first.left_center(), first.width());
        let bar = first.with_min_x(first.left() + wide + 2.0 * GAP);
        let bar = Rect::from_center_size(bar.center(), vec2(bar.width(), HEIGHT));
        let shown = ui.interact(bar, Id::unique("search"), Sense::hover());
        widgets::is_progress(&shown, t.tracking(), share);
        ui.painter().rect_filled(bar, 3, theme::WALL_TOP);
        ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * share), 3, theme::HOT);
        ui.ctx().request_repaint_after(SOON);
        let stop = Button::new(t.stop()).help(t.stop_help());
        let place = last.with_min_x(last.right() - stop.width(ui));
        if at(ui, place, "stop the search", |ui| ui.add(stop)).clicked()
            && let Some(following) = self.studio.following()
        {
            following.search = None;
        }
    }

    /// How the last search ended, or what to do now.
    fn end_of_the_search(&mut self, ui: &mut Ui, area: Rect) {
        /// The words come before the button.
        const LEAST: f32 = 300.0;
        let t = self.t;
        let mut room = area;
        let range = self.studio.range_of_the_path();
        if let Some([first, last]) = range {
            let help = t.range_of_the_path_help(first, last);
            let button = Button::new(t.range_of_the_path()).help(&help);
            let width = button.width(ui);
            if area.width() - width - 2.0 * GAP >= LEAST {
                let (rest, place) = area.split_left_right_at_x(area.right() - width);
                room = rest.with_max_x(rest.right() - 2.0 * GAP);
                if at(ui, place, "range of the path", |ui| ui.add(button)).clicked() {
                    self.studio.take_the_range([first, last]);
                }
            }
        }
        let said = self.studio.about_the_following(t);
        widgets::announce(ui, "what was found", said.first().map_or("", String::as_str), false);
        // The shorter one when all of it has no room.
        let laid: Vec<_> =
            said.into_iter().map(|words| widgets::lines_of(ui, theme::small(words), room.width(), 2)).collect();
        let Some(words) = laid.iter().find(|words| !words.elided).or(laid.last()) else { return };
        let start = room.left_center() - vec2(0.0, words.size().y / 2.0);
        ui.painter().galley(start, words.clone(), theme::SOFT);
    }

    /// The image of the screen, and the way to those that someone placed by hand.
    fn image_of_the_path(&mut self, ui: &mut Ui, area: Rect) {
        const WORDS: f32 = 152.0;
        let t = self.t;
        let Some((image, _)) = self.studio.videos.here() else { return };
        let Some(range) = self.studio.videos.image_in_the_line() else { return };
        let is_there = self.studio.is_the_line_there();
        let Some(following) = self.studio.following() else { return };
        let is_lost = matches!(&following.told, Some(Told::Found(report)) if report.has_lost(image));
        let Some(line) = self.studio.videos.current().current_line() else { return };
        let (track, surface) = (line.track.clone(), line.surface.clone());
        let placed = placed_by_hand(line);
        if placed.is_empty() {
            return;
        }
        let start = track.as_ref().map(|track| track.start).or(surface.as_ref().map(|surface| surface.start));
        let state = match placed.iter().find(|at| range.contains(at)).filter(|_| is_there) {
            Some(&at) if Some(at) == start => Some(t.start_of_the_path()),
            Some(_) => Some(t.corrected()),
            None => is_lost.then(|| t.lost()),
        };
        let mut row = Row(area);
        let before = placed.iter().rfind(|&&at| at < range.start).copied();
        let after = placed.iter().find(|&&at| at >= range.end).copied();
        let mut wanted = None;
        let mut go = |ui: &mut Ui, place: Rect, (icon, name): (Icon, &str), to: Option<Time>| {
            let button = Button::icon(icon, name).unless(to.is_none().then(|| t.no_other_image()));
            if at(ui, place, name, |ui| ui.add(button)).clicked() {
                wanted = to;
            }
        };
        go(ui, row.take(button::HEIGHT), (Icon::Left, t.placed_before()), before);
        let words = theme::small_figures(ui, &t.image_and_state(image, state), theme::TEXT);
        let place = row.take(WORDS);
        widgets::caption(ui, words, place.left_center(), place.width());
        go(ui, row.take(button::HEIGHT), (Icon::Right, t.placed_after()), after);
        if let Some(at) = wanted {
            self.studio.videos.seek(at.seconds());
        }
        if let Some(track) = track {
            let width = |name: &str| widgets::width_of_a_switch(ui, name).ceil() + 1.0;
            let all = t.turn_with_the_point();
            let name = if width(all) <= row.0.width() { all } else { t.turn() };
            let place = row.0.with_min_x(row.0.right() - width(name));
            let switch = |ui: &mut Ui| widgets::switch(ui, true, name, track.turn);
            if at(ui, place, "turn with the point", switch).clicked() {
                self.studio.change_lines(About::Alone, |reel| {
                    reel.edit(|line| line.track.iter_mut().for_each(|track| track.turn = !track.turn));
                });
            }
        } else if state == Some(t.corrected()) {
            let button = Button::new(t.remove_the_correction()).help(t.remove_the_correction_help());
            let place = row.0.with_min_x(row.0.right() - button.width(ui));
            if at(ui, place, "remove the correction", |ui| ui.add(button)).clicked() {
                self.studio.fix_the_corners(false);
            }
        }
    }

    /// What can be done, with what someone probably wants next at the end.
    fn end_of_the_following(&mut self, ui: &mut Ui, area: Rect) {
        /// Under this width, some buttons lose their words.
        const NARROW: f32 = 520.0;
        let t = self.t;
        let is_there = self.studio.is_the_line_there();
        let Some(line) = self.studio.videos.current().current_line() else { return };
        let surface = line.surface.as_ref();
        let (has_a_surface, has_a_path) = (surface.is_some(), line.track.is_some() || surface.is_some());
        let is_known = line.track.is_some() || surface.is_some_and(|surface| surface.path.len() > 1);
        let is_narrow = area.width() < NARROW;
        let has_an_aim = self.studio.aim().is_some();
        let Some(following) = self.studio.following() else { return };
        let subject = following.subject;
        let is_gone = matches!(&following.told, Some(Told::Found(Report { gone: Some(_), .. }) | Told::Refused(_)));
        let mut left = Row(area);
        if has_a_path {
            let button = Button::new(t.stop_following()).help(t.stop_following_help());
            let button = if is_narrow { button.without_words(Icon::Cross) } else { button };
            if at(ui, left.take(button.width(ui)), "stop following", |ui| ui.add(button)).clicked() {
                return self.studio.stop_following();
            }
        }
        if has_a_surface {
            let button = Button::new(t.corners()).help(t.corners_help());
            let button = if is_narrow { button.without_words(Icon::Polygon) } else { button };
            let place = left.take(button.width(ui));
            self.opens(ui, place, ("corners", t.corners(), button), Self::numbers_of_the_corners);
        }
        if !has_a_path && !has_an_aim {
            // The corners have numbers, and the arrows move a point: neither needs a mouse.
            let (name, help) = match subject {
                Subject::Point => (t.point_in_the_middle(), t.point_in_the_middle_help()),
                Subject::Surface => (t.frame_in_the_middle(), t.frame_in_the_middle_help()),
            };
            let button = Button::new(name).help(help).unless((!is_there).then(|| t.not_at_this_image()));
            let place = left.take(button.width(ui));
            if at(ui, place, "in the middle", |ui| ui.add(button)).clicked() {
                match subject {
                    Subject::Point => self.studio.aim_at_the_middle(ui.ctx()),
                    Subject::Surface => self.studio.frame_the_middle(),
                }
            }
        }
        // The next step is the last button, and the orange one.
        let can_search = has_a_path || has_an_aim;
        let wants_a_search = can_search && (!is_known || is_gone || has_an_aim);
        let label = if is_known { t.follow_from_here() } else { t.follow_it() };
        let search = Button::new(label).main_if(wants_a_search).help(t.follow_it_help());
        let search = search.unless((!is_there).then(|| t.not_at_this_image()));
        let done = if has_a_path { Button::new(t.done()) } else { Button::new(t.cancel()) };
        let done_help = if has_an_aim { t.stop_help() } else { t.done_help() };
        let done = done.main_if(has_a_path && !wants_a_search).help(done_help);
        let mut right = left.0;
        let mut from_the_right = |width: f32| {
            let (rest, place) = right.split_left_right_at_x(right.right() - width);
            right = rest.with_max_x(rest.right() - GAP);
            place
        };
        let widths = [&search, &done].map(|button| button.width(ui));
        let [search_place, done_place] = match (can_search, wants_a_search) {
            (false, _) => [Rect::NOTHING, from_the_right(widths[1])],
            (true, true) => [0, 1].map(|number| from_the_right(widths[number])),
            (true, false) => {
                let done = from_the_right(widths[1]);
                [from_the_right(widths[0]), done]
            }
        };
        let more = has_a_path.then(|| from_the_right(button::HEIGHT));
        // In the order of the page, for the keyboard.
        if let Some(place) = more {
            let more = at(ui, place, "search", |ui| ui.add(Button::icon(Icon::More, t.search_actions())));
            widgets::menu(&more, t.search_actions(), RectAlign::BOTTOM_END, |ui| self.ways_to_search(ui, is_there));
        }
        let add_search = |view: &mut Self, ui: &mut Ui| {
            if can_search && at(ui, search_place, "follow", |ui| ui.add(search)).clicked() {
                view.studio.follow_from_here(ui.ctx(), None, Way::Usual);
            }
        };
        let add_done = |view: &mut Self, ui: &mut Ui| {
            if at(ui, done_place, "end of the following", |ui| ui.add(done)).clicked() {
                view.studio.videos.mode = None;
            }
        };
        if wants_a_search {
            add_done(self, ui);
            add_search(self, ui);
        } else {
            add_search(self, ui);
            add_done(self, ui);
        }
    }

    /// The other ways to search, and where to look at what was found.
    fn ways_to_search(&mut self, ui: &mut Ui, is_there: bool) {
        let t = self.t;
        for (way, name) in [(Way::Before, t.only_before()), (Way::After, t.only_after())] {
            if widgets::menu_item(ui, is_there, name).clicked() {
                self.studio.follow_from_here(ui.ctx(), None, way);
            }
        }
        ui.separator();
        let told = self.studio.following().and_then(|following| following.told.as_ref());
        let least = if let Some(Told::Found(report)) = told { report.least_sure() } else { None };
        if widgets::menu_item(ui, least.is_some(), t.least_sure_image()).clicked()
            && let (Some(image), Some(facts)) = (least, self.studio.videos.current().facts)
        {
            self.studio.videos.seek(Time::of_image(image, facts.rate).seconds());
        }
        let range = self.studio.range_of_the_path();
        if widgets::menu_item(ui, range.is_some(), t.range_of_the_path()).clicked()
            && let Some(range) = range
        {
            self.studio.take_the_range(range);
        }
    }

    /// Where the corners are at the image of the screen, and what is true of all the surface.
    fn numbers_of_the_corners(&mut self, ui: &mut Ui) {
        const FIELD: f32 = 74.0;
        let t = self.t;
        self.change_keys(ui);
        let Some(image) = self.studio.videos.image_in_the_line() else { return };
        let line = self.studio.videos.current().current_line();
        let Some(surface) = line.and_then(|line| line.surface.clone()) else { return };
        let corners = surface.at(image.start).0;
        let names = t.each_corner();
        let settings = Settings::new(ui, &names, 2.0 * FIELD + GAP);
        for (corner, name) in names.into_iter().enumerate() {
            let mut row = Row(settings.line(ui, name, 2.0 * FIELD + GAP));
            for (axis, side) in ["X", "Y"].into_iter().enumerate() {
                let id = Id::unique(("corner of a surface", corner, axis));
                let words = format!("{name}, {side}");
                let now = Some(corners[corner][axis]);
                if let Some((asked, about)) = self.number(ui, row.take(FIELD), (id, &words, t.number_help()), (now, ""))
                {
                    let mut corners = corners;
                    corners[corner][axis] = asked.clamp(-FAR, FAR);
                    self.studio.put_the_corners(about, corners);
                }
            }
        }
        let is_start = image.contains(&surface.start);
        let is_placed = placed_in(&surface, &image).is_some();
        let switch = widgets::switch(ui, !is_start, t.placed_by_hand(), is_placed);
        if !is_start && switch.clicked() {
            self.studio.fix_the_corners(!is_placed);
        }
        widgets::explain(switch, t.placed_by_hand_help());
        let switch = widgets::switch(ui, true, t.blur_of_the_surface(), surface.blur);
        if switch.clicked() {
            self.studio.change_lines(About::Alone, |reel| {
                reel.edit(|line| line.surface.iter_mut().for_each(|surface| surface.blur = !surface.blur));
            });
        }
        widgets::explain(switch, t.blur_of_the_surface_help());
    }

    /// What the mouse and the arrows do on the picture.
    pub(super) fn follow(&mut self, ui: &Ui, response: &Response, frame: Frame, now: Time) {
        let by = arrows(ui, response);
        if by != [0.0; 2] {
            self.studio.move_the_corner(by);
            self.studio.move_the_aim(by);
        }
        if !self.studio.is_the_line_there() {
            return;
        }
        let (mouse, is_down, is_pressed) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.primary_down(), pointer.primary_pressed())
        });
        let Some(following) = self.studio.following() else { return };
        if following.search.is_none()
            && let Some(mouse) = mouse
        {
            if is_pressed && response.contains_pointer() {
                response.request_focus();
                self.studio.take_a_corner(frame, mouse, now);
            } else if is_down {
                self.studio.pull_the_corners(mouse, frame.on_the_screen(mouse));
            } else {
                self.studio.let_the_corners_go(ui.ctx());
            }
        }
        self.show_what_it_follows(ui, response, frame, now);
        theme::focus_ring_inside(ui, response, 7);
    }

    fn show_what_it_follows(&mut self, ui: &Ui, response: &Response, frame: Frame, now: Time) {
        let t = self.t;
        let texture = self.studio.videos.booth.as_ref().and_then(super::booth::Booth::texture);
        let line = self.studio.videos.current().current_line().cloned();
        let aim = self.studio.aim();
        let (Some(line), Some(following)) = (line, self.studio.following()) else { return };
        let is_searching = following.search.is_some();
        let subject = following.subject;
        let held = following.held.as_ref().map(|held| (held.take, held.from, held.to));
        let corner = following.corner;
        let mut cursor = CursorIcon::Default;
        let surface = match held {
            Some((Take::Frame, from, to)) => Some(corners_between(from, to)),
            _ => line.surface.as_ref().map(|surface| surface.at(now).0),
        };
        if subject == Subject::Surface
            && let Some(corners) = surface
        {
            let outline = Outline(corners.map(|corner| frame.on_the_window(corner)));
            let [a, b, c, d] = outline.0;
            for (width, color) in [(3.5, theme::WALL_TOP.gamma_multiply(0.7)), (1.5, theme::HOT)] {
                ui.painter().line(vec![a, b, c, d, a], Stroke::new(width, color));
            }
            if !is_searching {
                (0..4).for_each(|number| frame::grip(ui, outline.0[number], corner == Some(number)));
            }
            if let Some((Take::Corner(number), ..)) = held {
                texture.iter().for_each(|&video| frame.enlarge(ui, video, outline.0[number]));
                frame.tell(ui, &t.precise_coordinates(corners[number]));
            }
            let over = response.hover_pos().and_then(|mouse| part_of(&outline, mouse));
            cursor = match held.map(|(take, ..)| take).or(over).filter(|_| !is_searching) {
                Some(Take::Corner(number)) => stretches(outline.0[number] - outline.0[(number + 2) % 4]),
                Some(Take::All) if held.is_some() => CursorIcon::Grabbing,
                Some(Take::All) => CursorIcon::Grab,
                Some(Take::Frame) => CursorIcon::Crosshair,
                _ => cursor,
            };
        } else if subject == Subject::Surface && !is_searching {
            cursor = CursorIcon::Crosshair;
        }
        if subject == Subject::Point {
            let known = line.track.as_ref().map(|track| Known::between(&track.path, now));
            let chosen = held.map(|(_, _, to)| to).or(aim);
            if let Some(place) = chosen.or(known.map(|[x, y, _]| [x, y])) {
                let there = frame.on_the_window(place);
                draw_a_target(ui, there);
                if chosen.is_some() {
                    texture.iter().for_each(|&video| frame.enlarge(ui, video, there));
                    frame.tell(ui, &t.precise_coordinates(place));
                }
            }
            if !is_searching {
                cursor = CursorIcon::Crosshair;
            }
        }
        if response.hovered() || held.is_some() {
            ui.ctx().set_cursor_icon(cursor);
        }
    }
}

/// When someone has placed what a line follows: its start, and what was corrected.
pub(super) fn placed_by_hand(line: &Line) -> Vec<Time> {
    let fixed = line.surface.iter().flat_map(|surface| surface.fix.iter().map(|row| row.at).chain([surface.start]));
    let mut placed: Vec<_> = line.track.iter().map(|track| track.start).chain(fixed).collect();
    placed.sort_unstable();
    placed
}

impl Studio {
    /// The images where the last search found something, when the line shows on others.
    fn range_of_the_path(&mut self) -> Option<[u32; 2]> {
        let Some(Told::Found(report)) = &self.following()?.told else { return None };
        let ends = report.ends;
        let (line, facts) = (self.videos.current().current_line()?, self.videos.current().facts?);
        let shown = [line.from.first_image(facts.rate), line.to.first_image(facts.rate).saturating_sub(1)];
        (shown != ends && ends[0] < ends[1]).then_some(ends)
    }

    /// The line starts and ends with what it follows.
    fn take_the_range(&mut self, [first, last]: [u32; 2]) {
        self.change_lines(About::Alone, |reel| {
            let Some(facts) = reel.facts else { return };
            let [from, to] = [first, last + 1].map(|image| Time::of_image(image, facts.rate));
            reel.edit(|line| set_times(line, from, to));
        });
    }

    /// How the last search ended, or what to do now, then the same with fewer words.
    fn about_the_following(&mut self, t: Language) -> Vec<String> {
        let is_there = self.is_the_line_there();
        let has_an_aim = self.aim().is_some();
        let Some(line) = self.videos.current().current_line() else { return Vec::new() };
        let is_known = line.surface.as_ref().is_some_and(|surface| surface.path.len() > 1);
        let (has_a_track, has_a_surface) = (line.track.is_some(), line.surface.is_some());
        let Some(following) = self.following() else { return Vec::new() };
        let is_a_point = following.subject == Subject::Point;
        let words = match (&following.told, is_a_point) {
            _ if !is_there => t.not_at_this_image().to_owned(),
            _ if has_an_aim => t.move_the_point().to_owned(),
            (Some(Told::Dropped), _) => t.search_was_dropped().to_owned(),
            (Some(Told::Refused(Refusal::Plain)), _) => t.nothing_to_follow().to_owned(),
            (Some(Told::Refused(Refusal::BadStart)), _) => t.nothing_there().to_owned(),
            (Some(Told::Refused(Refusal::Error(error))), _) => t.error_in_the_studio(error),
            (Some(Told::Found(report)), _) => {
                let least = report.least_sure();
                let gone = report.gone.map(|image| (image, image > report.ends[1]));
                return [least, None].map(|least| t.what_was_followed(report.count(), least, gone, is_a_point)).into();
            }
            (None, true) if has_a_track => t.correct_the_point().to_owned(),
            (None, true) => t.click_a_point().to_owned(),
            (None, false) if is_known => t.correct_the_surface().to_owned(),
            (None, false) if has_a_surface => t.place_the_corners().to_owned(),
            (None, false) => t.drag_a_surface().to_owned(),
        };
        vec![words]
    }

    fn move_the_corner(&mut self, [x, y]: Point) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let Some(following) = self.following().filter(|following| following.search.is_none()) else { return };
        let Some(corner) = following.corner else { return };
        let line = self.videos.current().current_line();
        let Some(surface) = line.and_then(|line| line.surface.as_ref()) else { return };
        let mut corners = surface.at(image.start).0;
        corners[corner] = [corners[corner][0] + x, corners[corner][1] + y];
        self.put_the_corners(About::typing("corner"), corners);
    }

    /// Moves the point to follow: the one that was found at this image, or the one that the arrows have moved.
    fn move_the_aim(&mut self, [x, y]: Point) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let track = self.videos.current().current_line().and_then(|line| line.track.as_ref());
        let known = track.map(|track| Known::between(&track.path, image.start)).map(|[x, y, _]| [x, y]);
        let Some(from) = self.aim().or(known) else { return };
        let is_free = |following: &&mut Following| following.subject == Subject::Point && following.search.is_none();
        if let Some(following) = self.following().filter(is_free) {
            following.aim = Some((image.start, on_the_screen([from[0] + x, from[1] + y])));
        }
    }

    /// Puts the corners of the surface somewhere at the image of the screen.
    fn put_the_corners(&mut self, about: About, corners: Corners) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        self.change_lines(about, |reel| {
            reel.edit(|line| line.surface.iter_mut().for_each(|surface| put(surface, &image, corners)));
        });
    }

    /// Keeps the corners where they are at the image of the screen, or forgets what was corrected there.
    fn fix_the_corners(&mut self, is_placed: bool) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        self.change_lines(About::Alone, |reel| {
            reel.edit(|line| {
                let Some(surface) = &mut line.surface else { return };
                if is_placed {
                    surface.correct(image.start, surface.at(image.start).0);
                } else {
                    surface.fix.retain(|row| !image.contains(&row.at));
                }
            });
        });
    }

    fn take_a_corner(&mut self, frame: Frame, mouse: Pos2, now: Time) {
        if let Some(booth) = &mut self.videos.booth {
            booth.player.pause();
        }
        let surface = self.videos.current().current_line().and_then(|line| line.surface.clone());
        let from = on_the_screen(frame.on_the_screen(mouse));
        let Some(following) = self.following() else { return };
        let take = match (following.subject, &surface) {
            (Subject::Point, _) => Some(Take::Point),
            (Subject::Surface, None) => Some(Take::Frame),
            (Subject::Surface, Some(surface)) => {
                let corners = surface.at(now).0.map(|corner| frame.on_the_window(corner));
                part_of(&Outline(corners), mouse)
            }
        };
        following.corner = if let Some(Take::Corner(corner)) = take { Some(corner) } else { None };
        following.aim = None;
        following.held = take.map(|take| Held { take, from, to: from, mouse, has_moved: false, surface });
        self.videos.reels[self.videos.current].settle();
    }

    fn pull_the_corners(&mut self, mouse: Pos2, to: Point) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let Some(held) = self.following().and_then(|following| following.held.as_mut()) else { return };
        held.to = on_the_screen(to);
        held.has_moved |= is_far(mouse, held.mouse);
        let by = [held.to[0] - held.from[0], held.to[1] - held.from[1]];
        let moved = |[x, y]: Point| [x + by[0], y + by[1]];
        let Some(mut surface) = held.surface.clone().filter(|_| held.has_moved) else { return };
        let mut corners = surface.at(image.start).0;
        match held.take {
            Take::Corner(corner) => corners[corner] = moved(corners[corner]),
            Take::All => corners = corners.map(moved),
            Take::Point | Take::Frame => return,
        }
        put(&mut surface, &image, corners);
        self.change_lines(About::Held("corners"), |reel| reel.edit(|line| line.surface = Some(surface)));
    }

    fn let_the_corners_go(&mut self, ctx: &Context) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let Some(held) = self.following().and_then(|following| following.held.take()) else { return };
        self.videos.reels[self.videos.current].settle();
        match held.take {
            Take::Point => self.follow_from_here(ctx, Some(held.to), Way::Usual),
            Take::Frame => {
                let corners = corners_between(held.from, held.to);
                let [width, height] = [0, 1].map(|axis| corners[2][axis] - corners[0][axis]);
                if width.min(height) < SMALLEST {
                    return;
                }
                self.start_the_surface(image.start, corners);
            }
            Take::Corner(_) | Take::All => {}
        }
    }

    /// The line follows a surface, which has these corners at a time.
    fn start_the_surface(&mut self, start: Time, corners: Corners) {
        let surface = Surface { start, path: vec![Known::of_surface(start, corners, [0.0; 2])], ..Surface::default() };
        self.change_lines(About::Alone, |reel| {
            reel.edit(|line| (line.track, line.surface) = (None, Some(surface)));
        });
    }

    /// A point without a mouse: it starts in the middle of what shows of the video, and the arrows move it.
    fn aim_at_the_middle(&mut self, ctx: &Context) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let [left, top, right, bottom] = self.videos.zoom.part();
        let middle = [f64::midpoint(left, right), f64::midpoint(top, bottom)].map(f64::round);
        if let Some(following) = self.following() {
            following.aim = Some((image.start, middle));
        }
        if let Some(booth) = &mut self.videos.booth {
            booth.player.pause();
        }
        ctx.memory_mut(|memory| memory.request_focus(screen_id()));
    }

    /// A surface without a mouse: a frame in the middle of what shows of the video.
    fn frame_the_middle(&mut self) {
        let Some(image) = self.videos.image_in_the_line() else { return };
        let [left, top, right, bottom] = self.videos.zoom.part();
        let place = |from: f64, to: f64, share: f64| (from + (to - from) * share).round();
        let [start, end] = [0.375, 0.625].map(|share| [place(left, right, share), place(top, bottom, share)]);
        self.start_the_surface(image.start, corners_between(start, end));
    }
}

/// The part of a surface that the mouse can take.
fn part_of(outline: &Outline, mouse: Pos2) -> Option<Take> {
    let away = |number: &usize| outline.0[*number].distance(mouse);
    let corner = (0..4).filter(|number| away(number) < NEAR).min_by(|a, b| away(a).total_cmp(&away(b)));
    corner.map(Take::Corner).or_else(|| outline.holds(mouse).then_some(Take::All))
}

/// The place that a line follows.
fn draw_a_target(ui: &Ui, place: Pos2) {
    for (width, color) in [(3.5, theme::WALL_TOP), (1.5, theme::HOT)] {
        ui.painter().circle_stroke(place, 8.0, Stroke::new(width, color));
        for way in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
            ui.painter().line_segment([place + way * 8.0, place + way * 14.0], Stroke::new(width, color));
        }
    }
}
