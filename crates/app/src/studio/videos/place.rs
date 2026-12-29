//! Where the words of a line are on the screen, and how they lean.

use eframe::egui::{
    Align, Color32, Id, Layout, Rect, RectAlign, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use sgp_engine::Project;
use sgp_engine::videos::{Line, SCREEN, Spot, Time, Video, What};

use super::Told;
use super::bar::{Row, at};
use super::panel::{Asked, apart, value};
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
const WIDTH: f32 = 240.0;
const ANGLE: f32 = 74.0;
const ARROW: f32 = 16.0;
/// The words go around this many degrees at most.
const MOST: f64 = 3600.0;

pub(super) type Point = [f64; 2];

impl View<'_> {
    pub(super) fn place(&mut self, ui: &mut Ui) {
        let t = self.t;
        self.change_keys(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.set_width(WIDTH.min(ui.available_width()));
        let reel = self.studio.videos.current();
        let Some(line) = reel.current_line().cloned() else { return };
        let usual = reel.video.place();
        let place = line.pos().unwrap_or(usual);
        let before = reel.next(false).map(|line| reel.video.line(line).pos().unwrap_or(usual));

        let around = around(&line, &self.studio.project);
        let current = (0..9).find(|&cell| is_near(place, place_of(cell, around)));
        if let Some(cell) = self.grid(ui, current) {
            self.put(|line, project| place_of(cell, self::around(line, project)));
        }
        let words = t.place_or_drag(&t.coordinates(place));
        ui.label(theme::small_figures(ui, &words, theme::FAINT));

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
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), button::HEIGHT));
        widgets::line_of(ui, theme::small(t.angle()), row.left_center(), row.width() - 2.0 * ANGLE - ARROW - 24.0);
        let mut fields = Row(row.with_min_x(row.right() - 2.0 * ANGLE - ARROW - 12.0));
        let [first, arrow, last] = [ANGLE, ARROW, ANGLE].map(|width| fields.take(width));
        Icon::To.paint(ui.painter(), arrow.center(), theme::FAINT);
        let turn = line.turn();
        let names = [[t.first_angle(), t.first_angle_help()], [t.last_angle(), t.last_angle_help()]];
        for (side, (area, words)) in [first, last].into_iter().zip(names).enumerate() {
            let id = Id::unique(("angle of a line", side));
            let (_, asked) = value(ui, area, id, words, &t.degrees(turn[side]));
            let (angle, about) = match asked {
                Some(Asked::Moved(by)) => (Some(turn[side] + f64::from(by)), About::Typing("angle")),
                Some(Asked::Written(text)) => (t.read_number(text.trim().trim_end_matches('°')), About::Alone),
                None => continue,
            };
            let Some(angle) = angle.map(|angle| angle.clamp(-MOST, MOST)) else { continue };
            self.studio.change_lines(about, |reel| reel.each(|line| lean(line, side, angle)));
        }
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
        let (_, screen) = ui.allocate_space(vec2(ui.available_width(), ui.available_width() * 9.0 / 16.0));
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

    /// A button that opens a panel on the line.
    pub(super) fn opens(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        (name, button): (&str, Button<'_>),
        content: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let button = at(ui, area, name, |ui| ui.add(button));
        widgets::panel(&button, name, RectAlign::TOP_START, |ui| {
            // A menu makes everything as wide as it is.
            ui.with_layout(Layout::top_down(Align::Min), |ui| content(self, ui));
        });
    }
}

/// Leans the words when the line starts, or when it ends. Words that do not turn still do not.
fn lean(line: &mut Line, side: usize, angle: f64) {
    let mut turn = line.turn();
    if side == 0 && turn[0] == turn[1] {
        turn = [angle; 2];
    }
    turn[side] = angle;
    line.set_turn(turn);
}

fn is_near(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 4.0 && (a[1] - b[1]).abs() < 4.0
}

/// One of the nine places, for words that go this far around their own place.
fn place_of(cell: usize, [left, up, right, down]: [f64; 4]) -> Point {
    let [width, height] = SCREEN;
    let x = [SIDE + left, width / 2.0, width - SIDE - right][cell % 3];
    let y = [TOP + up, (height + up - down) / 2.0, BOTTOM][cell / 3];
    [x.round(), y.round()]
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
