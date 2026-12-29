//! The buttons. All of them come from here: only their words and their color change.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::accesskit::Node;
use eframe::egui::{
    Color32, Galley, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, TextStyle, Ui, Widget, WidgetInfo, pos2,
    vec2,
};

use crate::language::Language;
use crate::theme;
use crate::widgets::{self, Icon};

/// Height of all that can be pressed or written in, but for the lines of the lists.
pub const HEIGHT: f32 = 36.0;
/// Width of the buttons with the shortest words.
pub const LEAST: f32 = 88.0;
/// Between the edge of a button and its words.
const SIDE: f32 = 14.0;
/// Room of a sign next to the words, with the space between them.
const SIGN: f32 = 20.0;

/// What tells where a button goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
    Nothing,
    Before(Icon),
    After(Icon),
    /// There is something new behind it.
    Lamp,
    /// In the place of the words, which show to whoever is on the button.
    Alone(Icon),
}

/// A box with a few words. The thing to do next is orange, and a page has one at most. All the others are brown.
#[derive(Clone, Copy)]
pub struct Button<'a> {
    label: &'a str,
    is_main: bool,
    sign: Sign,
    name: Option<&'a str>,
    help: Option<&'a str>,
    reason: Option<&'a str>,
    is_for_the_mouse: bool,
    least: f32,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            is_main: false,
            sign: Sign::Nothing,
            name: None,
            help: None,
            reason: None,
            is_for_the_mouse: false,
            least: LEAST,
        }
    }

    /// What there is to do next.
    pub fn main(label: &'a str) -> Self {
        Self::new(label).main_if(true)
    }

    pub fn main_if(self, is_main: bool) -> Self {
        Self { is_main, ..self }
    }

    /// Goes back to where someone comes from.
    pub fn back(label: &'a str) -> Self {
        Self::new(label).with(Icon::Back)
    }

    /// Adds something to a list.
    pub fn adds(label: &'a str) -> Self {
        Self::new(label).with(Icon::Plus)
    }

    /// The keyboard has its own keys for it, and does not come on it.
    pub fn for_the_mouse(self) -> Self {
        Self { is_for_the_mouse: true, ..self }
    }

    /// With a sign before its words.
    pub fn with(self, icon: Icon) -> Self {
        Self { sign: Sign::Before(icon), ..self }
    }

    /// For the places without room for words.
    pub fn icon(icon: Icon, label: &'a str) -> Self {
        Self::new(label).without_words(icon)
    }

    /// The same button once its words have no room left.
    pub fn without_words(self, icon: Icon) -> Self {
        Self { sign: Sign::Alone(icon), least: HEIGHT, ..self }
    }

    /// Opens what has no button of its own. Its words leave when they have no room.
    pub fn more(ui: &Ui, t: Language, room: f32) -> Button<'static> {
        let more = Button::new(t.more()).opens_a_menu().named(t.more_actions());
        if more.width(ui) <= room { more } else { Button::icon(Icon::More, t.more_actions()) }
    }

    pub fn opens_a_menu(self) -> Self {
        Self { sign: Sign::After(Icon::Down), ..self }
    }

    pub fn opens_the_browser(self) -> Self {
        Self { sign: Sign::After(Icon::Out), ..self }
    }

    pub fn has_news(self) -> Self {
        Self { sign: Sign::Lamp, ..self }
    }

    /// Its name for the people who listen to the window, when the words on it are not enough.
    pub fn named(self, name: &'a str) -> Self {
        Self { name: Some(name), ..self }
    }

    /// Says more to whoever is on it.
    pub fn help(self, help: &'a str) -> Self {
        Self { help: Some(help), ..self }
    }

    /// It is gray as long as there is a reason for it. The keyboard can still come on it, to read the reason.
    pub fn unless(self, reason: Option<&'a str>) -> Self {
        Self { reason, ..self }
    }

    pub fn is_main(&self) -> bool {
        self.is_main
    }

    pub fn is_ready(&self) -> bool {
        self.reason.is_none()
    }

    pub fn width(&self, ui: &Ui) -> f32 {
        let sides = match self.sign {
            Sign::Alone(_) => return HEIGHT,
            Sign::Nothing => 2.0 * SIDE,
            _ => 2.0 * SIDE + SIGN,
        };
        (words(ui, self.label, theme::TEXT).size().x + sides).ceil().max(self.least)
    }

    fn paint(&self, ui: &Ui, painter: &Painter, rect: Rect, [fill, edge, color]: [Color32; 3]) {
        painter.rect(rect, theme::RADIUS, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        if let Sign::Alone(icon) = self.sign {
            return icon.paint(painter, rect.center(), color);
        }
        let text = words(ui, self.label, color);
        let size = text.size();
        let room = if self.sign == Sign::Nothing { 0.0 } else { SIGN };
        let left = rect.center().x - (size.x + room) / 2.0;
        let (start, middle) = (rect.center().y - size.y / 2.0, rect.center().y);
        let is_first = matches!(self.sign, Sign::Before(_) | Sign::Lamp);
        painter.galley(pos2(if is_first { left + room } else { left }, start), text, color);
        match self.sign {
            Sign::Before(icon) => icon.paint(painter, pos2(left + 6.0, middle), color),
            Sign::After(icon) => icon.paint(painter, pos2(left + size.x + room - 6.0, middle), color),
            Sign::Lamp => widgets::lamp(painter, pos2(left + 5.0, middle), true),
            Sign::Nothing | Sign::Alone(_) => {}
        }
    }
}

impl Widget for Button<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let is_ready = self.is_ready();
        let sense = match (is_ready, self.is_for_the_mouse) {
            (true, false) => Sense::click(),
            (true, true) => Sense::CLICK,
            (false, _) => Sense::focusable_noninteractive(),
        };
        let (rect, response) = ui.allocate_exact_size(vec2(self.width(ui), HEIGHT), sense);
        let is_enabled = is_ready && ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, self.name.unwrap_or(self.label)));
        if !is_enabled {
            ui.ctx().accesskit_node_builder(response.id, Node::set_disabled);
        }
        let mut painter = ui.painter().clone();
        if ui.is_enabled() && !is_ready {
            painter.multiply_opacity(ui.visuals().disabled_alpha());
        }
        // A faded orange would be hard to read, and would still call for a click.
        let states = if self.is_main && is_enabled { theme::MAIN_BUTTON } else { theme::BUTTON };
        let touch = if is_ready { theme::touch(ui, &response) } else { None };
        self.paint(ui, &painter, rect, states[touch.map_or(0, |is_pressed| 1 + usize::from(is_pressed))]);
        theme::focus_ring(ui, &response, theme::RADIUS);
        let name = matches!(self.sign, Sign::Alone(_)).then_some(self.label);
        widgets::say_more(response, name, self.reason.or(self.help))
    }
}

fn words(ui: &Ui, label: &str, color: Color32) -> Arc<Galley> {
    ui.painter().layout_no_wrap(label.to_owned(), TextStyle::Button.resolve(ui.style()), color)
}

/// The next buttons of a line, which take this width together, end at its right.
pub fn at_the_end(ui: &mut Ui, width: f32) {
    ui.add_space((ui.available_width() - width).max(0.0));
}

/// A button that copies something, and says so for a while. `about` tells what it copies.
pub fn copy(ui: &mut Ui, [label, done]: [&str; 2], about: &str) -> bool {
    const WHILE: f64 = 2.0;
    let id = ui.scope_id().with(("copied", about));
    let now = ui.input(|input| input.time);
    let left = ui.data(|data| data.get_temp::<f64>(id)).map_or(0.0, |copied| copied + WHILE - now);
    let is_done = left > 0.0;
    let name = if about.is_empty() { label.to_owned() } else { format!("{label}, {about}") };
    // As wide as the longest of the two: nothing moves.
    let least = Button::new(label).width(ui).max(Button::new(done).width(ui));
    let button = Button { least, ..Button::new(if is_done { done } else { label }).named(&name) };
    let is_clicked = ui.add(button).clicked();
    widgets::announce(ui, about, if is_done { done } else { "" }, false);
    if is_done {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
    if is_clicked {
        ui.data_mut(|data| data.insert_temp(id, now));
    }
    is_clicked
}
