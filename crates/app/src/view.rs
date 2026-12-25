//! What the window shows.

use std::cmp::Ordering;
use std::time::Duration;

use eframe::egui::emath::easing;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align, Color32, FontId, Frame, Id, Key, Label, LayerId, Layout, Margin, Order, Popup, Rect, RectAlign, Response,
    RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, Vec2, WidgetInfo, WidgetText,
    lerp, pos2, vec2,
};
use sgp_engine::{Error, Info, Location, Report, State};

use crate::app::{self, Action, App, Notice, compare, is_same, is_same_version};
use crate::dialogs::{self, Around};
use crate::language::{self, Language};
use crate::meter::Meter;
use crate::studio::{self, Part};
use crate::system::{self, Choice};
use crate::task::{Found, Job};
use crate::theme::{self, Kind};
use crate::update;
use crate::widgets::{self, Choices, INSET, Icon, Way, case_front, lamp, page, within, within_color};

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
/// The least that the tubes leave: the title of the list, and three lines.
const LEAST: f32 = HEADER + 3.0 * (ROW + ROW_GAP) + 8.0;
/// Width of the texts to read: the eye loses its place in longer lines.
const READABLE: f32 = 520.0;
/// Under this size, the content scrolls: nothing would be left of it otherwise.
pub const SMALLEST: Vec2 = vec2(640.0, 420.0);

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        theme::notice_the_keyboard(ui.ctx());
        theme::rest_the_cursor(ui);
        let window = ui.max_rect().size();
        if window == window.max(SMALLEST) {
            return self.show_all(ui);
        }
        // The bars of the lists stand outside of them, and there is nothing outside of the window.
        let usual = ui.spacing().scroll;
        ui.spacing_mut().scroll.bar_outer_margin = 2.0;
        ScrollArea::both().auto_shrink(false).id_salt("window").show(ui, |ui| {
            ui.spacing_mut().scroll = usual;
            let (area, _) = ui.allocate_exact_size(window.max(SMALLEST), Sense::hover());
            within(ui, area, |ui| self.show_all(ui));
        });
    }

    fn show_all(&mut self, ui: &mut Ui) {
        let window = ui.max_rect();
        // Between the two, the front of the case rises or goes down, and the tubes with it. It leaves at once, and
        // slows down when it arrives.
        let is_in_studio = self.is_in_studio && self.studio.is_some();
        let way = ui.ctx().animate_bool_with_time_and_easing(
            Id::unique("studio"),
            is_in_studio,
            theme::time(ui.ctx(), 0.3),
            // egui turns the curve around on the way back.
            easing::cubic_out,
        );
        let room = window.height() - Status::of(content(window)).height - LEAST - FOOTER;
        let glass = Meter::glass(content(window).width(), room.min(window.height() * 0.36));
        let height = (window.height() - self.height_of_the_case(content(window))).max(Meter::height(glass));
        let height = lerp(height..=studio::BAR, way);
        let glass = lerp(glass..=studio::GLASS, way);
        let (wall, case) = window.split_top_bottom_at_y((window.top() + height).round());
        case_front(ui, case);
        theme::vertical_gradient(ui.painter(), wall, theme::WALL_TOP, theme::WALL);
        // The tubes leave the light to a dialog, and to what is about to be dropped.
        let is_dropping = ui.input(|input| !input.raw.hovered_files.is_empty());
        let is_weak = is_dropping || self.dialog.is_some() || self.is_incomplete() && !is_in_studio;
        let reading = self.reading();
        self.meter.show(ui.painter(), wall, glass, reading, is_weak);
        self.meter.light_the_case(ui.painter(), case, glass);
        if let Some((_, share)) = self.work() {
            if share > 0.0 {
                // The light runs along the edge of the case as the work goes on.
                theme::neon(ui.painter(), case.left_top(), pos2(case.left() + case.width() * share, case.top()), 8.0);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }

        let t = self.language;
        ui.data_mut(|data| {
            data.remove::<(Id, bool)>(app::main_button());
            data.remove::<Id>(app::list_of_translations());
        });
        // Escape closes what is in front, one thing at a time.
        let is_behind = self.dialog.is_some() || Popup::is_any_open(ui.ctx());
        let mut actions = if let Some(studio) = self.open_studio() {
            let mut view = studio::View { studio, t, way, is_behind, actions: Vec::new() };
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
            let report = self.selected.as_ref().and_then(|selected| self.reports.get(selected));
            let problems = report.and_then(|report| report.as_ref().ok()).map_or(&[][..], |report| &report.problems);
            let follows_updates = !self.config.ignores_updates;
            let around = Around { problems, update: &self.update, follows_updates, is_free: self.work().is_none() };
            if dialogs::show(ui, t, &mut dialog, &around, self.studio.as_mut(), &mut actions) {
                self.dialog = Some(dialog);
            } else {
                self.keep_what_was_written(dialog);
            }
        }
        if is_dropping {
            let [title, help] = self.what_to_drop();
            drop_here(ui, &title, &help);
        }
        self.catch_the_keyboard(ui.ctx());
        for action in actions {
            self.act(ui.ctx(), action);
            // The result shows in the next picture.
            ui.ctx().request_repaint();
        }
    }

    /// Height of what is under the tubes, if the window has it.
    fn height_of_the_case(&self, area: Rect) -> f32 {
        let list = HEADER + self.translations().len() as f32 * (ROW + ROW_GAP) + 8.0;
        Status::of(area).height + list.max(ENOUGH).max(area.height() * 0.45) + FOOTER
    }

    /// What happens to a file that is held above the window.
    fn what_to_drop(&mut self) -> [String; 2] {
        let t = self.language;
        let has_no_game = self.found.as_ref().is_some_and(|found| found.game.is_none());
        let is_behind = self.dialog.is_some();
        let words = match self.open_studio() {
            None if has_no_game => [t.drop_the_game(), t.drop_the_game_help()],
            None => [t.drop_here(), t.drop_help()],
            Some(_) if is_behind => [t.nothing_to_drop(), t.close_first()],
            Some(studio) => {
                let size = studio.gallery.size(&studio.project);
                if let Some(picture) = studio.gallery.current().filter(|_| studio.part == Part::Pictures) {
                    let name = picture.name.rsplit('/').next().unwrap_or(&picture.name);
                    return [t.drop_a_picture(name), size.map_or_default(|size| t.size_of_the_picture(size))];
                }
                [t.nothing_to_drop(), t.nothing_to_drop_help()]
            }
        };
        words.map(str::to_owned)
    }
}

/// Shown while another window of the program is open, which may have been given a translation.
pub fn already_open(ui: &mut Ui, t: Language, has_given: bool) {
    let window = ui.max_rect();
    case_front(ui, window);
    let help = if has_given { t.given_to_the_other() } else { t.already_open_help() };
    page(ui, content(window), t.already_open(), help, |_| {});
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
        // A file dropped during the work can be refused: the message waits for its end.
        let notice = self.app.notice.as_ref().filter(|_| self.app.work().is_none());
        let message = notice.and_then(|notice| Message::of(self.t, notice));
        let has_status = found.game.is_some() || message.is_some() || self.app.work().is_some();
        // In its own part: the button of a message must not take the keyboard away from what is under it.
        let status = if has_status { within(ui, above, |ui| self.status(ui, above, message)) } else { 20.0 };
        if !has_status {
            widgets::announce(ui, "game", self.t.where_is_the_game(), false);
        }
        let panel = above.with_min_y(above.top() + status);
        theme::well(ui.painter(), panel);
        self.app.meter.light_a_panel(ui.painter(), panel, self.window, self.glass);
        if found.game.is_none() {
            self.no_game(ui, panel, found.translations.len());
        } else if found.translations.is_empty() {
            self.no_translation(ui, panel);
        } else {
            let (list, details) = panel.split_left_right_at_x((panel.left() + LIST.min(panel.width() * 0.36)).round());
            within_color(ui, list, theme::WELL, |ui| self.list(ui));
            within_color(ui, details, theme::WELL, |ui| self.details(ui));
            ui.painter().vline(list.right() + 0.5, panel.y_range().shrink(1.0), (1.0, theme::LINE));
        }
    }

    /// What is in the game, the work in progress or what was done last. Returns the height it takes.
    fn status(&mut self, ui: &mut Ui, area: Rect, message: Option<Message>) -> f32 {
        let (app, t) = (self.app, self.t);
        let place = Status::of(area);
        let line = area.with_max_y(area.top() + place.height);
        let left = within(ui, line, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match (app.work(), app.state(), &app.notice) {
                    (Some((Job::Install(..) | Job::Update(..), _)), ..) => {
                        self.button(ui, Kind::Secondary, t.cancel(), Action::Cancel);
                    }
                    (Some(_), ..) => {}
                    (None, _, Some(Notice::NotUpdated(_))) => {
                        let page = Action::Browse(update::PAGE.to_owned());
                        self.button(ui, Kind::Secondary, t.download_page(), page);
                    }
                    (None, _, Some(Notice::Forgotten { places, count })) => {
                        self.button(ui, Kind::Secondary, t.put_back(*count), Action::Remember(places.clone()));
                    }
                    (None, State::Original, _) => {}
                    (None, ..) => self.button(ui, Kind::Secondary, t.restore(), Action::Restore),
                }
                ui.min_rect().left()
            })
            .inner
        });
        let room = (if left < area.right() { left - 20.0 } else { area.right() }) - area.left();
        let is_a_message = message.is_some();
        let is_bad = message.as_ref().map_or(app.is_incomplete(), |message| message.is_bad);
        let [title, detail] = message.map_or_else(|| self.state_of_the_game(), |message| message.words);
        widgets::announce(ui, "game", &self.announcement(&title, &detail), is_bad);
        let color = if is_bad { theme::BAD } else { theme::TEXT };
        let title_room = if is_a_message { room - CROSS } else { room };
        let letters = largest(ui, &title, (place.size, title_room), color, app.work().is_some());
        let middle = area.left_top() + vec2(0.0, place.title);
        // What went wrong is in the last words of a long title, which go on a second line.
        let wrap = TextWrapping { max_width: title_room.max(0.0), max_rows: 2, ..TextWrapping::default() };
        let letters = ui.painter().layout_job(LayoutJob { wrap, ..letters });
        let size = letters.size();
        let more = (size.y - size.y / letters.rows.len().max(1) as f32).round();
        let start = middle - vec2(0.0, (size.y - more) / 2.0);
        let shown = within(ui, Rect::from_min_size(start, size), |ui| ui.add(Label::new(letters)));
        match app.work() {
            Some((job, share)) => {
                let work = match job {
                    Job::Install(..) => t.installing(),
                    Job::Update(..) => t.downloading(),
                    Job::Create(..) | Job::Edit(..) | Job::Unpack(..) => t.opening(),
                    _ => t.restoring(),
                };
                widgets::is_progress(&shown, work, share);
            }
            None => widgets::is_a_title(&shown, &title),
        }
        if is_a_message {
            let cross = middle + vec2(shown.rect.width() + CROSS / 2.0, 0.0);
            let cross = Rect::from_center_size(cross, vec2(36.0, 36.0));
            let is_left = !self.is_behind && ui.input(|input| input.key_pressed(Key::Escape));
            if within(ui, cross, |ui| widgets::icon_button(ui, Icon::Cross, t.close())).clicked() || is_left {
                self.actions.push(Action::Dismiss);
            }
        }
        let detail = theme::body(detail);
        let mut lines = widgets::lines_of(ui, detail.clone(), room.min(READABLE), 3);
        if lines.elided {
            // Long lines, rather than a text without its end.
            lines = widgets::lines_of(ui, detail, room, 3);
        }
        let detail = lines;
        let height = detail.size().y;
        let one_line = height / detail.rows.len().max(1) as f32;
        let below = Rect::from_min_size(area.left_top() + vec2(0.0, place.detail + more), vec2(room, height));
        within(ui, below, |ui| ui.add(Label::new(detail).selectable(is_a_message)));
        place.height + more + (height - one_line).round()
    }

    /// A title and a line, when nothing went wrong.
    fn state_of_the_game(&self) -> [String; 2] {
        let (app, t) = (self.app, self.t);
        let step = |work: &str, share: f32| format!("{work} {}", t.percent(share.into()));
        match (app.work(), app.state()) {
            (Some((Job::Install(_, _, info), share)), _) => [step(t.installing(), share), info.name.clone()],
            (Some((Job::Create(..) | Job::Unpack(..) | Job::Edit(..), share)), _) => {
                [step(t.opening(), share), t.studio().to_owned()]
            }
            (Some((Job::Update(release, _), share)), _) => {
                [step(t.downloading(), share), format!("{} · {}", update::NAME, t.version(&release.version))]
            }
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

    /// The state in words, without the numbers that change all the time.
    fn announcement(&self, title: &str, detail: &str) -> String {
        match self.app.work() {
            Some((Job::Install(_, _, info), _)) => format!("{}. {}", self.t.installing(), info.name),
            Some((Job::Create(..) | Job::Unpack(..) | Job::Edit(..), _)) => self.t.opening().to_owned(),
            Some((Job::Update(..), _)) => format!("{}. {detail}", self.t.downloading()),
            _ => format!("{title}. {detail}"),
        }
    }

    /// `count` translations were added before the game was found.
    fn no_game(&mut self, ui: &mut Ui, area: Rect, count: usize) {
        let t = self.t;
        let help = if system::can_drop_files() { t.where_help_drop() } else { t.where_help() };
        let help = match count {
            0 => help.to_owned(),
            _ => format!("{help}\n{}", t.already_listed(count)),
        };
        page(ui, area, t.where_is_the_game(), &help, |ui| {
            widgets::line_of_buttons(ui, "game", |ui| {
                self.button(ui, Kind::Primary, t.choose_game(), Action::Choose(Choice::Game));
            });
        });
    }

    fn no_translation(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let help = if system::can_drop_files() { t.add_help_drop() } else { t.add_help() };
        ui.add_enabled_ui(self.app.work().is_none(), |ui| {
            page(ui, area, t.add_first(), help, |ui| {
                widgets::line_of_buttons(ui, "add", |ui| {
                    self.button(ui, Kind::Primary, t.choose_translation(), Action::Choose(Choice::Translation));
                });
                // For those who write one.
                widgets::line_of_buttons(ui, "start", |ui| {
                    self.button(ui, Kind::Quiet, t.new_translation(), Action::New);
                    self.button(ui, Kind::Quiet, t.choose_folder(), Action::Choose(Choice::Folder));
                });
            });
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        let (app, t) = (self.app, self.t);
        let (header, rows) = ui.max_rect().split_top_bottom_at_y(ui.max_rect().top() + HEADER);
        let header = Rect::from_min_max(header.min + vec2(INSET, 0.0), header.max - vec2(8.0, 0.0));
        within(ui, header, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let is_free = app.work().is_none();
                let mut add = theme::button_if(ui, is_free, Kind::Secondary, t.add(), vec2(0.0, 36.0));
                if !is_free {
                    add = widgets::explain(add, t.wait());
                }
                widgets::menu(&add, t.add(), RectAlign::BOTTOM_END, |ui| {
                    self.menu_item(ui, t.choose_translation(), Action::Choose(Choice::Translation));
                    ui.separator();
                    self.menu_item(ui, t.new_translation(), Action::New);
                    self.menu_item(ui, t.choose_folder(), Action::Choose(Choice::Folder));
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let title = ui.add(Label::new(theme::strong(t.translations())).truncate());
                    widgets::is_a_title(&title, t.translations());
                });
            });
        });
        let area = rows.shrink2(vec2(8.0, 0.0)).with_max_y(rows.bottom() - 8.0);
        let list = app.translations();
        let selected = list.iter().position(|(location, _)| app.selected.as_ref() == Some(location));
        // What was just added can be at the end of a long list.
        let last = Id::unique("last selected");
        let is_new = ui.data(|data| data.get_temp::<Option<Location>>(last)).as_ref() != Some(&app.selected);
        ui.data_mut(|data| data.insert_temp(last, app.selected.clone()));
        Choices::show(ui, (Id::unique("translations"), area), (Role::ListBox, t.translations()), |ui, group| {
            ui.data_mut(|data| data.insert_temp(app::list_of_translations(), group.id()));
            let moved = group.moved(ui, selected, list.len(), Way::Down);
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = ROW_GAP;
                for (number, (location, info)) in list.iter().enumerate() {
                    let name = info.as_ref().map_or_else(|_| location.name(), |info| info.name.clone());
                    let row = row(ui, &name, &self.line_about(location, info), selected == Some(number));
                    if selected == Some(number) {
                        group.mark(ui, &row, theme::INSIDE);
                    }
                    if moved == Some(number) || row.clicked() || is_new && selected == Some(number) {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() || moved == Some(number) {
                        self.actions.push(Action::Select(location.clone()));
                    }
                }
            });
        });
    }

    /// What the list says of a translation.
    fn line_about(&self, location: &Location, info: &Result<Info, Error>) -> Line {
        let (app, t) = (self.app, self.t);
        let about = |info: &Info| format!("{} · {}", language::own_name(&info.language), info.version);
        let line = |text: &str, color, lamp| {
            let mut words = vec![text.to_owned()];
            words.extend(location.is_folder().then(|| t.a_draft().to_owned()));
            let mut others = app.translations().iter().filter_map(|(place, info)| Some((place, info.as_ref().ok()?)));
            let has_a_twin = |info| others.any(|other| are_twins((location, info), other));
            words.extend(info.as_ref().ok().is_some_and(has_a_twin).then(|| location.name()));
            Line { text: words.join(" · "), color, lamp }
        };
        let info = match info {
            Ok(info) => info,
            Err(Error::NewerFormat(_)) => return line(t.too_recent(), theme::BAD, None),
            Err(_) => return line(t.unreadable(), theme::BAD, None),
        };
        match (app.work(), app.state()) {
            (Some((Job::Install(_, _, new), _)), _) if is_same_version(info, new) => {
                line(t.is_installing(), theme::FAINT, Some(false))
            }
            // Nothing is whole in the game while it changes.
            (Some((Job::Install(..) | Job::Restore(_), _)), _) => line(&about(info), theme::FAINT, None),
            // Another version of the same translation is not in the game.
            (_, State::Translated(installed)) if is_same_version(info, &installed.translation) => {
                line(t.installed(), theme::FAINT, Some(true))
            }
            (_, State::Incomplete(Some(installed))) if is_same_version(info, &installed.translation) => {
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
        let list = ScrollArea::vertical().auto_shrink(false).id_salt(location);
        // Away from the round corner.
        let list = list.scroll_bar_rect(text.shrink2(vec2(0.0, 9.0)));
        within(ui, text.shrink2(vec2(6.0, 0.0)), |ui| {
            list.show(ui, |ui| {
                let margin = Margin { left: 14, right: 14, top: 16, bottom: 10 };
                Frame::new().inner_margin(margin).show(ui, |ui| match info {
                    Ok(info) => self.about(ui, location, info),
                    Err(error) => {
                        let title = ui.add(Label::new(theme::title(location.name(), 17.0)).wrap());
                        widgets::is_a_title(&title, &location.name());
                        readable(ui, theme::body(self.t.error(error)).color(theme::BAD));
                        if matches!(error, Error::NewerFormat(_)) {
                            ui.add_space(4.0);
                            self.button(ui, Kind::Secondary, self.t.update_the_program(), Action::About);
                        }
                    }
                });
                if !self.is_behind {
                    widgets::scroll_by_page(ui);
                }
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
                let title = ui.add(Label::new(theme::title(&info.name, 17.0)).wrap());
                widgets::is_a_title(&title, &info.name);
                ui.add(Label::new(theme::body(facts.join(" · "))).wrap());
            });
        });
        if !info.description.is_empty() {
            ui.add_space(4.0);
            readable(ui, theme::body(info.description.trim()).color(theme::TEXT));
        }
        if let Some(address) = info.website.as_deref().filter(|address| is_web_address(address)) {
            widgets::link(ui, address, address);
        }
        ui.add_space(8.0);
        match self.app.report(location) {
            None => {
                ui.label(theme::body(t.checking()));
            }
            Some(Err(error)) => readable(ui, theme::body(t.error(error)).color(theme::BAD)),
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
                let (kind, label) = self.what_to_install(info);
                let has_content = matches!(app.report(location), Some(Ok(report)) if !is_empty(report));
                let is_ready = is_free && has_content;
                let install = main_button(ui, is_ready, kind, label);
                if install.clicked() {
                    self.actions.push(Action::Install);
                } else if !is_ready {
                    let why = match app.report(location) {
                        _ if !is_free => t.wait().to_owned(),
                        None => t.checking().to_owned(),
                        Some(Err(error)) => t.error(error),
                        Some(Ok(_)) => t.nothing_translated().to_owned(),
                    };
                    widgets::explain(install, &why);
                }
            }
            let mut quiet = vec![(t.open_folder().to_owned(), Action::Open(location.path.clone()))];
            let leaving = app.leaving_with(&location.path);
            if leaving > 0 {
                let label = t.forget_all(leaving, location.is_folder());
                quiet.push((label, Action::Forget(location.path.clone())));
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
                let edit = theme::button_if(ui, is_free, Kind::Secondary, t.edit(), vec2(0.0, 36.0));
                if is_one_click(&edit) {
                    self.actions.push(Action::Edit(location.clone()));
                } else if !is_free {
                    widgets::explain(edit, t.wait());
                }
            }
            if has_room {
                for (label, action) in quiet {
                    let is_ready = self.can(&action);
                    let button = theme::button_if(ui, is_ready, Kind::Quiet, label, vec2(0.0, 36.0));
                    if is_one_click(&button) {
                        self.actions.push(action);
                    } else if !is_ready {
                        widgets::explain(button, t.wait());
                    }
                }
            } else {
                let more = widgets::icon_button(ui, Icon::More, t.more());
                widgets::menu(&more, t.more(), RectAlign::TOP_END, |ui| {
                    for (label, action) in quiet {
                        self.menu_item(ui, &label, action);
                    }
                    if !is_free {
                        // Why some lines are gray: no words show next to them for the keyboard.
                        ui.label(theme::small(t.wait()));
                    }
                });
            }
        });
    }

    /// The main button for a translation: how much it calls for a click, and what it does.
    fn what_to_install(&self, info: &Info) -> (Kind, &'static str) {
        let (app, t) = (self.app, self.t);
        let Some(other) = installed(app).filter(|other| is_same(info, other)) else {
            return (Kind::Primary, t.install());
        };
        let has_failed = matches!(app.notice, Some(Notice::Failed(_) | Notice::Unread(_) | Notice::Crashed));
        match compare(&info.version, &other.version) {
            _ if info.version == other.version => {
                let is_fine = matches!(app.state(), State::Translated(_)) && !has_failed;
                (if is_fine { Kind::Secondary } else { Kind::Primary }, t.install_again())
            }
            Some(Ordering::Greater) => (Kind::Primary, t.update()),
            // An older version can come back, but nothing calls for it.
            Some(Ordering::Less | Ordering::Equal) => (Kind::Secondary, t.install()),
            None => (Kind::Primary, t.install()),
        }
    }

    /// The folder of the game, and the language of the window.
    fn footer(&mut self, ui: &mut Ui) {
        const LANGUAGES: f32 = 72.0;
        let (app, t) = (self.app, self.t);
        let area = ui.max_rect();
        let is_old = app.update.next().is_some();
        let (left, right) = area.split_left_right_at_x(area.right() - LANGUAGES);
        let (left, about) = left.split_left_right_at_x(left.right() - if is_old { 156.0 } else { 96.0 });
        let line = Layout::left_to_right(Align::Center);
        if let Some(game) = app.game() {
            within(ui, left, |ui| {
                ui.with_layout(line, |ui| {
                    ui.label(theme::small(t.game()));
                    let folder = language::short(game.root());
                    ui.scope(|ui| {
                        ui.set_max_width(ui.available_width() - 110.0);
                        ui.add(Label::new(theme::small(&folder).color(theme::SOFT)).truncate());
                    });
                    let is_ready = app.work().is_none();
                    let label = RichText::new(t.change()).small();
                    let change = theme::button_if(ui, is_ready, Kind::Quiet, label, vec2(0.0, 36.0));
                    // The line cuts a long folder: it is whole next to the button.
                    let words = if is_ready { &folder } else { t.wait() };
                    if widgets::explain(change.accessible_name(t.change_game()), words).clicked() {
                        self.actions.push(Action::Choose(Choice::Game));
                    }
                });
            });
        }
        within(ui, about, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                let label = if is_old { t.new_version() } else { t.about() };
                let button = theme::button(ui, Kind::Quiet, RichText::new(label).small());
                if is_old {
                    lamp(ui, button.rect.left_center(), true);
                }
                if button.clicked() {
                    self.actions.push(Action::About);
                }
            });
        });
        let area = Rect::from_center_size(right.center(), vec2(LANGUAGES, 30.0));
        let current = Language::ALL.iter().position(|&language| language == t);
        let about = (Role::RadioGroup, t.window_language());
        Choices::show(ui, (Id::unique("languages"), area), about, |ui, group| {
            let moved = group.moved(ui, current, Language::ALL.len(), Way::Across);
            for (number, language) in Language::ALL.into_iter().enumerate() {
                let width = LANGUAGES / Language::ALL.len() as f32;
                let place = Rect::from_min_size(area.min + vec2(width * number as f32, 0.0), vec2(width, 30.0));
                let button = language_button(ui, place, language, language == t);
                if language == t {
                    group.mark(ui, &button, 8);
                }
                if button.clicked() || moved == Some(number) {
                    self.actions.push(Action::Speak(language));
                }
            }
        });
    }

    fn button(&mut self, ui: &mut Ui, kind: Kind, label: &str, action: Action) {
        let response = match kind {
            Kind::Primary => main_button(ui, ui.is_enabled(), kind, label),
            // A button that takes the place of another one does not take its keyboard.
            _ => ui.push_id(label, |ui| theme::button(ui, kind, label)).inner,
        };
        if is_one_click(&response) {
            self.actions.push(action);
        }
    }

    /// Whether nothing is in the way of an action: the work in progress leaves little to do.
    fn can(&self, action: &Action) -> bool {
        self.app.work().is_none() || matches!(action, Action::Open(_))
    }

    fn menu_item(&mut self, ui: &mut Ui, label: &str, action: Action) {
        let is_ready = self.can(&action);
        let item = widgets::menu_item(ui, is_ready, label);
        if item.clicked() {
            self.actions.push(action);
        } else if !is_ready {
            item.on_hover_text(self.t.wait());
        }
    }
}

/// The button that does what the page is for. The keyboard goes there when it has no other place, and stays there
/// during the work.
fn main_button(ui: &mut Ui, is_ready: bool, kind: Kind, label: &str) -> Response {
    let button = theme::button_if(ui, is_ready, kind, label, theme::MAIN);
    ui.data_mut(|data| data.insert_temp(app::main_button(), (button.id, is_ready)));
    button
}

/// The second click of a double-click can fall on what has just come there.
pub fn is_one_click(button: &Response) -> bool {
    button.clicked() && !button.double_clicked() && !button.triple_clicked()
}

/// A text to read, on lines that are not too long.
fn readable(ui: &mut Ui, text: RichText) {
    ui.scope(|ui| {
        ui.set_max_width(READABLE.min(ui.available_width()));
        // An error can be sent to the author.
        ui.add(Label::new(text).wrap().selectable(true));
    });
}

/// What the list says of a translation under its name, and its lamp if it has one.
struct Line {
    text: String,
    color: Color32,
    lamp: Option<bool>,
}

/// One line of the list of translations.
fn row(ui: &mut Ui, name: &str, line: &Line, is_selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
    let words = format!("{name}, {}", line.text);
    widgets::is_an_option(&response, Role::ListBoxOption, &words, is_selected);
    widgets::line_back(ui, &response, is_selected);
    let mut room = rect.width() - 24.0;
    if let Some(is_on) = line.lamp {
        room -= 24.0;
        lamp(ui, pos2(rect.right() - 20.0, rect.center().y), is_on);
    }
    let mut is_cut = false;
    for (text, y) in [(theme::strong(name), 18.0), (theme::small(&line.text).color(line.color), 37.0)] {
        let text = WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Body);
        is_cut |= text.elided;
        ui.painter().galley(rect.min + vec2(12.0, y - text.size().y / 2.0), text, theme::TEXT);
    }
    if is_cut { response.on_hover_ui(|ui| _ = ui.label(format!("{name}\n{}", line.text))) } else { response }
}

/// Whether two translations of the list are the same version of the same one, and both files or both drafts: only
/// their names in the folders tell them apart.
fn are_twins((place, info): (&Location, &Info), (other, theirs): (&Location, &Info)) -> bool {
    place != other && place.is_folder() == other.is_folder() && is_same_version(info, theirs)
}

/// A title as large as its room lets it be.
fn largest(ui: &Ui, title: &str, (usual, room): (f32, f32), color: Color32, runs: bool) -> LayoutJob {
    let sizes = [usual, 40.0, 32.0, 26.0].into_iter().filter(|&size| size <= usual);
    let mut titles = sizes.map(|size| theme::headline(ui, title, size, color, runs));
    let fitting = titles.find(|title| ui.painter().layout_job(title.clone()).size().x <= room);
    fitting.unwrap_or_else(|| theme::headline(ui, title, 21.0, color, runs))
}

/// A line of the report: a name, a gauge and a number.
fn measure(ui: &mut Ui, name: &str, share: f32, value: &str) {
    const NAME: f32 = 92.0;
    let line = vec2(ui.available_width(), 24.0);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        let start = ui.cursor().left();
        ui.label(theme::body(name));
        ui.add_space((start + NAME - ui.cursor().left()).max(0.0));
        theme::gauge(ui, vec2((ui.available_width() - 60.0).max(40.0), 10.0), share);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(theme::strong(value)));
    });
}

fn language_button(ui: &mut Ui, rect: Rect, language: Language, is_current: bool) -> Response {
    let color = if is_current { theme::TEXT } else { theme::FAINT };
    let text = WidgetText::from(RichText::new(language.code()).small().color(color));
    let text = text.into_galley(ui, None, f32::INFINITY, TextStyle::Small);
    let response = ui.interact(rect, Id::unique(("language", language.code())), Sense::CLICK);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, language.name()));
    let touched = theme::touched(ui, &response, theme::HOVERED);
    if let Some(fill) = if is_current { Some(theme::SELECTED) } else { touched } {
        ui.painter().rect_filled(rect, 8, fill);
    }
    if is_current {
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.0, theme::EDGE), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - text.size() / 2.0, text, color);
    response.on_hover_ui(|ui| _ = ui.label(language.name()))
}

/// Covers the window while a file is held above it.
fn drop_here(ui: &Ui, title: &str, help: &str) {
    let painter = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::unique("drop")));
    let window = ui.ctx().content_rect();
    painter.rect_filled(window, 0, theme::SHADE);
    painter.rect_stroke(window.shrink(6.0), 10, Stroke::new(2.0, theme::HOT), StrokeKind::Inside);
    // In the middle, and on several lines in a narrow window.
    let lay = |text: &str, font: FontId, color| {
        let mut job = LayoutJob::simple(text.to_owned(), font, color, window.width() - 88.0);
        job.halign = Align::Center;
        painter.layout_job(job)
    };
    let title = lay(title, FontId::new(25.0, theme::display()), theme::TEXT);
    let help = lay(help, FontId::proportional(15.0), theme::SOFT);
    // On a plate of its own: what is under it would be in the way.
    let size = vec2(title.size().x.max(help.size().x) + 64.0, title.size().y + help.size().y + 56.0);
    let plate = Rect::from_center_size(window.center(), size);
    painter.rect(plate, 18, theme::CASE_TOP, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
    let below = plate.top() + 28.0 + title.size().y;
    painter.galley(pos2(plate.center().x, plate.top() + 24.0), title, theme::TEXT);
    painter.galley(pos2(plate.center().x, below + 4.0), help, theme::SOFT);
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

/// What is said of the last thing that was done, in the place of the state of the game.
struct Message {
    words: [String; 2],
    is_bad: bool,
}

impl Message {
    fn of(t: Language, notice: &Notice) -> Option<Self> {
        let (words, is_bad) = match notice {
            // The state of the game says it.
            Notice::Installed => return None,
            Notice::Failed(error) | Notice::Unread(error) => (t.failure(error), true),
            Notice::Crashed => ([t.crashed(), t.crashed_help()].map(str::to_owned), true),
            Notice::NoChooser => ([t.no_chooser(), t.no_chooser_help()].map(str::to_owned), true),
            Notice::NotUpdated(failure) => (t.update_failure(failure), true),
            Notice::Forgotten { places, count } => (t.forgotten(*count, places), false),
        };
        Some(Self { words, is_bad })
    }
}

/// Translations come from anyone: only links to the web are opened.
fn is_web_address(address: &str) -> bool {
    ["https://", "http://"].iter().any(|scheme| address.starts_with(scheme))
}
