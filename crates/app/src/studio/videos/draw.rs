//! Shapes that someone draws on the video, for example over the words of its picture. While they do, the tools have the
//! place of the line under the video.

use eframe::egui::{
    Color32, CursorIcon, Id, InputState, Key, Modifiers, Pos2, Rect, RectAlign, Response, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use sgp_engine::videos::{Aspect, Color, FAR, Form, LARGEST_ANGLE, MOST_POINTS, Setting, Shape, Show, Time};

use super::Mode;
use super::bar::{Row, at};
use super::frame::{self, Frame, Outline, angle_from, distance_to, half, is_far, straightened, turned};
use super::keys::{MARKS, difference};
use super::panel::{PLACE, Settings, swatches, value};
use super::place::Point;
use super::reel::About;
use super::screen::arrows;
use crate::button::{self, Button};
use crate::studio::Studio;
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Icon, Way};

/// The colors that are offered. The others are written, or taken from the video.
const INKS: [Color; 6] = [
    Color::WHITE,
    Color::BLACK,
    Color([255, 210, 74, 255]),
    Color([255, 122, 26, 255]),
    Color([216, 24, 24, 255]),
    Color([106, 200, 255, 255]),
];
/// Between two lines of tools.
const GAP: f32 = 6.0;
/// The widest and the thinnest strokes of the slider. A file can ask for others.
const WIDTHS: [f64; 2] = [2.0, 80.0];
/// How far the mouse goes before something is drawn, in pixels of the screen of the game.
const LEAST: f64 = 6.0;
/// The smallest side of a shape that someone stretches.
const SMALLEST: f64 = 4.0;
/// How close to its first point a shape closes.
const CLOSE: f64 = 22.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Choose,
    Rect,
    Oval,
    Pen,
    Polygon,
}

/// What the mouse does with a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Take {
    /// It draws it. There is none until the mouse has moved.
    Draw,
    Move,
    /// One of its corners, from the top left.
    Corner(usize),
    Turn,
}

/// What the mouse holds. Places are those of the file of the line.
struct Held {
    take: Take,
    from: Point,
    /// The same place on the window.
    mouse: Pos2,
    has_moved: bool,
    /// The shape before, or nothing until one is drawn.
    shape: Option<Shape>,
    /// All the places of the pen.
    path: Vec<Point>,
}

/// What someone draws with, and the shape that they chose.
pub(super) struct Drawing {
    pub line: usize,
    tool: Tool,
    pub shape: Option<usize>,
    pub color: Color,
    opacity: f64,
    width: f64,
    /// The points of a shape that is not closed yet.
    points: Vec<Point>,
    held: Option<Held>,
}

impl Drawing {
    pub fn is_something_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    fn new(line: usize, shape: Option<usize>) -> Self {
        let tool = if shape.is_some() { Tool::Choose } else { Tool::Rect };
        let (color, opacity, width) = (Color::WHITE, 1.0, 14.0);
        Self { line, tool, shape, color, opacity, width, points: Vec::new(), held: None }
    }
}

impl Studio {
    /// Opens the tools on the line that is open, and on one of its shapes.
    pub(super) fn start_drawing(&mut self, shape: Option<usize>) {
        let videos = &mut self.videos;
        let Some(line) = videos.current().current() else { return };
        if let Some(booth) = &mut videos.booth {
            booth.player.pause();
        }
        videos.mode = Some(Mode::Drawing(Drawing::new(line, shape)));
        (videos.comes, videos.has_texts, videos.picking) = (true, true, None);
        videos.work_on_the_lines();
    }

    fn drawing(&mut self) -> Option<&mut Drawing> {
        if let Some(Mode::Drawing(drawing)) = &mut self.videos.mode { Some(drawing) } else { None }
    }

    /// The shape that is chosen, as it shows at the image of the screen.
    fn chosen_shape(&mut self) -> Option<(usize, Shape)> {
        let number = self.drawing()?.shape?;
        let image = self.videos.image_in_the_line()?;
        let line = self.videos.current().current_line()?;
        (number < line.shapes.len()).then(|| (number, line.shape_at(number, image.start)))
    }

    /// Gives another form or another look to the shape that is chosen.
    fn change_the_shape(&mut self, about: About, change: impl FnOnce(&mut Shape)) {
        let Some((number, before)) = self.chosen_shape() else { return };
        let mut after = before.clone();
        change(&mut after);
        let values = difference(number, &before, &after);
        let line = self.videos.current().current();
        self.give(about, |number, _| if Some(number) == line { values.clone() } else { Default::default() });
    }

    /// Colors the next shapes, and the one that is chosen.
    pub(super) fn ink(&mut self, color: Color) {
        if let Some(drawing) = self.drawing() {
            drawing.color = color;
        }
        self.change_the_shape(About::Alone, |shape| shape.color = color);
    }

    fn set_opacity_of_the_ink(&mut self, opacity: f64) {
        if let Some(drawing) = self.drawing() {
            drawing.opacity = opacity;
        }
        self.change_the_shape(About::typing("opacity of a shape"), |shape| shape.opacity = opacity);
    }

    fn set_width_of_the_pen(&mut self, wide: f64) {
        if let Some(drawing) = self.drawing() {
            drawing.width = wide;
        }
        self.change_the_shape(About::typing("width of a shape"), |shape| {
            if let Form::Pen { width, .. } = &mut shape.form {
                *width = wide;
            }
        });
    }

    /// Adds a shape above the others, and chooses it.
    fn add_a_shape(&mut self, about: About, form: Form) {
        let Some(drawing) = self.drawing() else { return };
        let shape = Shape { opacity: drawing.opacity, ..Shape::new(form, drawing.color) };
        self.change_lines(about, |reel| reel.edit(|line| line.shapes.push(shape)));
        let last = self.videos.current().current_line().map(|line| line.shapes.len() - 1);
        if let Some(drawing) = self.drawing() {
            drawing.shape = last;
        }
    }

    /// Adds a shape in the middle of what shows of the video, for someone who has no mouse: the numbers and the arrows
    /// do the rest.
    fn add_in_the_middle(&mut self) {
        let [left, top, right, bottom] = self.videos.zoom.part();
        let show = self.show();
        let (Some((_, now)), Some(drawing)) = (self.videos.here(), self.drawing()) else { return };
        let (line, tool, width) = (drawing.line, drawing.tool, drawing.width);
        let middle = [f64::midpoint(left, right), f64::midpoint(top, bottom)];
        let [x, y] = show.in_line(line, now, middle).unwrap_or(middle);
        let half = [(right - left) / 8.0, (bottom - top) / 8.0].map(|side| side.round().max(SMALLEST));
        let start = [(x - half[0]).round(), (y - half[1]).round()];
        let size = half.map(|side| 2.0 * side);
        self.add_a_shape(
            About::Alone,
            match tool {
                Tool::Oval => Form::Oval { at: start, size },
                Tool::Pen => Form::Pen { points: vec![[start[0], y.round()], [start[0] + size[0], y.round()]], width },
                Tool::Choose | Tool::Rect | Tool::Polygon => Form::Rect { at: start, size },
            },
        );
    }

    fn remove_the_shape(&mut self) {
        let Some((number, _)) = self.chosen_shape() else { return };
        self.change_lines(About::Alone, |reel| reel.edit(|line| _ = line.remove_shape(number)));
        if let Some(drawing) = self.drawing() {
            drawing.shape = None;
        }
    }

    /// Puts the chosen shape above the next one, or under the one before.
    fn move_in_the_pile(&mut self, is_up: bool) {
        let Some((from, _)) = self.chosen_shape() else { return };
        let to = if is_up { from + 1 } else { from.wrapping_sub(1) };
        if self.videos.current().current_line().is_none_or(|line| to >= line.shapes.len()) {
            return;
        }
        self.change_lines(About::Alone, |reel| reel.edit(|line| line.move_shape(from, to)));
        if let Some(drawing) = self.drawing() {
            drawing.shape = Some(to);
        }
    }

    /// Closes the shape whose points are there. One or two of them are nothing.
    fn close_the_shape(&mut self) {
        let Some(drawing) = self.drawing() else { return };
        let points = std::mem::take(&mut drawing.points);
        if points.len() > 2 {
            self.add_a_shape(About::Alone, Form::Polygon { points });
        }
    }
}

impl View<'_> {
    /// The keys that work while someone draws, but in a field.
    pub(super) fn keys_of_the_drawing(&mut self, ui: &Ui, is_free: bool) {
        let pressed = |key| ui.input_mut(|input: &mut InputState| input.consume_key(Modifiers::NONE, key));
        let Some(drawing) = self.studio.drawing() else { return };
        let has_points = !drawing.points.is_empty();
        if pressed(Key::Escape) {
            if has_points {
                drawing.points.clear();
            } else {
                self.studio.videos.mode = None;
            }
        } else if is_free && pressed(Key::Enter) {
            if has_points { self.studio.close_the_shape() } else { self.studio.videos.mode = None }
        } else if pressed(Key::Delete) || pressed(Key::Backspace) {
            // The last point leaves first.
            if drawing.points.pop().is_none() {
                self.studio.remove_the_shape();
            }
        }
    }

    /// The tools, on three lines.
    pub(super) fn tools(&mut self, ui: &mut Ui, area: Rect) {
        let top = area.top() + ((area.height() - 3.0 * button::HEIGHT - 2.0 * GAP) / 2.0).floor().max(0.0);
        let line = |number: f32| {
            let top = top + number * (button::HEIGHT + GAP);
            Rect::from_x_y_ranges(area.x_range(), top..=top + button::HEIGHT)
        };
        self.forms(ui, line(0.0));
        self.inks(ui, line(1.0));
        self.end_of_the_tools(ui, line(2.0));
    }

    /// What someone draws, then what can be done with the shape that is chosen.
    fn forms(&mut self, ui: &mut Ui, area: Rect) {
        const SIDE: f32 = 9.0;
        const SIGN: f32 = 16.0;
        const APART: f32 = 6.0;
        let t = self.t;
        let tools = [
            (Tool::Choose, Icon::Pointer, t.choose_a_shape(), t.choose_a_shape_help()),
            (Tool::Rect, Icon::Rect, t.rectangle(), t.rectangle_help()),
            (Tool::Oval, Icon::Oval, t.oval(), t.oval_help()),
            (Tool::Pen, Icon::Pen, t.pen(), t.pen_help()),
            (Tool::Polygon, Icon::Polygon, t.polygon(), t.polygon_help()),
        ];
        let (chosen, count) = (self.studio.chosen_shape(), self.studio.videos.current().current_line());
        let count = count.map_or(0, |line| line.shapes.len());
        let Some(drawing) = self.studio.drawing() else { return };
        let (tool, mut width) = (drawing.tool, drawing.width);
        let is_pen = match &chosen {
            Some((_, Shape { form: Form::Pen { width: own, .. }, .. })) => {
                width = *own;
                true
            }
            Some(_) => false,
            None => tool == Tool::Pen,
        };
        let (rest, more) = area.split_left_right_at_x(area.right() - button::HEIGHT);
        let words = tools.map(|(_, _, name, _)| widgets::width_of(ui, theme::small(name)).ceil());
        let long = words.map(|words| 2.0 * SIDE + SIGN + APART + words);
        let slider = if is_pen { widgets::width_of(ui, theme::small(t.width_of_the_pen())) + 96.0 } else { 0.0 };
        let has_words = long.iter().sum::<f32>() + slider + GAP <= rest.width() - GAP;
        let widths = if has_words { long } else { [button::HEIGHT; 5] };
        let id = Id::unique("tools");
        let group = rest.with_max_x(rest.left() + widths.iter().sum::<f32>());
        let wanted = Choices::show(ui, (id, group), (Role::RadioGroup, t.tool()), |ui, group| {
            let current = tools.iter().position(|(other, ..)| *other == tool);
            let mut wanted = group.moved(ui, current, tools.len(), Way::Across);
            let mut left = rest.left();
            for (number, (width, (_, icon, name, help))) in widths.into_iter().zip(tools).enumerate() {
                let place = Rect::from_min_size(pos2(left, rest.top()), vec2(width, rest.height()));
                left = place.right();
                let response = ui.interact(place, id.with(number), Sense::CLICK);
                let is_current = current == Some(number);
                response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, name));
                let is_lit = theme::touch(ui, &response).is_some() || is_current;
                if is_current {
                    let edge = Stroke::new(1.0, theme::EDGE);
                    ui.painter().rect(place, theme::RADIUS, theme::SELECTED, edge, StrokeKind::Inside);
                    group.mark(ui, &response, theme::RADIUS);
                }
                let color = if is_lit { theme::TEXT } else { theme::SOFT };
                let sign =
                    if has_words { pos2(place.left() + SIDE + SIGN / 2.0, place.center().y) } else { place.center() };
                icon.paint(ui.painter(), sign, color);
                if has_words {
                    let start = sign + vec2(SIGN / 2.0 + APART, 0.0);
                    widgets::line_of(ui, theme::small(name).color(color), start, place.right() - start.x);
                }
                if is_one_click(&response) && !is_current {
                    wanted = Some(number);
                }
                widgets::say_more(response, (!has_words).then_some(name), Some(help));
            }
            wanted
        });
        if let Some(number) = wanted
            && let Some(drawing) = self.studio.drawing()
        {
            (drawing.tool, drawing.points) = (tools[number].0, Vec::new());
            // The next shape is not about the one that was chosen.
            drawing.shape = drawing.shape.filter(|_| tools[number].0 == Tool::Choose);
            self.studio.videos.picking = None;
        }
        let room = rest.with_min_x(group.right() + 2.0 * GAP).with_max_x(rest.right() - GAP);
        if is_pen && room.width() >= slider {
            let name = t.width_of_the_pen();
            let words = widgets::line_of(ui, theme::small(name), room.left_center(), room.width());
            let rail = room.with_min_x(room.left() + words + 8.0).with_max_x(room.left() + slider);
            let [least, most] = WIDTHS.map(|width| width as u32);
            let value = (width.round().max(WIDTHS[0]) as u32).min(most) - least;
            let shown = (Id::unique("width of the pen"), name);
            if let Some(value) = widgets::slider(ui, rail, shown, (value, most - least), &t.decimal(width)) {
                self.studio.set_width_of_the_pen(f64::from(value + least));
            }
        }
        let number = chosen.map(|(number, _)| number);
        let is_there = self.studio.is_the_line_there();
        let more = at(ui, more, "shape", |ui| ui.add(Button::icon(Icon::More, t.shape_actions())));
        widgets::menu(&more, t.shape_actions(), RectAlign::BOTTOM_END, |ui| {
            if widgets::menu_item(ui, is_there, t.add_in_the_middle()).clicked() {
                self.studio.add_in_the_middle();
            }
            ui.separator();
            if widgets::menu_item(ui, number.is_some_and(|number| number + 1 < count), t.shape_up()).clicked() {
                self.studio.move_in_the_pile(true);
            }
            if widgets::menu_item(ui, number.is_some_and(|number| number > 0), t.shape_down()).clicked() {
                self.studio.move_in_the_pile(false);
            }
            ui.separator();
            if widgets::menu_item_with(ui, number.is_some(), t.remove_shape(), &t.keys("Delete")).clicked() {
                self.studio.remove_the_shape();
            }
        });
    }

    /// The color and the opacity of what is drawn.
    fn inks(&mut self, ui: &mut Ui, area: Rect) {
        const WRITTEN: f32 = 84.0;
        const RAIL: f32 = 96.0;
        let t = self.t;
        let shape = self.studio.chosen_shape().map(|(_, shape)| (shape.color, shape.opacity));
        let Some(drawing) = self.studio.drawing() else { return };
        let (color, opacity) = shape.unwrap_or((drawing.color, drawing.opacity));
        let colors = INKS.map(|Color([red, green, blue, _])| Some(Color32::from_rgb(red, green, blue)));
        let colors: Vec<_> = colors.into_iter().zip(INKS.map(|color| t.name_of_a_color(color))).collect();
        let current = INKS.iter().position(|&ink| ink == color);
        let mut left = Row(area);
        let place = left.take(PLACE * INKS.len() as f32);
        if let Some(number) = at(ui, place, "inks", |ui| swatches(ui, place, t.color(), current, &colors)) {
            self.studio.ink(INKS[number]);
        }
        let id = Id::unique("color of a shape");
        let place = left.take(WRITTEN);
        let words = [t.written_color(), t.written_color_help()];
        let field = at(ui, place, "color", |ui| value(ui, place, id, words, &color.to_string()));
        if let Some(super::panel::Asked::Written(text)) = field.1
            && let Some(color) = read_a_color(&text)
        {
            self.studio.ink(color);
        }
        let place = left.take(button::HEIGHT);
        self.dropper(ui, place);
        let name = theme::small(t.opacity());
        let wide = widgets::width_of(ui, name.clone()) + 8.0;
        let room = left.0.with_min_x(left.0.left() + GAP);
        if room.width() >= wide + RAIL {
            widgets::line_of(ui, name, room.left_center(), wide);
            let rail = Rect::from_min_size(room.min + vec2(wide, 0.0), vec2(RAIL, room.height()));
            let value = (opacity * 100.0).round() as u32;
            let name = (Id::unique("opacity of a shape"), t.opacity());
            if let Some(value) = widgets::slider(ui, rail, name, (value, 100), &t.percent(opacity)) {
                self.studio.set_opacity_of_the_ink(f64::from(value) / 100.0);
            }
        }
    }

    /// The numbers of the shape, what the mouse can do, and the way out.
    fn end_of_the_tools(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let done = Button::main(t.done()).help(t.done_help());
        let (rest, end) = area.split_left_right_at_x(area.right() - done.width(ui));
        let mut left = Row(rest.with_max_x(rest.right() - GAP));
        let has_shape = self.studio.chosen_shape().is_some();
        if has_shape {
            let button = Button::new(t.numbers()).help(t.numbers_help());
            let place = left.take(button.width(ui));
            self.opens(ui, place, ("numbers", t.numbers(), button), Self::numbers_of_the_shape);
        }
        let is_there = self.studio.is_the_line_there();
        let is_picking = self.studio.videos.picking.is_some();
        let Some(tool) = self.studio.drawing().map(|drawing| drawing.tool) else { return };
        let hint = match tool {
            _ if is_picking => t.click_a_color(),
            _ if !is_there => t.not_at_this_image(),
            Tool::Choose => t.click_a_shape(),
            Tool::Polygon => t.click_each_point(),
            Tool::Rect | Tool::Oval | Tool::Pen => t.drag_to_draw(),
        };
        let hint = theme::small(hint);
        let room = left.0.with_min_x(left.0.left() + GAP);
        if widgets::width_of(ui, hint.clone()) <= room.width() {
            widgets::caption(ui, hint, room.left_center(), room.width());
        }
        if at(ui, end, "end of the tools", |ui| ui.add(done)).clicked() {
            self.studio.close_the_shape();
            self.studio.videos.mode = None;
        }
    }

    /// Every number of the shape that is chosen.
    fn numbers_of_the_shape(&mut self, ui: &mut Ui) {
        const FIELD: f32 = 74.0;
        let t = self.t;
        self.change_keys(ui);
        let Some((number, shape)) = self.studio.chosen_shape() else { return };
        let names = [t.place(), t.dimensions(), t.points(), t.width_of_the_pen(), t.angle(), t.opacity(), t.color()];
        let settings = Settings::new(ui, &names, 2.0 * FIELD + GAP + MARKS);
        let is_drawn = |what| super::keys::aspects_of(&shape.form).contains(&what);
        for (what, name) in Aspect::ALL.into_iter().zip(names) {
            if !is_drawn(what) {
                continue;
            }
            let line = settings.line(ui, name, 2.0 * FIELD + GAP + MARKS);
            let (controls, marks) = line.split_left_right_at_x(line.right() - MARKS);
            let mut row = Row(controls);
            let fields = fields_of(&shape, what);
            if fields.is_empty() {
                let words = match (what, &shape.form) {
                    (Aspect::Color, _) => shape.color.to_string(),
                    (_, Form::Pen { points, .. } | Form::Polygon { points }) => points.len().to_string(),
                    _ => String::new(),
                };
                widgets::line_of(ui, theme::small_figures(ui, &words, theme::SOFT), controls.left_center(), FIELD);
            }
            for (side, now) in fields.into_iter().enumerate() {
                let place = row.take(FIELD);
                let words = t.number_of_a_shape(what, side);
                let id = Id::unique(("number of a shape", what, side));
                let unit = match what {
                    Aspect::Angle => "°",
                    Aspect::Opacity => "%",
                    _ => "",
                };
                if let Some((asked, about)) = self.number(ui, place, (id, &words, t.number_help()), (Some(now), unit)) {
                    self.studio.change_the_shape(about, |shape| write_a_field(shape, what, side, asked));
                }
            }
            self.marks(ui, marks, name, &[Setting::Shape(number, what)]);
        }
        let all: Vec<_> = Aspect::ALL.into_iter().map(|what| Setting::Shape(number, what)).collect();
        self.way_through_the_keys(ui, &all);
    }

    /// What the mouse and the arrows do on the picture while someone draws.
    pub(super) fn draw(&mut self, ui: &Ui, response: &Response, frame: Frame, at: Time) {
        let by = arrows(ui, response);
        if by != [0.0; 2] {
            self.studio.change_the_shape(About::typing("place of a shape"), |shape| shift(shape, by));
        }
        if !self.studio.is_the_line_there() {
            return;
        }
        let show = self.studio.show();
        let Some(drawing) = self.studio.drawing() else { return };
        let number = drawing.line;
        let input = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.primary_down(), pointer.primary_pressed(), input.modifiers)
        });
        let (mouse, is_down, is_pressed, modifiers) = input;
        let on_the_line = |place: Pos2| show.in_line(number, at, frame.on_the_screen(place));
        let on_the_window = |point: Point| show.on_screen(number, at, point).map(|place| frame.on_the_window(place));
        if let (Some(mouse), Some(point)) = (mouse, mouse.and_then(on_the_line)) {
            let is_over = response.contains_pointer();
            if is_pressed && is_over {
                response.request_focus();
                self.studio.take_a_shape(&show, (at, frame, mouse), point);
            } else if is_down && self.studio.drawing().is_some_and(|drawing| drawing.held.is_some()) {
                self.studio.pull_the_shape(mouse, point, modifiers);
            } else {
                self.studio.let_the_shape_go();
            }
        }

        let chosen = self.studio.chosen_shape();
        let Some(drawing) = self.studio.drawing() else { return };
        if !drawing.points.is_empty() {
            let places: Vec<_> = drawing.points.iter().filter_map(|&point| on_the_window(point)).collect();
            let next = response.hover_pos();
            let stroke = Stroke::new(1.5, theme::HOT);
            ui.painter().line(places.iter().copied().chain(next).collect(), stroke);
            for (number, &place) in places.iter().enumerate() {
                let (radius, color) = if number == 0 { (5.5, theme::HOT) } else { (3.5, theme::TEXT) };
                ui.painter().circle(place, radius, color, Stroke::new(1.0, theme::WALL_TOP));
            }
        }
        let is_drawing = drawing.held.as_ref().is_some_and(|held| held.take == Take::Draw);
        let take = drawing.held.as_ref().map(|held| held.take);
        let mut cursor = if drawing.tool == Tool::Choose { CursorIcon::Default } else { CursorIcon::Crosshair };
        if let Some((_, shape)) = chosen.filter(|_| !is_drawing)
            && let Some(outline) = outline(&shape, &on_the_window)
        {
            outline.draw(ui, theme::HOT);
            if !matches!(take, Some(Take::Corner(_) | Take::Move)) {
                outline.draw_the_handle(ui, frame.seen);
            }
            outline.0.iter().for_each(|&corner| frame::grip(ui, corner, false));
            if let Some(mouse) = response.hover_pos() {
                let over = take.or_else(|| part_of(&outline, frame, mouse));
                cursor = match over {
                    Some(Take::Corner(corner)) => frame::stretches(outline.0[corner] - outline.0[(corner + 2) % 4]),
                    Some(Take::Turn) if take.is_some() => CursorIcon::Grabbing,
                    Some(Take::Turn) => CursorIcon::Grab,
                    Some(Take::Move) => CursorIcon::Grabbing,
                    _ => cursor,
                };
            }
            let [left, top, right, bottom] = shape.bounds();
            match take {
                Some(Take::Turn) => frame.tell(ui, &self.t.degrees(shape.turn)),
                Some(Take::Move) => frame.tell(ui, &self.t.coordinates([left, top])),
                Some(Take::Corner(_)) => frame.tell(ui, &self.t.sides([right - left, bottom - top])),
                _ => {}
            }
        }
        if response.hovered() || take.is_some() {
            ui.ctx().set_cursor_icon(cursor);
        }
        theme::focus_ring_inside(ui, response, 7);
    }
}

impl Studio {
    /// Whether the line that is open shows at the image of the screen.
    pub(super) fn is_the_line_there(&mut self) -> bool {
        let at = self.videos.here().map(|(_, at)| at);
        self.videos.current().current_line().zip(at).is_some_and(|(line, at)| line.shows_at(at))
    }

    /// The mouse goes down on the picture.
    fn take_a_shape(&mut self, show: &Show, (at, frame, mouse): (Time, Frame, Pos2), point: Point) {
        if let Some(booth) = &mut self.videos.booth {
            booth.player.pause();
        }
        let chosen = self.chosen_shape();
        let Some(drawing) = self.drawing() else { return };
        let (line, tool) = (drawing.line, drawing.tool);
        let on_the_window = |point: Point| show.on_screen(line, at, point).map(|place| frame.on_the_window(place));
        let over = chosen.as_ref().filter(|_| drawing.points.is_empty());
        let over = over.and_then(|(_, shape)| part_of(&outline(shape, &on_the_window)?, frame, mouse));
        let held = |take, shape| Some(Held { take, from: point, mouse, has_moved: false, shape, path: vec![point] });
        if let Some(part) = over {
            drawing.held = held(part, chosen.map(|(_, shape)| shape));
        } else if tool == Tool::Polygon {
            let away = |other: &Point| (point[0] - other[0]).hypot(point[1] - other[1]);
            // The second click of a double-click is on the last point.
            let is_again = drawing.points.last().is_some_and(|last| away(last) < LEAST);
            let is_closed = is_again || drawing.points.first().is_some_and(|first| away(first) < CLOSE);
            if is_closed && drawing.points.len() > 2 {
                return self.close_the_shape();
            }
            drawing.shape = None;
            if !is_again {
                drawing.points.push(point.map(f64::round));
            }
        } else if tool == Tool::Choose {
            let shape = self.shape_at(at, point);
            let Some(drawing) = self.drawing() else { return };
            (drawing.shape, drawing.held) = match shape {
                Some((number, shape)) => (Some(number), held(Take::Move, Some(shape))),
                None => (None, None),
            };
        } else {
            drawing.held = held(Take::Draw, None);
        }
        self.settle();
    }

    /// The next change is not undone with the one before.
    fn settle(&mut self) {
        let videos = &mut self.videos;
        videos.reels[videos.current].settle();
    }

    /// The highest shape of the line under a place.
    fn shape_at(&self, at: Time, point: Point) -> Option<(usize, Shape)> {
        let line = self.videos.current().current_line()?;
        let mut shapes = (0..line.shapes.len()).rev().map(|number| (number, line.shape_at(number, at)));
        shapes.find(|(_, shape)| touches(shape, point))
    }

    fn pull_the_shape(&mut self, mouse: Pos2, point: Point, modifiers: Modifiers) {
        let Some(drawing) = self.drawing() else { return };
        let (tool, wide) = (drawing.tool, drawing.width);
        let Some(held) = &mut drawing.held else { return };
        let (take, from) = (held.take, held.from);
        if take == Take::Draw {
            let form = if tool == Tool::Pen {
                // A straight line goes from its start to the mouse.
                held.path.truncate(if modifiers.shift { 1 } else { usize::MAX });
                if held.path.last().is_none_or(|last| (point[0] - last[0]).hypot(point[1] - last[1]) > 2.0) {
                    held.path.push(point.map(f64::round));
                }
                (held.path.len() > 1).then(|| Form::Pen { points: stroke(&held.path), width: wide })
            } else {
                rect_between(from, point, modifiers.shift).map(|(at, size)| match tool {
                    Tool::Oval => Form::Oval { at, size },
                    _ => Form::Rect { at, size },
                })
            };
            let Some(form) = form else { return };
            let is_new = held.shape.is_none();
            held.shape = Some(Shape::new(form.clone(), Color::WHITE));
            if is_new {
                self.add_a_shape(About::Held("shape"), form);
            } else {
                self.change_the_shape(About::Held("shape"), |shape| shape.form = form);
            }
            return;
        }
        held.has_moved |= is_far(mouse, held.mouse);
        let Some(before) = held.shape.clone().filter(|_| held.has_moved) else { return };
        let by = [point[0] - from[0], point[1] - from[1]];
        let after = match take {
            Take::Draw => return,
            Take::Move => {
                let mut after = before;
                shift(&mut after, by.map(f64::round));
                after
            }
            Take::Turn => {
                let middle = middle_of(&before);
                let angle = before.turn + angle_from(middle, point) - angle_from(middle, from);
                Shape { turn: half(straightened(angle, modifiers)), ..before }
            }
            Take::Corner(corner) => stretched(&before, corner, by, modifiers.shift),
        };
        self.change_the_shape(About::Held("shape"), |shape| *shape = after);
    }

    fn let_the_shape_go(&mut self) {
        let Some(Held { take, from, shape, .. }) = self.drawing().and_then(|drawing| drawing.held.take()) else {
            return;
        };
        self.settle();
        // A click with a tool chooses what is there.
        if take == Take::Draw && shape.is_none() {
            let at = self.videos.here().map_or_default(|(_, at)| at);
            let shape = self.shape_at(at, from).map(|(number, _)| number);
            if let Some(drawing) = self.drawing() {
                drawing.shape = shape;
            }
        }
    }
}

/// The part of a shape that the mouse can take without moving all of it.
fn part_of(outline: &Outline, frame: Frame, mouse: Pos2) -> Option<Take> {
    const AROUND: f32 = 9.0;
    if outline.has_the_handle(frame.seen, mouse)[0] {
        return Some(Take::Turn);
    }
    let near = |&(_, corner): &(usize, Pos2)| corner.distance(mouse) < AROUND;
    // The nearest one: they can be close to each other.
    let corners = outline.0.into_iter().enumerate().filter(near);
    corners.min_by(|a, b| a.1.distance(mouse).total_cmp(&b.1.distance(mouse))).map(|(corner, _)| Take::Corner(corner))
}

/// What is around a shape on the window. Nothing if it cannot be seen.
fn outline(shape: &Shape, on_the_window: &impl Fn(Point) -> Option<Pos2>) -> Option<Outline> {
    let ([left, top, right, bottom], middle) = (sides_of(shape), middle_of(shape));
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let mut places = [Pos2::ZERO; 4];
    for (place, corner) in places.iter_mut().zip(corners) {
        *place = on_the_window(turned(corner, middle, shape.turn))?;
    }
    Some(Outline(places))
}

/// Left, top, right and bottom, before it turns. A stroke goes around them.
fn sides_of(shape: &Shape) -> [f64; 4] {
    let [left, top, right, bottom] = shape.bounds();
    let by = if let Form::Pen { width, .. } = &shape.form { width / 2.0 } else { 0.0 };
    [left + by, top + by, right - by, bottom - by]
}

/// The place that a shape turns around.
fn middle_of(shape: &Shape) -> Point {
    let [left, top, right, bottom] = shape.bounds();
    [(left + right) / 2.0, (top + bottom) / 2.0]
}

fn shift(shape: &mut Shape, [x, y]: Point) {
    let points = match &mut shape.form {
        Form::Rect { at, .. } | Form::Oval { at, .. } => std::slice::from_mut(at),
        Form::Pen { points, .. } | Form::Polygon { points } => points,
    };
    points.iter_mut().for_each(|point| *point = [point[0] + x, point[1] + y]);
}

/// The place and the size of what is between two places, or a square. Nothing as long as they are too close.
fn rect_between(from: Point, to: Point, is_square: bool) -> Option<(Point, Point)> {
    let mut by = [to[0] - from[0], to[1] - from[1]];
    if is_square {
        let side = by[0].abs().max(by[1].abs());
        by = by.map(|by| side.copysign(by));
    }
    if by[0].hypot(by[1]) < LEAST {
        return None;
    }
    let ends = [0, 1].map(|axis| {
        let [a, b] = [from[axis], from[axis] + by[axis]].map(f64::round);
        (a.min(b), (a - b).abs().max(1.0))
    });
    Some((ends.map(|(start, _)| start), ends.map(|(_, length)| length)))
}

/// A shape once one of its corners has moved. The opposite one stays where it is, even if the shape is turned.
fn stretched(shape: &Shape, corner: usize, by: Point, keeps_its_proportions: bool) -> Shape {
    let (sides, middle) = (sides_of(shape), middle_of(shape));
    let [left, top, right, bottom] = sides;
    let is_first = [matches!(corner, 0 | 3), matches!(corner, 0 | 1)];
    let by = turned(by, [0.0; 2], -shape.turn);
    let before = [right - left, bottom - top];
    let mut size = [0, 1].map(|axis| {
        let grown = if is_first[axis] { before[axis] - by[axis] } else { before[axis] + by[axis] };
        grown.round().max(SMALLEST)
    });
    if keeps_its_proportions && before[0] > 0.0 && before[1] > 0.0 {
        let share = (size[0] / before[0]).max(size[1] / before[1]);
        size = before.map(|side| (side * share).max(1.0));
    }
    // A straight stroke stays so.
    let size = [0, 1].map(|axis| if before[axis] == 0.0 { 0.0 } else { size[axis] });
    let start = [0, 1].map(|axis| {
        let [start, end] = [sides[axis], sides[axis + 2]];
        if is_first[axis] { end - size[axis] } else { start }
    });
    // It turns around another place now.
    let new = [start[0] + size[0] / 2.0, start[1] + size[1] / 2.0];
    let there = turned(new, middle, shape.turn);
    let start = [0, 1].map(|axis| start[axis] + there[axis] - new[axis]);
    let mut shape = shape.clone();
    match &mut shape.form {
        Form::Rect { at, size: own } | Form::Oval { at, size: own } => (*at, *own) = (start, size),
        Form::Pen { points, .. } | Form::Polygon { points } => {
            for point in points {
                *point = [0, 1].map(|axis| {
                    let share = if before[axis] > 0.0 { (point[axis] - sides[axis]) / before[axis] } else { 0.0 };
                    start[axis] + share * size[axis]
                });
            }
        }
    }
    shape
}

/// Whether a place is on a shape, or on a stroke with a little room around it.
fn touches(shape: &Shape, point: Point) -> bool {
    const AROUND: f64 = 8.0;
    let [x, y] = turned(point, middle_of(shape), -shape.turn);
    let [left, top, right, bottom] = shape.bounds();
    match &shape.form {
        Form::Rect { .. } => (left..=right).contains(&x) && (top..=bottom).contains(&y),
        Form::Oval { size: [width, height], .. } => {
            let [across, down] = [(x - left) / width * 2.0 - 1.0, (y - top) / height * 2.0 - 1.0];
            across.hypot(down) <= 1.0
        }
        Form::Pen { points, width } => {
            let place = |[x, y]: Point| pos2(x as f32, y as f32);
            let reach = (width / 2.0).max(AROUND) as f32;
            let first = points.first().map(|&point| [point; 2]);
            let parts = points.windows(2).map(|part| [part[0], part[1]]).chain(first);
            parts.into_iter().any(|part| distance_to(place([x, y]), part.map(place)) <= reach)
        }
        Form::Polygon { points } => {
            let ends = points.iter().zip(points.iter().cycle().skip(1));
            let crosses = |([ax, ay], [bx, by]): &(&Point, &Point)| {
                (*ay > y) != (*by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax
            };
            ends.filter(crosses).count() % 2 == 1
        }
    }
}

/// The points of a stroke that the mouse has drawn, with as many of them as a line can have.
fn stroke(path: &[Point]) -> Vec<Point> {
    let mut close = 1.6;
    let mut points = thin(path, close);
    while points.len() > MOST_POINTS {
        close *= 1.5;
        points = thin(path, close);
    }
    points
}

/// The same stroke with fewer points: those that are this close to a straight line leave.
fn thin(points: &[Point], close: f64) -> Vec<Point> {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else { return Vec::new() };
    let length = (last[0] - first[0]).hypot(last[1] - first[1]);
    let away = |[x, y]: Point| {
        if length < 1.0 {
            (x - first[0]).hypot(y - first[1])
        } else {
            ((last[0] - first[0]) * (first[1] - y) - (first[0] - x) * (last[1] - first[1])).abs() / length
        }
    };
    let inside = 1..points.len().saturating_sub(1).max(1);
    let farthest = inside.map(|at| (at, away(points[at]))).max_by(|a, b| a.1.total_cmp(&b.1));
    match farthest {
        Some((at, distance)) if distance > close => {
            let mut before = thin(&points[..=at], close);
            before.pop();
            before.extend(thin(&points[at..], close));
            before
        }
        _ => vec![first, last],
    }
}

/// The numbers of something in a shape, for the fields that change them.
fn fields_of(shape: &Shape, what: Aspect) -> Vec<f64> {
    match (what, &shape.form) {
        (Aspect::Place, Form::Rect { at, .. } | Form::Oval { at, .. }) => at.to_vec(),
        (Aspect::Size, Form::Rect { size, .. } | Form::Oval { size, .. }) => size.to_vec(),
        (Aspect::Width, Form::Pen { width, .. }) => vec![*width],
        (Aspect::Angle, _) => vec![shape.turn],
        (Aspect::Opacity, _) => vec![shape.opacity * 100.0],
        _ => Vec::new(),
    }
}

fn write_a_field(shape: &mut Shape, what: Aspect, side: usize, value: f64) {
    match (what, &mut shape.form) {
        (Aspect::Place, Form::Rect { at, .. } | Form::Oval { at, .. }) => at[side] = value.clamp(-FAR, FAR),
        (Aspect::Size, Form::Rect { size, .. } | Form::Oval { size, .. }) => size[side] = value.clamp(1.0, FAR),
        (Aspect::Width, Form::Pen { width, .. }) => *width = value.clamp(1.0, FAR),
        (Aspect::Angle, _) => shape.turn = value.clamp(-LARGEST_ANGLE, LARGEST_ANGLE),
        (Aspect::Opacity, _) => shape.opacity = (value / 100.0).clamp(0.0, 1.0),
        _ => {}
    }
}

/// A color that someone wrote, with its `#` or without it.
pub(super) fn read_a_color(text: &str) -> Option<Color> {
    let text = text.trim();
    Color::read(text).or_else(|| Color::read(&format!("#{text}")))
}
