//! What the window shows.

use std::path::Path;

use eframe::egui::{
    Align, Align2, FontId, Frame, Id, Label, LayerId, Layout, Order, Rect, RectAlign, Response, RichText, Role,
    ScrollArea, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, WidgetInfo, WidgetText, lerp, pos2, vec2,
};
use sgp_engine::{Info, Location, Report, State};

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
const WIDEST: f32 = 1160.0;
const LIST: f32 = 290.0;
const GAP: f32 = 14.0;

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        let window = ui.max_rect();
        // Between the two, the front of the case rises or goes down, and the tubes with it.
        let is_in_studio = self.is_in_studio && self.studio.is_some();
        let way = ui.ctx().animate_bool_with_time_and_easing(
            Id::unique("studio"),
            is_in_studio,
            0.3,
            eframe::emath::easing::cubic_in_out,
        );
        let glass = Meter::glass(window.width(), window.height() * 0.36);
        let height = lerp(Meter::height(glass)..=studio::BAR, way);
        let glass = lerp(glass..=studio::GLASS, way);
        let (wall, case) = window.split_top_bottom_at_y((window.top() + height).round());
        case_front(ui, case);
        theme::vertical_gradient(ui.painter(), wall, theme::WALL_TOP, theme::WALL);
        let reading = self.reading();
        self.meter.show(ui.painter(), wall, glass, reading);
        self.meter.light_the_case(ui.painter(), case, glass);
        if let Some((_, share)) = self.work().filter(|(_, share)| *share > 0.0) {
            // The light runs along the edge of the case as the work goes on.
            theme::neon(ui.painter(), case.left_top(), pos2(case.left() + case.width() * share, case.top()), 7.0);
        }

        let t = self.language;
        let is_behind = self.dialog.is_some();
        let mut actions = if let Some(studio) = self.open_studio() {
            let mut view = studio::View { studio, t, is_settled: way == 1.0, is_behind, actions: Vec::new() };
            view.bar(ui, wall);
            view.case(ui, case);
            view.actions
        } else {
            let mut view = View { app: self, t, actions: Vec::new() };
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
    actions: Vec<Action>,
}

impl View<'_> {
    fn case(&mut self, ui: &mut Ui, area: Rect) {
        let (above, footer) = area.split_top_bottom_at_y(area.bottom() - 48.0);
        // The first look at the computer takes an instant: better show nothing than a wrong state.
        if let Some(found) = &self.app.found {
            self.panels(ui, above, found);
        }
        within(ui, footer, |ui| self.footer(ui));
    }

    fn panels(&mut self, ui: &mut Ui, above: Rect, found: &Found) {
        let (status, mut below) = above.split_top_bottom_at_y(above.top() + 76.0);
        if found.game.is_some() {
            within(ui, status, |ui| self.status(ui));
        } else {
            below = above.with_min_y(above.top() + 20.0);
        }
        if let Some(failure) = self.app.notice.as_ref().and_then(|notice| failure(self.t, notice)) {
            let answer = widgets::message(ui, below, &failure, true, None, self.t.close());
            below = below.with_min_y(below.top() + answer.height + 12.0);
            if answer.is_closed {
                self.actions.push(Action::Dismiss);
            }
        }
        if found.game.is_none() {
            self.no_game(ui, below);
        } else if found.translations.is_empty() {
            self.no_translation(ui, below);
        } else {
            let (list, rest) = below.split_left_right_at_x(below.left() + LIST.min(below.width() * 0.36));
            let details = rest.with_min_x(rest.left() + GAP);
            theme::well(ui.painter(), list);
            theme::well(ui.painter(), details);
            within(ui, list, |ui| self.list(ui));
            within(ui, details, |ui| self.details(ui));
        }
    }

    /// What is in the game, or the work in progress.
    fn status(&mut self, ui: &mut Ui) {
        let (app, t) = (self.app, self.t);
        let step = |work: &str, share: f32| format!("{work} {}", t.percent(share.into()));
        let (title, detail) = match (app.work(), app.state()) {
            (Some((Job::Install(_, _, info), share)), _) => (step(t.installing(), share), info.name.clone()),
            (Some((Job::Create(..) | Job::Edit(..), share)), _) => (step(t.opening(), share), t.studio().to_owned()),
            (Some(_), _) => (t.restoring().to_owned(), t.original().to_owned()),
            (None, State::Original) => (t.original().to_owned(), t.nothing_installed().to_owned()),
            (None, State::Incomplete(_)) => (t.incomplete().to_owned(), t.incomplete_help().to_owned()),
            (None, State::Translated(installed)) => {
                let info = &installed.translation;
                let detail = match app.notice {
                    Some(Notice::Installed) => t.is_installed().to_owned(),
                    _ => format!("{} · {}", info.name, t.version(&info.version)),
                };
                (t.translated(installed.share), detail)
            }
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            match (app.work(), app.state()) {
                (Some((Job::Install(..), _)), _) => {
                    self.button(ui, Kind::Secondary, t.cancel(), Action::Cancel);
                }
                (Some(_), _) | (None, State::Original) => {}
                (None, _) => self.button(ui, Kind::Secondary, t.restore(), Action::Restore),
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(14.0);
                ui.add(Label::new(theme::title(title, 25.0)).truncate());
                ui.add(Label::new(theme::body(detail)).truncate());
            });
        });
    }

    fn no_game(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        theme::well(ui.painter(), area);
        page(ui, area, t.where_is_the_game(), t.where_help(), |ui| {
            self.button(ui, Kind::Primary, t.choose_game(), Action::Choose(Choice::Game));
        });
    }

    fn no_translation(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let help = if system::can_drop_files() { t.add_help_drop() } else { t.add_help() };
        theme::well(ui.painter(), area);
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
        let (header, rows) = ui.max_rect().split_top_bottom_at_y(ui.max_rect().top() + 56.0);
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
                ui.spacing_mut().item_spacing.y = 2.0;
                for (location, info) in app.translations() {
                    let is_installed = |info| installed(app).is_some_and(|other| is_same(info, other));
                    let (name, detail, is_lit) = match info {
                        Ok(info) if is_installed(info) => (info.name.clone(), t.installed().to_owned(), true),
                        Ok(info) => {
                            let detail = format!("{} · {}", language::own_name(&info.language), info.version);
                            (info.name.clone(), detail, false)
                        }
                        Err(_) => (location.name(), t.unreadable().to_owned(), false),
                    };
                    let is_selected = app.selected.as_ref() == Some(location);
                    if row(ui, &name, &detail, is_lit, is_selected).clicked() {
                        self.actions.push(Action::Select(location.clone()));
                    }
                }
            });
        });
    }

    fn details(&mut self, ui: &mut Ui) {
        let app = self.app;
        let is_selected = |location| app.selected.as_ref() == Some(location);
        let Some((location, info)) = app.translations().iter().find(|(location, _)| is_selected(location)) else {
            return;
        };
        let area = ui.max_rect();
        let (text, bar) = area.split_top_bottom_at_y(area.bottom() - 60.0);
        within(ui, text.shrink2(vec2(6.0, 0.0)), |ui| {
            ScrollArea::vertical().auto_shrink(false).id_salt(location).show(ui, |ui| {
                Frame::new().inner_margin(vec2(INSET - 6.0, INSET - 4.0)).show(ui, |ui| match info {
                    Ok(info) => self.about(ui, location, info),
                    Err(error) => {
                        ui.add(Label::new(theme::title(location.name(), 20.0)).wrap());
                        ui.add(Label::new(theme::body(self.t.error(error)).color(theme::BAD)).wrap());
                    }
                });
            });
        });
        ui.painter().hline(bar.x_range().shrink(1.0), bar.top(), (1.0, theme::LINE));
        within(ui, bar.shrink2(vec2(12.0, 0.0)), |ui| self.actions(ui, location, info.as_ref().ok()));
    }

    fn about(&mut self, ui: &mut Ui, location: &Location, info: &Info) {
        let t = self.t;
        ui.spacing_mut().item_spacing.y = 5.0;
        let problems =
            self.app.report(location).and_then(|report| report.as_ref().ok()).map(|report| &report.problems[..]);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if let Some(problems) = problems.filter(|problems| !problems.is_empty()) {
                self.button(ui, Kind::Secondary, &t.problems(problems.len()), Action::Review);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.add(Label::new(theme::title(&info.name, 20.0)).wrap());
            });
        });
        let mut facts = vec![language::own_name(&info.language).to_owned(), t.version(&info.version)];
        facts.extend((!info.authors.is_empty()).then(|| t.by(&info.authors)));
        ui.add(Label::new(theme::body(facts.join(" · "))).wrap());
        if !info.description.is_empty() {
            ui.add_space(4.0);
            ui.add(Label::new(RichText::new(info.description.trim()).color(theme::TEXT)).wrap());
        }
        if let Some(address) = info.website.as_deref().filter(|address| is_web_address(address)) {
            let link = ui.hyperlink(address);
            theme::focus_ring(ui, &link, 4);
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
                    measure(ui, t.section(*section), Some(share as f32), &t.percent(share));
                }
                if report.pictures > 0 {
                    measure(ui, t.pictures(), None, &report.pictures.to_string());
                }
            }
        }
    }

    /// What can be done with the selected translation.
    fn actions(&mut self, ui: &mut Ui, location: &Location, info: Option<&Info>) {
        let (app, t) = (self.app, self.t);
        let is_free = app.work().is_none();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(info) = info {
                let (kind, label) = match (app.state(), installed(app).filter(|other| is_same(info, other))) {
                    (_, Some(other)) if other.version != info.version => (Kind::Primary, t.update()),
                    (State::Translated(_), Some(_)) => (Kind::Secondary, t.install_again()),
                    (_, Some(_)) => (Kind::Primary, t.install_again()),
                    (_, None) => (Kind::Primary, t.install()),
                };
                let has_content = matches!(app.report(location), Some(Ok(report)) if !is_empty(report));
                ui.add_enabled_ui(is_free && has_content, |ui| self.button(ui, kind, label, Action::Install));
                ui.add_enabled_ui(is_free && location.is_folder(), |ui| {
                    let edit = theme::button(ui, Kind::Secondary, t.edit()).on_disabled_hover_text(t.edit_help());
                    if edit.clicked() {
                        self.actions.push(Action::Edit(location.path.clone()));
                    }
                });
            }
            let open = Action::Open(location.path.clone());
            let forget = app.is_added(&location.path).then(|| Action::Forget(location.path.clone()));
            let labels = [Some(t.open_folder()), forget.as_ref().map(|_| t.forget())];
            let width = labels.into_iter().flatten().map(|label| theme::button_width(ui, label)).sum::<f32>();
            let has_room = width + ui.spacing().item_spacing.x <= ui.available_width();
            if has_room {
                self.button(ui, Kind::Quiet, t.open_folder(), open.clone());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !has_room {
                    let more = widgets::icon_button(ui, Icon::More, t.more());
                    widgets::menu(&more, RectAlign::TOP_END, |ui| {
                        self.menu_item(ui, t.open_folder(), open);
                        if let Some(forget) = forget {
                            self.menu_item(ui, t.forget(), forget);
                        }
                    });
                } else if let Some(forget) = forget {
                    ui.add_enabled_ui(is_free, |ui| self.button(ui, Kind::Quiet, t.forget(), forget));
                }
            });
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
        if theme::button(ui, kind, label).clicked() {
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

/// One line of the list of translations.
fn row(ui: &mut Ui, name: &str, detail: &str, is_lit: bool, is_selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_selected, format!("{name}, {detail}")));
    let fill = match (is_selected, response.hovered()) {
        (true, _) => theme::SELECTED,
        (false, true) => theme::HOVERED,
        (false, false) => theme::WELL,
    };
    ui.painter().rect_filled(rect, 10, fill);
    let mut room = rect.width() - 24.0;
    if is_lit {
        room -= 24.0;
        lamp(ui, pos2(rect.right() - 20.0, rect.center().y));
    }
    for (text, y) in [(theme::strong(name), 18.0), (theme::small(detail), 37.0)] {
        let text = WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Body);
        ui.painter().galley(rect.min + vec2(12.0, y - text.size().y / 2.0), text, theme::TEXT);
    }
    theme::focus_ring(ui, &response, 9);
    response.on_hover_text(name)
}

/// A line of the report: a name, a gauge if there is something to compare with, and a number.
fn measure(ui: &mut Ui, name: &str, share: Option<f32>, value: &str) {
    const NAME: f32 = 92.0;
    let line = vec2(ui.available_width(), 25.0);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        let start = ui.cursor().left();
        ui.label(theme::body(name));
        if let Some(share) = share {
            ui.add_space((start + NAME - ui.cursor().left()).max(0.0));
            theme::gauge(ui, vec2((ui.available_width() - 60.0).max(40.0), 9.0), share);
        }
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

/// A success needs no message: it shows in the status.
fn failure(t: Language, notice: &Notice) -> Option<String> {
    match notice {
        Notice::Installed => None,
        Notice::Failed(error) => Some(t.error(error)),
        Notice::Crashed => Some(t.crashed().to_owned()),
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
