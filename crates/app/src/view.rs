//! What the window shows.

use std::path::Path;

use eframe::egui::{
    Align, Align2, Color32, FontId, Frame, Id, Key, Label, LayerId, Layout, Order, Popup, Rect, RectAlign, Response,
    RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, WidgetInfo, WidgetText, lerp,
    pos2, vec2,
};
use sgp_engine::{Error, Info, Location, Report, State};

use crate::app::{Action, App, Notice, is_same};
use crate::dialogs;
use crate::language::{self, Language};
use crate::meter::Meter;
use crate::studio::{self, Studio};
use crate::system::{self, Choice};
use crate::task::{Found, Job};
use crate::theme::{self, Kind};
use crate::widgets::{self, INSET, Icon, case_front, lamp, page, within};

/// Room on the sides of the window.
const SIDE: f32 = 24.0;
/// Width from which the content stops growing with the window.
const WIDEST: f32 = 1400.0;
/// Width under which the titles are smaller.
const NARROW: f32 = 850.0;
const FOOTER: f32 = 48.0;
/// Width of the list of translations, height of its title and of its lines.
const LIST: f32 = 290.0;
const HEADER: f32 = 56.0;
const ROW: f32 = 54.0;
const ROW_GAP: f32 = 2.0;
/// Room for the button that closes a message, after its title.
const CROSS: f32 = 48.0;
/// Height that is enough for a translation. What the window has left goes to the tubes.
const ENOUGH: f32 = 384.0;
const LATEST_VERSION: &str = "https://github.com/retouching/SteinsGatePatcher/releases/latest";

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        let window = ui.max_rect();
        // Between the two, the front of the case rises or goes down, and the tubes with it.
        let is_in_studio = self.is_in_studio && self.studio.is_some();
        let way = ui.ctx().animate_bool_with_time_and_easing(
            Id::unique("studio"),
            is_in_studio,
            theme::time(ui.ctx(), 0.3),
            eframe::emath::easing::cubic_in_out,
        );
        let glass = Meter::glass(content(window).width(), window.height() * 0.36);
        let height = (window.height() - self.height_of_the_case(content(window))).max(Meter::height(glass));
        let height = lerp(height..=studio::BAR, way);
        let glass = lerp(glass..=studio::GLASS, way);
        let (wall, case) = window.split_top_bottom_at_y((window.top() + height).round());
        case_front(ui, case);
        theme::vertical_gradient(ui.painter(), wall, theme::WALL_TOP, theme::WALL);
        // The tubes leave the light to a dialog.
        let is_weak = self.dialog.is_some() || self.is_incomplete() && !is_in_studio;
        let reading = self.reading();
        self.meter.show(ui.painter(), wall, glass, reading, is_weak);
        self.meter.light_the_case(ui.painter(), case, glass);
        if let Some((_, share)) = self.work().filter(|(_, share)| *share > 0.0) {
            // The light runs along the edge of the case as the work goes on.
            theme::neon(ui.painter(), case.left_top(), pos2(case.left() + case.width() * share, case.top()), 7.0);
        }

        let t = self.language;
        // Escape closes what is in front, one thing at a time.
        let is_behind = self.dialog.is_some() || Popup::is_any_open(ui.ctx());
        let mut actions = if let Some(studio) = self.open_studio() {
            let mut view = studio::View { studio, t, is_settled: way == 1.0, is_behind, actions: Vec::new() };
            view.bar(ui, wall);
            view.case(ui, case);
            view.actions
        } else {
            let mut view = View { app: self, t, window, glass, is_behind, actions: Vec::new() };
            view.case(ui, content(case));
            view.actions
        };
        if !is_behind {
            self.give_back_the_keyboard(ui.ctx());
        }
        if let Some(mut dialog) = self.dialog.take() {
            let report = self.selected.as_ref().and_then(|selected| self.report(selected));
            let problems = report.and_then(|report| report.as_ref().ok()).map_or(&[][..], |report| &report.problems);
            let folder = self.studio.as_ref().map(Studio::folder);
            if dialogs::show(ui, t, &mut dialog, problems, folder, &mut actions) {
                self.dialog = Some(dialog);
            }
        }
        if !is_in_studio && ui.input(|input| !input.raw.hovered_files.is_empty()) {
            drop_here(ui, t);
        }
        for action in actions {
            self.act(ui.ctx(), action);
            // The result shows in the next picture.
            ui.ctx().request_repaint();
        }
    }

    /// Height of what is under the tubes, if the window has it.
    fn height_of_the_case(&self, area: Rect) -> f32 {
        let list = HEADER + self.translations().len() as f32 * (ROW + ROW_GAP) + 8.0;
        Status::of(area).height + list.max(ENOUGH) + FOOTER
    }
}

/// Shown while another window of the program is open.
pub fn already_open(ui: &mut Ui, t: Language) {
    let window = ui.max_rect();
    case_front(ui, window);
    page(ui, content(window), t.already_open(), t.already_open_help(), |_| {});
}

struct View<'a> {
    app: &'a App,
    t: Language,
    window: Rect,
    /// Width of the tubes, which light what is under them.
    glass: f32,
    /// A menu or a dialog is open in front.
    is_behind: bool,
    actions: Vec<Action>,
}

/// Where the state of the game is written, from the top of the case.
struct Status {
    /// Size of the title.
    size: f32,
    /// Middle of the title.
    title: f32,
    /// Top of what is under it.
    detail: f32,
    height: f32,
}

impl Status {
    fn of(area: Rect) -> Self {
        if area.width() < NARROW {
            Self { size: 32.0, title: 30.0, detail: 52.0, height: 84.0 }
        } else if area.width() < WIDEST {
            Self { size: 40.0, title: 35.0, detail: 62.0, height: 96.0 }
        } else {
            Self { size: 56.0, title: 45.0, detail: 79.0, height: 114.0 }
        }
    }
}

impl View<'_> {
    fn case(&mut self, ui: &mut Ui, area: Rect) {
        let (above, footer) = area.split_top_bottom_at_y(area.bottom() - FOOTER);
        // The first look at the computer takes an instant: better show nothing than a wrong state.
        if let Some(found) = &self.app.found {
            self.panel(ui, above, found);
        }
        within(ui, footer, |ui| self.footer(ui));
    }

    fn panel(&mut self, ui: &mut Ui, above: Rect, found: &Found) {
        let failure = self.app.notice.as_ref().and_then(|notice| failure(self.t, notice));
        let has_status = found.game.is_some() || failure.is_some();
        // In its own part: the button of a message must not take the keyboard away from what is under it.
        let status = if has_status { within(ui, above, |ui| self.status(ui, above, failure)) } else { 20.0 };
        let panel = above.with_min_y(above.top() + status);
        theme::well(ui.painter(), panel);
        self.app.meter.light_a_panel(ui.painter(), panel, self.window, self.glass);
        if found.game.is_none() {
            self.no_game(ui, panel);
        } else if found.translations.is_empty() {
            self.no_translation(ui, panel);
        } else {
            let (list, details) = panel.split_left_right_at_x((panel.left() + LIST.min(panel.width() * 0.36)).round());
            within(ui, list, |ui| self.list(ui));
            within(ui, details, |ui| self.details(ui));
            ui.painter().vline(list.right() + 0.5, panel.y_range().shrink(1.0), (1.0, theme::LINE));
        }
    }

    /// What is in the game, the work in progress or what went wrong. Returns the height it takes.
    fn status(&mut self, ui: &mut Ui, area: Rect, failure: Option<[String; 2]>) -> f32 {
        let (app, t) = (self.app, self.t);
        let place = Status::of(area);
        let line = area.with_max_y(area.top() + place.height);
        let has_failed = failure.is_some();
        let left = within(ui, line, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match (app.work(), app.state()) {
                    (Some((Job::Install(..), _)), _) => self.button(ui, Kind::Secondary, t.cancel(), Action::Cancel),
                    (Some(_), _) | (None, State::Original) => {}
                    (None, _) => self.button(ui, Kind::Secondary, t.restore(), Action::Restore),
                }
                ui.min_rect().left()
            })
            .inner
        });
        let room = (if left < area.right() { left - 20.0 } else { area.right() }) - area.left();
        let [title, detail] = failure.unwrap_or_else(|| self.state_of_the_game());
        let color = if has_failed || app.is_incomplete() { theme::BAD } else { theme::TEXT };
        let title_room = if has_failed { room - CROSS } else { room };
        let title = theme::headline(&title, largest(ui, &title, place.size, title_room), color);
        let middle = area.left_top() + vec2(0.0, place.title);
        let width = widgets::caption(ui, title, middle, title_room);
        if has_failed {
            let cross = Rect::from_center_size(middle + vec2(width + CROSS / 2.0, 0.0), vec2(36.0, 36.0));
            let is_left = !self.is_behind && ui.input(|input| input.key_pressed(Key::Escape));
            if within(ui, cross, |ui| widgets::icon_button(ui, Icon::Cross, t.close())).clicked() || is_left {
                self.actions.push(Action::Dismiss);
            }
        }
        let detail = widgets::lines_of(ui, theme::body(detail), room, 3);
        let height = detail.size().y;
        let one_line = height / detail.rows.len().max(1) as f32;
        let below = Rect::from_min_size(area.left_top() + vec2(0.0, place.detail), vec2(room, height));
        within(ui, below, |ui| ui.add(Label::new(detail)));
        place.height + (height - one_line).round()
    }

    /// A title and a line, when nothing went wrong.
    fn state_of_the_game(&self) -> [String; 2] {
        let (app, t) = (self.app, self.t);
        let step = |work: &str, share: f32| format!("{work} {}", t.percent(share.into()));
        match (app.work(), app.state()) {
            (Some((Job::Install(_, _, info), share)), _) => [step(t.installing(), share), info.name.clone()],
            (Some((Job::Create(..) | Job::Edit(..), share)), _) => [step(t.opening(), share), t.studio().to_owned()],
            (Some(_), _) => [t.restoring(), t.original()].map(str::to_owned),
            (None, State::Original) => [t.original(), t.nothing_installed()].map(str::to_owned),
            (None, State::Incomplete(_)) => [t.incomplete(), t.incomplete_help()].map(str::to_owned),
            (None, State::Translated(_)) if matches!(app.notice, Some(Notice::Installed)) => {
                [t.is_installed(), t.is_installed_help()].map(str::to_owned)
            }
            (None, State::Translated(installed)) => {
                let info = &installed.translation;
                [t.translated(installed.share), format!("{} · {}", info.name, t.version(&info.version))]
            }
        }
    }

    fn no_game(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        page(ui, area, t.where_is_the_game(), t.where_help(), |ui| {
            self.button(ui, Kind::Primary, t.choose_game(), Action::Choose(Choice::Game));
        });
    }

    fn no_translation(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let help = if system::can_drop_files() { t.add_help_drop() } else { t.add_help() };
        ui.add_enabled_ui(self.app.work().is_none(), |ui| {
            page(ui, area, t.add_first(), help, |ui| {
                self.button(ui, Kind::Primary, t.choose_zip(), Action::Choose(Choice::TranslationZip));
                self.button(ui, Kind::Secondary, t.choose_folder(), Action::Choose(Choice::TranslationFolder));
                self.button(ui, Kind::Quiet, t.new_translation(), Action::New);
            });
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        let (app, t) = (self.app, self.t);
        let (header, rows) = ui.max_rect().split_top_bottom_at_y(ui.max_rect().top() + HEADER);
        let header = Rect::from_min_max(header.min + vec2(INSET, 0.0), header.max - vec2(10.0, 0.0));
        within(ui, header, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let add = theme::button(ui, Kind::Secondary, t.add());
                widgets::menu(&add, RectAlign::BOTTOM_END, |ui| {
                    self.menu_item(ui, t.choose_zip(), Action::Choose(Choice::TranslationZip));
                    self.menu_item(ui, t.choose_folder(), Action::Choose(Choice::TranslationFolder));
                    ui.separator();
                    self.menu_item(ui, t.new_translation(), Action::New);
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(theme::strong(t.translations())).truncate());
                });
            });
        });
        within(ui, rows.shrink2(vec2(8.0, 0.0)).with_max_y(rows.bottom() - 8.0), |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = ROW_GAP;
                for (location, info) in app.translations() {
                    let name = info.as_ref().map_or_else(|_| location.name(), |info| info.name.clone());
                    let is_selected = app.selected.as_ref() == Some(location);
                    if row(ui, &name, &self.line_about(info), is_selected).clicked() {
                        self.actions.push(Action::Select(location.clone()));
                    }
                }
            });
        });
    }

    /// What the list says of a translation.
    fn line_about(&self, info: &Result<Info, Error>) -> Line {
        let (app, t) = (self.app, self.t);
        let line = |text: &str, color, lamp| Line { text: text.to_owned(), color, lamp };
        let info = match info {
            Ok(info) => info,
            Err(Error::NewerFormat(_)) => return line(t.too_recent(), theme::BAD, None),
            Err(_) => return line(t.unreadable(), theme::BAD, None),
        };
        match (app.work(), app.state()) {
            (Some((Job::Install(_, _, new), _)), _) if is_same(info, new) => {
                line(t.is_installing(), theme::FAINT, Some(false))
            }
            // Nothing is whole in the game while it changes.
            (Some((Job::Install(..) | Job::Restore(_), _)), _) => line(&about(info), theme::FAINT, None),
            (_, State::Translated(installed)) if is_same(info, &installed.translation) => {
                line(t.installed(), theme::FAINT, Some(true))
            }
            (_, State::Incomplete(Some(installed))) if is_same(info, &installed.translation) => {
                line(t.is_incomplete(), theme::BAD, Some(false))
            }
            _ => line(&about(info), theme::FAINT, None),
        }
    }

    fn details(&mut self, ui: &mut Ui) {
        let app = self.app;
        let is_selected = |location| app.selected.as_ref() == Some(location);
        let Some((location, info)) = app.translations().iter().find(|(location, _)| is_selected(location)) else {
            return;
        };
        let area = ui.max_rect();
        let (text, bar) = area.split_top_bottom_at_y(area.bottom() - 68.0);
        within(ui, text.shrink2(vec2(6.0, 0.0)), |ui| {
            ScrollArea::vertical().auto_shrink(false).id_salt(location).show(ui, |ui| {
                Frame::new().inner_margin(vec2(INSET - 6.0, INSET - 4.0)).show(ui, |ui| match info {
                    Ok(info) => self.about(ui, location, info),
                    Err(error) => {
                        ui.add(Label::new(theme::title(location.name(), 17.0)).wrap());
                        ui.add(Label::new(theme::body(self.t.error(error)).color(theme::BAD)).wrap());
                        if matches!(error, Error::NewerFormat(_)) {
                            widgets::link(ui, self.t.get_the_latest(), LATEST_VERSION);
                        }
                    }
                });
            });
        });
        ui.painter().hline(bar.x_range().shrink(1.0), bar.top(), (1.0, theme::LINE));
        within(ui, bar.shrink2(vec2(INSET, 0.0)), |ui| self.actions(ui, location, info.as_ref().ok()));
    }

    fn about(&mut self, ui: &mut Ui, location: &Location, info: &Info) {
        let t = self.t;
        ui.spacing_mut().item_spacing.y = 5.0;
        let problems =
            self.app.report(location).and_then(|report| report.as_ref().ok()).map(|report| &report.problems[..]);
        let mut facts = vec![language::own_name(&info.language).to_owned(), t.version(&info.version)];
        facts.extend((!info.authors.is_empty()).then(|| t.by(&info.authors)));
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if let Some(problems) = problems.filter(|problems| !problems.is_empty()) {
                self.button(ui, Kind::Secondary, &t.problems(problems.len()), Action::Review);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.add(Label::new(theme::title(&info.name, 17.0)).wrap());
                ui.add(Label::new(theme::body(facts.join(" · "))).wrap());
            });
        });
        if !info.description.is_empty() {
            ui.add_space(4.0);
            ui.add(Label::new(RichText::new(info.description.trim()).color(theme::TEXT)).wrap());
        }
        if let Some(address) = info.website.as_deref().filter(|address| is_web_address(address)) {
            widgets::link(ui, address, address);
        }
        ui.add_space(8.0);
        match self.app.report(location) {
            None => {
                ui.label(theme::body(t.checking()));
            }
            Some(Err(error)) => {
                ui.add(Label::new(theme::body(t.error(error)).color(theme::BAD)).wrap());
            }
            Some(Ok(report)) if is_empty(report) && report.problems.is_empty() => {
                ui.add(Label::new(theme::body(t.nothing_translated())).wrap());
            }
            Some(Ok(report)) => {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (section, coverage) in &report.sections {
                    let share = coverage.share();
                    measure(ui, t.section(*section), share as f32, &t.percent(share));
                }
                if report.pictures > 0 {
                    ui.add_space(3.0);
                    ui.label(theme::body(t.pictures_replaced(report.pictures)));
                }
            }
        }
    }

    /// What can be done with the selected translation: install it on the left, the rest on the right.
    fn actions(&mut self, ui: &mut Ui, location: &Location, info: Option<&Info>) {
        let (app, t) = (self.app, self.t);
        let is_free = app.work().is_none();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(info) = info {
                let has_failed = matches!(app.notice, Some(Notice::Failed(_) | Notice::Crashed));
                let (kind, label) = match (app.state(), installed(app).filter(|other| is_same(info, other))) {
                    (_, Some(other)) if other.version != info.version => (Kind::Primary, t.update()),
                    (State::Translated(_), Some(_)) if !has_failed => (Kind::Secondary, t.install_again()),
                    (_, Some(_)) => (Kind::Primary, t.install_again()),
                    (_, None) => (Kind::Primary, t.install()),
                };
                let has_content = matches!(app.report(location), Some(Ok(report)) if !is_empty(report));
                ui.add_enabled_ui(is_free && has_content, |ui| {
                    if theme::sized_button(ui, kind, label, theme::MAIN).clicked() {
                        self.actions.push(Action::Install);
                    }
                });
            }
            let mut quiet = vec![(t.open_folder(), Action::Open(location.path.clone()))];
            if app.is_added(&location.path) {
                quiet.push((t.forget(), Action::Forget(location.path.clone())));
            }
            let gap = ui.spacing().item_spacing.x;
            let edit = info.map_or(0.0, |_| theme::button_width(ui, t.edit()) + gap);
            let others = quiet.iter().map(|(label, _)| theme::button_width(ui, label)).sum::<f32>();
            let others = others + gap * (quiet.len() - 1) as f32;
            let has_room = edit + others <= ui.available_width();
            // The words of the last button end where the numbers above end.
            let margin = if has_room { ui.spacing().button_padding.x } else { 11.0 };
            let width = edit + if has_room { others } else { 36.0 };
            ui.add_space((ui.available_width() - width + margin).max(0.0));
            if info.is_some() {
                ui.add_enabled_ui(is_free && location.is_folder(), |ui| {
                    let edit = theme::button(ui, Kind::Secondary, t.edit()).on_disabled_hover_text(t.edit_help());
                    if edit.clicked() {
                        self.actions.push(Action::Edit(location.path.clone()));
                    }
                });
            }
            if has_room {
                for (label, action) in quiet {
                    let is_enabled = is_free || matches!(action, Action::Open(_));
                    ui.add_enabled_ui(is_enabled, |ui| self.button(ui, Kind::Quiet, label, action));
                }
            } else {
                let more = widgets::icon_button(ui, Icon::More, t.more());
                widgets::menu(&more, RectAlign::TOP_END, |ui| {
                    for (label, action) in quiet {
                        self.menu_item(ui, label, action);
                    }
                });
            }
        });
    }

    /// The folder of the game, and the language of the window.
    fn footer(&mut self, ui: &mut Ui) {
        const LANGUAGES: f32 = 72.0;
        let (app, t) = (self.app, self.t);
        let area = ui.max_rect();
        let (left, right) = area.split_left_right_at_x(area.right() - LANGUAGES);
        let line = Layout::left_to_right(Align::Center);
        if let Some(game) = app.game() {
            within(ui, left, |ui| {
                ui.with_layout(line, |ui| {
                    ui.label(theme::small(t.game()));
                    ui.scope(|ui| {
                        ui.set_max_width(ui.available_width() - 110.0);
                        ui.add(Label::new(theme::small(short(game.root())).color(theme::SOFT)).truncate());
                    });
                    ui.add_enabled_ui(app.work().is_none(), |ui| {
                        let label = RichText::new(t.change()).small();
                        if theme::button(ui, Kind::Quiet, label).clicked() {
                            self.actions.push(Action::Choose(Choice::Game));
                        }
                    });
                });
            });
        }
        within(ui, right, |ui| {
            ui.with_layout(line, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for language in Language::ALL {
                    if language_button(ui, LANGUAGES / 2.0, language, language == t).clicked() {
                        self.actions.push(Action::Speak(language));
                    }
                }
            });
        });
    }

    fn button(&mut self, ui: &mut Ui, kind: Kind, label: &str, action: Action) {
        let response = match kind {
            Kind::Primary => theme::sized_button(ui, kind, label, theme::MAIN),
            _ => theme::button(ui, kind, label),
        };
        if response.clicked() {
            self.actions.push(action);
        }
    }

    fn menu_item(&mut self, ui: &mut Ui, label: &str, action: Action) {
        let is_free = self.app.work().is_none();
        if ui.add_enabled_ui(is_free, |ui| widgets::menu_item(ui, label)).inner.clicked() {
            self.actions.push(action);
        }
    }
}

/// What the list says of a translation under its name, and its lamp if it has one.
struct Line {
    text: String,
    color: Color32,
    lamp: Option<bool>,
}

/// One line of the list of translations.
fn row(ui: &mut Ui, name: &str, line: &Line, is_selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_selected, format!("{name}, {}", line.text)));
    let fill = match (is_selected, response.hovered()) {
        (true, _) => theme::SELECTED,
        (false, true) => theme::HOVERED,
        (false, false) => theme::WELL,
    };
    ui.painter().rect_filled(rect, 10, fill);
    let mut room = rect.width() - 24.0;
    if let Some(is_on) = line.lamp {
        room -= 24.0;
        lamp(ui, pos2(rect.right() - 20.0, rect.center().y), is_on);
    }
    for (text, y) in [(theme::strong(name), 18.0), (theme::small(&line.text).color(line.color), 37.0)] {
        let text = WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Body);
        ui.painter().galley(rect.min + vec2(12.0, y - text.size().y / 2.0), text, theme::TEXT);
    }
    theme::focus_ring_inside(ui, &response, 10);
    response.on_hover_text(name)
}

/// What a translation is, in a few words.
fn about(info: &Info) -> String {
    format!("{} · {}", language::own_name(&info.language), info.version)
}

/// The largest size that lets a title fit in its room.
fn largest(ui: &Ui, title: &str, usual: f32, room: f32) -> f32 {
    let width = |size: f32| {
        ui.painter().layout_no_wrap(title.to_owned(), FontId::new(size, theme::display()), theme::TEXT).size().x
    };
    [usual, 40.0, 32.0, 26.0].into_iter().find(|&size| size <= usual && width(size) <= room).unwrap_or(21.0)
}

/// A line of the report: a name, a gauge and a number.
fn measure(ui: &mut Ui, name: &str, share: f32, value: &str) {
    const NAME: f32 = 92.0;
    let line = vec2(ui.available_width(), 25.0);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        let start = ui.cursor().left();
        ui.label(theme::body(name));
        ui.add_space((start + NAME - ui.cursor().left()).max(0.0));
        theme::gauge(ui, vec2((ui.available_width() - 60.0).max(40.0), 9.0), share);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(theme::strong(value)));
    });
}

fn language_button(ui: &mut Ui, width: f32, language: Language, is_current: bool) -> Response {
    let color = if is_current { theme::TEXT } else { theme::FAINT };
    let text = WidgetText::from(RichText::new(language.code()).small().color(color));
    let text = text.into_galley(ui, None, f32::INFINITY, TextStyle::Small);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_current, language.name()));
    if is_current || response.hovered() {
        ui.painter().rect_filled(rect, 8, if is_current { theme::SELECTED } else { theme::HOVERED });
    }
    ui.painter().galley(rect.center() - text.size() / 2.0, text, color);
    theme::focus_ring(ui, &response, 7);
    response.on_hover_text(language.name())
}

/// Covers the window while a file is held above it.
fn drop_here(ui: &Ui, t: Language) {
    let painter = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::unique("drop")));
    let window = ui.max_rect();
    painter.rect_filled(window, 0, theme::SHADE);
    painter.rect_stroke(window.shrink(16.0), 18, Stroke::new(2.0, theme::HOT), StrokeKind::Inside);
    let font = FontId::new(25.0, theme::display());
    painter.text(window.center(), Align2::CENTER_CENTER, t.drop_here(), font, theme::TEXT);
}

/// The middle of the case, where the content is.
fn content(case: Rect) -> Rect {
    let width = (case.width() - 2.0 * SIDE).min(WIDEST);
    Rect::from_center_size(case.center(), vec2(width, case.height()))
}

fn installed(app: &App) -> Option<&Info> {
    match app.state() {
        State::Translated(installed) | State::Incomplete(Some(installed)) => Some(&installed.translation),
        State::Original | State::Incomplete(None) => None,
    }
}

fn is_empty(report: &Report) -> bool {
    report.coverage().translated == 0 && report.pictures == 0
}

/// What went wrong the last time, and what to do about it.
fn failure(t: Language, notice: &Notice) -> Option<[String; 2]> {
    match notice {
        Notice::Installed => None,
        Notice::Failed(error) => Some(t.failure(error)),
        Notice::Crashed => Some([t.crashed(), t.crashed_help()].map(str::to_owned)),
    }
}

/// Translations come from anyone: only links to the web are opened.
fn is_web_address(address: &str) -> bool {
    ["https://", "http://"].iter().any(|scheme| address.starts_with(scheme))
}

/// A path, with `~` for the folder of the player.
fn short(path: &Path) -> String {
    let home = std::env::home_dir().filter(|home| home.parent().is_some());
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) if !cfg!(windows) => Path::new("~").join(rest).display().to_string(),
        _ => path.display().to_string(),
    }
}
