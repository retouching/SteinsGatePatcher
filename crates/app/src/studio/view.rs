//! What the studio shows: a bar with the tubes, a list, the screen of the game, and what to write under it.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::emath::GuiRounding;
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::{
    Align, Area, Color32, CursorIcon, FontId, Frame, Galley, Id, Key, KeyboardShortcut, Label, Layout, Margin,
    Modifiers, Order, Pos2, Rect, RectAlign, Response, Role, ScrollArea, Sense, Shadow, Shape, Stroke, StrokeKind,
    TextEdit, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, WidgetText, pos2, vec2,
};
use eframe::epaint::RectShape;
use sgp_engine::Place;

use super::{Message, Part, Studio, sets};
use crate::app::Action;
use crate::button::{self, Button};
use crate::language::Language;
use crate::meter::Meter;
use crate::system::Choice;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Icon, caption, within, within_color};

/// Height of the bar at the top of the window, and width of the tubes that stand there.
pub const BAR: f32 = 66.0;
pub const GLASS: f32 = 24.0;

const SIDE: f32 = 16.0;
pub(super) const GAP: f32 = 12.0;
/// Width of a message under which its button goes under its words.
const NARROW: f32 = 420.0;
/// Room for the texts under the screen, and the least they can do with.
const EDITOR: f32 = 212.0;
const SMALLEST_EDITOR: f32 = 186.0;
/// The most room that the words of a picture take from it, when it has a lot of them.
const MOST_WORDS: f32 = 0.45;
/// Edge of the simulated screen, and the most light that it gives to the case.
pub(super) const BEZEL: f32 = 7.0;
const BRIGHTEST: f32 = 90.0;
/// Height of a text alone, when its place on the screen is not known: four lines, and what is around them.
const BAND: f32 = 132.0;
/// Width of the list: a share of the window, and more when the screen has all it can use.
const LIST: f32 = 0.29;
const LISTS: [f32; 3] = [240.0, 350.0, 560.0];
/// Width that lets someone write under the screen. Without it, the list takes nothing more than its share.
const WRITABLE: f32 = 690.0;
/// Height of the window under which the list keeps its room for the texts.
const LOW: f32 = 500.0;
/// Size of the texts to read and to write, and height of their lines.
const WRITING: f32 = 16.0;
pub(super) const LINE: f32 = 24.0;

const NEXT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowDown);
const PREVIOUS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowUp);
const SEARCH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const ACCEPT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
const NEXT_PART: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::PageDown);
const PREVIOUS_PART: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::PageUp);

pub struct View<'a> {
    pub studio: &'a mut Studio,
    pub t: Language,
    /// How far the studio is open, from 0 to 1: the screen keeps its size once it is.
    pub way: f32,
    /// A menu or a dialog is open in front.
    pub is_behind: bool,
    pub actions: Vec<Action>,
}

/// What the button of a message does.
enum Answer {
    Open(PathBuf),
    /// Puts back the picture that has left this place.
    PutBack(String),
    Save,
}

impl View<'_> {
    fn is_settled(&self) -> bool {
        self.way == 1.0
    }

    fn is_on_texts(&self) -> bool {
        matches!(self.studio.part, Part::Texts(_))
    }

    /// What stands on both sides of the tubes. They take all the width while the studio opens: nothing shows
    /// over them.
    pub fn bar(&mut self, ui: &mut Ui, area: Rect) {
        within(ui, area, |ui| {
            ui.multiply_opacity(((self.way - 0.96) / 0.04).clamp(0.0, 1.0));
            self.around_the_tubes(ui, area);
        });
    }

    fn around_the_tubes(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let line = area.with_max_y(area.bottom() - Meter::STAND * GLASS);
        let room = (area.width() - Meter::width(GLASS)) / 2.0 - SIDE - GAP;
        let left = Rect::from_min_size(line.min + vec2(SIDE, 0.0), vec2(room, line.height()));
        let across = Layout::left_to_right(Align::Center);
        let back = Button::back(t.translations()).named(t.leave());
        let has_room = back.width(ui) + GAP + self.width_of_the_identity(ui) <= left.width();
        let back = if has_room { back } else { Button::icon(Icon::Back, t.leave()) };
        let (place, rest) = left.split_left_right_at_x(left.left() + back.width(ui));
        // On the large screen, there is another way back. The name does not move.
        if !self.studio.is_large {
            let back = within(ui, place, |ui| ui.with_layout(across, |ui| ui.add(back)).inner);
            if back.clicked() {
                self.actions.push(Action::Leave);
            }
        }
        self.identity(ui, rest.with_min_x(rest.left() + GAP));
        let right = Rect::from_min_max(pos2(line.right() - SIDE - room, line.top()), line.max - vec2(SIDE, 0.0));
        within(ui, right, |ui| {
            ui.with_layout(across, |ui| if self.studio.is_large { self.reduced(ui) } else { self.main_actions(ui) });
        });
    }

    /// The way back from the large screen.
    fn reduced(&mut self, ui: &mut Ui) {
        let t = self.t;
        let help = self.is_on_texts().then(|| t.large_help());
        let reduce = Button::new(t.reduce());
        let reduce = help.map_or(reduce, |help| reduce.help(help));
        let (width, gap) = (reduce.width(ui), ui.spacing().item_spacing.x);
        let words = help.map(|help| theme::small(help).color(theme::SOFT));
        let words = words.map(|words| WidgetText::from(words).into_galley(ui, None, f32::INFINITY, TextStyle::Small));
        let both = |words: &Arc<Galley>| width + GAP + words.size().x + gap;
        if let Some(words) = words.filter(|words| both(words) <= ui.available_width()) {
            button::at_the_end(ui, both(&words));
            ui.add(Label::new(words));
            ui.add_space(GAP);
        } else {
            button::at_the_end(ui, width);
        }
        if ui.add(reduce).clicked() {
            self.reduce();
        }
    }

    /// What concerns all of the translation. The line ends with its installation.
    fn main_actions(&mut self, ui: &mut Ui) {
        let t = self.t;
        let reason =
            (!self.studio.has_content()).then(|| t.nothing_to_install(self.studio.accepted(), self.studio.to_review()));
        let (install, export) = (Button::new(t.install()).unless(reason), Button::new(t.export()));
        let (room, gap) = (ui.available_width(), ui.spacing().item_spacing.x);
        let all = install.width(ui) + gap + export.width(ui) + gap;
        // What does not fit there is in the menu.
        let is_narrow = room < button::HEIGHT + all;
        let end = if is_narrow { install.width(ui) + gap } else { all };
        let more = Button::more(ui, t, room - end);
        button::at_the_end(ui, more.width(ui) + end);
        let more = ui.add(more);
        widgets::menu(&more, t.more_actions(), RectAlign::BOTTOM_END, |ui| {
            if is_narrow {
                self.menu_item(ui, t.export(), Action::Choose(Choice::Export));
                ui.separator();
            }
            self.menu_item(ui, t.details(), Action::Details);
            self.menu_item(ui, t.notes(), Action::Notes);
            self.menu_item(ui, t.with_an_agent(), Action::Agent);
            self.menu_item(ui, t.discord(), Action::Discord);
            ui.separator();
            self.menu_item(ui, t.open_folder(), Action::Open(self.studio.folder().to_owned()));
        });
        if !is_narrow && ui.add(export).clicked() {
            self.actions.push(Action::Choose(Choice::Export));
        }
        if is_one_click(&ui.add(install)) {
            self.actions.push(Action::InstallProject);
        }
    }

    /// Room that the identity can take: what it says of the texts does not change the way back next to it.
    fn width_of_the_identity(&self, ui: &Ui) -> f32 {
        let t = self.t;
        let states = [t.saved(), t.saving(), t.not_saved()].map(|state| format!("{} · {state}", t.translated(1.0)));
        let name = widgets::width_of(ui, theme::strong(&self.studio.project.info().name));
        states.into_iter().map(|state| widgets::width_of(ui, theme::small(state))).fold(name, f32::max)
    }

    /// The name of the translation, how far it is, and whether it is on the disk.
    fn identity(&mut self, ui: &mut Ui, area: Rect) {
        let (name, (state, color)) = (&self.studio.project.info().name, state(self.studio, self.t));
        let line = |y: f32| pos2(area.left(), area.center().y + y);
        let title = caption(ui, theme::strong(name), line(-9.0), area.width());
        widgets::is_a_title(&title, name);
        let all = format!("{} · {state}", self.t.translated(self.studio.share()));
        let words = |words: &str| theme::small(words).color(color);
        if widgets::width_of(ui, words(&all)) <= area.width() {
            caption(ui, words(&all), line(10.0), area.width());
        } else {
            // The tubes tell how far it is. Nothing else tells whether it is saved.
            caption(ui, words(state), line(10.0), area.width()).on_hover_text(all);
        }
    }

    fn menu_item(&mut self, ui: &mut Ui, label: &str, action: Action) {
        if widgets::menu_item(ui, true, label).clicked() {
            self.actions.push(action);
        }
    }

    pub fn case(&mut self, ui: &mut Ui, area: Rect) {
        if !self.is_behind {
            self.shortcuts(ui);
        }
        let area = area.shrink2(vec2(SIDE, GAP + 2.0));
        self.say_what_is_wrong(ui);
        let is_on_videos = self.studio.part == Part::Videos;
        if self.studio.is_large && is_on_videos {
            self.video_page(ui, area);
            return;
        }
        if self.studio.is_large {
            let screen = self.screen(ui, area);
            if self.studio.is_telling() {
                self.message(ui, screen.shrink(BEZEL + GAP));
            }
            return;
        }
        let width = width_of_the_list(area, is_on_videos);
        let (list, rest) = area.split_left_right_at_x((area.left() + width).round());
        theme::well(ui.painter(), list);
        within_color(ui, list, theme::WELL, |ui| self.browser(ui));
        let rest = rest.with_min_x(rest.left() + GAP);
        if is_on_videos { self.video_page(ui, rest) } else { self.workspace(ui, rest) }
    }

    /// Tells what is wrong with the text that was written last, once someone has stopped writing it or has left it.
    fn say_what_is_wrong(&self, ui: &Ui) {
        let (t, studio) = (self.t, &*self.studio);
        let current = if self.is_on_texts() { Some(studio.current) } else { studio.gallery.word };
        let written = studio.typed.filter(|&place| !studio.is_typing() || Some(place) != current);
        let problem = written.and_then(|place| Some((place, studio.project.line(place).problem.as_ref()?)));
        let words = problem.map_or_default(|(place, problem)| match studio.number(place) {
            (1.., _) if Some(place) != current => {
                format!("{} {}{} {}", t.text(), studio.number(place).0, t.colon(), t.problem(problem))
            }
            _ => t.problem(problem),
        });
        widgets::announce(ui, "problem", &words, false);
    }

    /// The words of a message, and what its button does.
    fn words_of(&self, message: &Message) -> ([String; 2], Option<(&'static str, Answer)>) {
        let t = self.t;
        let alone = |title: &str| [title.to_owned(), String::new()];
        match message {
            Message::Failed(error) | Message::Unread(error) => (t.failure_in_the_studio(error), None),
            Message::NotPutBack(name) => {
                let reason = self.studio.refusal_of(name).map(|error| t.error_in_the_studio(error));
                let reason = format!("{} {}", t.only_here(), reason.unwrap_or_default());
                ([t.not_put_back().to_owned(), reason], Some((t.try_again(), Answer::PutBack(name.clone()))))
            }
            Message::NotSaved => {
                let reason = self.studio.unsaved.as_ref().map(|error| t.error_in_the_studio(error));
                let reason = reason.unwrap_or_default();
                ([t.not_saved_title().to_owned(), reason], Some((t.try_again(), Answer::Save)))
            }
            Message::NotExported(error) => (t.export_failure(error), None),
            Message::Refused { problem, .. } => (alone(&t.problem(problem)), None),
            Message::TooManyPictures => (alone(t.one_picture()), None),
            Message::NoChooser => ([t.no_chooser(), t.no_chooser_help()].map(str::to_owned), None),
            Message::Written(path) => {
                let folder = path.parent().unwrap_or(path).to_owned();
                (alone(&t.written(path, self.studio.folder())), Some((t.open_folder(), Answer::Open(folder))))
            }
        }
    }

    /// How the last action went, or why nothing is on the screen. It stands over the top of the screen: nothing moves
    /// when it comes or leaves.
    fn message(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let is_bad = !matches!(self.studio.message, Some(Message::Written(_)));
        let ([title, help], mut answer) = match (&self.studio.message, self.studio.failure()) {
            (Some(message), _) => self.words_of(message),
            (None, Some(error)) => (t.failure_in_the_studio(error), None),
            (None, None) => return,
        };
        let said = if help.is_empty() { title.clone() } else { format!("{title}. {help}") };
        widgets::announce(ui, &format!("message {}", self.studio.told), &said, is_bad);
        let background = ui.painter().add(Shape::Noop);
        let mut is_closed = !self.is_behind && ui.input(|input| input.key_pressed(Key::Escape));
        let margin = Margin { left: 14, right: 6, top: 5, bottom: 5 };
        let mut wanted = None;
        let mut offer = |ui: &mut Ui, answer: &mut Option<(&str, Answer)>| {
            if let Some((label, answer)) = answer.take()
                && is_one_click(&ui.add(Button::new(label)))
            {
                wanted = Some(answer);
            }
        };
        let content = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            // The title, its button and the cross, then the rest on all the width.
            let line = vec2(ui.available_width(), button::HEIGHT);
            ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Min), |ui| {
                let gap = ui.spacing().item_spacing.x;
                let is_wide = area.width() >= NARROW;
                let next = answer.as_ref().filter(|_| is_wide);
                let next = next.map_or(0.0, |(label, _)| Button::new(label).width(ui) + gap);
                let room = vec2(ui.available_width() - next - button::HEIGHT - gap, button::HEIGHT);
                ui.allocate_ui_with_layout(room, Layout::top_down(Align::Min), |ui| {
                    ui.set_min_width(room.x);
                    ui.add_space(8.0);
                    ui.add(Label::new(theme::strong(title)).wrap());
                });
                if is_wide {
                    offer(ui, &mut answer);
                }
                is_closed |= ui.add(Button::icon(Icon::Cross, t.close())).clicked();
            });
            ui.set_max_width(ui.available_width() - 8.0);
            if !help.is_empty() {
                ui.add(Label::new(theme::body(help)).wrap());
                ui.add_space(3.0);
            }
            if answer.is_some() {
                offer(ui, &mut answer);
                ui.add_space(3.0);
            }
        };
        // The clicks on it are not for what is under it.
        let builder = UiBuilder::new().max_rect(area).sense(Sense::CLICK);
        let whole = ui.scope_builder(builder, |ui| Frame::new().inner_margin(margin).show(ui, content));
        let rect = area.with_max_y(whole.response.rect.bottom());
        let (fill, edge) = match is_bad {
            false => (theme::CASE_TOP, theme::CASE_EDGE),
            true => (theme::BAD_BACK, theme::BAD.gamma_multiply(0.45)),
        };
        let shadow = ui.visuals().popup_shadow.as_shape(rect, 11);
        let front = RectShape::new(rect, 11, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        ui.painter().set(background, Shape::Vec(vec![shadow.into(), front.into()]));
        if !is_closed && wanted.is_none() {
            return;
        }
        match wanted {
            Some(Answer::PutBack(name)) => self.studio.put_back(&name),
            Some(Answer::Save) => self.studio.save_and_tell(),
            Some(Answer::Open(folder)) => {
                self.actions.push(Action::Open(folder));
                self.studio.close_message();
            }
            None => self.studio.close_message(),
        }
        // The button is still there for one more try.
        self.studio.takes_focus = self.studio.message.is_none() || ui.input(|input| input.pointer.any_click());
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
                match self.studio.part {
                    Part::Texts(_) => self.studio.step(is_forward),
                    Part::Pictures => self.studio.gallery.step(is_forward),
                    Part::Videos if self.studio.videos.is_choosing => self.studio.videos.step(is_forward),
                    Part::Videos => self.step_line(ui, is_forward),
                }
                self.studio.is_away = true;
            }
        }
        for (shortcut, is_forward) in [(NEXT_PART, true), (PREVIOUS_PART, false)] {
            if pressed(&shortcut) {
                self.studio.is_large = false;
                self.studio.step_part(is_forward);
            }
        }
        if pressed(&SAVE) {
            self.studio.save_and_tell();
        }
        if self.is_on_texts() && pressed(&ACCEPT) {
            self.studio.accept();
        }
        if pressed(&SEARCH) {
            // The list is not on the large screen.
            self.studio.is_large = false;
            (self.studio.takes_focus, self.studio.is_list_waiting) = (false, false);
            if self.studio.part == Part::Videos {
                // The lines of a video have no search.
                self.studio.videos.is_choosing = true;
            }
            self.studio.take_the_search(ui);
        }
        if self.studio.part == Part::Videos {
            self.video_shortcuts(ui);
        }
        // The message leaves first.
        if !self.studio.is_telling() && ui.input(|input| input.key_pressed(Key::Escape)) {
            if self.studio.is_large {
                self.reduce();
            } else if self.is_on_texts() && self.studio.is_choosing {
                self.studio.stop_choosing();
                ui.data_mut(|data| data.insert_temp(sets::way_back(), true));
            }
        }
    }

    /// The column on the left.
    fn browser(&mut self, ui: &mut Ui) {
        let area = ui.max_rect().shrink(8.0);
        let (keys, rest) = area.split_top_bottom_at_y(area.top() + self.height_of_the_parts(ui));
        self.parts(ui, keys);
        let rest = rest.with_min_y(rest.top() + 8.0);
        // In the middle of the margin.
        ui.spacing_mut().scroll.bar_outer_margin = -5.5;
        match self.studio.part {
            Part::Texts(_) => self.text_browser(ui, rest),
            Part::Pictures => self.picture_browser(ui, rest),
            Part::Videos => self.video_browser(ui, rest),
        }
    }

    /// The screen, and what goes under it.
    fn workspace(&mut self, ui: &mut Ui, area: Rect) {
        let widest = (area.width() - 2.0 * BEZEL) / self.shape_of_the_screen() + 2.0 * BEZEL;
        let height = if !self.studio.has_screen() {
            BAND
        } else if self.is_on_texts() {
            let room = area.height() - GAP - EDITOR;
            // Better a little less room for the texts than a screen a little narrower than them.
            if widest <= room + EDITOR - SMALLEST_EDITOR { widest } else { room.max(80.0) }
        } else {
            let most = (area.height() * MOST_WORDS).max(SMALLEST_EDITOR);
            let words = self.height_of_the_words().clamp(SMALLEST_EDITOR, most);
            widest.min(area.height() - GAP - words).max(80.0)
        };
        let (screen, rest) = area.split_top_bottom_at_y((area.top() + height).round());
        let screen = self.screen(ui, screen);
        self.messages(ui, Rect::from_x_y_ranges(area.x_range(), screen.y_range()).shrink(BEZEL + GAP));
        let rest = rest.with_min_y(rest.top() + 8.0);
        match self.studio.part {
            Part::Texts(_) => self.editor(ui, rest),
            Part::Pictures => self.picture_panel(ui, rest),
            Part::Videos => {}
        }
    }

    /// Before what follows the screen for the keyboard, and over it for the eye: the screen of a low window is too narrow
    /// for words.
    pub(super) fn messages(&mut self, ui: &Ui, place: Rect) {
        if self.studio.is_telling() {
            let front = Area::new(Id::unique("message")).order(Order::Middle).fixed_pos(place.min).constrain(false);
            let front = front.accessibility_parent(ui.unique_id());
            front.show(ui.ctx(), |ui| within(ui, place, |ui| self.message(ui, place)));
        }
    }

    /// Width of the screen compared with its height: that of the game, or that of a picture.
    fn shape_of_the_screen(&mut self) -> f32 {
        let size = if self.is_on_texts() { None } else { self.studio.gallery.size(&self.studio.project) };
        // Around a picture as thin as a line, the screen is still a screen.
        size.map_or(16.0 / 9.0, |(width, height)| (width as f32 / height.max(1) as f32).clamp(0.5, 4.0))
    }

    /// What the game shows. Returns where it is.
    fn screen(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        // In its own part: what it shows must not take the keyboard away from what is under it.
        let has_screen = self.studio.has_screen();
        within(ui, area, |ui| if has_screen { self.simulation(ui, area) } else { self.band(ui, area) })
    }

    /// The font of the game on a dark band, for a text that no screen shows.
    fn band(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let pixels = ui.pixels_per_point();
        // Away from the round corners.
        let inside = area.shrink2(vec2(3.0, 6.0));
        if self.is_settled() {
            let side = |length: f32| (length * pixels).round().max(1.0) as usize;
            self.studio.show_on_screen((side(inside.width()), side(inside.height())));
        }
        ui.painter().rect_filled(area, theme::PANEL, theme::WALL_TOP);
        let stage = &self.studio.stage;
        if let Some(picture) = stage.picture.as_ref().filter(|picture| picture.is_page && stage.failure.is_none()) {
            let size = picture.texture.resolution_vec2() / pixels;
            // What is longer than the band can take the keyboard, to go down in it.
            let long = (size.y > inside.height() + 1.0).then(|| {
                let long = ui.interact(area, ui.scope_id().with("band"), Sense::focusable_noninteractive());
                long.widget_info(|| WidgetInfo::labeled(Role::ScrollView, true, self.t.game_font()));
                long
            });
            let list = ScrollArea::vertical().auto_shrink(false).id_salt(("band", self.studio.current));
            let list = list.scroll_bar_rect(area.shrink2(vec2(0.0, 9.0)));
            within_color(ui, inside, theme::WALL_TOP, |ui| {
                ui.spacing_mut().scroll.bar_outer_margin = 4.0;
                list.show(ui, |ui| {
                    if long.as_ref().is_some_and(Response::has_focus) {
                        widgets::scroll_by_keys(ui);
                    }
                    let room = vec2(ui.available_width(), size.y.max(inside.height()));
                    let (room, _) = ui.allocate_exact_size(room, Sense::hover());
                    let start = pos2(room.left(), room.center().y - size.y / 2.0).round_to_pixels(pixels);
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(picture.texture.id(), Rect::from_min_size(start, size), uv, Color32::WHITE);
                })
            });
            if let Some(long) = long {
                theme::focus_ring_inside(ui, &long, theme::PANEL);
            }
        }
        area
    }

    /// The simulated screen, as large as it can be. A click on a text of a menu goes to it, and a click elsewhere
    /// enlarges the screen.
    fn simulation(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let (room, shape) = (area.shrink(BEZEL).size(), self.shape_of_the_screen());
        let width = room.x.min(room.y * shape).max(16.0);
        let inner = Rect::from_center_size(area.center(), vec2(width, width / shape));
        let rect = inner.expand(BEZEL);
        let pixels = ui.pixels_per_point();
        if self.is_settled() {
            let side = |length: f32| (length * pixels).round().max(1.0) as usize;
            self.studio.show_on_screen((side(inner.width()), side(inner.height())));
        }
        let name = if self.studio.is_large { self.t.reduce() } else { self.t.enlarge() };
        let response = ui.interact(rect, ui.scope_id().with("screen"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let stage = &self.studio.stage;
        // Over the picture of another text, what went wrong could not be read.
        let picture = stage.picture.as_ref().filter(|picture| !picture.is_page && stage.failure.is_none());
        if let Some(picture) = picture {
            // The screen lights the case around it. A white picture must not drown the texts that are there.
            let [red, green, blue, _] = picture.light.to_array();
            let strength = 0.45 * (BRIGHTEST / f32::from(red.max(green).max(blue)).max(1.0)).min(1.0);
            let glow = Shadow { offset: [0, 4], blur: 70, spread: 2, color: picture.light.gamma_multiply(strength) };
            ui.painter().add(glow.as_shape(rect, 20));
        }
        ui.painter().rect_filled(rect, 13, theme::WALL_TOP);
        ui.painter().rect_stroke(rect, 13, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
        let mut pointed = None;
        if let Some(picture) = picture {
            let texture = &picture.texture;
            let size = texture.resolution_vec2();
            let scale = (inner.width() / size.x).min(inner.height() / size.y);
            let place = Rect::from_center_size(inner.center(), size * scale);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            // A picture of another shape keeps its corners.
            let radius = if place.contains_rect(inner.shrink(1.0)) { 7 } else { 0 };
            ui.painter().add(RectShape::filled(place, radius, Color32::WHITE).with_texture(texture.id(), uv));
            let current = if self.is_on_texts() { Some(self.studio.current) } else { self.studio.gallery.word };
            pointed = outline_the_texts(ui, &response, place, &picture.spots, current);
        }
        theme::focus_ring(ui, &response, 13);
        let cursor = match (pointed, self.studio.is_large) {
            (Some(_), _) => CursorIcon::PointingHand,
            (None, true) => CursorIcon::ZoomOut,
            (None, false) => CursorIcon::ZoomIn,
        };
        if is_one_click(&response.on_hover_cursor(cursor)) {
            match self.studio.is_large {
                true => self.reduce(),
                false => self.studio.is_large = pointed.is_none(),
            }
            if let Some(text) = pointed {
                self.studio.go_to(text);
            }
        }
        rect
    }

    /// Chooses what the screen shows, at the right of a line. Returns what is left of the line.
    pub(super) fn screen_choice(&mut self, ui: &mut Ui, line: Rect) -> Rect {
        /// Room for the name of the text, which comes first, then for this name and the number of the screen.
        const NAME: [f32; 2] = [200.0, 400.0];
        let choices = [(false, self.t.official()), (true, self.t.translation())];
        let area = line.with_min_x(line.right() - widgets::width_of_a_choice(ui, &choices));
        let about = if self.studio.has_screen() { self.t.on_screen() } else { self.t.game_font() };
        // The light of the screen falls there: a faint text would not be read.
        let name = theme::small(format!("{about}{}", self.t.colon())).color(theme::SOFT);
        let width = widgets::width_of(ui, name.clone()).ceil() + 1.0;
        let rest = line.with_max_x(area.left() - GAP);
        let has_room = rest.width() - width >= NAME[usize::from(self.has_a_screen_number())];
        let rest = if has_room {
            caption(ui, name, pos2(rest.right() - width, line.center().y), width);
            rest.with_max_x(rest.right() - width - 2.0 * GAP)
        } else {
            rest
        };
        // The keyboard goes through them from the left to the right.
        let rest = self.screen_number(ui, rest);
        let chosen = within(ui, area, |ui| {
            if !has_room {
                let whole = ui.interact(area, ui.scope_id().with("what the choice is"), Sense::hover());
                whole.on_hover_text(about);
            }
            widgets::choice(ui, area, about, self.studio.is_translated, &choices)
        });
        self.studio.is_translated = chosen.unwrap_or(self.studio.is_translated);
        rest
    }

    /// Whether the text is on one of the screens of a menu. When each text has its own screen, both have the same
    /// number.
    fn has_a_screen_number(&self) -> bool {
        let count = self.studio.screens();
        self.is_on_texts() && count > 1 && count != self.studio.number(self.studio.current).1
    }

    /// Goes from a screen of a menu to the others, at the right of a line. Returns what is left of the line.
    fn screen_number(&mut self, ui: &mut Ui, line: Rect) -> Rect {
        /// Widths of the line under which the arrows stand alone, then without the word that names the number.
        const NARROW: [f32; 2] = [300.0, 380.0];
        if !self.has_a_screen_number() {
            return line;
        }
        let count = self.studio.screens();
        let name = if line.width() < NARROW[1] { String::new() } else { format!("{} ", self.t.screen()) };
        let words = |number: usize| format!("{name}{} / {}", self.t.number(number), self.t.number(count));
        let number = theme::small_figures(ui, &words(self.studio.screen + 1), theme::SOFT);
        // The arrows stay where they are when the number has one more digit.
        let widest = ui.painter().layout_job(theme::small_figures(ui, &words(count), theme::SOFT)).size().x.ceil();
        let room = if line.width() < NARROW[0] { 4.0 } else { widest + 2.0 * GAP };
        let place = |right: f32| {
            Rect::from_center_size(pos2(right - button::HEIGHT / 2.0, line.center().y), Vec2::splat(button::HEIGHT))
        };
        let next = place(line.right());
        let previous = place(next.left() - room);
        if room > GAP {
            let width = ui.painter().layout_job(number.clone()).size().x;
            let middle = (previous.right() + next.left()) / 2.0;
            caption(ui, number, pos2(middle - width / 2.0, line.center().y), width + 1.0);
        }
        let arrows =
            [(previous, Icon::Left, self.t.previous_screen(), false), (next, Icon::Right, self.t.next_screen(), true)];
        for (place, icon, name, is_forward) in arrows {
            if within(ui, place, |ui| ui.add(Button::icon(icon, name))).clicked() {
                self.studio.turn(is_forward);
                // The mouse goes back to the texts. The keyboard stays there, to go on.
                self.studio.takes_focus = ui.input(|input| input.pointer.any_click());
            }
        }
        line.with_max_x(previous.left() - GAP)
    }
}

/// Outlines the current text on the screen, and those that can be clicked while the mouse is there. Returns the one
/// under the mouse.
fn outline_the_texts(
    ui: &Ui,
    screen: &Response,
    picture: Rect,
    spots: &[(Place, Rect)],
    current: Option<Place>,
) -> Option<Place> {
    let mouse = screen.interact_pointer_pos().or(screen.hover_pos());
    let pointed = mouse.and_then(|mouse| text_at(mouse, picture, spots));
    let at = |spot: &Rect| around(picture, spot);
    for (text, spot) in spots {
        let (is_current, is_pointed) = (Some(*text) == current, Some(*text) == pointed);
        let (width, strength) = match (is_current, is_pointed) {
            (true, _) => (2.0, 1.0),
            (false, true) => (1.5, 0.9),
            (false, false) if mouse.is_some() => (1.0, 0.45),
            (false, false) => continue,
        };
        let fill = if is_pointed { theme::HOT.gamma_multiply(0.18) } else { Color32::TRANSPARENT };
        // Orange alone is lost on the white screens of the phone.
        let shade = Stroke::new(width + 1.5, theme::WELL.gamma_multiply(strength));
        ui.painter().rect_stroke(at(spot), 4, shade, StrokeKind::Outside);
        let edge = Stroke::new(width, theme::HOT.gamma_multiply(strength));
        ui.painter().rect(at(spot), 4, fill, edge, StrokeKind::Outside);
    }
    pointed
}

/// The place of a text on the screen.
fn exact(picture: Rect, spot: &Rect) -> Rect {
    let [min, max] = [spot.min, spot.max].map(|corner| picture.lerp_inside(corner.to_vec2()));
    Rect::from_min_max(min, max)
}

/// The same, with some room for the mouse.
fn around(picture: Rect, spot: &Rect) -> Rect {
    exact(picture, spot).expand2(vec2(5.0, 3.0)).intersect(picture)
}

/// The text under the mouse. The room around a text covers its neighbors on a small screen: the closest one comes
/// first, then the smallest one if some are over others.
fn text_at(mouse: Pos2, picture: Rect, spots: &[(Place, Rect)]) -> Option<Place> {
    let under = spots.iter().filter(|(_, spot)| around(picture, spot).contains(mouse));
    let away = |spot: &Rect| exact(picture, spot).distance_sq_to_pos(mouse);
    let order = |a: &Rect, b: &Rect| away(a).total_cmp(&away(b)).then(a.area().total_cmp(&b.area()));
    under.min_by(|(_, a), (_, b)| order(a, b)).map(|&(text, _)| text)
}

/// In a low window, what is around the lists takes less room.
pub(super) fn is_low(ui: &Ui) -> bool {
    ui.ctx().content_rect().height() < LOW
}

/// The list takes its share of the window, then what the screen cannot use because of its shape: the screen
/// and the texts under it have the same sides. The sound of a video can use all the width that there is.
fn width_of_the_list(area: Rect, is_on_videos: bool) -> f32 {
    let [smallest, usual, largest] = LISTS;
    let share = (area.width() * LIST).clamp(smallest, usual);
    let height = area.height() - GAP - EDITOR - 2.0 * BEZEL;
    let screen = height * 16.0 / 9.0 + 2.0 * BEZEL;
    if is_on_videos || screen < WRITABLE { share } else { (area.width() - GAP - screen).clamp(share, largest) }
}

/// Whether what was typed is on the disk, in words.
pub fn state(studio: &Studio, t: Language) -> (&'static str, Color32) {
    if studio.unsaved.is_some() {
        (t.not_saved(), theme::BAD)
    } else if studio.is_saved() {
        (t.saved(), theme::FAINT)
    } else {
        (t.saving(), theme::FAINT)
    }
}

/// A text to read or to write. An empty one has the height of a line all the same.
pub(super) fn writing(text: &str, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (part, is_a_tag) in parts_of(text) {
        // The words come first: they are what is translated.
        let color = if is_a_tag { theme::FAINT } else { color };
        job.append(part, 0.0, TextFormat { line_height: Some(LINE), ..TextFormat::simple(writing_font(), color) });
    }
    job
}

pub(super) fn writing_font() -> FontId {
    FontId::proportional(WRITING)
}

/// The words of a text and its tags, and whether each part is one. Two braces stand for one that shows.
fn parts_of(text: &str) -> Vec<(&str, bool)> {
    let (mut parts, mut words, mut at) = (Vec::new(), 0, 0);
    while let Some(brace) = text[at..].find('{').map(|found| at + found) {
        if text[brace..].starts_with("{{") {
            at = brace + 2;
            continue;
        }
        let Some(end) = text[brace..].find('}').map(|found| brace + found + 1) else { break };
        parts.extend([(&text[words..brace], false), (&text[brace..end], true)]);
        (words, at) = (end, end);
    }
    parts.push((&text[words..], false));
    parts.retain(|(part, _)| !part.is_empty() || text.is_empty());
    parts
}

/// The letters of a text that someone writes.
pub(super) fn written(ui: &Ui, text: &str, width: f32) -> Arc<Galley> {
    let mut job = writing(text, theme::TEXT);
    job.wrap.max_width = width;
    ui.painter().layout_job(job)
}

impl Studio {
    /// Gives the keyboard to the search, with its words selected: what is typed takes their place.
    fn take_the_search(&self, ui: &Ui) {
        let words = match self.part {
            Part::Texts(_) => &self.words,
            Part::Pictures => &self.gallery.search,
            Part::Videos => &self.videos.search,
        };
        let end = CCursor::new(words.chars().count());
        let mut state = TextEdit::load_state(ui.ctx(), search_id()).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::default(), end)));
        state.store(ui.ctx(), search_id());
        ui.memory_mut(|memory| memory.request_focus(search_id()));
    }
}

pub(super) fn search_id() -> Id {
    Id::unique("search")
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Rect, pos2, vec2};
    use sgp_engine::Place;

    use super::{parts_of, text_at};

    /// Lines of a menu, in a small window: the room around one of them covers a part of the next ones.
    #[test]
    fn the_mouse_finds_the_closest_text() {
        let picture = Rect::from_min_size(pos2(100.0, 50.0), vec2(320.0, 180.0));
        let line = |line: usize, width: f32| {
            let top = 0.1 + 0.04 * line as f32;
            (Place { file: 0, line }, Rect::from_min_size(pos2(0.1, top), vec2(width, 0.03)))
        };
        // The second one is narrower than its neighbors, and the last one is all around.
        let mut spots = vec![line(0, 0.5), line(1, 0.1), line(2, 0.5)];
        spots.push((Place { file: 0, line: 3 }, Rect::from_min_size(pos2(0.05, 0.05), vec2(0.9, 0.5))));
        for (place, spot) in &spots[..3] {
            assert_eq!(text_at(picture.lerp_inside(spot.center().to_vec2()), picture, &spots), Some(*place));
        }
        // Above the second one, still on the first.
        assert_eq!(text_at(picture.lerp_inside(vec2(0.12, 0.128)), picture, &spots), Some(spots[0].0));
        assert_eq!(text_at(picture.lerp_inside(vec2(0.8, 0.4)), picture, &spots), Some(spots[3].0));
        assert_eq!(text_at(picture.lerp_inside(vec2(0.8, 0.8)), picture, &spots), None);
    }

    #[test]
    fn the_tags_are_apart_from_the_words() {
        assert_eq!(
            parts_of("See {tip}this{/tip}, {{ or {glyph 10}"),
            [
                ("See ", false),
                ("{tip}", true),
                ("this", false),
                ("{/tip}", true),
                (", {{ or ", false),
                ("{glyph 10}", true)
            ]
        );
        assert_eq!(parts_of("a {broken"), [("a {broken", false)]);
        assert_eq!(parts_of(""), [("", false)]);
    }
}
