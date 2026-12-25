//! What the studio shows: a bar with the tubes, a list, the screen of the game, and what to write under it.

use eframe::egui::{
    Align, Color32, CursorIcon, FontId, Id, Key, KeyboardShortcut, Label, Layout, Modifiers, Popup, Rect, RectAlign,
    RichText, Role, Sense, Shadow, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use eframe::epaint::RectShape;

use super::{Message, Studio, Tab, has_scenes};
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
    /// A dialog is open in front.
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
                let at = pos2(ui.cursor().left() + 2.0, line.center().y);
                let room = left.right() - at.x;
                let state = if self.studio.is_saved() { t.saved() } else { t.saving() };
                caption(ui, theme::strong(&self.studio.project.info().name), at - vec2(0.0, 9.0), room);
                caption(ui, theme::small(state), at + vec2(0.0, 10.0), room);
            });
        });
        let right = Rect::from_min_max(pos2(line.right() - SIDE - room, line.top()), line.max - vec2(SIDE, 0.0));
        within(ui, right, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(self.studio.has_content(), |ui| {
                    if theme::button(ui, Kind::Primary, t.install()).clicked() {
                        self.actions.push(Action::InstallProject);
                    }
                });
                let share = theme::button(ui, Kind::Secondary, t.share());
                Popup::menu(&share).align(RectAlign::BOTTOM_END).gap(4.0).show(|ui| {
                    self.menu_item(ui, t.export_zip(), Action::Choose(Choice::Export));
                    self.menu_item(ui, t.open_folder(), Action::Open(self.studio.folder().to_owned()));
                    ui.separator();
                    self.menu_item(ui, t.details(), Action::Details);
                    self.menu_item(ui, t.notes(), Action::Notes);
                    self.menu_item(ui, t.with_an_agent(), Action::Agent);
                });
            });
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
        let mut area = area.shrink2(vec2(SIDE, GAP + 2.0));
        if self.studio.message.is_some() {
            let height = self.message(ui, area);
            area = area.with_min_y(area.top() + height + GAP);
        }
        if self.studio.is_large {
            self.screen(ui, area);
            return;
        }
        let list = (area.width() * 0.29).clamp(240.0, 350.0);
        let (list, rest) = area.split_left_right_at_x(area.left() + list);
        theme::well(ui.painter(), list);
        within(ui, list, |ui| self.browser(ui));
        self.workspace(ui, rest.with_min_x(rest.left() + GAP));
    }

    /// How the last action went. Returns the height it takes.
    fn message(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let t = self.t;
        let (text, folder) = match &self.studio.message {
            Some(Message::Failed(error)) => (t.error(error), None),
            Some(Message::Refused(problem)) => (t.problem(problem), None),
            Some(Message::Written(path)) => (t.written(path), path.parent()),
            None => return 0.0,
        };
        let button = folder.is_some().then(|| t.open_folder());
        let answer = widgets::message(ui, area, &text, folder.is_none(), button, t.close());
        if answer.is_button_clicked {
            self.actions.extend(folder.map(|folder| Action::Open(folder.to_owned())));
        }
        if answer.is_closed || answer.is_button_clicked {
            self.studio.message = None;
        }
        answer.height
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
        if self.studio.is_large && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.studio.is_large = false;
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

    /// The screen, and what goes under it.
    fn workspace(&mut self, ui: &mut Ui, area: Rect) {
        let section = self.studio.project.documents()[self.studio.current.file].section;
        // The texts that have no scene are often long, and need room.
        let needs_room = self.studio.tab == Tab::Texts && !has_scenes(section);
        let editor = if needs_room { (area.height() * 0.5).max(EDITOR) } else { EDITOR };
        let widest = (area.width() - 2.0 * BEZEL) * 9.0 / 16.0 + 2.0 * BEZEL;
        // Better a little less room for the texts than a screen a little narrower than them.
        let room = area.height() - GAP - editor;
        let height = if widest <= room + EDITOR - SMALLEST_EDITOR { widest } else { room.max(80.0) };
        let (screen, rest) = area.split_top_bottom_at_y((area.top() + height).round());
        self.screen(ui, screen);
        let rest = rest.with_min_y(rest.top() + 8.0);
        match self.studio.tab {
            Tab::Texts => self.editor(ui, rest),
            Tab::Pictures => self.picture_panel(ui, rest),
        }
    }

    /// The simulated screen, as large as it can be. A click enlarges it.
    fn screen(&mut self, ui: &mut Ui, area: Rect) {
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
        let picture = self.studio.stage.picture.as_ref();
        if let Some((_, light)) = picture {
            // The screen lights the case around it.
            let glow = Shadow { offset: [0, 4], blur: 70, spread: 2, color: light.gamma_multiply(0.45) };
            ui.painter().add(glow.as_shape(rect, 20));
        }
        ui.painter().rect_filled(rect, 13, theme::WALL_TOP);
        ui.painter().rect_stroke(rect, 13, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
        if let Some((texture, _)) = picture {
            let size = texture.resolution_vec2();
            let scale = (inner.width() / size.x).min(inner.height() / size.y);
            let place = Rect::from_center_size(inner.center(), size * scale);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().add(RectShape::filled(place, 7, Color32::WHITE).with_texture(texture.id(), uv));
        }
        if let Some(error) = &self.studio.stage.failure {
            let text = RichText::new(self.t.error(error)).color(theme::BAD);
            within(ui, inner.shrink(20.0), |ui| ui.add(Label::new(text).wrap()));
        }
        theme::focus_ring(ui, &response, 13);
        let cursor = if self.studio.is_large { CursorIcon::ZoomOut } else { CursorIcon::ZoomIn };
        if response.on_hover_cursor(cursor).clicked() {
            self.studio.is_large = !self.studio.is_large;
        }
    }

    /// Chooses what the screen shows, at the right of a line. Returns what is left of the line.
    pub(super) fn screen_choice(&mut self, ui: &mut Ui, line: Rect) -> Rect {
        const WIDTH: f32 = 178.0;
        let area = Rect::from_min_max(pos2(line.right() - WIDTH, line.top()), line.max);
        let choices = [(false, self.t.official()), (true, self.t.translation())];
        let chosen = within(ui, area, |ui| choice(ui, area, self.studio.is_translated, &choices));
        self.studio.is_translated = chosen.unwrap_or(self.studio.is_translated);
        line.with_max_x(area.left() - GAP)
    }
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
