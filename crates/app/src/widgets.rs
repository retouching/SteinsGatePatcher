//! The controls that the patcher and the studio share.

use std::sync::Arc;

use eframe::egui::{
    Align, AsIdSalt, Button, Color32, Frame, Galley, Id, Key, Label, Layout, Margin, Modal, Popup, Pos2, Rect,
    RectAlign, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui,
    UiBuilder, WidgetInfo, WidgetText, pos2, vec2,
};

use crate::theme;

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
        // In the margin, so that the content is as wide as the title and the buttons.
        scroll_bar_over(ui, -16.0);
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

/// Takes no room for the scroll bars. They are drawn at a distance from the right side, or beyond it.
fn scroll_bar_over(ui: &mut Ui, distance: f32) {
    let scroll = &mut ui.spacing_mut().scroll;
    (scroll.floating_allocated_width, scroll.bar_outer_margin) = (0.0, distance);
}

/// A menu next to its button. The keyboard goes back to the button when it closes.
pub fn menu(button: &Response, align: RectAlign, items: impl FnOnce(&mut Ui)) {
    show_menu(button, Popup::menu(button).align(align), items);
}

/// The same under a field, and as wide as it.
pub fn menu_under(field: Rect, button: &Response, items: impl FnOnce(&mut Ui)) {
    let popup = Popup::menu(button).anchor(field).width(field.width());
    show_menu(button, popup.align(RectAlign::BOTTOM_START), items);
}

fn show_menu(button: &Response, popup: Popup<'_>, items: impl FnOnce(&mut Ui)) {
    let popup = popup.gap(4.0);
    let (id, was_open) = (popup.get_id(), popup.is_open());
    popup.show(items);
    if was_open && !Popup::is_id_open(&button.ctx, id) {
        button.request_focus();
    }
}

/// A line of a menu.
pub fn menu_item(ui: &mut Ui, label: &str) -> Response {
    let response = ui.add(Button::new(label).min_size(vec2(210.0, 34.0)));
    theme::focus_ring_inside(ui, &response, theme::RADIUS);
    if response.clicked() {
        // egui only does it for the mouse.
        ui.close();
    }
    response
}

/// Something that is on or off: a ring before its name, with a light in it once it is on.
pub fn toggle(ui: &mut Ui, label: &str, is_on: bool) -> Response {
    const RING: f32 = 5.0;
    const SIDE: f32 = 12.0;
    let color = if is_on { theme::TEXT } else { theme::SOFT };
    let text = WidgetText::from(RichText::new(label).color(color));
    let text = text.into_galley(ui, None, f32::INFINITY, TextStyle::Button);
    let (start, is_enabled) = (SIDE + 2.0 * RING + 8.0, ui.is_enabled());
    let (rect, response) = ui.allocate_exact_size(vec2(start + text.size().x + SIDE, 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, is_enabled, is_on, label));
    if response.hovered() && is_enabled {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::SELECTED);
    }
    let centre = rect.left_center() + vec2(SIDE + RING, 0.0);
    ui.painter().circle_stroke(centre, RING, Stroke::new(1.5, if is_on { theme::GLOW } else { theme::FAINT }));
    if is_on {
        ui.painter().circle_filled(centre, 2.4, theme::GLOW);
    }
    ui.painter().galley(pos2(rect.left() + start, rect.center().y - text.size().y / 2.0), text, color);
    theme::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// A name and a line about it, that open a menu.
pub fn heading(ui: &mut Ui, area: Rect, name: &str, detail: &str) -> Response {
    const SIDE: f32 = 8.0;
    const ARROW: f32 = 20.0;
    let cut = |ui: &Ui, text: RichText, room: f32| {
        WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room.max(0.0), TextStyle::Body)
    };
    let room = area.width() - 2.0 * SIDE;
    let (above, below) = (cut(ui, theme::strong(name), room - ARROW), cut(ui, theme::small(detail), room));
    let width = (above.size().x + ARROW).max(below.size().x) + 2.0 * SIDE;
    let rect = area.with_max_x(area.left() + width);
    let response = ui.interact(rect, ui.scope_id().with("heading"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}, {detail}")));
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::SELECTED);
    }
    let left = rect.left() + SIDE;
    let arrow = pos2(left + above.size().x + 13.0, rect.center().y - 8.0);
    for (text, y) in [(above, -9.0), (below, 10.0)] {
        ui.painter().galley(pos2(left, rect.center().y + y - text.size().y / 2.0), text, theme::TEXT);
    }
    Icon::Down.paint(ui, arrow, theme::SOFT);
    theme::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// An address that opens in the browser.
pub fn link(ui: &mut Ui, label: &str, address: &str) {
    const ARROW: f32 = 18.0;
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 0.0;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            let link = ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - ARROW);
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                ui.hyperlink_to(RichText::new(label).underline(), address)
            });
            theme::focus_ring(ui, &link.inner, 4);
            let (arrow, _) = ui.allocate_exact_size(vec2(ARROW, 16.0), Sense::hover());
            Icon::Out.paint(ui, arrow.center() + vec2(2.0, 0.0), theme::SOFT);
        });
    });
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

/// A small light, on for what is in the game.
pub fn lamp(ui: &Ui, centre: Pos2, is_on: bool) {
    let painter = ui.painter();
    if !is_on {
        painter.circle(centre, 4.0, theme::WALL_TOP, Stroke::new(1.0, theme::CASE_EDGE));
        return;
    }
    for (radius, strength) in [(9.0, 0.10), (6.5, 0.18), (4.0, 1.0)] {
        painter.circle_filled(centre, radius, theme::GLOW.gamma_multiply(strength));
    }
    painter.circle_filled(centre, 1.8, theme::CORE);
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
    /// Leaves the program.
    Out,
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
            Self::Out => {
                line(&[(-3.5, 3.5), (3.5, -3.5)]);
                line(&[(-2.0, -3.5), (3.5, -3.5), (3.5, 2.0)]);
            }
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

/// The same with its name next to it.
pub fn icon_and_words(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    const WORDS: f32 = 30.0;
    let is_enabled = ui.is_enabled();
    let text = WidgetText::from(name).into_galley(ui, None, f32::INFINITY, TextStyle::Button);
    let size = vec2(WORDS + text.size().x + 10.0, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
    let is_lit = response.hovered() && is_enabled;
    if is_lit {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::SELECTED);
    }
    let color = if is_lit { theme::TEXT } else { theme::SOFT };
    icon.paint(ui, rect.left_center() + vec2(16.0, 0.0), color);
    let place = pos2(rect.left() + WORDS, rect.center().y - text.size().y / 2.0);
    ui.painter().galley_with_override_text_color(place, text, color);
    theme::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// A text on one line that starts at a place, cut if it is too long. Returns its width.
pub fn caption(ui: &mut Ui, text: impl Into<WidgetText>, left_centre: Pos2, room: f32) -> f32 {
    let text = text.into().into_galley(ui, Some(TextWrapMode::Truncate), room.max(0.0), TextStyle::Body);
    let size = text.size();
    let area = Rect::from_min_size(left_centre - vec2(0.0, size.y / 2.0), size);
    within(ui, area, |ui| ui.add(Label::new(text)));
    size.x
}

/// A text on a few lines at most, that ends with `…` if it is longer.
pub fn lines_of(ui: &Ui, text: RichText, width: f32, most: usize) -> Arc<Galley> {
    let job = WidgetText::from(text).into_layout_job(ui.style(), TextStyle::Body.into(), Align::Min);
    let mut job = Arc::unwrap_or_clone(job);
    (job.wrap.max_width, job.wrap.max_rows) = (width.max(0.0), most);
    ui.painter().layout_job(job)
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
    let area = area.shrink(2.0);
    // The words take the room they need, and share what is left.
    let gap = (area.width() - width_of(ui, choices)) / choices.len() as f32;
    side_by_side(ui, area, gap, current, choices, |ui, rect, _, is_current| {
        let fill = if is_current { theme::SELECTED } else { theme::HOVERED };
        ui.painter().rect_filled(rect, theme::RADIUS - 2, fill);
    })
}

/// The same for what a list shows: words without a frame, and the current one lit from below.
pub fn filters<T: Copy + PartialEq>(ui: &mut Ui, area: Rect, current: T, choices: &[(T, &str)]) -> Option<T> {
    /// Where the texts of the list start.
    const SIDE: f32 = 8.0;
    const GAP: f32 = 24.0;
    let room = area.width() - 2.0 * SIDE - width_of(ui, choices);
    let gap = (room / (choices.len() - 1) as f32).min(GAP);
    let area = area.with_min_x(area.left() + SIDE - gap / 2.0);
    side_by_side(ui, area, gap, current, choices, |ui, rect, word, is_current| {
        if is_current {
            let y = rect.bottom() - 3.0;
            theme::neon(ui.painter(), pos2(word.left() + 1.0, y), pos2(word.right() - 1.0, y), 5.0);
        }
    })
}

fn word(ui: &Ui, label: &str) -> Arc<Galley> {
    WidgetText::from(label).into_galley(ui, None, f32::INFINITY, TextStyle::Small)
}

/// Width that some words take together.
fn width_of<T>(ui: &Ui, choices: &[(T, &str)]) -> f32 {
    choices.iter().map(|(_, label)| word(ui, label).size().x).sum()
}

/// Draws words that can be chosen, with a space between them. `paint` draws behind the one that is chosen and
/// the one under the mouse: it gets their part of the area, and that of the word itself.
fn side_by_side<T: Copy + PartialEq>(
    ui: &mut Ui,
    area: Rect,
    gap: f32,
    current: T,
    choices: &[(T, &str)],
    paint: impl Fn(&Ui, Rect, Rect, bool),
) -> Option<T> {
    let mut chosen = None;
    let mut left = area.left();
    for &(value, label) in choices {
        let text = word(ui, label);
        let width = text.size().x + gap;
        let rect = Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()));
        left += width;
        let response = ui.interact(rect, ui.scope_id().with(label), Sense::click());
        let is_current = value == current;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, label));
        let word = Rect::from_center_size(rect.center(), text.size());
        let is_lit = is_current || response.hovered();
        if is_lit {
            paint(ui, rect, word, is_current);
        }
        let color = if is_lit { theme::TEXT } else { theme::SOFT };
        ui.painter().galley_with_override_text_color(word.min, text, color);
        theme::focus_ring_inside(ui, &response, theme::RADIUS - 2);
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
    let area = ui.max_rect();
    scroll_bar_over(ui, 4.0);
    // Away from the round corners.
    let list = ScrollArea::vertical().auto_shrink(false).id_salt(id).scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
    list.show(ui, |ui| ui.add(whole(area, margin, edit))).inner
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

/// The part of an area that whole lines of a list take: a line cut in half looks like a mistake.
pub fn whole_rows(area: Rect, height: f32) -> Rect {
    area.with_max_y(area.top() + (area.height() / height).floor() * height)
}

/// Brings a line of a list into view, with some of its neighbors. `first` is the first line drawn.
pub fn scroll_to_row(ui: &Ui, height: f32, row: usize, first: usize) {
    let top = ui.max_rect().top() + (row as f32 - first as f32) * height;
    ui.scroll_to_rect(Rect::from_x_y_ranges(ui.max_rect().x_range(), top - 2.0 * height..=top + 3.0 * height), None);
}
