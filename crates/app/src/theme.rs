//! Colors, fonts and the few controls of the window.

use std::sync::{Arc, OnceLock};

use eframe::egui::style::{ScrollAnimation, ScrollStyle};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Color32, Context, CornerRadius, CursorIcon, Event, FallbackRequest, FontData, FontDefinitions, FontFamily,
    FontId, FontInsert, FontProvider, Id, Key, Painter, Pos2, Rect, Response, RichText, Shape, Stroke, TextStyle, Ui,
    Vec2, pos2, vec2,
};
use egui_system_font_provider::SystemFontProvider;

use crate::button;

/// How long the controls take to change, in seconds.
const MOTION: f32 = 0.12;
/// How long the text cursor blinks after the last thing that someone did, in seconds.
const BLINKING: f64 = 10.0;

/// The wall behind the meter.
pub const WALL_TOP: Color32 = Color32::from_rgb(9, 7, 6);
pub const WALL: Color32 = Color32::from_rgb(20, 15, 12);
/// Top of the case, where the tubes stand.
pub const PLATE_BACK: Color32 = Color32::from_rgb(27, 21, 17);
pub const PLATE: Color32 = Color32::from_rgb(41, 32, 26);
pub const PLATE_EDGE: Color32 = Color32::from_rgb(52, 41, 33);
/// Front of the case.
pub const CASE_EDGE: Color32 = Color32::from_rgb(74, 59, 48);
pub const CASE_TOP: Color32 = Color32::from_rgb(35, 28, 23);
pub const CASE: Color32 = Color32::from_rgb(27, 21, 17);
/// Hollows in the case, where the lists are.
pub const WELL: Color32 = Color32::from_rgb(18, 14, 11);
pub const HOVERED: Color32 = Color32::from_rgb(30, 24, 19);
/// Under what is pressed.
pub const PRESSED: Color32 = Color32::from_rgb(38, 30, 24);
pub const SELECTED: Color32 = Color32::from_rgb(46, 36, 29);
const LIGHTER: Color32 = Color32::from_rgb(60, 48, 39);
pub const LINE: Color32 = Color32::from_rgb(56, 45, 37);
/// Around what has to be found at first sight: a field to write in, the current line of a list.
pub const EDGE: Color32 = Color32::from_rgb(124, 100, 82);

pub const TEXT: Color32 = Color32::from_rgb(244, 234, 224);
pub const SOFT: Color32 = Color32::from_rgb(190, 174, 160);
pub const FAINT: Color32 = Color32::from_rgb(154, 139, 127);
pub const BAD: Color32 = Color32::from_rgb(255, 143, 128);
pub const BAD_BACK: Color32 = Color32::from_rgb(56, 26, 22);
/// Over the window while a dialog is open.
pub const SHADE: Color32 = Color32::from_rgba_premultiplied(9, 6, 5, 205);

/// The light of the tubes, and the action it calls for.
pub const GLOW: Color32 = Color32::from_rgb(255, 112, 28);
pub const CORE: Color32 = Color32::from_rgb(255, 214, 158);
pub const HOT: Color32 = Color32::from_rgb(255, 122, 26);
const HOT_HOVERED: Color32 = Color32::from_rgb(255, 146, 66);
const HOT_PRESSED: Color32 = Color32::from_rgb(226, 100, 14);
const ON_HOT: Color32 = Color32::from_rgb(27, 13, 3);

/// A button at rest, under the mouse and pressed: its box, its edge and its words.
pub const BUTTON: [[Color32; 3]; 3] = [[SELECTED, CASE_EDGE, TEXT], [LIGHTER, EDGE, TEXT], [PRESSED, CASE_EDGE, TEXT]];
pub const MAIN_BUTTON: [[Color32; 3]; 3] =
    [[HOT, HOT, ON_HOT], [HOT_HOVERED, HOT_HOVERED, ON_HOT], [HOT_PRESSED, HOT_PRESSED, ON_HOT]];

/// Roundness of the controls, of the panels, and of the lines that are 8 points inside of a panel.
pub const RADIUS: u8 = 9;
pub const PANEL: u8 = 14;
pub const INSIDE: u8 = PANEL - 8;

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    // The fonts of the other alphabets are looked for on the system, only when a text needs one.
    let system = OnceLock::new();
    ctx.add_font_provider(Arc::new(move |request: &FallbackRequest<'_>| {
        let font = system.get_or_init(SystemFontProvider::new).font_for(request)?;
        Some(with_its_weight(font, request.family))
    }));
    ctx.set_theme(egui::Theme::Dark);
    // A notch of the wheel moves the list of texts by two whole lines.
    ctx.options_mut(|options| {
        options.input_options.line_scroll_speed = 60.0;
        // That of Windows.
        options.input_options.max_double_click_delay = 0.5;
        // A slow press is a click too, as in the other programs.
        options.input_options.max_click_duration = f64::INFINITY;
    });
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(21.0, display())),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::new(15.0, medium())),
            (TextStyle::Small, FontId::proportional(13.0)),
            (TextStyle::Monospace, FontId::proportional(14.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.interact_size.y = button::HEIGHT;
        // The handle is all that tells that a list goes on. It stands in the margin, and moves nothing.
        style.spacing.scroll = ScrollStyle {
            foreground_color: true,
            floating_width: 3.0,
            floating_allocated_width: 0.0,
            bar_outer_margin: -4.0,
            dormant_handle_opacity: 0.4,
            active_handle_opacity: 0.4,
            interact_handle_opacity: 0.7,
            ..ScrollStyle::thin()
        };
        style.interaction.selectable_labels = false;
        style.animation_time = MOTION;

        let visuals = &mut style.visuals;
        visuals.override_text_color = None;
        visuals.weak_text_color = Some(FAINT);
        visuals.panel_fill = CASE;
        visuals.window_fill = CASE_TOP;
        visuals.window_stroke = Stroke::new(1.0, CASE_EDGE);
        visuals.window_corner_radius = CornerRadius::same(16);
        visuals.menu_corner_radius = CornerRadius::same(11);
        visuals.popup_shadow =
            egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(150) };
        visuals.window_shadow =
            egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: Color32::from_black_alpha(170) };
        visuals.extreme_bg_color = WELL;
        visuals.hyperlink_color = TEXT;
        visuals.selection.bg_fill = Color32::from_rgb(122, 58, 14);
        visuals.selection.stroke = Stroke::new(1.5, TEXT);
        visuals.text_cursor.stroke = Stroke::new(2.0, CORE);
        // Under the letters that are not chosen yet, in Japanese for example.
        visuals.ime_composition.active_underline_stroke = Stroke::new(2.0, CORE);
        visuals.ime_composition.inactive_underline_stroke = Stroke::new(2.0, FAINT);
        visuals.interact_cursor = Some(CursorIcon::PointingHand);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, SOFT);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        for (widget, fill, line) in [
            (&mut visuals.widgets.inactive, SELECTED, LINE),
            (&mut visuals.widgets.hovered, LIGHTER, CASE_EDGE),
            (&mut visuals.widgets.active, PRESSED, CASE_EDGE),
            (&mut visuals.widgets.open, LIGHTER, CASE_EDGE),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, line);
            widget.fg_stroke = Stroke::new(1.5, TEXT);
            widget.corner_radius = CornerRadius::same(RADIUS);
            widget.expansion = 0.0;
        }
    });
}

/// Stops what moves without being needed, or starts it again: some people feel sick when things move.
pub fn calm(ctx: &Context, is_wanted: bool) {
    if is_calm(ctx) == is_wanted {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(Id::unique("calm"), is_wanted));
    ctx.all_styles_mut(|style| {
        style.animation_time = if is_wanted { 0.0 } else { MOTION };
        style.scroll_animation = if is_wanted { ScrollAnimation::none() } else { ScrollAnimation::default() };
    });
}

pub fn is_calm(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(Id::unique("calm"))).unwrap_or(false)
}

/// The text cursor stops blinking when nobody has done anything for a while. The window has nothing to draw then.
pub fn rest_the_cursor(ui: &mut Ui) {
    let (now, is_used) = ui.input(|input| (input.time, !input.events.is_empty()));
    let last = ui.data_mut(|data| {
        let last = data.get_temp_mut_or(Id::unique("last event"), now);
        *last = if is_used { now } else { *last };
        *last
    });
    let blinks = !is_calm(ui.ctx()) && now < last + BLINKING;
    if ui.visuals().text_cursor.blink != blinks {
        ui.ctx().all_styles_mut(|style| style.visuals.text_cursor.blink = blinks);
        ui.set_style(ui.ctx().global_style());
    }
}

/// How long a change takes, in seconds.
pub fn time(ctx: &Context, usual: f32) -> f32 {
    if is_calm(ctx) { 0.0 } else { usual }
}

/// Without these colors, the title bar can be as light as its buttons.
#[cfg(windows)]
pub fn paint_title_bar(window: &winit::window::Window) {
    use winit::platform::windows::{Color, WindowExtWindows};

    let color = |color: Color32| Color::from_rgb(color.r(), color.g(), color.b());
    window.set_title_background_color(Some(color(WALL_TOP)));
    window.set_title_text_color(color(TEXT));
    window.set_border_color(Some(color(CASE_EDGE)));
}

/// A font of the system can have all its weights in one file, and it starts with the thinnest.
fn with_its_weight(mut font: FontInsert, family: &FontFamily) -> FontInsert {
    let weight = if *family == display() {
        700
    } else if *family == medium() {
        500
    } else {
        400
    };
    // Otherwise the first weight would be the one of all the families.
    font.name = format!("{} {weight}", font.name);
    font.data.tweak.coords.push(b"wght", weight as f32);
    font
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    for (name, data) in [
        ("text", &include_bytes!("../assets/fonts/RedHatText-Regular.otf")[..]),
        ("medium", include_bytes!("../assets/fonts/RedHatText-Medium.otf")),
        ("display", include_bytes!("../assets/fonts/RedHatDisplay-Bold.otf")),
    ] {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(data)));
    }
    for (family, name) in [
        (FontFamily::Proportional, "text"),
        (FontFamily::Monospace, "text"),
        (medium(), "medium"),
        (display(), "display"),
    ] {
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    fonts
}

pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

/// Whether the mouse presses a control, if it is on it. The hand shows there.
pub fn touch(ui: &Ui, response: &Response) -> Option<bool> {
    let is_pressed = response.is_pointer_button_down_on();
    if !ui.is_enabled() || !is_pressed && !response.hovered() {
        return None;
    }
    if let Some(cursor) = ui.visuals().interact_cursor {
        ui.ctx().set_cursor_icon(cursor);
    }
    Some(is_pressed)
}

/// Background that the mouse gives to a line of a list.
pub fn touched(ui: &Ui, response: &Response, hovered: Color32) -> Option<Color32> {
    touch(ui, response).map(|is_pressed| if is_pressed { PRESSED } else { hovered })
}

/// Outline of the control that the keyboard is on.
pub fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    if has_keyboard(response) {
        let rect = response.rect.expand(2.0);
        ui.painter().rect_stroke(rect, radius + 2, Stroke::new(2.0, HOT), egui::StrokeKind::Outside);
        follow_the_keyboard(ui, response.id, rect);
    }
}

/// The same for a line of a list, which has no room around it.
pub fn focus_ring_inside(ui: &Ui, response: &Response, radius: u8) {
    if has_keyboard(response) {
        ring_inside(ui, response.rect, radius);
        follow_the_keyboard(ui, response.id, response.rect);
    }
}

pub fn ring_inside(ui: &Ui, rect: Rect, radius: u8) {
    ui.painter().rect_stroke(rect, radius, Stroke::new(2.0, HOT), egui::StrokeKind::Inside);
}

/// Whether the player uses the keyboard, and is on this control.
pub fn has_keyboard(response: &Response) -> bool {
    response.has_focus() && is_the_keyboard_used(&response.ctx)
}

/// Whether the keyboard was used last, and not the mouse.
pub fn is_the_keyboard_used(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(keyboard())).unwrap_or(false)
}

/// Brings into view what the keyboard has just come on: egui leaves it where it is.
pub fn follow_the_keyboard(ui: &Ui, id: Id, area: Rect) {
    if ui.data(|data| data.get_temp(place_of_the_keyboard())) != Some(id) {
        ui.data_mut(|data| data.insert_temp(place_of_the_keyboard(), id));
        ui.scroll_to_rect(area, None);
    }
}

/// Whether what a control says can show next to it, for the keyboard. This covers something else: Escape and the mouse
/// take it away until the next key.
pub fn are_words_wanted(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(words_for_the_keyboard())).unwrap_or(false)
}

/// Remembers whether the keyboard was used last. A click gives the focus to a control too, and needs no outline.
pub fn notice_the_keyboard(ctx: &Context) {
    let (is_used, are_wanted) = ctx.input(|input| {
        let is_key =
            |event: &Event| matches!(event, Event::Key { pressed: true, .. } | Event::AccessKitActionRequest(_));
        let is_typing = input.events.iter().any(is_key);
        let is_away = input.key_pressed(Key::Escape) || input.pointer.delta() != Vec2::ZERO;
        ((is_typing || input.pointer.any_pressed()).then_some(is_typing), (is_typing || is_away).then_some(!is_away))
    });
    if let Some(are_wanted) = are_wanted {
        ctx.data_mut(|data| data.insert_temp(words_for_the_keyboard(), are_wanted));
    }
    if let Some(is_used) = is_used {
        ctx.data_mut(|data| {
            data.insert_temp(keyboard(), is_used);
            if !is_used {
                data.remove::<Id>(place_of_the_keyboard());
            }
        });
    }
}

fn keyboard() -> Id {
    Id::unique("keyboard")
}

fn words_for_the_keyboard() -> Id {
    Id::unique("words for the keyboard")
}

/// Where the last control that the keyboard came on leaves its id.
fn place_of_the_keyboard() -> Id {
    Id::unique("place of the keyboard")
}

pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, display())).color(TEXT)
}

/// The title of the window. Large letters look too far apart, but the words must not touch each other. What comes
/// after a number that `runs` stays in its place.
pub fn headline(ui: &Ui, text: &str, size: f32, color: Color32, runs: bool) -> LayoutJob {
    let spacing = if size < 30.0 { [0.0, 0.0] } else { [(-0.03 * size).round(), (-0.03 * size).round() + 2.0] };
    let numbers = if runs { Numbers::EndInPlace } else { Numbers::AsLetters };
    figures(ui, text, &FontId::new(size, display()), color, spacing, numbers)
}

/// Most digits are narrower than a zero. What becomes of the room that they leave.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Numbers {
    /// Nothing is left.
    AsLetters,
    /// It goes before the number: its digits stay together, and what follows does not move when it changes.
    EndInPlace,
    /// It goes around each digit: the numbers of a list are in line.
    InColumns,
}

/// A text with numbers, whose letters and words can be closer than usual.
fn figures(
    ui: &Ui,
    text: &str,
    font: &FontId,
    color: Color32,
    [letters, words]: [f32; 2],
    numbers: Numbers,
) -> LayoutJob {
    let width = |c: char| ui.ctx().fonts_mut(|fonts| fonts.glyph_width(font, c));
    let (zero, mut before) = (width('0'), 0.0);
    let mut job = LayoutJob::default();
    let is_figure = |c: char| numbers != Numbers::AsLetters && c.is_ascii_digit();
    let kind_of = |c: char| (is_figure(c), c.is_whitespace());
    let letters_of: Vec<_> = text.char_indices().collect();
    let is_alone = |c: char| numbers == Numbers::InColumns && is_figure(c);
    for part in letters_of.chunk_by(|a, b| kind_of(a.1) == kind_of(b.1) && !is_alone(a.1)) {
        let (start, first) = part[0];
        let end = part.last().map_or(start, |&(at, c)| at + c.len_utf8());
        let left = if is_figure(first) { part.iter().map(|&(_, c)| zero - width(c)).sum() } else { 0.0 };
        let after = if is_alone(first) { left / 2.0 } else { 0.0 };
        let extra_letter_spacing = if first.is_whitespace() { words } else { letters };
        let format = TextFormat { extra_letter_spacing, ..TextFormat::simple(font.clone(), color) };
        job.append(&text[start..end], before + left - after, format);
        before = after;
    }
    job
}

/// A small number, or a small text with numbers.
pub fn small_figures(ui: &Ui, text: &str, color: Color32) -> LayoutJob {
    figures(ui, text, &FontId::proportional(13.0), color, [0.0, 0.0], Numbers::InColumns)
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(15.0, medium())).color(TEXT)
}

/// A text to read, on lines far enough from each other.
pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).line_height(Some(22.0)).color(SOFT)
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(FAINT)
}

pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    for (corner, color) in
        [(rect.left_top(), top), (rect.right_top(), top), (rect.left_bottom(), bottom), (rect.right_bottom(), bottom)]
    {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(Shape::mesh(mesh));
}

/// A hollow in the case: darker, with its lower edge catching the light.
pub fn well(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, PANEL, WELL);
    painter.rect_stroke(rect, PANEL, Stroke::new(1.0, Color32::from_black_alpha(90)), egui::StrokeKind::Inside);
    let edge = rect.x_range().shrink(PANEL.into());
    painter.hline(edge, rect.bottom() + 0.5, (1.0, Color32::from_rgb(50, 40, 33)));
}

/// A line of lit gas. The width of its glow is an even number: the edges are then as sharp above as below.
pub fn neon(painter: &Painter, start: Pos2, end: Pos2, glow: f32) {
    for (width, color) in [(glow, GLOW.gamma_multiply(0.22)), (glow * 0.5, GLOW.gamma_multiply(0.55)), (2.0, CORE)] {
        painter.rect_filled(Rect::from_two_pos(start, end).expand(width / 2.0), width / 2.0, color);
    }
}

/// A gas-filled gauge: a glass rod where the light goes as far as the value.
pub fn gauge(ui: &mut Ui, size: Vec2, share: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let shown = ui.ctx().animate_value_with_time(response.id, share, time(ui.ctx(), 0.35));
    let painter = ui.painter();
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, Color32::from_rgb(32, 25, 20));
    painter.rect_stroke(rect, radius, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    let inner = rect.shrink2(vec2(radius, 0.0));
    if shown > 0.0 {
        let end = pos2(inner.left() + inner.width() * shown.min(1.0), rect.center().y);
        neon(painter, inner.left_center(), end, rect.height() - 2.0);
    }
    response
}
