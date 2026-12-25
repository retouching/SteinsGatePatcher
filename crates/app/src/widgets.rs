//! The controls that the patcher and the studio share.

use eframe::egui::{
    Align, AsIdSalt, Button, Color32, Frame, Id, Key, Label, Layout, Margin, Modal, Popup, Pos2, Rect, RectAlign,
    Response, RichText, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui,
    UiBuilder, WidgetInfo, WidgetText, pos2, vec2,
};

use crate::theme::{self, Kind};

/// Room inside the hollows.
pub const INSET: f32 = 20.0;

/// Adds content in a part of the window.
pub fn within<R>(ui: &mut Ui, area: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(area), add).inner
}

/// Front of the case, lit from above.
pub fn case_front(ui: &Ui, rect: Rect) {
    theme::vertical_gradient(ui.painter(), rect, theme::CASE_TOP, theme::CASE);
}

/// A dialog in the middle of the window: a title, a content that scrolls if needed, and buttons.
/// The content gives the field to write in first, if there is one. Returns whether the player leaves the dialog.
pub fn dialog(
    ui: &Ui,
    title: &str,
    width: f32,
    content: impl FnOnce(&mut Ui) -> Option<Response>,
    buttons: impl FnOnce(&mut Ui),
) -> bool {
    let window = ui.max_rect();
    let frame = Frame::new()
        .fill(theme::CASE_TOP)
        .stroke(Stroke::new(1.0, theme::CASE_EDGE))
        .corner_radius(18)
        .inner_margin(24.0)
        .shadow(ui.visuals().window_shadow);
    let modal = Modal::new(Id::unique(title)).frame(frame).backdrop_color(theme::SHADE);
    let response = modal.show(ui.ctx(), |ui| {
        ui.set_width(width.min(window.width() - 100.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add(Label::new(theme::title(title, 21.0)).wrap());
        let result = ScrollArea::vertical().max_height(window.height() - 200.0).show(ui, content).inner;
        ui.add_space(10.0);
        ui.with_layout(Layout::right_to_left(Align::Center), buttons);
        result
    });
    // The dialog is centred from its last height.
    remember(ui, response.response.id.with("height"), response.response.rect.height());
    let was_there = ui.memory(|memory| memory.areas().visible_last_frame(&response.response.layer_id));
    if let Some(field) = response.inner.as_ref().filter(|_| !was_there) {
        field.request_focus();
    }
    response.should_close()
}

/// A message in the middle of a part of the window, with what to do next.
pub fn page(ui: &mut Ui, area: Rect, title: &str, help: &str, buttons: impl FnOnce(&mut Ui)) {
    let width = 600f32.min(area.width() - 2.0 * INSET);
    within(ui, Rect::from_center_size(area.center(), vec2(width, 160.0)), |ui| {
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.add(Label::new(theme::title(title, 25.0)).wrap());
            ui.add(Label::new(theme::body(help)).wrap());
            ui.add_space(14.0);
            // The width of a line of buttons is known once it is drawn.
            let id = ui.scope_id().with("buttons");
            let width = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                let start = ui.cursor().left();
                buttons(ui);
                remember(ui, id, ui.min_rect().right() - start);
            });
        });
    });
}

/// What the player does with a message, and the height it takes.
pub struct Answer {
    pub height: f32,
    pub is_closed: bool,
    pub is_button_clicked: bool,
}

/// A message at the top of a part of the window, with a button if there is something to do about it.
pub fn message(ui: &mut Ui, area: Rect, text: &str, is_bad: bool, button: Option<&str>, close: &str) -> Answer {
    let background = ui.painter().add(Shape::Noop);
    let mut is_closed = ui.input(|input| input.key_pressed(Key::Escape));
    let mut is_button_clicked = false;
    let content = area.shrink2(vec2(14.0, 5.0)).with_max_x(area.right() - 6.0);
    let bottom = within(ui, content, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            is_closed |= icon_button(ui, Icon::Cross, close).clicked();
            is_button_clicked = button.is_some_and(|button| theme::button(ui, Kind::Quiet, button).clicked());
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.add_space(8.0);
                ui.add(Label::new(RichText::new(text).color(theme::TEXT)).wrap());
            });
        });
        ui.min_rect().bottom()
    });
    let rect = area.with_max_y(bottom + 5.0);
    let (fill, light) = if is_bad { (theme::BAD_BACK, theme::BAD) } else { (theme::SELECTED, theme::SOFT) };
    ui.painter().set(background, Shape::rect_filled(rect, 11, fill));
    let mark = Rect::from_min_size(rect.min + vec2(0.0, 11.0), vec2(3.0, rect.height() - 22.0));
    ui.painter().rect_filled(mark, 2, light);
    Answer { height: rect.height(), is_closed, is_button_clicked }
}

/// A menu next to its button. The keyboard goes back to the button when it closes.
pub fn menu(button: &Response, align: RectAlign, items: impl FnOnce(&mut Ui)) {
    let popup = Popup::menu(button).align(align).gap(4.0);
    let (id, was_open) = (popup.get_id(), popup.is_open());
    popup.show(items);
    if was_open && !Popup::is_id_open(&button.ctx, id) {
        button.request_focus();
    }
}

/// A line of a menu.
pub fn menu_item(ui: &mut Ui, label: &str) -> Response {
    let response = ui.add(Button::new(label).min_size(vec2(210.0, 34.0)));
    theme::focus_ring(ui, &response, 7);
    if response.clicked() {
        // egui only does it for the mouse.
        ui.close();
    }
    response
}

/// A button that stays down.
pub fn toggle(ui: &mut Ui, label: &str, is_on: bool) -> Response {
    let is_enabled = ui.is_enabled();
    let color = if is_on { theme::TEXT } else { theme::SOFT };
    let response =
        theme::button(ui, if is_on { Kind::Secondary } else { Kind::Quiet }, theme::body(label).color(color));
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, is_enabled, is_on, label));
    response
}

/// A small button for something to insert.
pub fn chip(ui: &mut Ui, label: &str) -> Response {
    let text = WidgetText::from(theme::small(label).color(theme::SOFT));
    let text = text.into_galley(ui, None, f32::INFINITY, TextStyle::Small);
    let (rect, response) = ui.allocate_exact_size(text.size() + vec2(16.0, 10.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let fill = if response.hovered() { theme::SELECTED } else { theme::WELL };
    ui.painter().rect_filled(rect, 7, fill);
    ui.painter().rect_stroke(rect, 7, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(8.0, 5.0), text, theme::SOFT);
    theme::focus_ring(ui, &response, 7);
    response
}

/// Keeps a length that the next picture needs. If it changed, this picture is drawn again first.
pub fn remember(ui: &Ui, id: Id, length: f32) {
    if ui.data(|data| data.get_temp::<f32>(id)) != Some(length) {
        ui.data_mut(|data| data.insert_temp(id, length));
        ui.ctx().request_discard("a length has changed");
    }
}

/// A small light: what is on, or done.
pub fn lamp(ui: &Ui, centre: Pos2) {
    for (radius, strength) in [(9.0, 0.10), (6.5, 0.18), (4.0, 1.0)] {
        ui.painter().circle_filled(centre, radius, theme::GLOW.gamma_multiply(strength));
    }
    ui.painter().circle_filled(centre, 1.8, theme::CORE);
}

/// What an icon shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Cross,
    Back,
    Search,
    Copy,
    /// Opens a list.
    Down,
    /// Opens what had no room.
    More,
}

impl Icon {
    /// Draws the icon in a square of 16 units.
    fn paint(self, ui: &Ui, centre: Pos2, color: Color32) {
        let stroke = Stroke::new(1.6, color);
        let at = |x: f32, y: f32| centre + vec2(x, y);
        let painter = ui.painter();
        let line = |points: &[(f32, f32)]| {
            for pair in points.windows(2) {
                painter.line_segment([at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1)], stroke);
            }
        };
        match self {
            Self::Cross => {
                line(&[(-4.5, -4.5), (4.5, 4.5)]);
                line(&[(4.5, -4.5), (-4.5, 4.5)]);
            }
            Self::Back => {
                line(&[(-1.0, -5.5), (-6.5, 0.0), (-1.0, 5.5)]);
                line(&[(-6.0, 0.0), (6.5, 0.0)]);
            }
            Self::Search => {
                painter.circle_stroke(at(-1.2, -1.2), 4.8, stroke);
                line(&[(2.4, 2.4), (6.0, 6.0)]);
            }
            Self::Copy => {
                let sheet = |x: f32, y: f32| Rect::from_min_size(at(x, y), vec2(8.0, 9.0));
                painter.rect_stroke(sheet(-2.0, -2.5), 2, stroke, StrokeKind::Middle);
                line(&[(-4.0, 3.0), (-6.0, 3.0), (-6.0, -6.5), (2.0, -6.5), (2.0, -4.5)]);
            }
            Self::Down => line(&[(-4.0, -2.0), (0.0, 2.2), (4.0, -2.0)]),
            Self::More => {
                for x in [-5.5, 0.0, 5.5] {
                    painter.circle_filled(at(x, 0.0), 1.7, color);
                }
            }
        }
    }
}

/// A button without words. Its name shows when the mouse is on it.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    let is_enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
    if response.hovered() && is_enabled {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::SELECTED);
    }
    icon.paint(ui, rect.center(), if response.hovered() { theme::TEXT } else { theme::SOFT });
    theme::focus_ring(ui, &response, theme::RADIUS);
    response.on_hover_text(name)
}

/// A text on one line that starts at a place, cut if it is too long. Returns its width.
pub fn caption(ui: &mut Ui, text: impl Into<WidgetText>, left_centre: Pos2, room: f32) -> f32 {
    let area = Rect::from_min_size(left_centre - vec2(0.0, 12.0), vec2(room.max(0.0), 24.0));
    let label = |ui: &mut Ui| ui.add(Label::new(text).truncate()).rect.width();
    within(ui, area, |ui| ui.with_layout(Layout::left_to_right(Align::Center), label).inner)
}

/// The same, for a part of a control that says by itself what it is.
pub fn line_of(ui: &Ui, text: impl Into<WidgetText>, left_centre: Pos2, room: f32) -> f32 {
    let text = text.into().into_galley(ui, Some(TextWrapMode::Truncate), room.max(0.0), TextStyle::Body);
    let size = text.size();
    ui.painter().galley(pos2(left_centre.x, left_centre.y - size.y / 2.0), text, theme::TEXT);
    size.x
}

/// One choice among a few, side by side. Returns the new choice, if there is one.
pub fn choice<T: Copy + PartialEq>(ui: &mut Ui, area: Rect, current: T, choices: &[(T, &str)]) -> Option<T> {
    ui.painter().rect_filled(area, theme::RADIUS, theme::WALL_TOP);
    let mut chosen = None;
    // The words take the room they need, and share what is left.
    let words: Vec<_> = choices
        .iter()
        .map(|&(value, label)| {
            let color = if value == current { theme::TEXT } else { theme::SOFT };
            WidgetText::from(theme::small(label).color(color)).into_galley(ui, None, f32::INFINITY, TextStyle::Small)
        })
        .collect();
    let spare = area.width() - 4.0 - words.iter().map(|text| text.size().x).sum::<f32>();
    let mut left = area.left() + 2.0;
    for (text, &(value, label)) in words.into_iter().zip(choices) {
        let width = text.size().x + spare / choices.len() as f32;
        let rect = Rect::from_min_size(pos2(left, area.top() + 2.0), vec2(width, area.height() - 4.0));
        left += width;
        let response = ui.interact(rect, ui.scope_id().with(label), Sense::click());
        let is_current = value == current;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, label));
        if is_current || response.hovered() {
            let fill = if is_current { theme::SELECTED } else { theme::HOVERED };
            ui.painter().rect_filled(rect, theme::RADIUS - 2, fill);
        }
        ui.painter().galley(rect.center() - text.size() / 2.0, text, theme::TEXT);
        theme::focus_ring(ui, &response, theme::RADIUS - 2);
        if response.clicked() && !is_current {
            chosen = Some(value);
        }
    }
    chosen
}

/// A hollow where a text is written on one line, under its name.
pub fn field(ui: &mut Ui, name: &str, edit: TextEdit<'_>) -> Response {
    let name = ui.label(theme::small(name));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let response = write_line(ui, rect, (12, 12), edit).labelled_by(name.id);
    ui.add_space(4.0);
    response
}

/// Writes on one line.
pub fn line_edit<'a>(text: &'a mut String, hint: &str) -> TextEdit<'a> {
    TextEdit::singleline(text).hint_text(theme::body(hint).color(theme::FAINT)).text_color(theme::TEXT)
}

/// A hollow where someone writes a line, with some room on its left and on its right.
pub fn write_line(ui: &mut Ui, area: Rect, (left, right): (i8, i8), edit: TextEdit<'_>) -> Response {
    let above = ((area.height() - ui.text_style_height(&TextStyle::Body)) / 2.0).round() as i8;
    hollow(ui, area, |ui| ui.add(whole(area, Margin { left, right, top: above, bottom: 0 }, edit)))
}

/// Adds a text field that takes all the room, and scrolls when the text is longer.
pub fn write_text(ui: &mut Ui, id: impl AsIdSalt, margin: Margin, edit: TextEdit<'_>) -> Response {
    let edit = whole(ui.max_rect(), margin, edit);
    ScrollArea::vertical().auto_shrink(false).id_salt(id).show(ui, |ui| ui.add(edit)).inner
}

/// A text field that covers an area, so that all of it takes the clicks.
fn whole(area: Rect, margin: Margin, edit: TextEdit<'_>) -> TextEdit<'_> {
    let frame = Frame::NONE.inner_margin(margin);
    edit.frame(frame).desired_width(f32::INFINITY).desired_rows(1).min_size(area.size())
}

/// A hollow in a panel. Its edge is lit while someone writes in it.
pub fn hollow(ui: &mut Ui, area: Rect, write: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.painter().rect_filled(area, theme::RADIUS, theme::WALL_TOP);
    let response = within(ui, area, |ui| {
        // The height of the buttons is not for the texts.
        ui.spacing_mut().interact_size.y = 0.0;
        write(ui)
    });
    let color = if response.has_focus() { theme::SOFT } else { theme::LINE };
    ui.painter().rect_stroke(area, theme::RADIUS, Stroke::new(1.0, color), StrokeKind::Inside);
    response
}

/// The field that looks for something in a list. Returns whether the words have changed.
pub fn search_field(ui: &mut Ui, area: Rect, id: Id, words: &mut String, hint: &str, clear: &str) -> bool {
    let has_words = !words.is_empty();
    let sides = (34, if has_words { 36 } else { 10 });
    let response = write_line(ui, area, sides, line_edit(words, hint).id(id)).accessible_name(hint);
    Icon::Search.paint(ui, area.left_center() + vec2(18.0, 0.0), theme::FAINT);
    if has_words {
        let cross = area.with_min_x(area.right() - 36.0);
        let is_cleared = within(ui, cross, |ui| icon_button(ui, Icon::Cross, clear)).clicked();
        if is_cleared || response.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
            words.clear();
            return true;
        }
    }
    response.changed()
}

/// Says that a list is empty.
pub fn nothing(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.vertical_centered(|ui| ui.add(Label::new(theme::body(text)).wrap()));
}

/// Brings a line of a list into view, with some of its neighbors. `first` is the first line drawn.
pub fn scroll_to_row(ui: &Ui, height: f32, row: usize, first: usize) {
    let top = ui.max_rect().top() + (row as f32 - first as f32) * height;
    ui.scroll_to_rect(Rect::from_x_y_ranges(ui.max_rect().x_range(), top - 2.0 * height..=top + 3.0 * height), None);
}
