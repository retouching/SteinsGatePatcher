//! The controls that the patcher and the studio share.

use std::cell::Cell;
use std::sync::Arc;

use eframe::egui::accesskit::{self, Live};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, AsIdSalt, Color32, Event, EventFilter, Frame, Galley, Id, InputState, Key, Label, Layout, Margin, Memory,
    Modal, Modifiers, Painter, Popup, PopupCloseBehavior, PopupKind, Pos2, Rect, RectAlign, Response, RichText, Role,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui, UiBuilder, UiStackInfo, Vec2,
    WidgetInfo, WidgetText, lerp, pos2, vec2,
};

use crate::button::{Button, HEIGHT};
use crate::language::Language;
use crate::theme;
use crate::view::is_one_click;

/// Room inside the hollows.
pub const INSET: f32 = 20.0;
/// Roundness of the dialogs.
pub const DIALOG: u8 = 18;

/// Adds content in a part of the window.
pub fn within<R>(ui: &mut Ui, area: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(area), add).inner
}

/// Adds content in the next part of a column. What is in it can go over its edges: the rest does not move.
pub fn band<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui, Rect) -> R) -> R {
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), height));
    add(&mut ui.new_child(UiBuilder::new().max_rect(area)), area)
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

/// The same for a line of a list: the keyboard has its words beside the list, whose other lines stay in view.
pub fn show_name_of_a_line(response: Response, name: &str) -> Response {
    if theme::has_keyboard(&response) {
        show_next_to(&response, name, RectAlign::RIGHT);
    }
    response.on_hover_ui(|ui| _ = ui.label(name))
}

/// Both of them: the name of a control that has no room for it, and what there is to say about it.
pub fn say_more(response: Response, name: Option<&str>, words: Option<&str>) -> Response {
    match (name, words) {
        (Some(name), Some(words)) => {
            response.ctx.accesskit_node_builder(response.id, |node| node.set_description(words));
            show_name(response, &format!("{name}\n{words}"))
        }
        (Some(name), None) => show_name(response, name),
        (None, Some(words)) => explain(response, words),
        (None, None) => response,
    }
}

/// egui only shows these words to the mouse.
fn show_to_the_keyboard(response: &Response, words: &str) {
    if theme::has_keyboard(response) {
        // Above it: below is where the keyboard goes next.
        show_next_to(response, words, RectAlign::TOP_START);
    }
}

fn show_next_to(response: &Response, words: &str, align: RectAlign) {
    let is_free = !response.hovered() && !response.clicked() && !Popup::is_any_open(&response.ctx);
    if is_free && theme::are_words_wanted(&response.ctx) {
        // Not the id that egui gives to it: the menu of the same button would have it too.
        let id = response.id.with("words for the keyboard");
        // A click goes to what the words cover.
        let popup = Popup::from_response(response).id(id).kind(PopupKind::Tooltip).interactable(false);
        popup.align(align).gap(6.0).show(|ui| {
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

    /// Shows more about the current one to the keyboard, which is on all of them together and not on it.
    pub fn explain(&self, current: &Response, words: &str) {
        if theme::has_keyboard(&self.group) {
            show_next_to(current, words, RectAlign::TOP_START);
        }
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

/// How someone leaves a dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// What the dialog is for.
    Main,
    /// The other way out, which is always there.
    WayOut,
    /// Escape, or a click next to the dialog.
    Escape,
}

/// A dialog in the middle of the window: a title, a content that scrolls if needed, and its buttons. The main one is
/// at the end of the line, and the way out just before it. What is `aside` starts on the left. The keyboard goes
/// first to what the content gives, or else to the last button.
pub fn dialog(
    ui: &Ui,
    (about, title): (&str, &str),
    width: f32,
    content: impl FnOnce(&mut Ui) -> Option<Response>,
    aside: impl FnOnce(&mut Ui),
    (way_out, main): (Button<'_>, Option<Button<'_>>),
) -> Option<Answer> {
    let window = ui.ctx().content_rect();
    let frame = Frame::new()
        .fill(theme::CASE_TOP)
        .stroke(Stroke::new(1.0, theme::CASE_EDGE))
        .corner_radius(DIALOG)
        .inner_margin(24.0)
        .shadow(ui.visuals().window_shadow);
    let id = Id::unique(("dialog", about));
    let modal = Modal::new(id).area(Modal::default_area(id).accessible_name(title));
    let modal = modal.frame(frame).backdrop_color(theme::SHADE);
    let response = modal.show(ui.ctx(), |ui| {
        ui.ctx().accesskit_node_builder(id, accesskit::Node::set_modal);
        ui.set_width(width.min(window.width() - 100.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        // In the middle of the margin.
        ui.spacing_mut().scroll.bar_outer_margin = -14.0;
        let shown = ui.add(Label::new(theme::title(title, 21.0)).wrap());
        is_a_title(&shown, title);
        // The answers end the last line. In a narrow window, what has no room before them goes above.
        let (all, gap) = (ui.available_width(), ui.spacing().item_spacing.x);
        let widths = [way_out.width(ui), main.map_or(0.0, |main| main.width(ui))];
        let answers = widths[0] + main.map_or(0.0, |_| gap) + widths[1];
        let are_apart = answers > all;
        let next_to_it = if are_apart { widths[0] } else { answers } + 2.0 * gap;
        // It is known once it is drawn.
        let width_aside = id.with("width of what is aside");
        let wanted = ui.data(|data| data.get_temp::<f32>(width_aside)).unwrap_or_default();
        let is_above = wanted > 0.0 && wanted + next_to_it > all;
        let next_line = HEIGHT + ui.spacing().item_spacing.y;
        let more = next_line * f32::from(u8::from(is_above) + u8::from(are_apart));
        let room = (room_in_a_dialog(ui) - more).max(48.0);
        let field = ScrollArea::vertical().max_height(room).show(ui, |ui| {
            let first = content(ui);
            scroll_by_page(ui);
            first
        });
        ui.add_space(10.0);
        let buttons = band(ui, HEIGHT + more, |ui, area| {
            let (first, last) = (area.with_max_y(area.top() + HEIGHT), area.with_min_y(area.bottom() - HEIGHT));
            let end = if is_above { area.right() } else { area.right() - next_to_it };
            let across = Layout::left_to_right(Align::Center);
            let shown = within(ui, first.with_max_x(end), |ui| ui.with_layout(across, aside).response);
            remember(ui, width_aside, shown.rect.width().ceil());
            let place = if are_apart {
                last.with_min_x(last.right() - widths[0]).translate(vec2(0.0, -next_line))
            } else {
                last.with_min_x(last.right() - answers)
            };
            let way_out = within(ui, place, |ui| ui.add(way_out));
            let place = last.with_min_x(last.right() - widths[1]);
            (way_out, main.map(|main| within(ui, place, |ui| ui.add(main))))
        });
        (field.inner, buttons)
    });
    // The second click of a double-click, or the one that closes a menu, is not for what is behind the dialog.
    let behind = &response.backdrop_response;
    let is_for_something_else = behind.clicked() && (!is_one_click(behind) || response.any_popup_open);
    let is_escaped = response.should_close() && !is_for_something_else;
    let (field, (way_out, main)) = response.inner;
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
    let first = field.as_ref().or(main.as_ref()).unwrap_or(&way_out).id;
    let (last_first, last_on) = ui.data(|data| data.get_temp::<(Id, Id)>(kept)).unwrap_or((first, first));
    let wanted = if was_there && last_first == first { last_on } else { first };
    if !was_there || is_lost {
        ui.memory_mut(|memory| memory.request_focus(wanted));
    }
    // What has the keyboard may be leaving, when something else comes first.
    let is_known = was_there && last_first == first;
    ui.data_mut(|data| data.insert_temp(kept, (first, now_on.filter(|_| is_known).unwrap_or(wanted))));
    if main.is_some_and(|main| is_one_click(&main)) {
        Some(Answer::Main)
    } else if is_one_click(&way_out) {
        Some(Answer::WayOut)
    } else {
        is_escaped.then_some(Answer::Escape)
    }
}

/// Height of what a dialog can show between its title and its buttons. In a low window, it takes some of the room
/// that is around the dialog.
pub fn room_in_a_dialog(ui: &Ui) -> f32 {
    let height = ui.ctx().content_rect().height();
    (height - 200.0).max((height - 148.0).clamp(80.0, 200.0))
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

/// A menu where someone clicked with the other button of the mouse, once `Popup::open_id` has opened it. The keyboard
/// goes to `back` when it closes.
pub fn menu_at(ui: &Ui, (id, name): (Id, &str), place: Pos2, back: Id, items: impl FnOnce(&mut Ui)) {
    let popup = Popup::new(id, ui.ctx().clone(), place, ui.layer_id()).kind(PopupKind::Menu);
    let popup = popup.open_memory(None).close_behavior(PopupCloseBehavior::CloseOnClick).accessible_name(name);
    let was_open = popup.is_open();
    popup.show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        items(ui);
    });
    if was_open && !Popup::is_any_open(ui.ctx()) && !ui.ctx().text_edit_focused() {
        ui.memory_mut(|memory| memory.request_focus(back));
    }
}

/// What a button opens to set something, over the page: it stays there while someone uses it. A click elsewhere or
/// Escape closes it.
pub fn panel(button: &Response, name: &str, align: RectAlign, content: impl FnOnce(&mut Ui)) {
    show_panel(button, name, Popup::menu(button).align(align), content);
}

/// The same with an identifier of its own: `Popup::open_id` opens it, and not a click on the button.
pub fn panel_of(button: &Response, (id, name): (Id, &str), align: RectAlign, content: impl FnOnce(&mut Ui)) {
    let popup = Popup::from_response(button).id(id).kind(PopupKind::Menu).open_memory(None);
    show_panel(button, name, popup.align(align), content);
}

fn show_panel(button: &Response, name: &str, popup: Popup<'_>, content: impl FnOnce(&mut Ui)) {
    let popup = popup.gap(6.0).accessible_name(name).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let (id, was_open) = (popup.get_id(), popup.is_open());
    let shown = popup.show(|ui| {
        ui.set_max_width(ui.ctx().content_rect().width() - 40.0);
        content(ui);
    });
    let ctx = &button.ctx;
    // The keyboard goes through what is in it. It closes behind someone who leaves it.
    let is_left = |panel: Response| {
        let on = ctx.memory(Memory::focused).and_then(|on| ctx.read_response(on));
        on.is_some_and(|on| on.id != button.id && on.layer_id != panel.layer_id)
    };
    if was_open && theme::is_the_keyboard_used(ctx) && shown.is_some_and(|shown| is_left(shown.response)) {
        Popup::close_id(ctx, id);
        return;
    }
    let is_open = Popup::is_id_open(ctx, id);
    ctx.accesskit_node_builder(button.id, |node| {
        node.set_has_popup(accesskit::HasPopup::Dialog);
        node.set_expanded(is_open);
    });
    if was_open && !is_open && !ctx.text_edit_focused() {
        button.request_focus();
    }
}

/// Where a menu asks its first line to take the keyboard, and where it asks its last one.
fn first_line() -> Id {
    Id::unique("first line of the menu")
}

fn last_line() -> Id {
    Id::unique("last line of the menu")
}

fn show_menu(button: &Response, name: &str, popup: Popup<'_>, items: impl FnOnce(&mut Ui)) {
    let mut popup = popup.gap(4.0).accessible_name(name);
    if button.clicked() && !is_one_click(button) {
        // The second click of a double-click leaves the menu open.
        popup = popup.open_memory(None).close_behavior(PopupCloseBehavior::IgnoreClicks);
    }
    let (id, was_open) = (popup.get_id(), popup.is_open());
    if !was_open && button.clicked() && !button.ctx.input(|input| input.pointer.any_click()) {
        button.ctx.data_mut(|data| data.insert_temp(first_line(), true));
    }
    if was_open {
        let pressed = |key| button.ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        for (key, line) in [(Key::Home, first_line()), (Key::End, last_line())] {
            if pressed(key) {
                button.ctx.data_mut(|data| data.insert_temp(line, true));
            }
        }
    }
    popup.show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        items(ui);
    });
    button.ctx.data_mut(|data| data.remove::<bool>(last_line()));
    if was_open && button.ctx.input(|input| input.key_pressed(Key::Tab)) {
        // The menu closes behind someone who leaves it, and the keyboard goes back to its button.
        Popup::close_id(&button.ctx, id);
    }
    let is_open = Popup::is_id_open(&button.ctx, id);
    button.ctx.accesskit_node_builder(button.id, |node| {
        node.set_has_popup(accesskit::HasPopup::Menu);
        node.set_expanded(is_open);
    });
    // A click in a field closes the menu, and the field keeps the keyboard.
    if was_open && !is_open && !button.ctx.text_edit_focused() {
        button.request_focus();
    }
}

/// A line of a menu.
pub fn menu_item(ui: &mut Ui, is_ready: bool, label: &str) -> Response {
    menu_item_with(ui, is_ready, label, "")
}

/// The same with a few words at its end: the keys that do the same thing, or what is chosen.
pub fn menu_item_with(ui: &mut Ui, is_ready: bool, label: &str, more: &str) -> Response {
    /// What the roundness of the menu leaves at this distance from its edge.
    const ROUND: u8 = 4;
    const SIDE: f32 = 10.0;
    let sense = if is_ready { Sense::click() } else { Sense::focusable_noninteractive() };
    let text = WidgetText::from(label).into_galley(ui, None, f32::INFINITY, TextStyle::Button);
    let more = (!more.is_empty()).then(|| WidgetText::from(theme::small(more)));
    let more = more.map(|more| more.into_galley(ui, None, f32::INFINITY, TextStyle::Small));
    let apart = more.as_ref().map_or(0.0, |more| 24.0 + more.size().x);
    let size = vec2((text.size().x + apart + 2.0 * SIDE).max(210.0), 34.0);
    // As wide as the menu.
    let (rect, response) = ui.allocate_at_least(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, is_ready, label));
    let mut painter = ui.painter().clone();
    if is_ready {
        if let Some(fill) = theme::touched(ui, &response, theme::SELECTED) {
            painter.rect_filled(rect, ROUND, fill);
        }
    } else {
        ui.ctx().accesskit_node_builder(response.id, accesskit::Node::set_disabled);
        painter.multiply_opacity(ui.visuals().disabled_alpha());
    }
    painter.galley(pos2(rect.left() + SIDE, rect.center().y - text.size().y / 2.0), text, theme::TEXT);
    if let Some(more) = more {
        let start = rect.right_center() - vec2(SIDE + more.size().x, more.size().y / 2.0);
        painter.galley(start, more, theme::FAINT);
    }
    if !ui.is_sizing_pass() {
        let is_first = ui.data_mut(|data| data.remove_temp::<bool>(first_line())).is_some();
        // Each line takes it from the one before.
        if is_first || ui.data(|data| data.get_temp::<bool>(last_line())).is_some() {
            response.request_focus();
        }
    }
    theme::focus_ring_inside(ui, &response, ROUND);
    if response.clicked() {
        ui.close();
    }
    response
}

/// The hollow of a switch, and the space before its words.
const TROUGH: Vec2 = vec2(32.0, 18.0);
const TO_ITS_WORDS: f32 = 9.0;

pub fn width_of_a_switch(ui: &Ui, label: &str) -> f32 {
    let words = WidgetText::from(label).into_galley(ui, None, f32::INFINITY, TextStyle::Button);
    TROUGH.x + TO_ITS_WORDS + words.size().x
}

/// Something that is on or off. The keyboard can still come on it when it is not ready, to learn what it waits for.
pub fn switch(ui: &mut Ui, is_ready: bool, label: &str, is_on: bool) -> Response {
    let color = if is_on { theme::TEXT } else { theme::SOFT };
    let text = WidgetText::from(RichText::new(label).color(color));
    // Its words go on a second line in a narrow window. A line that is as wide as they are can be a little less.
    let room = ui.available_width() - TROUGH.x - TO_ITS_WORDS + 1.0;
    let text = text.into_galley(ui, Some(TextWrapMode::Wrap), room, TextStyle::Button);
    let sense = if is_ready { Sense::click() } else { Sense::focusable_noninteractive() };
    let height = ui.spacing().interact_size.y.max(text.size().y);
    let size = vec2(TROUGH.x + TO_ITS_WORDS + text.size().x, height);
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::selected(Role::Switch, is_ready, is_on, label));
    let mut painter = ui.painter().clone();
    let is_touched = is_ready && theme::touch(ui, &response).is_some();
    if !is_ready {
        painter.multiply_opacity(ui.visuals().disabled_alpha());
    }
    let trough = Rect::from_center_size(rect.left_center() + vec2(TROUGH.x / 2.0, 0.0), TROUGH);
    let edge = match (is_on, is_touched) {
        (true, _) => theme::GLOW,
        (false, true) => theme::SOFT,
        (false, false) => theme::EDGE,
    };
    let radius = TROUGH.y / 2.0;
    painter.rect(trough, radius, theme::WALL_TOP, Stroke::new(1.0, edge), StrokeKind::Inside);
    let way = ui.ctx().animate_bool_with_time(response.id, is_on, theme::time(ui.ctx(), 0.12));
    let knob = pos2(lerp(trough.left() + radius..=trough.right() - radius, way), trough.center().y);
    if is_on {
        lamp(&painter, knob, true);
    } else {
        painter.circle_filled(knob, 5.0, edge);
    }
    painter.galley(pos2(trough.right() + TO_ITS_WORDS, rect.center().y - text.size().y / 2.0), text, color);
    theme::focus_ring(ui, &response.clone().with_new_rect(rect.expand2(vec2(3.0, 0.0))), theme::RADIUS);
    response
}

/// A line with a knob, across, or down when it is higher than wide. Returns the value that someone gives to it, from 0
/// to `most`. `words` say it.
pub fn slider(ui: &mut Ui, area: Rect, (id, name): (Id, &str), (value, most): (u32, u32), words: &str) -> Option<u32> {
    const RADIUS: f32 = 6.0;
    let response = ui.interact(area, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo { value: Some(value.into()), ..WidgetInfo::labeled(Role::Slider, true, name) });
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(most.into());
        node.set_numeric_value(value.into());
        node.set_value(words);
    });
    let is_high = area.height() > area.width();
    let (start, end) = if is_high {
        (area.center_bottom() - vec2(0.0, RADIUS + 2.0), area.center_top() + vec2(0.0, RADIUS + 2.0))
    } else {
        (area.left_center() + vec2(RADIUS + 2.0, 0.0), area.right_center() - vec2(RADIUS + 2.0, 0.0))
    };
    let knob = start.lerp(end, value as f32 / most.max(1) as f32);
    let painter = ui.painter();
    for (to, color) in [(end, theme::EDGE), (knob, theme::SOFT)] {
        painter.rect_filled(Rect::from_two_pos(start, to).expand(2.0), 2, color);
    }
    let color = if theme::touch(ui, &response).is_some() { theme::CORE } else { theme::TEXT };
    painter.circle_filled(knob, RADIUS, color);
    theme::focus_ring(ui, &response, theme::RADIUS);
    let mut wanted = value;
    if response.is_pointer_button_down_on()
        && let Some(mouse) = response.interact_pointer_pos()
    {
        let along = (end - start).normalized();
        let share = (mouse - start).dot(along) / (end - start).length().max(1.0);
        wanted = (share.clamp(0.0, 1.0) * most as f32).round() as u32;
    }
    if response.has_focus() {
        let filter = EventFilter { vertical_arrows: true, horizontal_arrows: true, ..EventFilter::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        let pressed = |keys: [Key; 2]| {
            let mut count = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key)) as u32;
            keys.map(&mut count).iter().sum::<u32>()
        };
        let (more, less) = (pressed([Key::ArrowUp, Key::ArrowRight]), pressed([Key::ArrowDown, Key::ArrowLeft]));
        wanted = (wanted + more).saturating_sub(less).min(most);
        if pressed([Key::Home; 2]) > 0 {
            wanted = 0;
        }
        if pressed([Key::End; 2]) > 0 {
            wanted = most;
        }
    }
    Some(wanted).filter(|&wanted| wanted != value)
}

/// Room of the arrow of a link.
const ARROW: f32 = 18.0;

pub fn width_of_a_link(ui: &Ui, label: &str) -> f32 {
    width_of(ui, label) + ARROW
}

/// Whether someone pressed Enter here. A key held down since something else does not count.
pub fn is_entered(ui: &Ui) -> bool {
    let is_it = |event: &Event| matches!(event, Event::Key { key: Key::Enter, pressed: true, repeat: false, .. });
    ui.input(|input| input.events.iter().any(is_it))
}

/// An address that opens in the browser.
pub fn link(ui: &mut Ui, label: &str, address: &str) {
    ui.scope(|ui| {
        // As high as its words, in the middle of the line of something higher.
        ui.spacing_mut().interact_size.y = ui.text_style_height(&TextStyle::Body);
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            let room = ui.available_width() - ARROW;
            let is_cut = width_of(ui, label) > room;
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
            Icon::Out.paint(ui.painter(), arrow.center() + vec2(2.0, 0.0), theme::SOFT);
        });
    });
}

/// Buttons for the tags to insert, on one line. A menu has those that do not fit in it: `all` is its name when no
/// button is before it, and `others` when there are some. Returns the one that was clicked.
pub fn tags<'a>(ui: &mut Ui, labels: &'a [String], help: &str, [all, others]: [&str; 2]) -> Option<&'a String> {
    let mut chosen = None;
    for (number, label) in labels.iter().enumerate() {
        let is_last = number + 1 == labels.len();
        let button = Button::new(label).help(help);
        let room = ui.available_width() - if is_last { 0.0 } else { HEIGHT + ui.spacing().item_spacing.x };
        if button.width(ui) > room {
            let name = if number == 0 { all } else { others };
            let more = ui.add(Button::icon(Icon::More, name));
            menu(&more, name, RectAlign::TOP_START, |ui| {
                let clicked = labels[number..].iter().filter(|label| menu_item(ui, true, label).clicked());
                chosen = clicked.last().or(chosen);
            });
            break;
        }
        if ui.add(button).clicked() {
            chosen = Some(label);
        }
    }
    chosen
}

/// Keeps a length that the next picture needs. If it changed, this picture is drawn again first.
pub fn remember(ui: &Ui, id: Id, length: f32) {
    if ui.data(|data| data.get_temp::<f32>(id)) != Some(length) {
        ui.data_mut(|data| data.insert_temp(id, length));
        ui.ctx().request_discard("a length has changed");
    }
}

/// A small light, on for what is in the game.
pub fn lamp(painter: &Painter, centre: Pos2, is_on: bool) {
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
    /// Puts a copy on the disk.
    Save,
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
    /// Something to know before going on.
    Warning,
    /// The parts of the studio.
    Talk,
    Menus,
    Phone,
    Book,
    Boards,
    Launcher,
    Picture,
    Film,
    Play,
    Pause,
    Enlarge,
    Volume,
    Mute,
    Headphones,
    Plus,
    Minus,
    /// Plays the same thing again.
    Again,
    /// From a moment to another one.
    To,
    /// How the letters look.
    Letters,
    /// Goes anywhere.
    Move,
    /// Draws on the video.
    Pencil,
    /// What it draws, and what chooses it.
    Pointer,
    Rect,
    Oval,
    Pen,
    Polygon,
    /// Takes a color.
    Dropper,
    /// A value that stays until the next one.
    Hold,
}

impl Icon {
    /// Draws the icon in a square of 16 units.
    pub fn paint(self, painter: &Painter, centre: Pos2, color: Color32) {
        let stroke = Stroke::new(1.6, color);
        let at = |x: f32, y: f32| centre + vec2(x, y);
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
            Self::Save => {
                line(&[(0.0, -6.5), (0.0, 2.0)]);
                line(&[(-3.5, -1.5), (0.0, 2.0), (3.5, -1.5)]);
                line(&[(-6.0, 2.5), (-6.0, 5.5), (6.0, 5.5), (6.0, 2.5)]);
            }
            Self::Down => line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
            Self::Up => line(&[(-4.0, 2.0), (0.0, -2.0), (4.0, 2.0)]),
            Self::Left => line(&[(2.0, -4.5), (-2.5, 0.0), (2.0, 4.5)]),
            Self::Right => line(&[(-2.0, -4.5), (2.5, 0.0), (-2.0, 4.5)]),
            // The window that starts the game.
            Self::Launcher => {
                painter.rect_stroke(Rect::from_center_size(centre, vec2(14.0, 11.0)), 2, stroke, StrokeKind::Middle);
                line(&[(-1.8, -2.6), (2.6, 0.0), (-1.8, 2.6), (-1.8, -2.6)]);
            }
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
            // The sign of @channel, where the messages are.
            Self::Boards => {
                painter.circle_stroke(centre, 2.7, stroke);
                let tail = [(2.7, -2.7), (2.7, 1.3), (3.4, 2.5), (4.6, 2.8), (5.8, 2.1)];
                let around = (0..=24).map(|step| f32::to_radians(-305.0 * step as f32 / 24.0));
                line(
                    &tail
                        .into_iter()
                        .chain(around.map(|angle| (6.5 * angle.cos(), 6.5 * angle.sin())))
                        .collect::<Vec<_>>(),
                );
            }
            Self::Picture => {
                painter.rect_stroke(Rect::from_center_size(centre, vec2(14.0, 11.0)), 2, stroke, StrokeKind::Middle);
                line(&[(-5.5, 4.0), (-1.5, -0.5), (1.0, 2.0), (3.0, 0.0), (6.0, 3.0)]);
            }
            Self::Film => {
                painter.rect_stroke(Rect::from_center_size(centre, vec2(14.0, 11.0)), 2, stroke, StrokeKind::Middle);
                painter.add(Shape::convex_polygon(
                    vec![at(-2.2, -3.0), at(3.2, 0.0), at(-2.2, 3.0)],
                    color,
                    Stroke::NONE,
                ));
            }
            Self::Play => {
                let triangle = vec![at(-3.5, -5.5), at(5.5, 0.0), at(-3.5, 5.5)];
                painter.add(Shape::convex_polygon(triangle, color, Stroke::new(1.0, color)));
            }
            Self::Pause => {
                for x in [-3.0, 3.0] {
                    painter.rect_filled(Rect::from_center_size(at(x, 0.0), vec2(3.2, 11.0)), 1, color);
                }
            }
            Self::Volume | Self::Mute => {
                line(&[(-7.0, -2.5), (-4.5, -2.5), (-1.0, -5.5), (-1.0, 5.5), (-4.5, 2.5), (-7.0, 2.5), (-7.0, -2.5)]);
                if self == Self::Mute {
                    line(&[(2.5, -2.5), (7.5, 2.5)]);
                    line(&[(7.5, -2.5), (2.5, 2.5)]);
                    return;
                }
                for radius in [3.4, 6.8] {
                    let around = (-4..=4).map(|step| f32::to_radians(12.0 * step as f32));
                    line(&around.map(|angle| (0.6 + radius * angle.cos(), radius * angle.sin())).collect::<Vec<_>>());
                }
            }
            Self::Headphones => {
                let around = (0..=12).map(|step| f32::to_radians(180.0 + 15.0 * step as f32));
                line(&around.map(|angle| (6.0 * angle.cos(), 6.0 * angle.sin())).collect::<Vec<_>>());
                for x in [-5.0, 5.0] {
                    let ear = Rect::from_min_max(at(x - 1.6, 0.0), at(x + 1.6, 6.0));
                    painter.rect_stroke(ear, 1, stroke, StrokeKind::Middle);
                }
            }
            Self::Plus => {
                line(&[(-5.5, 0.0), (5.5, 0.0)]);
                line(&[(0.0, -5.5), (0.0, 5.5)]);
            }
            Self::Minus => line(&[(-5.5, 0.0), (5.5, 0.0)]),
            Self::Again => {
                line(&[(-6.5, -5.5), (-6.5, 5.5)]);
                line(&[(6.5, -5.5), (6.5, 5.5)]);
                let triangle = vec![at(-2.6, -3.8), at(3.4, 0.0), at(-2.6, 3.8)];
                painter.add(Shape::convex_polygon(triangle, color, Stroke::new(1.0, color)));
            }
            Self::To => {
                line(&[(-6.0, 0.0), (6.0, 0.0)]);
                line(&[(1.5, -4.0), (6.0, 0.0), (1.5, 4.0)]);
            }
            Self::Letters => {
                line(&[(-7.0, 5.0), (-3.3, -5.0), (0.4, 5.0)]);
                line(&[(-5.6, 1.5), (-1.0, 1.5)]);
                painter.circle_stroke(at(4.3, 2.3), 2.7, stroke);
                line(&[(7.0, -0.8), (7.0, 5.0)]);
            }
            Self::Move => {
                line(&[(-6.0, 0.0), (6.0, 0.0)]);
                line(&[(0.0, -6.0), (0.0, 6.0)]);
                for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let side = |by: f32| (4.4 * x - by * y, 4.4 * y + by * x);
                    line(&[side(-2.2), (6.8 * x, 6.8 * y), side(2.2)]);
                }
            }
            Self::Pencil => {
                line(&[(-6.0, 6.0), (-5.0, 2.0), (2.8, -5.8), (5.8, -2.8), (-2.0, 5.0), (-6.0, 6.0), (-5.0, 2.0)]);
                line(&[(0.8, -3.8), (3.8, -0.8)]);
            }
            Self::Pointer => line(&[
                (-4.0, -6.0),
                (-4.0, 5.0),
                (-1.2, 2.4),
                (0.8, 6.4),
                (2.8, 5.4),
                (0.9, 1.6),
                (4.6, 1.4),
                (-4.0, -6.0),
                (-4.0, 5.0),
            ]),
            Self::Rect => {
                painter.rect_stroke(Rect::from_center_size(centre, vec2(12.0, 9.0)), 1, stroke, StrokeKind::Middle);
            }
            Self::Oval => _ = painter.circle_stroke(centre, 5.6, stroke),
            Self::Pen => line(&[
                (-6.5, 3.0),
                (-5.2, -0.6),
                (-3.4, -2.4),
                (-1.6, -1.6),
                (-0.4, 1.2),
                (1.2, 2.8),
                (3.2, 1.6),
                (4.8, -1.4),
                (6.5, -3.4),
            ]),
            Self::Polygon => {
                let points = [(-5.5, -2.5), (1.0, -5.5), (6.0, 0.5), (1.5, 5.5), (-4.0, 4.0)];
                line(&[&points[..], &points[..2]].concat());
                for (x, y) in points {
                    painter.circle_filled(at(x, y), 1.6, color);
                }
            }
            Self::Dropper => {
                line(&[(1.0, -2.8), (-5.0, 3.2), (-6.0, 6.0), (-3.2, 5.0), (2.8, -1.0)]);
                line(&[(-0.6, -4.4), (4.4, 0.6)]);
                painter.add(Shape::line(vec![at(2.2, -2.2), at(4.8, -4.8)], Stroke::new(4.0, color)));
            }
            Self::Hold => {
                line(&[(-6.0, 3.5), (0.5, 3.5), (0.5, -3.5), (6.0, -3.5)]);
            }
            Self::Enlarge => {
                for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    line(&[(6.0 * x, 2.5 * y), (6.0 * x, 6.0 * y), (2.5 * x, 6.0 * y)]);
                }
            }
            Self::Out => {
                line(&[(-3.5, 3.5), (3.5, -3.5)]);
                line(&[(-2.0, -3.5), (3.5, -3.5), (3.5, 2.0)]);
            }
            Self::Warning => {
                line(&[(0.0, -5.5), (6.0, 5.0), (-6.0, 5.0), (0.0, -5.5), (6.0, 5.0)]);
                line(&[(0.0, -1.8), (0.0, 1.4)]);
                painter.circle_filled(at(0.0, 3.2), 0.9, color);
            }
            Self::More => {
                for x in [-6.0, 0.0, 6.0] {
                    painter.circle_filled(at(x, 0.0), 1.7, color);
                }
            }
        }
    }
}

/// A button at the end of a field. It is a part of the field, and has no box of its own.
pub fn icon_in_a_field(ui: &mut Ui, field: Rect, icon: Icon, name: &str) -> Response {
    /// Its background stays inside of the edge of the field.
    const MARGIN: u8 = 3;
    let place = Rect::from_center_size(pos2(field.right() - HEIGHT / 2.0, field.center().y), Vec2::splat(HEIGHT));
    within(ui, place, |ui| {
        let (rect, response) = ui.allocate_exact_size(place.size(), Sense::click());
        let is_enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
        let (inside, radius) = (rect.shrink(MARGIN.into()), theme::RADIUS - MARGIN);
        let fill = theme::touched(ui, &response, theme::SELECTED);
        if let Some(fill) = fill {
            ui.painter().rect_filled(inside, radius, fill);
        }
        icon.paint(ui.painter(), rect.center(), if fill.is_some() { theme::TEXT } else { theme::SOFT });
        theme::focus_ring(ui, &response.clone().with_new_rect(inside), radius);
        show_name(response, name)
    })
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

/// Width of a text on one line.
pub fn width_of(ui: &Ui, text: impl Into<WidgetText>) -> f32 {
    text.into().into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Body).size().x
}

/// A text on a few lines at most, that ends with `…` if it is longer. The lines are about as long as each
/// other: a word alone on the last one looks lost.
pub fn lines_of(ui: &Ui, text: RichText, width: f32, most: usize) -> Arc<Galley> {
    balanced(ui, &WidgetText::from(text).into_layout_job(ui.style(), TextStyle::Body.into(), Align::Min), width, most)
}

/// The same for a text that already has its letters.
pub fn balanced(ui: &Ui, job: &LayoutJob, width: f32, most: usize) -> Arc<Galley> {
    let lay = |width: f32| {
        let mut job = LayoutJob::clone(job);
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

/// Most room between two words to choose from.
const GAP: f32 = 24.0;

/// One choice among a few: words on a line, and the current one is lit from below. `about` tells what is chosen.
/// Returns the new choice, if there is one.
pub fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    area: Rect,
    about: &str,
    current: T,
    choices: &[(T, &str)],
) -> Option<T> {
    let room = area.width() - words_of(ui, choices);
    let gap = (room / (choices.len() - 1) as f32).min(GAP);
    // Not from its name, which changes with the language of the window.
    let id = ui.scope_id().with("choice");
    // The space between two words belongs to both of them: a click there chooses one.
    let area = area.with_min_x(area.left() - gap / 2.0);
    Choices::show(ui, (id, area), (Role::RadioGroup, about), |ui, group| {
        let at = choices.iter().position(|&(value, _)| value == current);
        let mut chosen = group.moved(ui, at, choices.len(), Way::Across).map(|number| choices[number].0);
        let mut left = area.left();
        for &(value, label) in choices {
            let text = word(ui, label);
            let rect = Rect::from_min_size(pos2(left, area.top()), vec2(text.size().x + gap, area.height()));
            left = rect.right();
            let is_current = value == current;
            let response = ui.interact(rect, id.with(label), Sense::CLICK);
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, label));
            let is_lit = theme::touch(ui, &response).is_some() || is_current;
            let color = if is_lit { theme::TEXT } else { theme::SOFT };
            let word = Rect::from_center_size(rect.center(), text.size());
            ui.painter().galley_with_override_text_color(word.min, text, color);
            if is_current {
                light_under(ui.painter(), word);
                group.mark(ui, &response, theme::RADIUS);
            } else if is_one_click(&response) {
                chosen = Some(value);
            }
        }
        chosen
    })
}

/// The light that shows the current one of a few words.
pub fn light_under(painter: &Painter, words: Rect) {
    let y = (words.bottom() + 2.5).round();
    theme::neon(painter, pos2(words.left() + 1.0, y), pos2(words.right() - 1.0, y), 6.0);
}

/// Width that a choice takes, when nothing keeps its words close to each other.
pub fn width_of_a_choice<T>(ui: &Ui, choices: &[(T, &str)]) -> f32 {
    words_of(ui, choices) + GAP * (choices.len() - 1) as f32
}

fn words_of<T>(ui: &Ui, choices: &[(T, &str)]) -> f32 {
    choices.iter().map(|(_, label)| word(ui, label).size().x).sum()
}

fn word(ui: &Ui, label: &str) -> Arc<Galley> {
    WidgetText::from(label).into_galley(ui, None, f32::INFINITY, TextStyle::Small)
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
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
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
    // Its frame can be lower than what egui keeps for a list.
    let list = ScrollArea::vertical().auto_shrink(false).min_scrolled_height(0.0).id_salt(id);
    // Away from the round corners.
    let list = list.scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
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
pub fn search_field(ui: &mut Ui, area: Rect, id: Id, words: &mut String, t: Language, hint: &str) -> Search {
    let has_words = !words.is_empty();
    let sides = (34, if has_words { HEIGHT as i8 } else { 10 });
    let edit = line_edit(words, hint).id(id).return_key(None);
    let response = write_line(ui, area, sides, false, edit).accessible_name(hint).on_hover_text(t.search_keys());
    Icon::Search.paint(ui.painter(), area.left_center() + vec2(18.0, 0.0), theme::FAINT);
    if has_words {
        let is_cleared = icon_in_a_field(ui, area, Icon::Cross, t.clear()).clicked();
        // Escape does one thing at a time: what is in front of the list stays.
        let is_escaped = |input: &mut InputState| input.consume_key(Modifiers::NONE, Key::Escape);
        if is_cleared || response.lost_focus() && ui.input_mut(is_escaped) {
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

/// Says why a list is empty, unless something else does, and where to go from there. Returns whether someone goes.
pub fn nothing(ui: &mut Ui, text: &str, way_out: Option<&str>) -> bool {
    ui.add_space(14.0);
    ui.vertical_centered(|ui| {
        if !text.is_empty() {
            in_the_middle(ui, theme::body(text));
            ui.add_space(4.0);
        }
        way_out.is_some_and(|label| ui.add(Button::new(label)).clicked())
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
    // No more of them than there is room for: egui does not move for what is larger than the view.
    let around = ((ui.clip_rect().height() - height) / 2.0).clamp(0.0, 2.0 * height);
    let range = top - around..=top + height + around;
    ui.scroll_to_rect(Rect::from_x_y_ranges(ui.max_rect().x_range(), range), None);
}
