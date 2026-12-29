//! The three pages, drawn in a window of 1040 by 620.

use eframe::egui;
use egui::{Color32, Pos2, Rect, Role, Sense, Stroke, StrokeKind, TextureHandle, Vec2, WidgetInfo, pos2, vec2};
use sgp_engine::{Image, LAUNCHER_SIZE};

use crate::controller::{BUTTONS, Controller};
use crate::fonts;
use crate::pictures::{AROUND, Pictures, SHADOW, logo};
use crate::settings::{Display, SIZES};
use crate::stage::{DIM, INK, ORANGE, PEACH, Stage, TAB, Touch, WHITE, lines, pale, texture};
use crate::texts::{Texts, fill};

pub const SIZE: Vec2 = vec2(LAUNCHER_SIZE.0 as f32, LAUNCHER_SIZE.1 as f32);
const LEFT: f32 = 58.0;
const RIGHT: f32 = 982.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Screen,
    Controller,
}

#[derive(Default)]
pub struct Textures {
    logo: Option<TextureHandle>,
    blueprint: Option<TextureHandle>,
    pub title: Option<TextureHandle>,
    kurisu: Option<TextureHandle>,
    shadow: Option<TextureHandle>,
}

impl Textures {
    pub fn new(ctx: &egui::Context) -> Self {
        Self { logo: logo().map(|picture| texture(ctx, "launcher-logo", &picture)), ..Self::default() }
    }

    pub fn receive(&mut self, ctx: &egui::Context, pictures: &Pictures) {
        let load = |name: &str, picture: &Option<Image>| picture.as_ref().map(|picture| texture(ctx, name, picture));
        self.blueprint = load("launcher-blueprint", &pictures.blueprint);
        self.title = load("launcher-title", &pictures.title);
        self.kurisu = load("launcher-kurisu", &pictures.kurisu);
        self.shadow = load("launcher-shadow", &pictures.shadow);
    }

    pub fn has_the_game(&self) -> bool {
        self.blueprint.is_some() || self.kurisu.is_some()
    }
}

/// The sky, the blueprint, the logo and Kurisu. `away` goes to 1 when the settings open, `seen` when the pictures of
/// the game are there, and `lean` follows the mouse.
pub fn scenery(stage: &Stage, textures: &Textures, away: f32, seen: f32, lean: Vec2) {
    let follow = |force: f32| lean * vec2(force, force * 0.6) * (1.0 - away);
    let place = |x: f32, y: f32, size: Vec2, by: Vec2| Rect::from_min_size(stage.at(x, y) + by, size);
    stage.sky(place(0.0, 0.0, SIZE, Vec2::ZERO));
    if let Some(blueprint) = &textures.blueprint {
        let by = follow(-4.5) + vec2(-210.0, 40.0) * away;
        stage.blueprint(blueprint, place(-150.0, -60.0, vec2(1726.0, 732.0), by), |part| {
            let home = 0.5 * (0.2 + 0.8 * ((part - 0.30) / 0.22).clamp(0.0, 1.0));
            (home + (0.1 - home) * away) * seen
        });
    }
    if away >= 1.0 {
        return;
    }
    if let Some(logo) = &textures.logo {
        let size = logo.resolution_vec2() * (640.0 / logo.resolution_vec2().x);
        stage.image(logo, place(40.0, 30.0, size, follow(-2.5) - vec2(0.0, 340.0 * away)), 1.0);
    }
    if let (Some(kurisu), Some(shadow)) = (&textures.kurisu, &textures.shadow) {
        let zoom = 570.0 / kurisu.resolution_vec2().x;
        let by = follow(5.0) + vec2(500.0 * away, 0.0);
        let large = zoom * SHADOW as f32;
        let around = AROUND as f32 * large;
        let size = shadow.resolution_vec2() * large;
        stage.image(shadow, place(588.0 - 14.0 - around, 22.0 + 10.0 - around, size, by), seen);
        stage.image(kurisu, place(588.0, 22.0, kurisu.resolution_vec2() * zoom, by), seen);
    }
}

/// What the player asks on the first page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Play,
    Settings,
    Quit,
}

/// Also gives the end of the first word, where the dial goes.
pub fn home(stage: &Stage, texts: &Texts, is_free: bool) -> (Option<Menu>, f32) {
    let entries = [
        (&texts.play, 334.0, 116.0, Menu::Play),
        (&texts.settings, 466.0, 40.0, Menu::Settings),
        (&texts.quit, 520.0, 40.0, Menu::Quit),
    ];
    let mut clicked = None;
    let ends = entries.map(|(name, y, size, menu)| {
        let (touch, end) = stage.entry(stage.at(LEFT, y), name, size, 480.0, is_free);
        if touch.is_clicked && is_free {
            clicked = Some(menu);
        }
        end
    });
    (clicked, stage.x_of(ends[0]))
}

/// What goes wrong on the first page.
pub fn problem(stage: &Stage, text: &str) {
    stage.write(stage.at(LEFT, 584.0), text, stage.fitting(text, fonts::text(16.0), 520.0), PEACH);
}

/// Who made the translation, in the corner. The coat of Kurisu is white: the text has its own ground.
pub fn credit(stage: &Stage, text: &str) {
    let font = stage.fitting(text, fonts::text(15.0), 560.0);
    let size = stage.painter().layout_no_wrap(text.to_owned(), font.clone(), WHITE).size();
    let corner = stage.at(SIZE.x, SIZE.y);
    let place = Rect::from_min_max(corner - size - vec2(28.0, 16.0), corner);
    stage.painter().rect_filled(place, 0.0, INK);
    stage.painter().rect_filled(Rect::from_min_size(place.min, vec2(4.0, place.height())), 0.0, ORANGE);
    stage.write(place.min + vec2(16.0, 9.0), text, font, WHITE);
    stage.say(place, &WidgetInfo::labeled(Role::Label, true, text));
}

/// The top and the bottom of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    Go(Page),
    Usual,
}

pub fn bar(stage: &Stage, texts: &Texts, page: Page, has_usual: bool) -> Option<Bar> {
    let mut clicked = None;
    let mut x = LEFT;
    // The two tabs have the same size, and leave room for the buttons on the right of the controller.
    let together = [texts.screen.as_str(), &texts.controller].concat();
    let font = stage.fitting(&together, fonts::title(TAB), 600.0);
    for (name, to) in [(&texts.screen, Page::Screen), (&texts.controller, Page::Controller)] {
        let (touch, end) = stage.tab(stage.at(x, 32.0), name, font.clone(), to == page);
        if touch.is_clicked {
            clicked = Some(Bar::Go(to));
        }
        x = stage.x_of(end) + 40.0;
    }
    let (touch, end) = stage.entry(stage.at(LEFT, 543.0), &texts.back, 28.0, 170.0, true);
    if touch.is_clicked {
        clicked = Some(Bar::Go(Page::Home));
    }
    let next = stage.at(stage.x_of(end) + 26.0, 543.0);
    if has_usual && stage.entry(next, &texts.default, 28.0, 190.0, true).0.is_clicked {
        clicked = Some(Bar::Usual);
    }
    clicked
}

/// A sentence at the bottom, on the right. It takes several lines when it must.
pub fn sentence(stage: &Stage, text: &str, color: Color32) {
    stage.write_up(stage.at(RIGHT, 576.0), 480.0, text, fonts::text(16.0), color);
}

/// What takes the place of the settings when they cannot be read.
pub fn no_settings(stage: &Stage, texts: &Texts) {
    stage.write(stage.at(LEFT, 158.0), &texts.no_settings, fonts::text(16.0), WHITE);
}

/// The page of the screen. Gives the new settings when they change.
pub fn screen(
    stage: &Stage,
    texts: &Texts,
    display: Display,
    monitor: Vec2,
    title: Option<&TextureHandle>,
) -> Option<Display> {
    let line = |y: f32, name: &str, is_useful: bool| {
        let font = stage.fitting(name, fonts::text(16.0), 470.0);
        stage.write(stage.at(LEFT, y), name, font, pale(WHITE, if is_useful { 1.0 } else { DIM }));
        stage.at(LEFT, y + 26.0)
    };
    let mut new = display;
    let large = fonts::title(27.0);
    let modes = [(texts.full_screen.as_str(), true), (&texts.window, false)];
    let at = line(158.0, &texts.display, true);
    if let Some(is_full_screen) = stage.choices(at, large.clone(), display.is_full_screen, &modes, true) {
        new.is_full_screen = is_full_screen;
    }
    let names = SIZES.map(|[width, height]| format!("{width}×{height}"));
    let sizes: Vec<_> = names.iter().enumerate().map(|(rank, name)| (name.as_str(), rank)).collect();
    // On the full screen, the game takes all of it: the size is only for the window, as the official launcher says.
    let is_window = !display.is_full_screen;
    let at = line(262.0, &texts.size, is_window);
    if let Some(size) = stage.choices(at, fonts::text(20.0), display.size, &sizes, is_window) {
        new.size = size;
    }
    let videos = [(texts.high.as_str(), false), (&texts.standard, true)];
    let at = line(366.0, &texts.videos, true);
    if let Some(is_standard) = stage.choices(at, large, display.is_standard, &videos, true) {
        new.is_standard = is_standard;
    }
    draw_monitor(stage, display, monitor, title);
    (new != display).then_some(new)
}

/// The place of the screen and of the game on the drawing. A game larger than the screen stops at its sides.
fn scale(display: Display, monitor: Vec2) -> [Vec2; 2] {
    let scale = (vec2(400.0, 225.0) / monitor).min_elem();
    let [width, height] = SIZES[display.size].map(|side| side as f32);
    let screen = monitor * scale;
    [screen, if display.is_full_screen { screen } else { (vec2(width, height) * scale).min(screen) }]
}

/// The screen of the player, to scale, with the place that the game takes.
fn draw_monitor(stage: &Stage, display: Display, monitor: Vec2, title: Option<&TextureHandle>) {
    const MIDDLE: Pos2 = pos2(790.0, 299.5);
    let painter = stage.painter();
    let (thin, thick) = (Stroke::new(1.0, pale(WHITE, 0.55)), Stroke::new(2.0, WHITE));
    stage.dashes(pos2(MIDDLE.x, 152.0), pos2(MIDDLE.x, 520.0), thin);
    stage.dashes(pos2(560.0, MIDDLE.y), pos2(1020.0, MIDDLE.y), thin);
    let [screen, wanted] = scale(display, monitor);
    let middle = stage.placed(MIDDLE);
    painter.rect_stroke(Rect::from_center_size(middle, screen), 0.0, thick, StrokeKind::Middle);
    painter.rect_stroke(Rect::from_center_size(middle, screen + Vec2::splat(20.0)), 6.0, thick, StrokeKind::Middle);
    // The foot follows the bottom of the screen.
    let foot = |at: Pos2| stage.placed(at) + vec2(0.0, (screen.y - 225.0) / 2.0);
    stage.trace("M745 422L735 466H845L835 422M700 466H880", foot, thick);
    let real = [monitor.x, monitor.y].map(|side| side.round() as i32);
    let [width, height] = if display.is_full_screen { real } else { SIZES[display.size] };
    // On the full screen, the arrows already give its size.
    if !display.is_full_screen {
        let size = format!("{}×{}", real[0], real[1]);
        stage.write_aside(foot(pos2(880.0, 473.0)), 1.0, 0.0, &size, fonts::text(14.0), pale(WHITE, 0.8));
    }

    let animated = |side: &'static str, to: f32| {
        if stage.is_a_picture() {
            return to;
        }
        stage.ui.ctx().animate_value_with_time(stage.ui.scope_id().with(("game", side)), to, 0.2)
    };
    let size = vec2(animated("width", wanted.x), animated("height", wanted.y));
    let game = Rect::from_center_size(MIDDLE, size);
    let placed = Rect::from_center_size(middle, size);
    painter.rect(placed, 0.0, pale(WHITE, 0.22), thick, StrokeKind::Middle);
    if !display.is_full_screen {
        painter.hline(placed.x_range(), placed.top() + 12.0, thick);
    }
    if let Some(title) = title {
        stage.image(title, Rect::from_center_size(middle + vec2(0.0, 3.0), vec2(0.78, 0.13) * size.x), 1.0);
    }
    let (left, right, top, bottom) = (game.left(), game.right(), game.top(), game.bottom());
    let across = format!(
        "M{left} 170V140M{right} 170V140M{left} 148H{right}M{} 143L{left} 148L{} 153M{} 143L{right} 148L{} 153",
        left + 9.0,
        left + 9.0,
        right - 9.0,
        right - 9.0
    );
    let upright = format!(
        "M573 {top}H543M573 {bottom}H543M551 {top}V{bottom}M546 {}L551 {top}L556 {}M546 {}L551 {bottom}L556 {}",
        top + 9.0,
        top + 9.0,
        bottom - 9.0,
        bottom - 9.0
    );
    stage.trace(&(across + &upright), |at| stage.placed(at), thick);
    stage.write_centered(stage.at(MIDDLE.x, 132.0), &width.to_string(), fonts::text(17.0), WHITE);
    stage.write_upright(stage.at(533.0, MIDDLE.y), &height.to_string(), fonts::text(17.0), WHITE);
}

/// A button of the controller: its name, the bottom of its label, and the line that goes to it.
struct Button {
    name: &'static str,
    is_left: bool,
    y: f32,
    line: &'static str,
    shape: Form,
}

enum Form {
    Round(f32, f32, f32),
    Trigger { above: &'static str, below: &'static str, sides: &'static str, is_right: bool },
}

const HIGH: [&str; 3] = [
    "M86 52C100 30 140 25 164 35",
    "M92 52C110 40 140 38 160 44",
    "M86 52C100 30 140 25 164 35L160 44C140 38 110 40 92 52Z",
];
const LOW: [&str; 3] = [
    "M100 31C102 8 116 0 131 2C146 4 150 18 152 30",
    "M100 31C114 26 134 25 152 30",
    "M100 31C102 8 116 0 131 2C146 4 150 18 152 30C134 25 114 26 100 31Z",
];

const fn round(x: f32, y: f32, radius: f32) -> Form {
    Form::Round(x, y, radius)
}

const fn trigger([above, below, sides]: [&'static str; 3], is_right: bool) -> Form {
    Form::Trigger { above, below, sides, is_right }
}

const fn button(name: &'static str, is_left: bool, y: f32, line: &'static str, shape: Form) -> Button {
    Button { name, is_left, y, line, shape }
}

/// In the order of the numbers that the game gives them.
const ALL: [Button; BUTTONS] = [
    button("A", false, 374.0, "M615 358H650L666 374H982", round(290.0, 120.0, 10.5)),
    button("B", false, 330.0, "M643 330H982", round(312.0, 98.0, 10.5)),
    button("X", false, 242.0, "M575 317V294L585 284H639L681 242H982", round(268.0, 98.0, 10.5)),
    button("Y", false, 286.0, "M615 303H660L677 286H982", round(290.0, 76.0, 10.5)),
    button("LB", true, 242.0, "M376 252L366 242H58", trigger(HIGH, false)),
    button("RB", false, 154.0, "M604 252L702 154H982", trigger(HIGH, true)),
    button("BACK", true, 286.0, "M462 322V296L452 286H58", round(178.0, 98.0, 6.5)),
    button("START", false, 198.0, "M517 322V286L530 273H624L699 198H982", round(222.0, 98.0, 6.5)),
    button("LS", true, 330.0, "M359 330H58", round(112.0, 98.0, 17.0)),
    button("RS", false, 418.0, "M571 398H680L700 418H982", round(248.0, 152.0, 17.0)),
    button("LT", true, 198.0, "M398 218L378 198H58", trigger(LOW, false)),
    button("RT", false, 110.0, "M582 218L690 110H982", trigger(LOW, true)),
];
/// The order of the keyboard: the column on the left, then the one on the right.
const READING: [u8; BUTTONS] = [10, 4, 6, 8, 11, 5, 7, 2, 3, 1, 0, 9];

const SHELL: &str = "M92 52C110 40 140 38 160 44L240 44C260 38 290 40 308 52C345 70 372 150 386 215C394 255 370 272 345 258C322 245 300 205 278 196L122 196C100 205 78 245 55 258C30 272 6 255 14 215C28 150 55 70 92 52Z";
const CROSS: &str = "M145 132H159V145H172V159H159V172H145V159H132V145H145Z";

/// From the drawing of the controller, 400 wide, to the window.
fn laid(at: Pos2) -> Pos2 {
    pos2(240.0 + at.x * 1.25, 208.0 + at.y * 1.25)
}

/// Where the list of the actions of a button goes.
pub fn place_of_list(button: u8) -> Pos2 {
    let button = &ALL[usize::from(button)];
    pos2(if button.is_left { 104.0 } else { 768.0 }, (button.y - 40.0).min(284.0))
}

/// The page of the controller. Gives the button that is clicked. `notice` takes the place of the help.
pub fn controller(
    stage: &Stage,
    texts: &Texts,
    controller: &Controller,
    open: Option<u8>,
    notice: Option<&str>,
) -> Option<u8> {
    let painter = stage.painter();
    let over = |at: Pos2| stage.placed(laid(at));
    let (thin, thick) = (Stroke::new(1.0, pale(WHITE, 0.55)), Stroke::new(2.0, WHITE));
    for [from_x, from_y, to_x, to_y] in [
        [490.0, 190.0, 490.0, 520.0],
        [320.0, 330.0, 690.0, 330.0],
        [380.0, 270.0, 380.0, 400.0],
        [550.0, 340.0, 550.0, 460.0],
    ] {
        stage.dashes(pos2(from_x, from_y), pos2(to_x, to_y), thin);
    }
    for (x, y, radius) in [(112.0, 98.0, 37.0), (248.0, 152.0, 37.0), (290.0, 98.0, 40.0)] {
        painter.circle_stroke(over(pos2(x, y)), radius * 1.25, thin);
    }
    stage.trace(SHELL, over, thick);
    stage.trace(CROSS, over, thick);
    for (x, y, radius) in [(112.0, 98.0, 26.0), (248.0, 152.0, 26.0), (200.0, 68.0, 12.0)] {
        painter.circle_stroke(over(pos2(x, y)), radius * 1.25, thick);
    }

    let (mut clicked, mut help) = (None, None);
    for number in READING {
        let action = controller.action(number);
        let touch = draw_button(stage, texts, number, action, open == Some(number));
        if touch.is_clicked {
            clicked = Some(number);
        }
        if touch.is_lit {
            help = action;
        }
    }
    if open.is_none() {
        let text = match (help, notice) {
            (Some(action), _) => texts.actions[action][1].clone(),
            (None, Some(notice)) => notice.to_owned(),
            (None, None) => not_set(texts, controller).unwrap_or_else(|| texts.help.clone()),
        };
        sentence(stage, &text, WHITE);
    }
    clicked
}

/// Tells what no button does, if there is something.
pub fn not_set(texts: &Texts, controller: &Controller) -> Option<String> {
    let buttons = controller.buttons();
    let without = buttons.iter().zip(&texts.actions).filter(|(button, _)| button.is_none());
    let without: Vec<_> = without.map(|(_, [name, _])| name.as_str()).collect();
    (!without.is_empty()).then(|| fill(&texts.not_set, "not_set", &without.join(", ")))
}

/// The label of a button, its line and its drawing. All of them answer.
fn draw_button(stage: &Stage, texts: &Texts, number: u8, action: Option<usize>, is_open: bool) -> Touch {
    let painter = stage.painter();
    let button = &ALL[usize::from(number)];
    let name = action.map_or(texts.nothing.as_str(), |action| &texts.actions[action][0]);
    let place = stage.rect(if button.is_left { LEFT } else { 724.0 }, button.y - 35.0, 258.0, 34.0);
    let mut touch = stage.touch(place, &format!("{}, {name}", button.name), Role::Button, None);

    let over = |at: Pos2| stage.placed(laid(at));
    let mirrored = |at: Pos2| over(pos2(400.0 - at.x, at.y));
    let zone = match button.shape {
        Form::Round(x, y, radius) => Rect::from_center_size(over(pos2(x, y)), Vec2::splat(2.5 * radius.max(9.0))),
        Form::Trigger { sides, is_right, .. } => {
            Rect::from_points(&lines(sides, |at| if is_right { mirrored(at) } else { over(at) })[0].0)
        }
    };
    if !stage.is_a_picture() {
        let sense = Sense::click().difference(Sense::FOCUSABLE);
        let drawing = stage.ui.interact(zone, stage.ui.scope_id().with(("drawing", number)), sense);
        touch.is_clicked |= drawing.clicked();
        touch.is_lit |= drawing.hovered();
    }
    touch.is_lit |= is_open;
    let is_lit = touch.is_lit;

    let side = if is_lit { ORANGE } else { WHITE };
    stage.trace(button.line, |at| stage.placed(at), Stroke::new(1.5, side));
    match button.shape {
        Form::Round(x, y, radius) => {
            let ground = if is_lit { pale(ORANGE, 0.4) } else { Color32::TRANSPARENT };
            painter.circle(over(pos2(x, y)), radius * 1.25, ground, Stroke::new(2.0, side));
            if button.name.len() == 1 {
                let center = over(pos2(x, y)) + vec2(0.0, 1.0);
                stage.write_centered(center, button.name, fonts::text(17.0), WHITE);
            }
        }
        Form::Trigger { above, below, sides, is_right } => {
            let place = |at: Pos2| if is_right { mirrored(at) } else { over(at) };
            if is_lit {
                let [above, below] = [above, below].map(|line| lines(line, place).swap_remove(0).0);
                stage.band(&above, &below, pale(ORANGE, 0.4));
            }
            stage.trace(sides, place, Stroke::new(2.0, side));
        }
    }
    let color = if is_lit { PEACH } else { WHITE };
    stage.write(place.min + vec2(0.0, 8.0), button.name, fonts::text(16.0), color);
    let font = stage.fitting(name, fonts::title(22.0), 198.0);
    let at = place.min + vec2(60.0, 3.0 + 22.0 - font.size);
    stage.write(at, name, font, if action.is_none() && !is_lit { pale(color, 0.8) } else { color });
    touch
}

/// What the player asks next to the name of the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    List,
    Look,
}

/// The name of the controller, which opens when there are several, and the arrow that looks for them. Also gives what
/// the one under the mouse does.
pub fn controller_name<'a>(
    stage: &Stage,
    texts: &'a Texts,
    name: &str,
    has_others: bool,
    is_looking: bool,
) -> (Option<Name>, Option<&'a str>) {
    let at = stage.at(LEFT, 126.0);
    let (mut clicked, mut hint) = (None, None);
    let font = stage.fitting(name, fonts::text(16.0), 850.0);
    let mut end = at.x + stage.width(name, &font);
    let mut color = WHITE;
    if has_others {
        let place = Rect::from_min_max(at - vec2(0.0, 6.0), pos2(end + 24.0, at.y + 24.0));
        let touch = stage.touch(place, &texts.change_controller, Role::ComboBox, None);
        if touch.is_lit {
            (color, hint) = (PEACH, Some(texts.change_controller.as_str()));
        }
        let point = pos2(end + 14.0, at.y + 9.0);
        let line = vec![point + vec2(-5.0, -3.0), point + vec2(0.0, 3.0), point + vec2(5.0, -3.0)];
        stage.painter().line(line, Stroke::new(2.0, color));
        if touch.is_clicked {
            clicked = Some(Name::List);
        }
        end = place.right();
    }
    stage.write(at, name, font, color);
    let center = pos2(end + 22.0, at.y + 9.0);
    if is_looking {
        stage.dial(center, 10.0, &texts.searching);
        return (clicked, hint);
    }
    let touch = stage.arrow(center, &texts.search);
    if touch.is_clicked {
        clicked = Some(Name::Look);
    }
    (clicked, hint.or(touch.is_lit.then_some(&texts.search)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_that_is_drawn_is_the_one_of_the_player() {
        let display = |is_full_screen, size| Display { is_full_screen, size, is_standard: true };
        let large = vec2(2560.0, 1440.0);
        assert_eq!(scale(display(false, 2), large), [vec2(400.0, 225.0), vec2(300.0, 168.75)]);
        assert_eq!(scale(display(true, 2), large), [vec2(400.0, 225.0); 2]);
        assert_eq!(scale(display(false, 2), vec2(1920.0, 1080.0)), [vec2(400.0, 225.0); 2]);
        // A wide screen, then a screen smaller than the picture.
        assert_eq!(scale(display(true, 0), vec2(3840.0, 1080.0))[0], vec2(400.0, 112.5));
        assert_eq!(scale(display(false, 2), vec2(1280.0, 720.0)), [vec2(400.0, 225.0); 2]);
    }
}
