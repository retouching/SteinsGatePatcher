//! Colors, fonts and the few controls of the window.

use std::sync::{Arc, OnceLock};

use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Button, Color32, Context, CornerRadius, CursorIcon, FallbackRequest, FocusDirection, FontData,
    FontDefinitions, FontFamily, FontId, FontProvider, Id, Painter, Pos2, Rect, Response, RichText, Shape, Stroke,
    TextStyle, Ui, Vec2, pos2, vec2,
};
use egui_system_font_provider::SystemFontProvider;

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
pub const SELECTED: Color32 = Color32::from_rgb(46, 36, 29);
pub const LINE: Color32 = Color32::from_rgb(56, 45, 37);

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

/// Roundness of the controls, and of the panels.
pub const RADIUS: u8 = 9;
pub const PANEL: u8 = 14;

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    // The fonts of the other alphabets are looked for on the system, only when a text needs one.
    let system = OnceLock::new();
    ctx.add_font_provider(Arc::new(move |request: &FallbackRequest<'_>| {
        system.get_or_init(SystemFontProvider::new).font_for(request)
    }));
    ctx.set_theme(egui::Theme::Dark);
    // A notch of the wheel moves the list of texts by two whole lines.
    ctx.options_mut(|options| options.input_options.line_scroll_speed = 60.0);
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
        style.spacing.button_padding = vec2(14.0, 8.0);
        style.spacing.interact_size.y = 36.0;
        style.spacing.icon_width = 18.0;
        style.spacing.icon_spacing = 9.0;
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.interaction.selectable_labels = false;
        style.animation_time = 0.12;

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
        visuals.selection.stroke = Stroke::new(1.5, HOT);
        visuals.interact_cursor = Some(CursorIcon::PointingHand);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, SOFT);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        for (widget, fill, line) in [
            (&mut visuals.widgets.inactive, SELECTED, LINE),
            (&mut visuals.widgets.hovered, Color32::from_rgb(60, 48, 39), CASE_EDGE),
            (&mut visuals.widgets.active, Color32::from_rgb(38, 30, 24), CASE_EDGE),
            (&mut visuals.widgets.open, Color32::from_rgb(60, 48, 39), CASE_EDGE),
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

/// Stops what moves without being needed: some people feel sick when things move.
pub fn calm(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(Id::unique("calm"), true));
    ctx.all_styles_mut(|style| {
        style.animation_time = 0.0;
        style.scroll_animation = ScrollAnimation::none();
        style.visuals.text_cursor.blink = false;
    });
}

pub fn is_calm(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(Id::unique("calm"))).unwrap_or(false)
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

/// Weight of an action.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one to do next.
    Primary,
    Secondary,
    /// Hardly visible until it is needed.
    Quiet,
}

pub fn button(ui: &mut Ui, kind: Kind, label: impl Into<RichText>) -> Response {
    sized_button(ui, kind, label, vec2(0.0, 36.0))
}

/// Size of the button that does what the page is for.
pub const MAIN: Vec2 = vec2(140.0, 44.0);

/// A button that takes at least some room.
pub fn sized_button(ui: &mut Ui, kind: Kind, label: impl Into<RichText>, size: Vec2) -> Response {
    // A faded orange would be hard to read, and would still call for a click.
    let kind = if kind == Kind::Primary && !ui.is_enabled() { Kind::Secondary } else { kind };
    let response = ui
        .scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            let color = match kind {
                Kind::Primary => ON_HOT,
                Kind::Secondary => TEXT,
                Kind::Quiet => SOFT,
            };
            if kind != Kind::Secondary {
                let fills = match kind {
                    Kind::Primary => [HOT, HOT_HOVERED, HOT_PRESSED],
                    _ => [Color32::TRANSPARENT, SELECTED, WELL],
                };
                for (widget, fill) in
                    [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active].into_iter().zip(fills)
                {
                    widget.weak_bg_fill = fill;
                    widget.bg_stroke = Stroke::NONE;
                }
            }
            // egui would write it like a text.
            let label = label.into().color(color).fallback_text_style(TextStyle::Button);
            ui.add(Button::new(label).min_size(size))
        })
        .inner;
    focus_ring(ui, &response, RADIUS);
    response
}

/// Width that a button takes.
pub fn button_width(ui: &Ui, label: &str) -> f32 {
    let font = TextStyle::Button.resolve(ui.style());
    ui.painter().layout_no_wrap(label.to_owned(), font, TEXT).size().x + 2.0 * ui.spacing().button_padding.x
}

/// Outline of the control that the keyboard is on.
pub fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    if has_keyboard(response) {
        let rect = response.rect.expand(2.0);
        ui.painter().rect_stroke(rect, radius + 2, Stroke::new(2.0, HOT), egui::StrokeKind::Outside);
    }
}

/// The same for a line of a list, which has no room around it.
pub fn focus_ring_inside(ui: &Ui, response: &Response, radius: u8) {
    if has_keyboard(response) {
        ui.painter().rect_stroke(response.rect, radius, Stroke::new(2.0, HOT), egui::StrokeKind::Inside);
    }
}

/// A click gives the focus too, and needs no outline.
fn has_keyboard(response: &Response) -> bool {
    response.focused_via().is_some_and(|direction| direction != FocusDirection::None)
}

pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, display())).color(TEXT)
}

/// The title of the window. Large letters look too far apart, but the words must not touch each other.
pub fn headline(text: &str, size: f32, color: Color32) -> LayoutJob {
    let (letters, words) =
        if size < 30.0 { (0.0, 0.0) } else { ((-0.03 * size).round(), (-0.03 * size).round() + 2.0) };
    let format = |extra_letter_spacing| TextFormat {
        extra_letter_spacing,
        ..TextFormat::simple(FontId::new(size, display()), color)
    };
    let mut job = LayoutJob::default();
    for part in text.split_inclusive(char::is_whitespace) {
        let word = part.trim_end();
        job.append(word, 0.0, format(letters));
        job.append(&part[word.len()..], 0.0, format(words));
    }
    job
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(15.0, medium())).color(TEXT)
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).color(SOFT)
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

/// A line of lit gas.
pub fn neon(painter: &Painter, start: Pos2, end: Pos2, glow: f32) {
    for (width, color) in [(glow, GLOW.gamma_multiply(0.22)), (glow * 0.5, GLOW.gamma_multiply(0.55)), (2.0, CORE)] {
        painter.line_segment([start, end], Stroke::new(width, color));
        painter.circle_filled(start, width / 2.0, color);
        painter.circle_filled(end, width / 2.0, color);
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
