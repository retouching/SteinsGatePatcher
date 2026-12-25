//! The controls that the patcher and the studio share.

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::accesskit::{self, Live};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, AsIdSalt, Button, Color32, EventFilter, Frame, Galley, Id, Key, Label, Layout, Margin, Memory, Modal,
    Modifiers, Popup, PopupKind, Pos2, Rect, RectAlign, Response, RichText, Role, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui, UiBuilder, UiStackInfo, Vec2, WidgetInfo, WidgetText, pos2,
    vec2,
};

use crate::theme::{self, Kind};

/// Room inside the hollows.
pub const INSET: f32 = 20.0;

/// Adds content in a part of the window.
pub fn within<R>(ui: &mut Ui, area: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(area), add).inner
}

/// Adds content in the next part of a column. It keeps its height, whatever is in it.
pub fn band<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui, Rect) -> R) -> R {
    let room = vec2(ui.available_width(), height);
    let band = ui.allocate_ui(room, |ui| {
        ui.set_min_size(room);
        let area = ui.max_rect();
        add(ui, area)
    });
    band.inner
}

/// The same over another color: what scrolls fades into it where it is cut.
pub fn within_color<R>(ui: &mut Ui, area: Rect, color: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let background = UiStackInfo::default().with_frame(Frame::new().fill(color));
    ui.scope_builder(UiBuilder::new().max_rect(area).ui_stack_info(background), add).inner
}

/// Tells something `about` a part of the window to the people who listen to it, each time that the words change.
/// Nothing shows. What is urgent does not wait for the end of what they are listening to.
pub fn announce(ui: &Ui, about: &str, words: &str, is_urgent: bool) {
    let nowhere = Rect::from_min_size(ui.max_rect().min, Vec2::ZERO);
    let response = ui.interact(nowhere, Id::unique(("announcement", about)), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, words));
    let live = if is_urgent { Live::Assertive } else { Live::Polite };
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_live(live));
}

/// Says more about a control to whoever is on it, with the mouse or with the keyboard.
pub fn explain(response: Response, words: &str) -> Response {
    show_to_the_keyboard(&response, words);
    response.on_hover_text(words)
}

/// The same with the name of the control, which is already its name for the people who listen to the window.
pub fn show_name(response: Response, name: &str) -> Response {
    show_to_the_keyboard(&response, name);
    response.on_hover_ui(|ui| _ = ui.label(name))
}

/// egui only shows these words to the mouse.
fn show_to_the_keyboard(response: &Response, words: &str) {
    let is_free = !response.hovered() && !response.clicked() && !Popup::is_any_open(&response.ctx);
    if theme::has_keyboard(response) && is_free {
        // Not the id that egui gives to it: the menu of the same button would have it too.
        let id = response.id.with("words for the keyboard");
        Popup::from_response(response).id(id).kind(PopupKind::Tooltip).show(|ui| {
            ui.set_max_width(ui.spacing().tooltip_width);
            ui.label(words);
        });
    }
}

/// With the keyboard, a text longer than its room goes by pages. To call once all of it is there: what is longer
/// than its room inside of it comes first.
pub fn scroll_by_page(ui: &Ui) {
    let room = ui.clip_rect().height();
    if ui.min_rect().height() < room + 1.0 {
        return;
    }
    let pages = ui.input_mut(|input| {
        let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as f32;
        count(Key::PageUp) - count(Key::PageDown)
    });
    if pages != 0.0 {
        // Some lines stay, to go on reading from there.
        ui.scroll_with_delta(vec2(0.0, pages * (room - 40.0).max(20.0)));
    }
}

/// The same with the arrows too, for a part that has the keyboard and nothing to choose in it.
pub fn scroll_by_keys(ui: &Ui) {
    const LINE: f32 = 27.0;
    if let Some(id) = ui.memory(Memory::focused) {
        let filter = EventFilter { vertical_arrows: true, ..EventFilter::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    }
    let room = ui.clip_rect().height();
    let delta = ui.input_mut(|input| {
        let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as f32;
        let lines = count(Key::ArrowUp) - count(Key::ArrowDown);
        let pages = count(Key::PageUp) - count(Key::PageDown);
        lines * LINE + pages * (room - LINE).max(LINE)
    });
    if delta != 0.0 {
        ui.scroll_with_delta(vec2(0.0, delta));
    }
}

/// A part of the window that takes the keyboard as a whole. `role` tells what it is, and `name` what it is about.
fn group<R>(
    ui: &mut Ui,
    (id, area): (Id, Rect),
    (role, name): (Role, &str),
    add: impl FnOnce(&mut Ui, Response) -> R,
) -> R {
    let builder = UiBuilder::new().scope_id(id).max_rect(area).sense(Sense::focusable_noninteractive());
    let builder = builder.accessibility_role(role).accessibility_label(name);
    ui.scope_builder(builder, |ui| {
        let group = ui.response();
        // egui tells the place of a control, and not that of a group.
        ui.ctx().accesskit_node_builder(group.id, |node| {
            let (min, max) = (area.min.to_vec2(), area.max.to_vec2());
            node.set_bounds(accesskit::Rect::new(min.x.into(), min.y.into(), max.x.into(), max.y.into()));
        });
        add(ui, group)
    })
    .inner
}

/// A text in a hollow of its own, where the keys go through it.
pub fn long_text(ui: &mut Ui, name: &str, text: LayoutJob, height: f32) -> Response {
    const MARGIN: Vec2 = vec2(12.0, 10.0);
    band(ui, height, |ui, area| {
        theme::well(ui.painter(), area);
        let id = ui.scope_id().with(name);
        group(ui, (id, area), (Role::Document, name), |ui, group| {
            within_color(ui, area.shrink2(MARGIN), theme::WELL, |ui| {
                // In the middle of the margin.
                ui.spacing_mut().scroll.bar_outer_margin = -8.0;
                // Another text starts from its top.
                ScrollArea::vertical().auto_shrink(false).id_salt(name).show(ui, |ui| {
                    ui.add(Label::new(text).wrap().selectable(true));
                    if group.has_focus() {
                        scroll_by_keys(ui);
                    }
                });
            });
            if theme::has_keyboard(&group) {
                theme::ring_inside(ui, area, theme::PANEL);
                theme::follow_the_keyboard(ui, id, area);
            }
            group
        })
    })
}

/// How some choices stand next to each other.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Down,
    Across,
    /// On lines of a few choices each.
    Grid(usize),
}

/// Several lines or words, one of which is chosen. Together they take the keyboard once, and the arrows change
/// the choice.
pub struct Choices {
    group: Response,
    /// The current one has its outline.
    is_marked: Cell<bool>,
}

impl Choices {
    /// `role` tells what they are together, and `name` what they are about.
    pub fn show<R>(
        ui: &mut Ui,
        (id, area): (Id, Rect),
        (role, name): (Role, &str),
        add: impl FnOnce(&mut Ui, &Self) -> R,
    ) -> R {
        group(ui, (id, area), (role, name), |ui, group| {
            let choices = Self { group, is_marked: Cell::new(false) };
            let result = add(ui, &choices);
            if theme::has_keyboard(&choices.group) {
                // Nothing may be chosen, or the choice may be out of view.
                if !choices.is_marked.get() {
                    theme::ring_inside(ui, area, theme::RADIUS);
                }
                theme::follow_the_keyboard(ui, id, area);
            }
            result
        })
    }

    pub fn has_keyboard(&self) -> bool {
        self.group.has_focus()
    }

    pub fn id(&self) -> Id {
        self.group.id
    }

    /// The new choice among `count`, if a key asks for one. The keys go along the choices.
    pub fn moved(&self, ui: &Ui, current: Option<usize>, count: usize, way: Way) -> Option<usize> {
        /// Lines that a whole page goes over.
        const PAGE: usize = 8;
        if !self.has_keyboard() || count == 0 {
            return None;
        }
        let filter = EventFilter {
            vertical_arrows: way != Way::Across,
            horizontal_arrows: way != Way::Down,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(self.group.id, filter));
        let last = count - 1;
        let at = current.unwrap_or(0);
        let next = current.map_or(0, |at| at + 1);
        let along = |[back, forward]: [Key; 2]| [(back, at.saturating_sub(1)), (forward, next)];
        let (across, down) = ([Key::ArrowLeft, Key::ArrowRight], [Key::ArrowUp, Key::ArrowDown]);
        let mut keys = match way {
            Way::Down => along(down).to_vec(),
            Way::Across => along(across).to_vec(),
            // A line up or down stays in the same column. The last line may be shorter.
            Way::Grid(columns) => {
                let above = at.checked_sub(columns).unwrap_or(at);
                let below = if at / columns < last / columns { at + columns } else { at };
                [along(across), [(Key::ArrowUp, above), (Key::ArrowDown, below)]].concat()
            }
        };
        let page = if let Way::Grid(columns) = way { 2 * columns } else { PAGE };
        keys.extend([
            (Key::PageUp, at.saturating_sub(page)),
            (Key::PageDown, at + page),
            (Key::Home, 0),
            (Key::End, last),
        ]);
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let (_, wanted) = keys.into_iter().find(|&(key, _)| pressed(key))?;
        Some(wanted.min(last)).filter(|&wanted| Some(wanted) != current)
    }

    /// Outline of the current one, when the keyboard is on them.
    pub fn mark(&self, ui: &Ui, current: &Response, radius: u8) {
        if theme::has_keyboard(&self.group) {
            theme::ring_inside(ui, current.rect, radius);
            self.is_marked.set(true);
        }
        ui.ctx().accesskit_node_builder(self.group.id, |node| {
            node.set_active_descendant(current.id.accesskit_id());
        });
    }
}

/// Tells what one of the choices is, and whether it is the current one.
pub fn is_an_option(line: &Response, role: Role, words: &str, is_current: bool) {
    line.widget_info(|| WidgetInfo::labeled(role, true, words));
    line.ctx.accesskit_node_builder(line.id, |node| node.set_selected(is_current));
}

/// Background of a line of a list, if it is the current one or under the mouse.
pub fn line_back(ui: &Ui, line: &Response, is_current: bool) {
    let touched = theme::touched(ui, line, theme::HOVERED);
    if is_current {
        let edge = Stroke::new(1.0, theme::EDGE);
        ui.painter().rect(line.rect, theme::INSIDE, theme::SELECTED, edge, StrokeKind::Inside);
    } else if let Some(fill) = touched {
        ui.painter().rect_filled(line.rect, theme::INSIDE, fill);
    }
}

/// Front of the case, lit from above.
pub fn case_front(ui: &Ui, rect: Rect) {
    theme::vertical_gradient(ui.painter(), rect, theme::CASE_TOP, theme::CASE);
}

/// A dialog in the middle of the window: a title, a content that scrolls if needed, and buttons.
/// Both give what takes the keyboard first, if they have it. Returns whether the player leaves the dialog.
pub fn dialog(
    ui: &Ui,
    (about, title): (&str, &str),
    width: f32,
    content: impl FnOnce(&mut Ui) -> Option<Response>,
    buttons: impl FnOnce(&mut Ui) -> Option<Response>,
) -> bool {
    let window = ui.ctx().content_rect();
    let frame = Frame::new()
        .fill(theme::CASE_TOP)
        .stroke(Stroke::new(1.0, theme::CASE_EDGE))
        .corner_radius(18)
        .inner_margin(24.0)
        .shadow(ui.visuals().window_shadow);
    let id = Id::unique(("dialog", about));
    let modal = Modal::new(id).area(Modal::default_area(id).accessible_name(title));
    let modal = modal.frame(frame).backdrop_color(theme::SHADE);
    let response = modal.show(ui.ctx(), |ui| {
        ui.set_width(width.min(window.width() - 100.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        // In the middle of the margin.
        ui.spacing_mut().scroll.bar_outer_margin = -14.0;
        let shown = ui.add(Label::new(theme::title(title, 21.0)).wrap());
        is_a_title(&shown, title);
        let area = ScrollArea::vertical().max_height(room_in_a_dialog(ui));
        let field = area.show(ui, |ui| {
            let first = content(ui);
            scroll_by_page(ui);
            first
        });
        ui.add_space(10.0);
        let button = ui.with_layout(Layout::right_to_left(Align::Center), buttons).inner;
        field.inner.or(button)
    });
    // The dialog is centred from its last height.
    remember(ui, response.response.id.with("height"), response.response.rect.height());
    let was_there = ui.memory(|memory| memory.areas().visible_last_frame(&response.response.layer_id));
    // The keyboard never leaves the dialog: Escape can take it away from a field without closing anything.
    // It goes back to where it was, unless something else comes first now.
    let now_on = ui.memory(Memory::focused);
    // On the way from the last control to the first one, nothing has it either.
    let is_on_its_way = ui.input(|input| input.key_pressed(Key::Tab));
    let is_lost = now_on.is_none() && !is_on_its_way && !Popup::is_any_open(ui.ctx());
    let kept = response.response.id.with("keyboard");
    if let Some(first) = response.inner.as_ref() {
        let (last_first, last_on) = ui.data(|data| data.get_temp::<(Id, Id)>(kept)).unwrap_or((first.id, first.id));
        let wanted = if was_there && last_first == first.id { last_on } else { first.id };
        if !was_there || is_lost {
            ui.memory_mut(|memory| memory.request_focus(wanted));
        }
        ui.data_mut(|data| data.insert_temp(kept, (first.id, now_on.filter(|_| was_there).unwrap_or(wanted))));
    }
    response.should_close()
}

/// Height of what a dialog can show between its title and its buttons.
pub fn room_in_a_dialog(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().height() - 200.0).max(100.0)
}

/// A message in the middle of a part of the window, with what to do next: `buttons` adds lines of them.
pub fn page(ui: &mut Ui, area: Rect, title: &str, help: &str, buttons: impl FnOnce(&mut Ui)) {
    let width = 600f32.min(area.width() - 2.0 * INSET);
    // Its height is known once it is drawn.
    let id = Id::unique("height of the page");
    let height = ui.data(|data| data.get_temp(id)).unwrap_or(160.0);
    within(ui, Rect::from_center_size(area.center(), vec2(width, height)), |ui| {
        let page = ui.vertical_centered(|ui| {
            let shown = ui.add(Label::new(theme::title(title, 25.0)).wrap());
            is_a_title(&shown, title);
            in_the_middle(ui, theme::body(help));
            ui.add_space(6.0);
            buttons(ui);
        });
        remember(ui, id, page.response.rect.height());
    });
}

/// A text in the middle, on lines of about the same length.
fn in_the_middle(ui: &mut Ui, text: RichText) {
    let width = lines_of(ui, text.clone(), ui.available_width(), usize::MAX).size().x.ceil() + 1.0;
    ui.allocate_ui(vec2(width, 0.0), |ui| ui.add(Label::new(text).wrap()));
}

/// A line of buttons in the middle.
pub fn line_of_buttons(ui: &mut Ui, id: impl AsIdSalt, buttons: impl FnOnce(&mut Ui)) {
    // Its width is known once it is drawn.
    let id = ui.scope_id().with(id);
    let width = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        let start = ui.cursor().left();
        buttons(ui);
        remember(ui, id, ui.min_rect().right() - start);
    });
}

/// A menu next to its button. The keyboard goes back to the button when it closes.
pub fn menu(button: &Response, name: &str, align: RectAlign, items: impl FnOnce(&mut Ui)) {
    show_menu(button, name, Popup::menu(button).align(align), items);
}

/// The same under a field, and as wide as it.
pub fn menu_under(field: Rect, button: &Response, name: &str, items: impl FnOnce(&mut Ui)) {
    let popup = Popup::menu(button).anchor(field).width(field.width());
    show_menu(button, name, popup.align(RectAlign::BOTTOM_START), items);
}

/// Where the menu that opens with the keyboard asks its first line to take it.
fn first_line() -> Id {
    Id::unique("first line of the menu")
}

fn show_menu(button: &Response, name: &str, popup: Popup<'_>, items: impl FnOnce(&mut Ui)) {
    let popup = popup.gap(4.0).accessible_name(name);
    let (id, was_open) = (popup.get_id(), popup.is_open());
    if !was_open && button.clicked() && !button.ctx.input(|input| input.pointer.any_click()) {
        button.ctx.data_mut(|data| data.insert_temp(first_line(), true));
    }
    popup.show(|ui| {
        ui.spacing_mut().button_padding.x = 10.0;
        ui.spacing_mut().item_spacing.y = 2.0;
        items(ui);
    });
    let is_open = Popup::is_id_open(&button.ctx, id);
    button.ctx.accesskit_node_builder(button.id, |node| {
        node.set_has_popup(accesskit::HasPopup::Menu);
        node.set_expanded(is_open);
    });
    if was_open && !is_open {
        button.request_focus();
    }
}

/// A line of a menu.
pub fn menu_item(ui: &mut Ui, is_ready: bool, label: &str) -> Response {
    /// What the roundness of the menu leaves at this distance from its edge.
    const ROUND: u8 = 4;
    let sense = if is_ready { Sense::click() } else { Sense::focusable_noninteractive() };
    let button = Button::new(label).corner_radius(ROUND).min_size(vec2(210.0, 34.0)).sense(sense);
    let add = |ui: &mut Ui| {
        theme::color_the_next_button(ui);
        if !is_ready {
            ui.visuals_mut().interact_cursor = None;
            ui.multiply_opacity(ui.visuals().disabled_alpha());
        }
        ui.add(button)
    };
    let response = ui.scope(add).inner;
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(Role::MenuItem);
        if !is_ready {
            node.set_disabled();
        }
    });
    if !ui.is_sizing_pass() && ui.data_mut(|data| data.remove_temp::<bool>(first_line())).is_some() {
        response.request_focus();
    }
    theme::focus_ring_inside(ui, &response, ROUND);
    if response.clicked() {
        // egui only does it for the mouse.
        ui.close();
    }
    response
}

/// Something that is on or off: a ring before its name, with a light in it once it is on. The keyboard can still
/// come on it when it is not ready, to learn what it waits for.
pub fn toggle(ui: &mut Ui, is_ready: bool, label: &str, is_on: bool) -> Response {
    let shown = ui.scope(|ui| {
        if !is_ready {
            ui.visuals_mut().interact_cursor = None;
            ui.multiply_opacity(ui.visuals().disabled_alpha());
        }
        ring_and_words(ui, is_ready, label, is_on)
    });
    // Outside of what is faded, like the outline of a button.
    theme::focus_ring(ui, &shown.inner, theme::RADIUS);
    shown.inner
}

fn ring_and_words(ui: &mut Ui, is_ready: bool, label: &str, is_on: bool) -> Response {
    const RING: f32 = 5.0;
    const SIDE: f32 = 12.0;
    let color = if is_on { theme::TEXT } else { theme::SOFT };
    let text = WidgetText::from(RichText::new(label).color(color));
    let text = text.into_galley(ui, None, f32::INFINITY, TextStyle::Button);
    let start = SIDE + 2.0 * RING + 8.0;
    let sense = if is_ready { Sense::click() } else { Sense::focusable_noninteractive() };
    let (rect, response) = ui.allocate_exact_size(vec2(start + text.size().x + SIDE, 36.0), sense);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, is_ready, is_on, label));
    if let Some(fill) = theme::touched(ui, &response, theme::SELECTED).filter(|_| is_ready) {
        ui.painter().rect_filled(rect, theme::RADIUS, fill);
    }
    let centre = rect.left_center() + vec2(SIDE + RING, 0.0);
    ui.painter().circle_stroke(centre, RING, Stroke::new(1.5, if is_on { theme::GLOW } else { theme::FAINT }));
    if is_on {
        ui.painter().circle_filled(centre, 2.4, theme::GLOW);
    }
    ui.painter().galley(pos2(rect.left() + start, rect.center().y - text.size().y / 2.0), text, color);
    response
}

/// A name and a line about it, that open a menu.
pub fn heading(ui: &mut Ui, area: Rect, name: &str, (detail, color): (&str, Color32)) -> Response {
    const SIDE: f32 = 8.0;
    const ARROW: f32 = 20.0;
    let cut = |ui: &Ui, text: RichText, room: f32| {
        WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room.max(0.0), TextStyle::Body)
    };
    let room = area.width() - 2.0 * SIDE;
    let below = cut(ui, theme::small(detail).color(color), room);
    let above = cut(ui, theme::strong(name), room - ARROW);
    let is_cut = above.elided || below.elided;
    let width = (above.size().x + ARROW).max(below.size().x) + 2.0 * SIDE;
    let rect = area.with_max_x(area.left() + width);
    let response = ui.interact(rect, ui.scope_id().with("heading"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}, {detail}")));
    if let Some(fill) = theme::touched(ui, &response, theme::SELECTED) {
        ui.painter().rect_filled(rect, theme::RADIUS, fill);
    }
    let left = rect.left() + SIDE;
    let arrow = pos2(left + above.size().x + 13.0, rect.center().y - 8.0);
    for (text, y) in [(above, -9.0), (below, 10.0)] {
        ui.painter().galley(pos2(left, rect.center().y + y - text.size().y / 2.0), text, theme::TEXT);
    }
    Icon::Down.paint(ui, arrow, theme::SOFT);
    theme::focus_ring(ui, &response, theme::RADIUS);
    if is_cut { show_name(response, &format!("{name}\n{detail}")) } else { response }
}

/// An address that opens in the browser.
pub fn link(ui: &mut Ui, label: &str, address: &str) {
    const ARROW: f32 = 18.0;
    ui.scope(|ui| {
        // As high as its words, in the middle of the line of something higher.
        ui.spacing_mut().interact_size.y = ui.text_style_height(&TextStyle::Body);
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            let room = ui.available_width() - ARROW;
            let font = TextStyle::Body.resolve(ui.style());
            let is_cut = ui.painter().layout_no_wrap(label.to_owned(), font, theme::TEXT).size().x > room;
            let link = ui.scope(|ui| {
                ui.set_max_width(room);
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                ui.hyperlink_to(RichText::new(label).underline(), address)
            });
            theme::focus_ring(ui, &link.inner, 4);
            if is_cut || label != address {
                show_name(link.inner, address);
            }
            let (arrow, _) = ui.allocate_exact_size(vec2(ARROW, 16.0), Sense::hover());
            Icon::Out.paint(ui, arrow.center() + vec2(2.0, 0.0), theme::SOFT);
        });
    });
}

/// Small buttons for things to insert, on one line. A menu has those that do not fit in it. Returns the one that was
/// clicked.
pub fn chips<'a>(ui: &mut Ui, labels: &'a [String], help: &str, others: &str) -> Option<&'a String> {
    /// Width of the button of the menu.
    const MORE: f32 = 36.0;
    let mut chosen = None;
    for (number, label) in labels.iter().enumerate() {
        let is_last = number + 1 == labels.len();
        let room = ui.available_width() - if is_last { 0.0 } else { MORE + ui.spacing().item_spacing.x };
        if words_of_a_chip(ui, label).size().x + 2.0 * CHIP.x > room {
            let more = icon_button(ui, Icon::More, others);
            menu(&more, others, RectAlign::TOP_START, |ui| {
                let clicked = labels[number..].iter().filter(|label| menu_item(ui, true, label).clicked());
                chosen = clicked.last().or(chosen);
            });
            break;
        }
        if explain(chip(ui, label), help).clicked() {
            chosen = Some(label);
        }
    }
    chosen
}

/// Around the words of a chip.
const CHIP: Vec2 = vec2(8.0, 5.0);

fn words_of_a_chip(ui: &Ui, label: &str) -> Arc<Galley> {
    WidgetText::from(theme::small(label).color(theme::SOFT)).into_galley(ui, None, f32::INFINITY, TextStyle::Small)
}

fn chip(ui: &mut Ui, label: &str) -> Response {
    let text = words_of_a_chip(ui, label);
    let (rect, response) = ui.allocate_exact_size(text.size() + 2.0 * CHIP, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let fill = theme::touched(ui, &response, theme::SELECTED).unwrap_or(theme::WELL);
    ui.painter().rect_filled(rect, 7, fill);
    ui.painter().rect_stroke(rect, 7, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
    ui.painter().galley(rect.min + CHIP, text, theme::SOFT);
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
    /// Closes it.
    Up,
    /// The one before, and the one after.
    Left,
    Right,
    /// Leaves the program.
    Out,
    /// Opens what had no room.
    More,
    /// The parts of the studio.
    Talk,
    Menus,
    Phone,
    Book,
    Boards,
    Picture,
}

impl Icon {
    /// Draws the icon in a square of 16 units.
    pub fn paint(self, ui: &Ui, centre: Pos2, color: Color32) {
        let stroke = Stroke::new(1.6, color);
        let at = |x: f32, y: f32| centre + vec2(x, y);
        let painter = ui.painter();
        // In one piece: the corners are whole, and all the parts have the same weight.
        let line = |points: &[(f32, f32)]| {
            painter.add(Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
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
            Self::Down => line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
            Self::Up => line(&[(-4.0, 2.0), (0.0, -2.0), (4.0, 2.0)]),
            Self::Left => line(&[(2.0, -4.5), (-2.5, 0.0), (2.0, 4.5)]),
            Self::Right => line(&[(-2.0, -4.5), (2.5, 0.0), (-2.0, 4.5)]),
            // Someone speaks.
            Self::Talk => line(&[
                (-1.5, 3.5),
                (-5.0, 6.5),
                (-5.0, 3.5),
                (-6.5, 3.5),
                (-6.5, -5.5),
                (6.5, -5.5),
                (6.5, 3.5),
                (-1.5, 3.5),
            ]),
            // The lines of a menu, and the one that is chosen.
            Self::Menus => {
                line(&[(-3.0, -5.0), (6.5, -5.0)]);
                line(&[(-3.0, 0.0), (6.5, 0.0)]);
                line(&[(-3.0, 5.0), (6.5, 5.0)]);
                line(&[(-6.5, -2.0), (-5.0, 0.0), (-6.5, 2.0)]);
            }
            Self::Phone => {
                painter.rect_stroke(Rect::from_center_size(centre, vec2(9.0, 14.0)), 2, stroke, StrokeKind::Middle);
                line(&[(-1.5, 4.5), (1.5, 4.5)]);
            }
            Self::Book => {
                line(&[(0.0, -4.0), (-6.5, -5.5), (-6.5, 4.0), (0.0, 5.5), (6.5, 4.0), (6.5, -5.5), (0.0, -4.0)]);
                line(&[(0.0, -4.0), (0.0, 5.5)]);
            }
            // Two people answer each other.
            Self::Boards => {
                line(&[(-3.5, 2.0), (-6.0, 4.5), (-6.5, -6.0), (2.5, -6.0), (2.5, -3.5)]);
                line(&[(3.0, 4.5), (5.5, 7.0), (6.5, 4.5), (6.5, -1.0), (-1.0, -1.0), (-1.0, 4.5), (3.0, 4.5)]);
            }
            Self::Picture => {
                painter.rect_stroke(Rect::from_center_size(centre, vec2(14.0, 11.0)), 2, stroke, StrokeKind::Middle);
                line(&[(-5.5, 4.0), (-1.5, -0.5), (1.0, 2.0), (3.0, 0.0), (6.0, 3.0)]);
            }
            Self::Out => {
                line(&[(-3.5, 3.5), (3.5, -3.5)]);
                line(&[(-2.0, -3.5), (3.5, -3.5), (3.5, 2.0)]);
            }
            Self::More => {
                for x in [-6.0, 0.0, 6.0] {
                    painter.circle_filled(at(x, 0.0), 1.7, color);
                }
            }
        }
    }
}

/// A button without words. Its name shows to whoever is on it.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let response = icon_alone(ui, icon, name);
    show_name(response, name)
}

/// The same for a button that says its name by another way.
pub fn icon_alone(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    icon_on(ui, icon, name, (0.0, theme::RADIUS))
}

/// A button at the end of a field: its background stays inside of the edge of the field.
pub fn icon_in_a_field(ui: &mut Ui, field: Rect, icon: Icon, name: &str) -> Response {
    const MARGIN: u8 = 3;
    let place = Rect::from_center_size(pos2(field.right() - 18.0, field.center().y), vec2(36.0, 36.0));
    let shape = (f32::from(MARGIN), theme::RADIUS - MARGIN);
    let response = within(ui, place, |ui| icon_on(ui, icon, name, shape));
    show_name(response, name)
}

/// Draws the icon on a background that starts at some distance from the edges of the button.
fn icon_on(ui: &mut Ui, icon: Icon, name: &str, (margin, radius): (f32, u8)) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    let is_enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
    let fill = theme::touched(ui, &response, theme::SELECTED);
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect.shrink(margin), radius, fill);
    }
    icon.paint(ui, rect.center(), if fill.is_some() { theme::TEXT } else { theme::SOFT });
    theme::focus_ring(ui, &response.clone().with_new_rect(rect.shrink(margin)), radius);
    response
}

/// An icon with its name next to it.
pub fn icon_and_words(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    const WORDS: f32 = 30.0;
    let is_enabled = ui.is_enabled();
    let text = WidgetText::from(name).into_galley(ui, None, f32::INFINITY, TextStyle::Button);
    let size = vec2(WORDS + text.size().x + 10.0, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
    let fill = theme::touched(ui, &response, theme::SELECTED);
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, theme::RADIUS, fill);
    }
    let color = if fill.is_some() { theme::TEXT } else { theme::SOFT };
    icon.paint(ui, rect.left_center() + vec2(16.0, 0.0), color);
    let place = pos2(rect.left() + WORDS, rect.center().y - text.size().y / 2.0);
    ui.painter().galley_with_override_text_color(place, text, color);
    theme::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// Goes back to what a list comes from: an arrow and its name, in a few points.
pub fn way_back(ui: &mut Ui, id: Id, area: Rect, name: &str) -> Response {
    const ARROW: f32 = 24.0;
    const SIDE: f32 = 8.0;
    let room = area.width() - ARROW - SIDE;
    let text =
        WidgetText::from(theme::small(name)).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Small);
    let rect = area.with_max_x(area.left() + ARROW + text.size().x + SIDE);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let fill = theme::touched(ui, &response, theme::SELECTED);
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, theme::INSIDE, fill);
    }
    let color = if fill.is_some() { theme::TEXT } else { theme::SOFT };
    Icon::Back.paint(ui, rect.left_center() + vec2(12.0, 0.0), color);
    let place = pos2(rect.left() + ARROW, rect.center().y - text.size().y / 2.0);
    ui.painter().galley_with_override_text_color(place, text, color);
    theme::focus_ring_inside(ui, &response, theme::INSIDE);
    response
}

/// A text on one line that starts at a place, cut if it is too long.
pub fn caption(ui: &mut Ui, text: impl Into<WidgetText>, left_centre: Pos2, room: f32) -> Response {
    let text = text.into().into_galley(ui, Some(TextWrapMode::Truncate), room.max(0.0), TextStyle::Body);
    let size = text.size();
    let area = Rect::from_min_size(left_centre - vec2(0.0, size.y / 2.0), size);
    within(ui, area, |ui| ui.add(Label::new(text)))
}

/// Tells the people who listen to the window that a text is the title of what follows: they go from one to the other.
pub fn is_a_title(shown: &Response, words: &str) {
    shown.ctx.accesskit_node_builder(shown.id, |node| {
        node.set_role(Role::Heading);
        node.clear_value();
        node.set_label(words);
    });
}

/// Tells how far some work is to the people who listen to the window, on the text that shows it.
pub fn is_progress(shown: &Response, work: &str, share: f32) {
    shown.ctx.accesskit_node_builder(shown.id, |node| {
        node.set_role(Role::ProgressIndicator);
        node.clear_value();
        node.set_label(work);
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(100.0);
        node.set_numeric_value(f64::from((share * 100.0).floor()));
    });
}

/// A button that copies something, and says so for a while. `about` tells what it copies.
pub fn copy_button(ui: &mut Ui, kind: Kind, [label, done]: [&str; 2], about: &str) -> bool {
    const WHILE: f64 = 2.0;
    let id = ui.scope_id().with(("copied", about));
    let now = ui.input(|input| input.time);
    let left = ui.data(|data| data.get_temp::<f64>(id)).map_or(0.0, |copied| copied + WHILE - now);
    let shown = if left > 0.0 { done } else { label };
    // As wide as the longest of the two names: nothing moves.
    let width = theme::button_width(ui, label).max(theme::button_width(ui, done));
    let button = theme::sized_button(ui, kind, shown, vec2(width, 36.0));
    let name = if about.is_empty() { label.to_owned() } else { format!("{label}, {about}") };
    let button = button.accessible_name(name);
    announce(ui, about, if left > 0.0 { done } else { "" }, false);
    if left > 0.0 {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
    if button.clicked() {
        ui.data_mut(|data| data.insert_temp(id, now));
    }
    button.clicked()
}

/// A text on a few lines at most, that ends with `…` if it is longer. The lines are about as long as each
/// other: a word alone on the last one looks lost.
pub fn lines_of(ui: &Ui, text: RichText, width: f32, most: usize) -> Arc<Galley> {
    let job = WidgetText::from(text).into_layout_job(ui.style(), TextStyle::Body.into(), Align::Min);
    let lay = |width: f32| {
        let mut job = LayoutJob::clone(&job);
        (job.wrap.max_width, job.wrap.max_rows) = (width, most);
        ui.painter().layout_job(job)
    };
    let (mut least, mut enough) = (0.0, width.max(0.0));
    let widest = lay(enough);
    if widest.elided || widest.rows.len() < 2 {
        return widest;
    }
    while enough - least > 4.0 {
        let middle = (least + enough) / 2.0;
        let tried = lay(middle);
        let is_enough = !tried.elided && tried.rows.len() == widest.rows.len();
        *(if is_enough { &mut enough } else { &mut least }) = middle;
    }
    lay(enough)
}

/// The same, for a part of a control that says by itself what it is.
pub fn line_of(ui: &Ui, text: impl Into<WidgetText>, left_centre: Pos2, room: f32) -> f32 {
    let text = text.into().into_galley(ui, Some(TextWrapMode::Truncate), room.max(0.0), TextStyle::Body);
    let size = text.size();
    ui.painter().galley(pos2(left_centre.x, left_centre.y - size.y / 2.0), text, theme::TEXT);
    size.x
}

/// One choice among a few, side by side. `about` tells what is chosen. Returns the new choice, if there is one.
pub fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    area: Rect,
    about: (Role, &str),
    current: T,
    choices: &[(T, &str)],
) -> Option<T> {
    ui.painter().rect_filled(area, theme::RADIUS, theme::WALL_TOP);
    let area = area.shrink(2.0);
    // The words take the room they need, and share what is left.
    let gap = (area.width() - width_of(ui, choices)) / choices.len() as f32;
    side_by_side(ui, area, about, gap, current, choices, |ui, [rect, _], fill, is_current| {
        ui.painter().rect_filled(rect, theme::RADIUS - 2, fill);
        if is_current {
            let edge = Stroke::new(1.0, theme::EDGE);
            ui.painter().rect_stroke(rect, theme::RADIUS - 2, edge, StrokeKind::Inside);
        }
    })
}

/// The same for what a list shows: words without a frame, and the current one lit from below.
pub fn filters<T: Copy + PartialEq>(
    ui: &mut Ui,
    area: Rect,
    about: &str,
    current: T,
    choices: &[(T, &str)],
) -> Option<T> {
    /// Where the texts of the list start.
    const SIDE: f32 = 8.0;
    const GAP: f32 = 24.0;
    let room = area.width() - 2.0 * SIDE - width_of(ui, choices);
    let gap = (room / (choices.len() - 1) as f32).min(GAP);
    let area = area.with_min_x(area.left() + SIDE - gap / 2.0);
    side_by_side(ui, area, (Role::RadioGroup, about), gap, current, choices, |ui, [rect, word], _, is_current| {
        if is_current {
            let y = rect.bottom() - 4.0;
            theme::neon(ui.painter(), pos2(word.left() + 1.0, y), pos2(word.right() - 1.0, y), 6.0);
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
/// the one under the mouse: it gets their part of the area, that of the word itself, and the color to put there.
fn side_by_side<T: Copy + PartialEq>(
    ui: &mut Ui,
    area: Rect,
    (role, name): (Role, &str),
    gap: f32,
    current: T,
    choices: &[(T, &str)],
    paint: impl Fn(&Ui, [Rect; 2], Color32, bool),
) -> Option<T> {
    let id = ui.scope_id().with(name);
    Choices::show(ui, (id, area), (role, name), |ui, group| {
        let at = choices.iter().position(|&(value, _)| value == current);
        let mut chosen = group.moved(ui, at, choices.len(), Way::Across).map(|number| choices[number].0);
        let mut left = area.left();
        for &(value, label) in choices {
            let text = word(ui, label);
            let width = text.size().x + gap;
            let rect = Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()));
            left += width;
            let response = ui.interact(rect, id.with(label), Sense::CLICK);
            let is_current = value == current;
            if role == Role::TabList {
                is_an_option(&response, Role::Tab, label, is_current);
            } else {
                response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, label));
            }
            let word = Rect::from_center_size(rect.center(), text.size());
            let touched = theme::touched(ui, &response, theme::HOVERED);
            let fill = if is_current { Some(theme::SELECTED) } else { touched };
            if let Some(fill) = fill {
                paint(ui, [rect, word], fill, is_current);
            }
            let color = if fill.is_some() { theme::TEXT } else { theme::SOFT };
            ui.painter().galley_with_override_text_color(word.min, text, color);
            if is_current {
                group.mark(ui, &response, theme::RADIUS - 2);
            } else if response.clicked() {
                chosen = Some(value);
            }
        }
        chosen
    })
}

/// A hollow where a text is written on one line, under its name. `wrong` tells what it needs, once someone
/// tried to go on without it.
pub fn field(ui: &mut Ui, name: &str, wrong: Option<&str>, edit: TextEdit<'_>) -> Response {
    let mut above = LayoutJob::default();
    let format = |color| TextFormat::simple(TextStyle::Small.resolve(ui.style()), color);
    above.append(name, 0.0, format(theme::FAINT));
    if let Some(wrong) = wrong {
        above.append(&format!(" {wrong}"), 4.0, format(theme::BAD));
    }
    let name = ui.add(Label::new(above).sense(Sense::CLICK));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let response = write_line(ui, rect, (12, 12), wrong.is_some(), edit).labelled_by(name.id);
    if name.clicked() {
        response.request_focus();
    }
    ui.add_space(4.0);
    response
}

/// Writes on one line.
pub fn line_edit<'a>(text: &'a mut String, hint: &str) -> TextEdit<'a> {
    let hint = RichText::new(hint).color(theme::FAINT);
    TextEdit::singleline(text).hint_text(hint).text_color(theme::TEXT)
}

/// A hollow where someone writes a line, with some room on its left and on its right.
pub fn write_line(ui: &mut Ui, area: Rect, (left, right): (i8, i8), is_wrong: bool, edit: TextEdit<'_>) -> Response {
    let above = ((area.height() - ui.text_style_height(&TextStyle::Body)) / 2.0).round() as i8;
    hollow(ui, area, is_wrong, |ui| ui.add(whole(area, Margin { left, right, top: above, bottom: 0 }, edit)))
}

/// Adds a text field that takes all the room, and scrolls when the text is longer.
pub fn write_text(ui: &mut Ui, id: impl AsIdSalt, margin: Margin, edit: TextEdit<'_>) -> Response {
    let area = ui.max_rect();
    ui.spacing_mut().scroll.bar_outer_margin = 4.0;
    // Away from the round corners.
    let list = ScrollArea::vertical().auto_shrink(false).id_salt(id).scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
    let write = |ui: &mut Ui| {
        let response = ui.add(whole(area, margin, edit));
        if response.has_focus() {
            scroll_by_page(ui);
        }
        response
    };
    list.show(ui, write).inner
}

/// A text field that covers an area, so that all of it takes the clicks.
fn whole(area: Rect, margin: Margin, edit: TextEdit<'_>) -> TextEdit<'_> {
    let frame = Frame::NONE.inner_margin(margin);
    edit.frame(frame).desired_width(f32::INFINITY).desired_rows(1).min_size(area.size())
}

/// A hollow in a panel. Its edge is lit while someone writes in it.
pub fn hollow(ui: &mut Ui, area: Rect, is_wrong: bool, write: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.painter().rect_filled(area, theme::RADIUS, theme::WALL_TOP);
    let response = within_color(ui, area, theme::WALL_TOP, |ui| {
        // The height of the buttons is not for the texts.
        ui.spacing_mut().interact_size.y = 0.0;
        write(ui)
    });
    edge_of_a_field(ui, area, theme::RADIUS, &response, is_wrong);
    response
}

pub fn edge_of_a_field(ui: &Ui, area: Rect, radius: u8, field: &Response, is_wrong: bool) {
    let color = match (is_wrong, field.has_focus()) {
        (true, _) => theme::BAD,
        (false, true) => theme::SOFT,
        (false, false) => theme::EDGE,
    };
    let width = if field.has_focus() { 2.0 } else { 1.0 };
    ui.painter().rect_stroke(area, radius, Stroke::new(width, color), StrokeKind::Inside);
    if theme::has_keyboard(field) {
        theme::follow_the_keyboard(ui, field.id, area);
    }
}

/// What someone did in a field that looks for something.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Search {
    Nothing,
    /// The words are not the same.
    Changed,
    /// On to the first result.
    Entered,
}

/// The field that looks for something in a list.
pub fn search_field(ui: &mut Ui, area: Rect, id: Id, words: &mut String, hint: &str, clear: &str) -> Search {
    let has_words = !words.is_empty();
    let sides = (34, if has_words { 36 } else { 10 });
    let edit = line_edit(words, hint).id(id).return_key(None);
    let response = write_line(ui, area, sides, false, edit).accessible_name(hint).on_hover_text("Ctrl + F");
    Icon::Search.paint(ui, area.left_center() + vec2(18.0, 0.0), theme::FAINT);
    if has_words {
        let is_cleared = icon_in_a_field(ui, area, Icon::Cross, clear).clicked();
        if is_cleared || response.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
            words.clear();
            // The cross leaves with the words, and Escape takes the keyboard away.
            response.request_focus();
            return Search::Changed;
        }
        if response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            return Search::Entered;
        }
    }
    if response.changed() { Search::Changed } else { Search::Nothing }
}

/// Says why a list is empty, and where to go from there. Returns whether someone goes.
pub fn nothing(ui: &mut Ui, text: &str, way_out: Option<&str>) -> bool {
    ui.add_space(14.0);
    ui.vertical_centered(|ui| {
        in_the_middle(ui, theme::body(text));
        ui.add_space(4.0);
        way_out.is_some_and(|label| theme::button(ui, Kind::Secondary, label).clicked())
    })
    .inner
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
