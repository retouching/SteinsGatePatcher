//! What the studio shows: a bar with the tubes, a list, the screen of the game, and what to write under it.

use eframe::egui::emath::GuiRounding;
use eframe::egui::{
    Align, Color32, CursorIcon, FontId, Id, Key, KeyboardShortcut, Label, Layout, Modifiers, Rect, RectAlign, RichText,
    Role, ScrollArea, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use eframe::epaint::RectShape;

use super::{Message, Studio, Tab};
use crate::app::Action;
use crate::language::Language;
use crate::meter::Meter;
use crate::system::Choice;
use crate::theme::{self, Kind};
use crate::widgets::{self, Icon, caption, choice, icon_button, within};

/// Height of the bar at the top of the window, and width of the tubes that stand there.
pub const BAR: f32 = 66.0;
pub const GLASS: f32 = 24.0;

const SIDE: f32 = 16.0;
pub(super) const GAP: f32 = 12.0;
/// Room for the texts under the screen, and the least they can do with.
const EDITOR: f32 = 212.0;
const SMALLEST_EDITOR: f32 = 186.0;
/// Edge of the simulated screen.
const BEZEL: f32 = 7.0;
/// Height of a text alone, when its place on the screen is not known.
const BAND: f32 = 120.0;
/// Width of the list: a share of the window, and more when the screen has all it can use.
const LIST: f32 = 0.29;
const LISTS: [f32; 3] = [240.0, 350.0, 560.0];
/// Width that lets someone write under the screen. Without it, the list takes nothing more than its share.
const WRITABLE: f32 = 690.0;
/// Size of the texts to read and to write.
const WRITING: f32 = 16.0;

const NEXT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowDown);
const PREVIOUS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowUp);
const SEARCH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);

pub struct View<'a> {
    pub studio: &'a mut Studio,
    pub t: Language,
    /// The window has settled: the screen will keep its size.
    pub is_settled: bool,
    /// A menu or a dialog is open in front.
    pub is_behind: bool,
    pub actions: Vec<Action>,
}

impl View<'_> {
    /// What stands on both sides of the tubes.
    pub fn bar(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let line = area.with_max_y(area.bottom() - Meter::STAND * GLASS);
        let room = (area.width() - Meter::width(GLASS)) / 2.0 - SIDE - GAP;
        let left = Rect::from_min_max(line.min + vec2(SIDE - 6.0, 0.0), pos2(line.left() + SIDE + room, line.bottom()));
        within(ui, left, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if icon_button(ui, Icon::Back, t.leave()).clicked() {
                    self.actions.push(Action::Leave);
                }
                self.heading(ui, left.with_min_x(ui.cursor().left() - 6.0).shrink2(vec2(0.0, 6.0)));
            });
        });
        let right = Rect::from_min_max(pos2(line.right() - SIDE - room, line.top()), line.max - vec2(SIDE, 0.0));
        within(ui, right, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.studio.is_large {
                    if theme::button(ui, Kind::Secondary, t.reduce()).clicked() {
                        self.reduce();
                    }
                    return;
                }
                ui.add_enabled_ui(self.studio.has_content(), |ui| {
                    if theme::button(ui, Kind::Secondary, t.install()).clicked() {
                        self.actions.push(Action::InstallProject);
                    }
                });
                if theme::button(ui, Kind::Quiet, t.export()).clicked() {
                    self.actions.push(Action::Choose(Choice::Export));
                }
            });
        });
    }

    /// The name of the translation, which opens what concerns all of it.
    fn heading(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let state = if self.studio.is_saved() { t.saved() } else { t.saving() };
        let state = format!("{} · {state}", t.translated(self.studio.share()));
        let heading = widgets::heading(ui, area, &self.studio.project.info().name, &state);
        widgets::menu(&heading, RectAlign::BOTTOM_START, |ui| {
            self.menu_item(ui, t.details(), Action::Details);
            self.menu_item(ui, t.notes(), Action::Notes);
            self.menu_item(ui, t.with_an_agent(), Action::Agent);
            ui.separator();
            self.menu_item(ui, t.open_folder(), Action::Open(self.studio.folder().to_owned()));
        });
    }

    fn menu_item(&mut self, ui: &mut Ui, label: &str, action: Action) {
        if widgets::menu_item(ui, label).clicked() {
            self.actions.push(action);
        }
    }

    pub fn case(&mut self, ui: &mut Ui, area: Rect) {
        if !self.is_behind {
            self.shortcuts(ui);
        }
        let area = area.shrink2(vec2(SIDE, GAP + 2.0));
        let screen = if self.studio.is_large {
            self.screen(ui, area)
        } else {
            let (list, rest) = area.split_left_right_at_x((area.left() + width_of_the_list(area)).round());
            theme::well(ui.painter(), list);
            within(ui, list, |ui| self.browser(ui));
            self.workspace(ui, rest.with_min_x(rest.left() + GAP))
        };
        if self.studio.message.is_some() {
            self.message(ui, screen.shrink(BEZEL + GAP));
        }
    }

    /// How the last action went, over the top of the screen: nothing moves when it comes or leaves.
    fn message(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let ([title, help], folder) = match &self.studio.message {
            Some(Message::Failed(error)) => (t.failure_in_the_studio(error), None),
            Some(Message::NotExported(error)) => (t.export_failure(error), None),
            Some(Message::Refused(problem)) => ([t.problem(problem), String::new()], None),
            Some(Message::Written(path)) => ([t.written(path), String::new()], path.parent()),
            None => return,
        };
        let background = ui.painter().add(Shape::Noop);
        let mut is_closed = !self.is_behind && ui.input(|input| input.key_pressed(Key::Escape));
        let content = Rect::from_min_max(area.min + vec2(14.0, 5.0), pos2(area.right() - 6.0, area.bottom()));
        let bottom = within(ui, content, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                is_closed |= icon_button(ui, Icon::Cross, t.close()).clicked();
                if let Some(folder) = folder
                    && theme::button(ui, Kind::Quiet, t.open_folder()).clicked()
                {
                    self.actions.push(Action::Open(folder.to_owned()));
                    is_closed = true;
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add_space(8.0);
                    ui.add(Label::new(theme::strong(title)).wrap());
                    if !help.is_empty() {
                        ui.add(Label::new(theme::body(help)).wrap());
                    }
                });
            });
            ui.min_rect().bottom()
        });
        let rect = area.with_max_y(bottom + 5.0);
        let (fill, edge) = match folder {
            Some(_) => (theme::CASE_TOP, theme::CASE_EDGE),
            None => (theme::BAD_BACK, theme::BAD.gamma_multiply(0.45)),
        };
        let shadow = ui.visuals().popup_shadow.as_shape(rect, 11);
        let front = RectShape::new(rect, 11, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        ui.painter().set(background, Shape::Vec(vec![shadow.into(), front.into()]));
        if is_closed {
            self.studio.message = None;
            self.studio.takes_focus = true;
        }
    }

    /// Goes back to the texts from the large screen.
    fn reduce(&mut self) {
        self.studio.is_large = false;
        self.studio.takes_focus = true;
    }

    /// The keys that work wherever the keyboard is.
    fn shortcuts(&mut self, ui: &mut Ui) {
        let pressed = |shortcut: &KeyboardShortcut| ui.input_mut(|input| input.consume_shortcut(shortcut));
        for (shortcut, is_forward) in [(NEXT, true), (PREVIOUS, false)] {
            if pressed(&shortcut) {
                match self.studio.tab {
                    Tab::Texts => self.studio.step(is_forward),
                    Tab::Pictures => self.studio.gallery.step(is_forward),
                }
                self.studio.is_away = true;
            }
        }
        if pressed(&SAVE) {
            self.studio.save();
        }
        if pressed(&SEARCH) {
            self.studio.is_choosing = false;
            ui.memory_mut(|memory| memory.request_focus(search_id()));
        }
        // The message leaves first.
        let is_reduced = self.studio.is_large && self.studio.message.is_none();
        if is_reduced && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.reduce();
        }
    }

    /// The column on the left.
    fn browser(&mut self, ui: &mut Ui) {
        let area = ui.max_rect().shrink(8.0);
        let (tabs, rest) = area.split_top_bottom_at_y(area.top() + 36.0);
        let names = [(Tab::Texts, self.t.texts()), (Tab::Pictures, self.t.pictures())];
        if let Some(tab) = within(ui, tabs, |ui| choice(ui, tabs, self.studio.tab, &names)) {
            self.studio.open_tab(tab);
        }
        let rest = rest.with_min_y(rest.top() + 8.0);
        match self.studio.tab {
            Tab::Texts => self.text_browser(ui, rest),
            Tab::Pictures => self.picture_browser(ui, rest),
        }
    }

    /// The screen, and what goes under it. Returns where the screen is.
    fn workspace(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let widest = (area.width() - 2.0 * BEZEL) * 9.0 / 16.0 + 2.0 * BEZEL;
        let room = area.height() - GAP - EDITOR;
        let height = if !self.has_screen() {
            BAND
        } else if widest <= room + EDITOR - SMALLEST_EDITOR {
            // Better a little less room for the texts than a screen a little narrower than them.
            widest
        } else {
            room.max(80.0)
        };
        let (screen, rest) = area.split_top_bottom_at_y((area.top() + height).round());
        let screen = self.screen(ui, screen);
        let rest = rest.with_min_y(rest.top() + 8.0);
        match self.studio.tab {
            Tab::Texts => self.editor(ui, rest),
            Tab::Pictures => self.picture_panel(ui, rest),
        }
        screen
    }

    /// Whether what the game shows is known. Otherwise, there is only a text.
    fn has_screen(&mut self) -> bool {
        self.studio.tab == Tab::Pictures || self.studio.project.has_screen(self.studio.current)
    }

    /// What the game shows. Returns where it is.
    fn screen(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        // In its own part: what it shows must not take the keyboard away from what is under it.
        within(ui, area, |ui| if self.has_screen() { self.simulation(ui, area) } else { self.band(ui, area) })
    }

    /// The font of the game on a dark band: the glossary and the mails have a screen that is not known.
    fn band(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let pixels = ui.pixels_per_point();
        if self.is_settled {
            let side = |length: f32| (length * pixels).round().max(1.0) as usize;
            self.studio.show_on_screen((side(area.width()), side(area.height())));
        }
        ui.painter().rect_filled(area, theme::PANEL, theme::WALL_TOP);
        let stage = &self.studio.stage;
        if let Some(picture) = stage.picture.as_ref().filter(|picture| picture.is_page) {
            let size = picture.texture.resolution_vec2() / pixels;
            let list = ScrollArea::vertical().auto_shrink(false).id_salt(("band", self.studio.current));
            list.show(ui, |ui| {
                let room = vec2(ui.available_width(), size.y.max(area.height()));
                let (room, _) = ui.allocate_exact_size(room, Sense::hover());
                let start = pos2(room.left(), room.center().y - size.y / 2.0).round_to_pixels(pixels);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(picture.texture.id(), Rect::from_min_size(start, size), uv, Color32::WHITE);
            });
        }
        self.failure(ui, area);
        area
    }

    /// Why nothing can be drawn.
    fn failure(&self, ui: &mut Ui, area: Rect) {
        if let Some(error) = &self.studio.stage.failure {
            let text = RichText::new(self.t.error_in_the_studio(error)).color(theme::BAD);
            within(ui, area.shrink(20.0), |ui| ui.add(Label::new(text).wrap()));
        }
    }

    /// The simulated screen, as large as it can be. A click enlarges it.
    fn simulation(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let room = area.shrink(BEZEL).size();
        let width = room.x.min(room.y * 16.0 / 9.0).max(16.0);
        let inner = Rect::from_center_size(area.center(), vec2(width, width * 9.0 / 16.0));
        let rect = inner.expand(BEZEL);
        let pixels = ui.pixels_per_point();
        if self.is_settled {
            let side = |length: f32| (length * pixels).round().max(1.0) as usize;
            self.studio.show_on_screen((side(inner.width()), side(inner.height())));
        }
        let name = if self.studio.is_large { self.t.reduce() } else { self.t.enlarge() };
        let response = ui.interact(rect, ui.scope_id().with("screen"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let picture = self.studio.stage.picture.as_ref().filter(|picture| !picture.is_page);
        if let Some(picture) = picture {
            // The screen lights the case around it.
            let glow = Shadow { offset: [0, 4], blur: 70, spread: 2, color: picture.light.gamma_multiply(0.45) };
            ui.painter().add(glow.as_shape(rect, 20));
        }
        ui.painter().rect_filled(rect, 13, theme::WALL_TOP);
        ui.painter().rect_stroke(rect, 13, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
        if let Some(picture) = picture {
            let texture = &picture.texture;
            let size = texture.resolution_vec2();
            let scale = (inner.width() / size.x).min(inner.height() / size.y);
            let place = Rect::from_center_size(inner.center(), size * scale);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().add(RectShape::filled(place, 7, Color32::WHITE).with_texture(texture.id(), uv));
        }
        self.failure(ui, inner);
        theme::focus_ring(ui, &response, 13);
        let cursor = if self.studio.is_large { CursorIcon::ZoomOut } else { CursorIcon::ZoomIn };
        if response.on_hover_cursor(cursor).clicked() {
            match self.studio.is_large {
                true => self.reduce(),
                false => self.studio.is_large = true,
            }
        }
        rect
    }

    /// Chooses what the screen shows, at the right of a line. Returns what is left of the line.
    pub(super) fn screen_choice(&mut self, ui: &mut Ui, line: Rect) -> Rect {
        const WIDTH: f32 = 178.0;
        /// Room for the name of the text, which comes first.
        const NAME: f32 = 300.0;
        let area = Rect::from_min_max(pos2(line.right() - WIDTH, line.top()), line.max);
        let choices = [(false, self.t.official()), (true, self.t.translation())];
        let chosen = within(ui, area, |ui| choice(ui, area, self.studio.is_translated, &choices));
        self.studio.is_translated = chosen.unwrap_or(self.studio.is_translated);
        let name = if self.has_screen() { self.t.on_screen() } else { self.t.game_font() };
        let font = FontId::proportional(13.0);
        let width = ui.painter().layout_no_wrap(name.into(), font, theme::FAINT).size().x.ceil() + 1.0;
        let rest = line.with_max_x(area.left() - GAP);
        if rest.width() - width < NAME {
            return rest;
        }
        caption(ui, theme::small(name), pos2(rest.right() - width, line.center().y), width);
        rest.with_max_x(rest.right() - width - GAP)
    }
}

/// The list takes its share of the window, then what the screen cannot use because of its shape: the screen
/// and the texts under it have the same sides.
fn width_of_the_list(area: Rect) -> f32 {
    let [smallest, usual, largest] = LISTS;
    let share = (area.width() * LIST).clamp(smallest, usual);
    let height = area.height() - GAP - EDITOR - 2.0 * BEZEL;
    let screen = height * 16.0 / 9.0 + 2.0 * BEZEL;
    if screen < WRITABLE { share } else { (area.width() - GAP - screen).clamp(share, largest) }
}

/// A text to read or to write.
pub(super) fn writing(text: &str) -> RichText {
    RichText::new(text).font(writing_font()).color(theme::TEXT)
}

pub(super) fn writing_font() -> FontId {
    FontId::proportional(WRITING)
}

pub(super) fn search_id() -> Id {
    Id::unique("search")
}
