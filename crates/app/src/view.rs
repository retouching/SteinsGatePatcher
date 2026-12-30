//! What the window shows.

use std::cmp::Ordering;
use std::io::ErrorKind;
use std::time::Duration;

use eframe::egui::accesskit::Node;
use eframe::egui::emath::easing;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Align2, Color32, Event, FontId, Frame, Id, Key, Label, LayerId, Layout, Margin, Order, Popup, Rect,
    RectAlign, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, UiBuilder,
    Vec2, WidgetText, lerp, pos2, vec2,
};
use sgp_engine::{Error, Info, Location, Problem, Report, State};

use crate::app::{self, Action, App, Notice, compare, is_same, is_same_version};
use crate::button::{self, Button};
use crate::dialogs::{self, Around};
use crate::language::{self, Language};
use crate::meter::Meter;
use crate::studio::{self, Part};
use crate::system::{self, Choice};
use crate::task::{Found, Job};
use crate::theme;
use crate::update;
use crate::widgets::{self, Choices, INSET, Icon, Way, case_front, lamp, page, within, within_color};

/// Room on the sides of the window: a share of it, between these two.
const SIDE: f32 = 0.025;
const SIDES: [f32; 2] = [16.0, 24.0];
/// Width from which the content stops growing with the window.
const WIDEST: f32 = 1400.0;
/// Width under which the titles are smaller.
const NARROW: f32 = 850.0;
const FOOTER: f32 = 52.0;
/// Width of the list of translations, which is a share of a narrow window, height of its title and of its lines.
const LIST: f32 = 290.0;
const SHARE: f32 = 0.375;
const HEADER: f32 = 56.0;
const ROW: f32 = 54.0;
const ROW_GAP: f32 = 2.0;
/// What a warning adds to a line of the list.
const WARNING: f32 = 20.0;
/// Height of a line of the title of a translation.
const TITLE: f32 = 23.0;
/// Room for the button that closes a message, after its title.
const CROSS: f32 = 48.0;
/// Height that is enough for a translation. What the window has left goes to the tubes.
const ENOUGH: f32 = 384.0;
/// The least that the tubes leave: the title of the list, and three lines.
const LEAST: f32 = HEADER + 3.0 * (ROW + ROW_GAP) + 8.0;
/// Width of the texts to read: the eye loses its place in longer lines.
const READABLE: f32 = 520.0;
/// The window when it opens: a translation shows whole.
pub const USUAL: Vec2 = vec2(980.0, 750.0);
/// Under this size, the content scrolls: nothing would be left of it otherwise.
pub const SMALLEST: Vec2 = vec2(640.0, 420.0);

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        theme::notice_the_keyboard(ui.ctx());
        theme::rest_the_cursor(ui);
        answer_once(ui);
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
        if self.dialog.is_some() {
            // Nothing can be used there: the people who listen to the window only hear the dialog.
            ui.ctx().accesskit_node_builder(ui.unique_id(), Node::set_hidden);
        }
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
            let around = Around {
                edition: self.edition(),
                problems,
                update: &self.update,
                follows_updates,
                is_on_discord: !self.config.hides_from_discord,
                is_free: self.work().is_none(),
            };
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
        let height = |(_, info): &(Location, Result<Info, Error>)| {
            let has_a_warning = info.as_ref().is_ok_and(|info| self.other_language(info).is_some());
            ROW + ROW_GAP + if has_a_warning { WARNING } else { 0.0 }
        };
        let list = HEADER + self.translations().iter().map(height).sum::<f32>() + 8.0;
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
                    let name = t.picture(&picture.name, picture.screen);
                    return [t.drop_a_picture(&name), size.map_or_default(|size| t.size_of_the_picture(size))];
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
        } else if let Some(message) = self.app.notice.as_ref().and_then(|notice| Message::of(self.t, notice)) {
            let [title, help] = &message.words;
            widgets::announce(ui, "game", &format!("{title}. {help}"), message.is_bad);
            page(ui, above, title, help, |_| {});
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
            let (list, details) = panel.split_left_right_at_x((panel.left() + LIST.min(panel.width() * SHARE)).round());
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
        let button = match (app.work(), app.state(), &app.notice) {
            (Some((Job::Install(..) | Job::Update(..), _)), ..) => Some((Button::new(t.cancel()), Action::Cancel)),
            (Some(_), ..) => None,
            (None, _, Some(Notice::NotUpdated(failure))) if failure.can_be_tried_again() => {
                Some((Button::new(t.try_again()), Action::Update))
            }
            (None, _, Some(Notice::NotUpdated(_))) => {
                let page = Action::Browse(update::PAGE.to_owned());
                Some((Button::new(t.download_page()).opens_the_browser(), page))
            }
            (None, _, Some(Notice::Forgotten { places, count })) => {
                Some((Button::new(t.put_back(*count)), Action::Remember(places.clone())))
            }
            // Without a game, the page under it has this button.
            (None, _, Some(Notice::Failed(Error::NotAGame(_)))) if app.game().is_some() => {
                Some((Button::new(t.choose_game()), Action::Choose(Choice::Game)))
            }
            (None, State::Original, _) => None,
            (None, ..) => Some((Button::new(t.restore()), Action::Restore)),
        };
        let room = area.width() - button.as_ref().map_or(0.0, |(button, _)| button.width(ui) + 20.0);
        let is_a_message = message.is_some();
        let is_bad = message.as_ref().map_or(app.is_incomplete(), |message| message.is_bad);
        let [title, detail] = message.map_or_else(|| self.state_of_the_game(), |message| message.words);
        widgets::announce(ui, "game", &self.announcement(&title, &detail), is_bad);
        let color = if is_bad { theme::BAD } else { theme::TEXT };
        let title_room = if is_a_message { room - CROSS } else { room };
        let letters = largest(ui, &title, (place.size, title_room), color, app.work().is_some());
        let middle = area.left_top() + vec2(0.0, place.title);
        // What went wrong is in the last words of a long title, which go on a second line.
        let letters = widgets::balanced(ui, &letters, title_room, 2);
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
            let cross = middle + vec2(shown.rect.width() + CROSS - button::HEIGHT / 2.0, 0.0);
            let cross = Rect::from_center_size(cross, Vec2::splat(button::HEIGHT));
            let is_left = !self.is_behind && ui.input(|input| input.key_pressed(Key::Escape));
            if within(ui, cross, |ui| ui.add(Button::icon(Icon::Cross, t.close()))).clicked() || is_left {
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
        if let Some((button, action)) = button {
            // It stays the same one when a message comes before it.
            let place = UiBuilder::new().scope_id(Id::unique("button of the game")).max_rect(line);
            ui.scope_builder(place.layout(Layout::left_to_right(Align::Center)), |ui| {
                button::at_the_end(ui, button.width(ui));
                self.button(ui, button, action);
            });
        }
        place.height + more + (height - one_line).round()
    }

    /// A title and a line, when nothing went wrong.
    fn state_of_the_game(&self) -> [String; 2] {
        let (app, t) = (self.app, self.t);
        let step = |work: &str, share: f32| format!("{work} {}", t.percent(share.into()));
        match (app.work(), app.state()) {
            (Some((Job::Install(_, _, info, _), share)), _) => [step(t.installing(), share), info.name.clone()],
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
            Some((Job::Install(_, _, info, _), _)) => format!("{}. {}", self.t.installing(), info.name),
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
                self.button(ui, Button::main(t.choose_game()).unless(self.why_wait()), Action::Choose(Choice::Game));
            });
        });
    }

    fn no_translation(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let help = if system::can_drop_files() { t.add_help_drop() } else { t.add_help() };
        let reason = self.why_wait();
        page(ui, area, t.add_first(), help, |ui| {
            widgets::line_of_buttons(ui, "add", |ui| {
                let add = Button::main(t.choose_translation()).unless(reason);
                self.button(ui, add, Action::Choose(Choice::Translation));
            });
            // For those who write one.
            widgets::line_of_buttons(ui, "start", |ui| {
                self.button(ui, Button::new(t.new_translation()).unless(reason), Action::New);
                self.button(ui, Button::new(t.choose_folder()).unless(reason), Action::Choose(Choice::Folder));
            });
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        let (app, t) = (self.app, self.t);
        let (header, rows) = ui.max_rect().split_top_bottom_at_y(ui.max_rect().top() + HEADER);
        let header = Rect::from_min_max(header.min + vec2(INSET, 0.0), header.max - vec2(8.0, 0.0));
        within(ui, header, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let add = ui.add(Button::new(t.add()).opens_a_menu().unless(self.why_wait()));
                widgets::menu(&add, t.add(), RectAlign::BOTTOM_END, |ui| {
                    self.menu_item(ui, t.choose_translation(), None, Action::Choose(Choice::Translation));
                    ui.separator();
                    self.menu_item(ui, t.new_translation(), None, Action::New);
                    self.menu_item(ui, t.choose_folder(), None, Action::Choose(Choice::Folder));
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
            // In the middle of the margin.
            ui.spacing_mut().scroll.bar_outer_margin = -5.5;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = ROW_GAP;
                for (number, (location, info)) in list.iter().enumerate() {
                    let name = info.as_ref().map_or_else(|_| location.name(), |info| info.name.clone());
                    let (row, whole) = row(ui, &name, &self.line_about(location, info), selected == Some(number));
                    if selected == Some(number) {
                        group.mark(ui, &row, theme::INSIDE);
                        whole.inspect(|words| group.explain(&row, words));
                    }
                    if moved == Some(number) || row.clicked() || is_new && selected == Some(number) {
                        row.scroll_to_me(None);
                    }
                    if is_one_click(&row) || moved == Some(number) {
                        self.actions.push(Action::Select(location.clone()));
                    }
                }
            });
        });
    }

    /// What the list says of a translation.
    fn line_about(&self, location: &Location, info: &Result<Info, Error>) -> Line {
        let (app, t) = (self.app, self.t);
        let line = |text: &str, color, lamp| {
            let mut words = vec![text.to_owned()];
            words.extend(location.is_folder().then(|| t.a_draft().to_owned()));
            let mut others = app.translations().iter().filter_map(|(place, info)| Some((place, info.as_ref().ok()?)));
            let has_a_twin = |info| others.any(|other| are_twins((location, info), other));
            words.extend(info.as_ref().ok().is_some_and(has_a_twin).then(|| location.name()));
            Line { text: words.join(" · "), warning: None, color, lamp }
        };
        let about = |info: &Info| Line {
            warning: app.other_language(info).map(|_| t.better_in(info.edition)),
            ..line(&format!("{} · {}", language::own_name(&info.language), info.version), theme::FAINT, None)
        };
        let info = match info {
            Ok(info) => info,
            Err(Error::NewerFormat(_)) => return line(t.too_recent(), theme::BAD, None),
            Err(error) if is_gone(error) => return line(t.not_found(), theme::FAINT, None),
            Err(_) => return line(t.unreadable(), theme::BAD, None),
        };
        match (app.work(), app.state()) {
            (Some((Job::Install(_, _, new, _), _)), _) if is_same_version(info, new) => {
                line(t.is_installing(), theme::FAINT, Some(false))
            }
            // Nothing is whole in the game while it changes.
            (Some((Job::Install(..) | Job::Restore(_), _)), _) => about(info),
            // Another version of the same translation is not in the game, nor what was written since.
            _ if app.is_in_the_game(location, info) => line(t.installed(), theme::FAINT, Some(true)),
            (_, State::Incomplete(Some(installed))) if is_same_version(info, &installed.translation) => {
                line(t.is_incomplete(), theme::BAD, Some(false))
            }
            _ => about(info),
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
                        let words = theme::body(self.error_of(location, error));
                        readable(ui, if is_gone(error) { words } else { words.color(theme::BAD) });
                    }
                });
                if !self.is_behind {
                    widgets::scroll_by_page(ui);
                }
            });
        });
        ui.painter().hline(bar.x_range().shrink(1.0), bar.top(), (1.0, theme::LINE));
        within(ui, bar.shrink2(vec2(INSET, 0.0)), |ui| self.actions(ui, location, info));
    }

    fn about(&mut self, ui: &mut Ui, location: &Location, info: &Info) {
        let t = self.t;
        ui.spacing_mut().item_spacing.y = 5.0;
        let problems =
            self.app.report(location).and_then(|report| report.as_ref().ok()).map(|report| &report.problems[..]);
        let mut facts =
            vec![language::own_name(&info.language).to_owned(), t.version(&info.version), t.from(info.edition)];
        facts.extend((!info.authors.is_empty()).then(|| t.by(&info.authors)));
        let mut room = ui.available_width();
        if let Some(problems) = problems.filter(|problems| !problems.is_empty()) {
            let words = t.problems(problems.len());
            let button = Button::new(&words);
            room -= button.width(ui) + ui.spacing().item_spacing.x;
            // In the middle of the first line of the title, which does not move for it.
            let line = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), TITLE));
            let size = vec2(button.width(ui), button::HEIGHT);
            let place = Align2::RIGHT_CENTER.align_size_within_rect(size, line);
            self.button(&mut ui.new_child(UiBuilder::new().max_rect(place)), button, Action::Review);
        }
        ui.scope(|ui| {
            ui.set_max_width(room);
            let title = ui.add(Label::new(theme::title(&info.name, 17.0)).wrap());
            widgets::is_a_title(&title, &info.name);
            ui.add(Label::new(theme::body(facts.join(" · "))).wrap());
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
            Some(Err(error)) => readable(ui, theme::body(self.error_of(location, error)).color(theme::BAD)),
            Some(Ok(report)) if report.is_empty() && report.problems.is_empty() => {
                ui.add(Label::new(theme::body(t.nothing_to_install(0, report.to_review))).wrap());
            }
            Some(Ok(report)) => {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (section, coverage) in &report.sections {
                    let share = coverage.share();
                    measure(ui, t.section(*section), share as f32, &t.percent(share));
                }
                let pictures = (report.pictures > 0).then(|| t.pictures_replaced(report.pictures));
                let lines = (report.lines > 0).then(|| t.lines_of_the_videos(report.lines));
                for text in pictures.into_iter().chain(lines) {
                    ui.add_space(3.0);
                    ui.label(theme::body(text));
                }
            }
        }
    }

    /// What can be done with the selected translation. The line ends with what puts something new in the game.
    fn actions(&mut self, ui: &mut Ui, location: &Location, info: &Result<Info, Error>) {
        let (app, t) = (self.app, self.t);
        let mut main = match info {
            Ok(info) => {
                let (label, is_main, reason) = self.install(location, info);
                Some((label, is_main, reason, Action::Install))
            }
            Err(Error::NewerFormat(_)) => Some((t.update_the_program(), true, None, Action::About)),
            Err(_) => None,
        };
        // The rest, each with what it waits for.
        let mut others = vec![(t.open_folder().to_owned(), None, Action::Open(location.path.clone()))];
        let leaving = app.leaving_with(&location.path);
        if leaving > 0 {
            let reason = self.why_wait().map(str::to_owned);
            others.push((t.forget_all(leaving, location.is_folder()), reason, Action::Forget(location.path.clone())));
        }
        // All that a file has is already there. Whoever has a draft is used to this button.
        let is_done = !location.is_folder() && info.as_ref().is_ok_and(|info| app.is_in_the_game(location, info));
        if let Some((label, _, reason, action)) = main.take_if(|_| is_done) {
            others.insert(0, (label.to_owned(), reason, action));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let gap = ui.spacing().item_spacing.x;
            let end = main.as_ref().map_or(0.0, |(label, ..)| Button::new(label).width(ui) + 2.0 * gap);
            if info.is_ok() {
                let edit = Button::new(t.edit()).unless(self.why_wait());
                self.button(ui, edit, Action::Edit(location.clone()));
            }
            let room = others.iter().map(|(label, ..)| Button::new(label).width(ui) + gap).sum::<f32>() - gap;
            if info.is_err() && room + end <= ui.available_width() {
                for (label, reason, action) in others {
                    self.button(ui, Button::new(&label).unless(reason.as_deref()), action);
                }
            } else {
                let more = ui.add(Button::more(ui, t, ui.available_width() - end));
                widgets::menu(&more, t.more_actions(), RectAlign::TOP_START, |ui| {
                    let reason = others.iter().find_map(|(_, reason, _)| reason.clone());
                    for (label, reason, action) in others {
                        self.menu_item(ui, &label, reason.as_deref(), action);
                    }
                    if let Some(reason) = reason {
                        // Why some lines are gray: no words show next to them for the keyboard.
                        ui.label(theme::small(reason));
                    }
                });
            }
            if let Some((label, is_main, reason, action)) = main {
                let main = Button::new(label).main_if(is_main).unless(reason.as_deref());
                button::at_the_end(ui, main.width(ui));
                if is_one_click(&main_button(ui, main)) {
                    self.actions.push(action);
                }
            }
        });
    }

    /// What the last button for a translation does, whether something calls for it, and why it cannot be used yet.
    fn install(&self, location: &Location, info: &Info) -> (&'static str, bool, Option<String>) {
        let (app, t) = (self.app, self.t);
        let (label, is_main) = self.what_to_install(location, info);
        let reason = match app.report(location) {
            _ if app.work().is_some() => Some(t.wait().to_owned()),
            None => Some(t.checking().to_owned()),
            Some(Err(error)) => Some(self.error_of(location, error)),
            Some(Ok(report)) => why_nothing(t, report).map(str::to_owned),
        };
        (label, is_main, reason)
    }

    /// Why a translation cannot be read. The one who has its folder writes it, and can repair it.
    fn error_of(&self, location: &Location, error: &Error) -> String {
        if location.is_folder() { self.t.error_in_the_studio(error) } else { self.t.error(error) }
    }

    fn what_to_install(&self, location: &Location, info: &Info) -> (&'static str, bool) {
        let (app, t) = (self.app, self.t);
        let Some(other) = app.installed().map(|other| &other.translation).filter(|other| is_same(info, other)) else {
            return (t.install(), true);
        };
        match compare(&info.version, &other.version) {
            // The game needs it when something is missing there, or when its texts are not the last ones.
            _ if info.version == other.version => match app.state() {
                State::Translated(_) if app.is_in_the_game(location, info) => (t.install_again(), false),
                State::Translated(_) => (t.update(), true),
                _ => (t.install_again(), true),
            },
            Some(Ordering::Greater) => (t.update(), true),
            // An older version can come back, but nothing calls for it.
            Some(Ordering::Less | Ordering::Equal) => (t.install(), false),
            None => (t.install(), true),
        }
    }

    /// The folder of the game, and the language of the window.
    fn footer(&mut self, ui: &mut Ui) {
        let (app, t) = (self.app, self.t);
        let area = ui.max_rect();
        let line = Layout::left_to_right(Align::Center);
        let gap = ui.spacing().item_spacing.x;
        let languages = Language::ALL.map(|language| (language, language.name()));
        let (words, about) = (widgets::width_of_a_choice(ui, &languages), self.about_the_program());
        let (left, right) = area.split_left_right_at_x(area.right() - words - 2.0 * gap - about.width(ui));
        if let Some(game) = app.game() {
            within(ui, left.with_max_x(left.right() - 2.0 * gap), |ui| {
                ui.with_layout(line, |ui| {
                    ui.label(theme::small(t.game()));
                    let folder = language::short(game.root());
                    // The line cuts a long folder: it is whole next to the button.
                    let change = Button::new(t.change()).named(t.change_game()).help(&folder).unless(self.why_wait());
                    ui.scope(|ui| {
                        ui.set_max_width(ui.available_width() - change.width(ui) - gap);
                        ui.add(Label::new(theme::small(&folder).color(theme::SOFT)).truncate());
                    });
                    self.button(ui, change, Action::Choose(Choice::Game));
                });
            });
        }
        within(ui, right, |ui| ui.with_layout(line, |ui| self.button(ui, about, Action::About)));
        let news = app.update.next().and_then(|_| t.update_state(&app.update)).unwrap_or_default();
        widgets::announce(ui, "new version", &news, false);
        let area = right.with_min_x(right.right() - words);
        if let Some(language) = within(ui, area, |ui| widgets::choice(ui, area, t.window_language(), t, &languages)) {
            self.actions.push(Action::Speak(language));
        }
    }

    fn about_the_program(&self) -> Button<'static> {
        let is_old = self.app.update.next().is_some();
        if is_old { Button::new(self.t.new_version()).has_news() } else { Button::new(self.t.about()) }
    }

    fn button(&mut self, ui: &mut Ui, button: Button<'_>, action: Action) {
        let response = if button.is_main() {
            main_button(ui, button)
        } else {
            // A button that takes the place of another one does not take its keyboard. Its words are not what it is:
            // they change with the language of the window.
            ui.push_id(std::mem::discriminant(&action), |ui| ui.add(button)).inner
        };
        if is_one_click(&response) {
            self.actions.push(action);
        }
    }

    /// Why most of the buttons are gray, while some work is in progress.
    fn why_wait(&self) -> Option<&'static str> {
        self.app.work().is_some().then_some(self.t.wait())
    }

    /// A line of a menu, gray as long as there is a reason for it.
    fn menu_item(&mut self, ui: &mut Ui, label: &str, reason: Option<&str>, action: Action) {
        let item = widgets::menu_item(ui, reason.is_none(), label);
        if item.clicked() {
            self.actions.push(action);
        } else if let Some(reason) = reason {
            item.on_hover_text(reason);
        }
    }
}

/// The button that does what the page is for. The keyboard goes there when it has no other place, and stays there
/// during the work.
fn main_button(ui: &mut Ui, button: Button<'_>) -> Response {
    let is_ready = button.is_ready() && ui.is_enabled();
    let button = ui.add(button);
    ui.data_mut(|data| data.insert_temp(app::main_button(), (button.id, is_ready)));
    button
}

/// Held down, a key answers once: what it has just opened must be read first, and a field that opens stays empty.
fn answer_once(ui: &Ui) {
    let kept = Id::unique("key that answered");
    let is_writing = ui.ctx().text_edit_focused();
    let mut held = ui.data(|data| data.get_temp::<Option<Key>>(kept)).flatten();
    ui.input_mut(|input| {
        input.events.retain(|event| match event {
            Event::Key { key: key @ (Key::Enter | Key::Space), pressed, repeat, .. } => {
                if !repeat {
                    held = (*pressed && !is_writing).then_some(*key);
                }
                !repeat || is_writing && held.is_none()
            }
            Event::Text(text) => held != Some(Key::Space) || text != " ",
            _ => true,
        });
    });
    ui.data_mut(|data| data.insert_temp(kept, held));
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
    /// What to know before an installation, on a line of its own.
    warning: Option<String>,
    color: Color32,
    lamp: Option<bool>,
}

/// One line of the list of translations, and all its words if some of them are cut.
fn row(ui: &mut Ui, name: &str, line: &Line, is_selected: bool) -> (Response, Option<String>) {
    let height = ROW + line.warning.as_ref().map_or(0.0, |_| WARNING);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::CLICK);
    let lines = || [name, &line.text].into_iter().chain(line.warning.as_deref()).collect::<Vec<_>>();
    let words = lines().join(", ");
    widgets::is_an_option(&response, Role::ListBoxOption, &words, is_selected);
    widgets::line_back(ui, &response, is_selected);
    let mut room = rect.width() - 24.0;
    if let Some(is_on) = line.lamp {
        room -= 24.0;
        lamp(ui.painter(), pos2(rect.right() - 20.0, rect.center().y), is_on);
    }
    let mut is_cut = false;
    let mut write = |text: RichText, x: f32, y: f32| {
        let text = WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room - x, TextStyle::Body);
        is_cut |= text.elided;
        ui.painter().galley(rect.min + vec2(12.0 + x, y - text.size().y / 2.0), text, theme::TEXT);
    };
    write(theme::strong(name), 0.0, 18.0);
    write(theme::small(&line.text).color(line.color), 0.0, 37.0);
    if let Some(warning) = &line.warning {
        write(theme::small(warning).color(theme::CORE), 20.0, 57.0);
        Icon::Warning.paint(ui.painter(), rect.min + vec2(19.0, 57.0), theme::HOT);
    }
    let whole = is_cut.then(|| lines().join("\n"));
    let response = match &whole {
        Some(words) => response.on_hover_ui(|ui| _ = ui.label(words)),
        None => response,
    };
    (response, whole)
}

/// Whether the list says the same of two translations, both files or both drafts: only their names in the folders tell
/// them apart.
fn are_twins((place, info): (&Location, &Info), (other, theirs): (&Location, &Info)) -> bool {
    let words = |info: &Info| [&info.name, &info.language, &info.version].map(String::clone);
    place != other && place.is_folder() == other.is_folder() && words(info) == words(theirs)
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
    painter.rect(plate, widgets::DIALOG, theme::CASE_TOP, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
    let below = plate.top() + 28.0 + title.size().y;
    painter.galley(pos2(plate.center().x, plate.top() + 24.0), title, theme::TEXT);
    painter.galley(pos2(plate.center().x, below + 4.0), help, theme::SOFT);
}

/// The middle of the case, where the content is.
fn content(case: Rect) -> Rect {
    let [smallest, usual] = SIDES;
    let side = (case.width() * SIDE).round().clamp(smallest, usual);
    let width = (case.width() - 2.0 * side).min(WIDEST);
    Rect::from_center_size(case.center(), vec2(width, case.height()))
}

/// The file was moved or deleted, or its disk is away: nothing is wrong with the translation.
fn is_gone(error: &Error) -> bool {
    matches!(error, Error::Io { source, .. } if source.kind() == ErrorKind::NotFound)
}

/// Why a translation has nothing for the game, if this is so.
pub fn why_nothing(t: Language, report: &Report) -> Option<&'static str> {
    let is_wrong = |problem: &&Problem| problem.line > 0 && problem.kind.is_ignored();
    report.is_empty().then(|| t.nothing_to_install(report.problems.iter().filter(is_wrong).count(), report.to_review))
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
