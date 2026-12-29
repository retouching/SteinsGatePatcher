//! Where the words of a line are on the screen, and how they lean.

use eframe::egui::{
    Align, Color32, Id, Layout, Rect, RectAlign, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use sgp_engine::Project;
use sgp_engine::videos::{Key, LARGEST_ANGLE, Line, SCREEN, Setting, Spot, Time, Video, What};

use super::Told;
use super::bar::{Row, at};
use super::follow::Subject;
use super::keys::MARKS;
use super::panel::apart;
use super::reel::About;
use crate::button::{self, Button};
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Icon, Way};

/// What stays free around the words, on a screen of 1920 × 1080.
const SIDE: f64 = 96.0;
const TOP: f64 = 80.0;
/// Where the words end at the bottom of the screen.
const BOTTOM: f64 = 1000.0;
/// Width of the panel, and of the small screen where the places are.
const WIDTH: f32 = 284.0;
const GRID: f32 = 240.0;
const FIELD: f32 = 74.0;
const ARROW: f32 = 16.0;

pub(super) type Point = [f64; 2];

impl View<'_> {
    pub(super) fn place(&mut self, ui: &mut Ui) {
        /// What a high panel leaves of the window.
        const AROUND: f32 = 40.0;
        self.change_keys(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.set_width(WIDTH.min(ui.available_width()));
        ui.set_max_height(ui.ctx().content_rect().height() - AROUND);
        ScrollArea::vertical().show(ui, |ui| self.places_and_angles(ui));
    }

    fn places_and_angles(&mut self, ui: &mut Ui) {
        let t = self.t;
        let videos = &mut self.studio.videos;
        let Some((number, line)) = videos.current().current().zip(videos.current().current_line().cloned()) else {
            return;
        };
        let place = videos.place_of(number);
        let before = videos.current().next(false).map(|before| videos.place_of(before));

        let around = around(&line, &self.studio.project);
        let current = (0..9).find(|&cell| is_near(place, place_of(cell, around)));
        if let Some(cell) = self.grid(ui, current) {
            self.put(|line, project| place_of(cell, self::around(line, project)));
        }
        let (fields, marks) = self.fields(ui, t.coordinates_of_the_text());
        for (axis, name) in ["X", "Y"].into_iter().enumerate() {
            let id = Id::unique(("place of a line", axis));
            if let Some((at, about)) =
                self.number(ui, fields[2 * axis], (id, name, t.number_help()), (Some(place[axis]), ""))
            {
                let by = [0, 1].map(|other| if other == axis { at - place[axis] } else { 0.0 });
                let by = on_the_screen(&[place], by);
                let place = [place[0] + by[0], place[1] + by[1]];
                self.studio.give(about, |_, _| Key { pos: Some(place), ..Key::default() });
            }
        }
        self.marks(ui, marks, t.place(), &[Setting::Place]);
        ui.label(theme::small(t.or_drag_the_text()).color(theme::FAINT));

        let why = match before {
            None => Some(t.first_line()),
            Some(before) => (before == place).then(|| t.same_place()),
        };
        if ui.add(Button::new(t.like_the_line_before()).unless(why)).clicked()
            && let Some(before) = before
        {
            self.put(|_, _| before);
        }
        let why = line.pos().is_none().then(|| t.already_there());
        let button = Button::new(t.place_for_all()).help(t.place_for_all_help()).unless(why);
        if ui.add(button).clicked() {
            self.studio.change_lines(About::Alone, |reel| {
                reel.video.set_place(place);
                reel.each(|line| line.set_pos(None));
            });
            self.studio.videos.told = Some((Told::Place(place), self.studio.now));
        }

        ui.separator();
        self.angles(ui, number, &line);
        ui.separator();
        self.what_the_line_follows(ui, &line);
        self.way_through_the_keys(ui, &[Setting::Place, Setting::Angle]);
    }

    /// The way to the tools that make the line follow something.
    fn what_the_line_follows(&mut self, ui: &mut Ui, line: &Line) {
        let t = self.t;
        let known = [(line.track.is_some(), Subject::Point), (line.surface.is_some(), Subject::Surface)];
        let is_following = known.iter().any(|(is_it, _)| *is_it);
        for (is_it, subject) in known {
            let (new, change, help) = match subject {
                Subject::Point => (t.follow_a_point(), t.change_the_point(), t.follow_a_point_help()),
                Subject::Surface => (t.follow_a_surface(), t.change_the_surface(), t.follow_a_surface_help()),
            };
            let label = if is_it { change } else { new };
            // What it follows comes alone. It has to leave before something else.
            if (is_it || !is_following) && ui.add(Button::new(label).help(help)).clicked() {
                self.studio.start_following(subject);
                ui.close();
            }
        }
        if is_following && ui.add(Button::new(t.stop_following()).help(t.stop_following_help())).clicked() {
            self.studio.stop_following();
        }
    }

    /// How the words lean at the first image and at the last one, or at this image when they have keys.
    fn angles(&mut self, ui: &mut Ui, number: usize, line: &Line) {
        let t = self.t;
        let (fields, marks) = self.fields(ui, t.angle());
        let turn = self.studio.videos.turn_of(number);
        let names = if line.keys_of(Setting::Angle).next().is_some() {
            &[[t.angle(), t.number_help()]][..]
        } else {
            Icon::To.paint(ui.painter(), fields[1].center(), theme::FAINT);
            &[[t.first_angle(), t.first_angle_help()], [t.last_angle(), t.last_angle_help()]]
        };
        for (side, &[name, help]) in names.iter().enumerate() {
            let id = Id::unique(("angle of a line", side));
            if let Some((angle, about)) = self.number(ui, fields[2 * side], (id, name, help), (Some(turn[side]), "°"))
            {
                let angle = angle.clamp(-LARGEST_ANGLE, LARGEST_ANGLE);
                let chosen = self.studio.videos.current().chosen().clone();
                let angles = chosen.into_iter();
                let angles = angles.map(|line| (line, turned(self.studio.videos.turn_of(line), side, angle))).collect();
                self.studio.turn_each(about, angles);
            }
        }
        self.marks(ui, marks, t.angle(), &[Setting::Angle]);
    }

    /// The places of two fields after their name, of what is between them, and of the marks of a setting.
    fn fields(&self, ui: &mut Ui, name: &str) -> ([Rect; 3], Rect) {
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), button::HEIGHT));
        let (row, marks) = row.split_left_right_at_x(row.right() - MARKS);
        let start = (row.right() - 2.0 * FIELD - ARROW - 18.0).max(row.left());
        widgets::line_of(ui, theme::small(name), row.left_center(), start - row.left());
        let mut fields = Row(row.with_min_x(start));
        ([FIELD, ARROW, FIELD].map(|width| fields.take(width)), marks)
    }

    /// Puts each of the chosen lines somewhere.
    fn put(&mut self, place: impl Fn(&Line, &Project) -> Point) {
        let studio = &mut *self.studio;
        let reel = studio.videos.current();
        let places: Vec<_> =
            reel.chosen().iter().map(|&number| (number, place(reel.video.line(number), &studio.project))).collect();
        studio.put_lines(About::Alone, &places);
    }

    /// Nine places on a small screen. Returns the one that someone chooses.
    fn grid(&self, ui: &mut Ui, current: Option<usize>) -> Option<usize> {
        const MARK: [f32; 2] = [22.0, 4.0];
        let width = ui.available_width().min(GRID);
        let (_, room) = ui.allocate_space(vec2(ui.available_width(), width * 9.0 / 16.0));
        let screen = Rect::from_center_size(room.center(), vec2(width, room.height()));
        let edge = Stroke::new(1.0, theme::CASE_EDGE);
        ui.painter().rect(screen, theme::INSIDE, Color32::BLACK, edge, StrokeKind::Outside);
        let id = Id::unique("places of a line");
        let content = |ui: &mut Ui, group: &Choices| {
            let mut chosen = group.moved(ui, current, 9, Way::Grid(3));
            for (number, name) in self.t.places().into_iter().enumerate() {
                let size = screen.size() / 3.0;
                let start = screen.min + size * vec2((number % 3) as f32, (number / 3) as f32);
                let area = Rect::from_min_size(start, size);
                let cell = ui.interact(area, id.with(number), Sense::CLICK);
                let is_current = current == Some(number);
                cell.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, name));
                let middle = area.center() + vec2(0.0, [-7.0, 0.0, 7.0][number / 3]);
                let mark = Rect::from_center_size(middle, MARK.into());
                let color = match theme::touch(ui, &cell) {
                    _ if is_current => theme::HOT,
                    Some(_) => theme::TEXT,
                    None => theme::CASE_EDGE,
                };
                if is_current {
                    ui.painter().rect_filled(mark.expand(3.0), 5, theme::GLOW.gamma_multiply(0.25));
                }
                ui.painter().rect_filled(mark, 2, color);
                if is_current {
                    group.mark(ui, &cell, theme::INSIDE);
                } else if is_one_click(&cell) {
                    chosen = Some(number);
                }
                widgets::show_name(cell, name);
            }
            chosen
        };
        apart(ui, screen, "places", |ui| Choices::show(ui, (id, screen), (Role::RadioGroup, self.t.place()), content))
    }

    /// The keys that work in a panel too.
    pub(super) fn change_keys(&mut self, ui: &Ui) {
        self.keys_of_the_changes(ui);
        self.keys_of_the_playback(ui);
    }

    /// A button that opens a panel on the line. Its `id` does not change with the language of the window.
    pub(super) fn opens(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        (id, name, button): (&str, &str, Button<'_>),
        content: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let button = at(ui, area, id, |ui| ui.add(button));
        widgets::panel(&button, name, RectAlign::TOP_START, |ui| {
            // A menu makes everything as wide as it is.
            ui.with_layout(Layout::top_down(Align::Min), |ui| content(self, ui));
        });
    }
}

/// How far places can go together. They stay on the screen, and one that is already out of it goes no further.
pub(super) fn on_the_screen(places: &[Point], by: Point) -> Point {
    [0, 1].map(|axis| {
        let back = places.iter().map(|place| -place[axis].max(0.0)).fold(f64::NEG_INFINITY, f64::max);
        let forth = places.iter().map(|place| (SCREEN[axis] - place[axis]).max(0.0)).fold(f64::INFINITY, f64::min);
        by[axis].clamp(back, forth)
    })
}

/// Two angles once the first or the last one is another one. Words that do not turn still do not.
fn turned(mut turn: [f64; 2], side: usize, angle: f64) -> [f64; 2] {
    if side == 0 && turn[0] == turn[1] {
        turn = [angle; 2];
    }
    turn[side] = angle;
    turn
}

fn is_near(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 4.0 && (a[1] - b[1]).abs() < 4.0
}

/// One of the nine places, for words that go this far around their own place.
fn place_of(cell: usize, [left, up, right, down]: [f64; 4]) -> Point {
    let [width, height] = SCREEN;
    let x = [SIDE + left, width / 2.0, width - SIDE - right][cell % 3];
    let y = [TOP + up, (height + up - down) / 2.0, BOTTOM][cell / 3];
    [x.round().clamp(0.0, width), y.round().clamp(0.0, height)]
}

/// How far the words of a line go around their place, on the left, up, on the right and down.
fn around(line: &Line, project: &Project) -> [f64; 4] {
    let [x, y] = SCREEN.map(|side| side / 2.0);
    // Straight, and without what they follow.
    let to = Time::new(1.0).unwrap_or_default();
    let mut alone = Line { text: line.text.clone(), to, ..Line::default() };
    alone.set_pos(Some([x, y]));
    alone.set_turn([0.0; 2]);
    let mut video = Video::new("alone");
    video.add(alone);
    let spots = video.in_studio(project.info().edition, project.fonts()).spots(Time::default());
    let bounds = spots.iter().filter(|spot| spot.what != What::Shape(0)).map(Spot::bounds);
    let all = bounds.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    all.map_or([0.0; 4], |[left, top, right, bottom]| [x - left, y - top, right - x, bottom - y])
}
