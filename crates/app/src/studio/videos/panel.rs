//! What the panels of the page of a video are made of: a setting on each line, after its name.

use eframe::egui::{
    Color32, Id, Key, Modifiers, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, vec2,
};

use super::reel::About;
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Way};

/// Height of a line, and what is between a name and its setting.
const LINE: f32 = 32.0;
const APART: f32 = 16.0;
/// Room of a color, and its side.
pub(super) const PLACE: f32 = 32.0;
const SWATCH: f32 = 22.0;

/// The names are in a column.
pub(super) struct Settings {
    names: f32,
}

impl Settings {
    /// `width` is that of the widest setting.
    pub fn new(ui: &mut Ui, names: &[&str], width: f32) -> Self {
        ui.spacing_mut().item_spacing.y = 2.0;
        let widths = names.iter().map(|name| widgets::width_of(ui, theme::small(*name)));
        let names = widths.fold(0.0, f32::max).ceil();
        ui.set_width((names + APART + width).min(ui.available_width()));
        Self { names }
    }

    /// The place of a setting that takes this width, on the next line.
    pub fn line(&self, ui: &mut Ui, name: &str, width: f32) -> Rect {
        let (_, line) = ui.allocate_space(vec2(self.names + APART + width, LINE));
        if !name.is_empty() {
            widgets::line_of(ui, theme::small(name), line.left_center(), self.names + 1.0);
        }
        line.with_min_x(line.left() + self.names + APART).with_max_x(line.left() + self.names + APART + width)
    }

    /// One of a few words.
    pub fn choice<T: Copy + PartialEq>(&self, ui: &mut Ui, name: &str, current: T, choices: &[(T, &str)]) -> Option<T> {
        let place = self.line(ui, name, widgets::width_of_a_choice(ui, choices));
        apart(ui, place, name, |ui| widgets::choice(ui, place, name, current, choices))
    }

    /// One of a few colors, each with its name, and their place. The one without a color is none of them.
    pub fn colors(
        &self,
        ui: &mut Ui,
        name: &str,
        current: Option<usize>,
        colors: &[(Option<Color32>, String)],
    ) -> (Rect, Option<usize>) {
        let place = self.line(ui, name, PLACE * colors.len() as f32);
        // Under the first letters of the words of the other lines.
        let place = place.translate(vec2((SWATCH - PLACE) / 2.0, 0.0));
        (place, apart(ui, place, name, |ui| swatches(ui, place, name, current, colors)))
    }
}

/// Colors on a line. The one without a color is none of them.
pub(super) fn swatches(
    ui: &mut Ui,
    place: Rect,
    name: &str,
    current: Option<usize>,
    colors: &[(Option<Color32>, String)],
) -> Option<usize> {
    let id = ui.scope_id().with("colors");
    Choices::show(ui, (id, place), (Role::RadioGroup, name), |ui, group| {
        let mut chosen = group.moved(ui, current, colors.len(), Way::Across);
        for (number, (color, name)) in colors.iter().enumerate() {
            let left = place.left_top() + vec2(PLACE * number as f32, 0.0);
            let area = Rect::from_min_size(left, vec2(PLACE, place.height()));
            let swatch = ui.interact(area, id.with(number), Sense::CLICK);
            let is_current = current == Some(number);
            swatch.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, name));
            paint_a_swatch(ui, &swatch, *color, is_current);
            if is_current {
                group.mark(ui, &swatch, theme::RADIUS);
            } else if is_one_click(&swatch) {
                chosen = Some(number);
            }
            widgets::show_name(swatch, name);
        }
        chosen
    })
}

/// Adds something at a place that has already been taken: the next line does not move.
pub(super) fn apart<R>(ui: &mut Ui, area: Rect, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().scope_id(ui.scope_id().with(name)).max_rect(area)))
}

fn paint_a_swatch(ui: &Ui, swatch: &Response, color: Option<Color32>, is_current: bool) {
    let square = Rect::from_center_size(swatch.rect.center(), vec2(SWATCH, SWATCH));
    let is_touched = theme::touch(ui, swatch).is_some();
    let edge = if is_touched { theme::SOFT } else { theme::EDGE };
    let painter = ui.painter();
    painter.rect(square, 5, color.unwrap_or(theme::WALL_TOP), Stroke::new(1.0, edge), StrokeKind::Inside);
    if color.is_none() {
        let corner = square.shrink(5.0);
        painter.line_segment([corner.left_bottom(), corner.right_top()], Stroke::new(1.6, edge));
    }
    if is_current {
        painter.rect_stroke(square.expand(3.5), 8, Stroke::new(2.0, theme::GLOW), StrokeKind::Inside);
    }
}

/// What someone asks for in a field that has a value.
pub(super) enum Asked {
    Written(String),
    /// So many steps up, or down.
    Moved(i32),
}

/// A field where someone writes a value, or changes it with the arrows: by one, or by ten with Shift.
pub(super) fn value(
    ui: &mut Ui,
    area: Rect,
    id: Id,
    [name, help]: [&str; 2],
    shown: &str,
) -> (Response, Option<Asked>) {
    let written = id.with("written");
    let has_keyboard = ui.memory(|memory| memory.has_focus(id));
    let mut asked = None;
    if has_keyboard {
        let pressed = |modifiers, key| ui.input_mut(|input| input.count_and_consume_key(modifiers, key)) as i32;
        // With Shift first: the other one takes them too.
        let far = pressed(Modifiers::SHIFT, Key::ArrowUp) - pressed(Modifiers::SHIFT, Key::ArrowDown);
        let near = pressed(Modifiers::NONE, Key::ArrowUp) - pressed(Modifiers::NONE, Key::ArrowDown);
        if (far, near) != (0, 0) {
            asked = Some(Asked::Moved(10 * far + near));
            forget(ui, id);
            // What it does shows in the next picture.
            ui.ctx().request_repaint();
        }
    }
    let kept = ui.data(|data| data.get_temp::<String>(written)).filter(|_| has_keyboard);
    let mut text = kept.unwrap_or_else(|| shown.to_owned());
    let edit = widgets::line_edit(&mut text, "").id(id).return_key(None);
    let field = widgets::write_line(ui, area, (10, 4), false, edit).accessible_name(name);
    ui.ctx().accesskit_node_builder(field.id, |node| node.set_description(help));
    if field.changed() {
        ui.data_mut(|data| data.insert_temp(written, text.clone()));
    }
    let is_entered = field.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
    let is_left = field.lost_focus() && !ui.input(|input| input.key_pressed(Key::Escape));
    if is_entered || field.lost_focus() {
        forget(ui, id);
    }
    if (is_entered || is_left) && text != shown {
        asked = Some(Asked::Written(text));
    }
    (field.on_hover_text(help), asked)
}

impl View<'_> {
    /// A field for a number, to the hundredth. Returns the one that someone asks for. Nothing shows when `now` is
    /// several of them.
    pub(super) fn number(
        &self,
        ui: &mut Ui,
        area: Rect,
        (id, name, help): (Id, &str, &str),
        (now, unit): (Option<f64>, &str),
    ) -> Option<(f64, About)> {
        let t = self.t;
        let shown = now.map_or_default(|now| t.decimal((now * 100.0).round() / 100.0 + 0.0) + unit);
        match value(ui, area, id, [name, help], &shown).1? {
            Asked::Moved(by) => Some((now? + f64::from(by), About::Typing("number"))),
            Asked::Written(text) => {
                let number = t.read_number(text.trim().trim_end_matches(['°', '%']))?;
                Some(((number * 100.0).round() / 100.0, About::Alone))
            }
        }
    }
}

/// Shows the value again in the place of what was written.
pub(super) fn forget(ui: &Ui, id: Id) {
    ui.data_mut(|data| data.remove::<String>(id.with("written")));
}
