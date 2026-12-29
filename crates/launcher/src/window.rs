//! The window: what the player does, and what the pages show.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, Vec2, ViewportCommand, vec2};
use sgp_engine::Game;

use crate::controller::{self, ACTIONS, Connected, Controller, Found, Source};
use crate::fonts;
use crate::game::{Play, Step};
use crate::pages::{self, Bar, Menu, Name, Page, SIZE, Textures};
use crate::pictures::Pictures;
use crate::settings::{Display, Settings, USUAL};
use crate::stage::{PEACH, Pick, Stage, WHITE};
use crate::texts::{Texts, fill};

/// A search is always seen for a while.
pub const SEARCH: Duration = Duration::from_millis(700);

/// The name of the dial. Nobody reads it: there is no text next to it.
pub const STARTING: &str = "Starting";

/// The game. It stays once the window is closed: the program waits for its end.
pub type Shared = Arc<Mutex<Play>>;

pub fn of(play: &Shared) -> MutexGuard<'_, Play> {
    play.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Actions(u8),
    Controllers,
}

pub struct Search {
    found: Receiver<Found>,
    since: Instant,
    /// The player asked for it.
    pub is_wanted: bool,
}

/// What the window needs to know before it opens.
pub struct Start {
    /// `None` when its files cannot be read. It can start all the same.
    pub game: Option<Game>,
    pub texts: Texts,
    /// The font of the translation.
    pub font: Option<Vec<u8>>,
    /// The folder of the settings of the game.
    pub settings: Option<PathBuf>,
    pub controllers: Source,
}

pub struct Window {
    play: Shared,
    texts: Texts,
    page: Page,
    /// Shows until the next click.
    pub problem: Option<String>,
    settings: Option<Settings>,
    folder: PathBuf,
    /// The controllers that are connected, once Windows has answered.
    connected: Option<Vec<Connected>>,
    /// The last line of the log about them.
    note: String,
    source: Source,
    pub search: Option<Search>,
    /// What the search gave, until the next click.
    pub notice: Option<String>,
    controller: Option<Controller>,
    list: Option<List>,
    pictures: Receiver<(Pictures, Vec<String>)>,
    pub textures: Textures,
    /// Follows the mouse slowly, from -1 to 1.
    lean: Vec2,
    is_fitted: bool,
}

impl Window {
    pub fn new(ctx: &egui::Context, play: Shared, start: Start) -> Self {
        let Start { game, texts, font, settings: folder, controllers: source } = start;
        let font = font.filter(|font| {
            let is_readable = fonts::is_readable(&texts, font);
            if !is_readable {
                of(&play).note("the font of the translation cannot be read");
            }
            is_readable
        });
        ctx.set_fonts(fonts::only(&texts, font));
        ctx.set_theme(egui::Theme::Dark);
        // The bar of the window keeps the colors of the system.
        ctx.options_mut(|options| options.sync_window_theme = false);
        ctx.all_styles_mut(|style| style.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand));
        let (sender, pictures) = channel();
        if let Some(game) = game {
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let _ = sender.send(Pictures::read(&game));
                wake.request_repaint();
            });
        }
        let settings = folder.as_deref().map(Settings::open);
        match &settings {
            Some(Err(error)) => of(&play).note(&format!("settings not read: {error}")),
            None => of(&play).note("no folder for the settings"),
            Some(Ok(_)) => {}
        }
        let mut window = Self {
            play,
            texts,
            page: Page::Home,
            problem: None,
            settings: settings.and_then(Result::ok),
            folder: folder.unwrap_or_default(),
            connected: None,
            note: String::new(),
            source,
            search: None,
            notice: None,
            controller: None,
            list: None,
            pictures,
            textures: Textures::new(ctx),
            lean: Vec2::ZERO,
            is_fitted: false,
        };
        window.read_controller();
        window.look(ctx, false);
        window
    }

    fn read_controller(&mut self) {
        let number = self.settings.as_ref().and_then(Settings::controller);
        self.controller = number.and_then(|number| {
            Controller::open(&self.folder, number)
                .inspect_err(|error| of(&self.play).note(&format!("buttons not read: {error}")))
                .ok()
        });
    }

    fn saved(&mut self, result: std::io::Result<()>) {
        if let Err(error) = result {
            of(&self.play).note(&format!("settings not saved: {error}"));
            self.problem = Some(self.texts.not_saved.clone());
        }
    }

    fn look(&mut self, ctx: &egui::Context, is_wanted: bool) {
        let wake = ctx.clone();
        let found = controller::look(self.source.clone(), move || wake.request_repaint());
        self.search = Some(Search { found, since: Instant::now(), is_wanted });
        self.notice = None;
        self.list = None;
    }

    /// Takes the answer of the search, when it is there.
    fn find(&mut self) {
        let Some(search) = &self.search else { return };
        if search.is_wanted && search.since.elapsed() < SEARCH {
            return;
        }
        let Ok(Found { controllers, note }) = search.found.try_recv() else { return };
        let is_wanted = search.is_wanted;
        self.search = None;
        if note != self.note {
            of(&self.play).note(&note);
            self.note = note;
        }
        let is_first = self.connected.is_none();
        let before = self.connected.take().unwrap_or_default();
        let newest = controllers.iter().rposition(|one| !before.contains(one));
        let newest = newest.map(|rank| (rank, controllers[rank].name.clone()));
        if controllers != before {
            self.list = None;
        }
        self.connected = Some(controllers);
        if !is_wanted {
            // Nobody has chosen a controller yet: the first one works at once.
            if is_first && newest.is_some() && self.settings.as_ref().is_some_and(|settings| settings.is_new) {
                self.choose(0);
            }
            return;
        }
        let Some((rank, name)) = newest else {
            self.notice = Some(self.texts.no_new_controller.clone());
            return;
        };
        self.notice = Some(fill(&self.texts.new_controller, "new_controller", &name));
        // The one of the player is not connected: the new one works at once.
        if self.chosen().is_none() {
            self.choose(rank);
        }
    }

    /// The controller of the settings of the game, when it is connected.
    fn chosen(&self) -> Option<usize> {
        let number = self.settings.as_ref()?.controller()?;
        self.connected.as_ref()?.iter().position(|one| one.number == number)
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.notice = None;
        self.list = None;
        self.problem = None;
    }

    /// Whether the game is starting.
    fn follow(&mut self, ctx: &egui::Context) -> bool {
        match of(&self.play).step() {
            Step::Waiting => return false,
            Step::Starting => ctx.request_repaint_after(Duration::from_millis(100)),
            Step::Started => ctx.send_viewport_cmd(ViewportCommand::Close),
            Step::Closed => {
                self.problem = Some(self.texts.closed.clone());
                return false;
            }
        }
        true
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let Ok((pictures, reasons)) = self.pictures.try_recv() else { return };
        for reason in reasons {
            of(&self.play).note(&format!("picture missing: {reason}"));
        }
        self.textures.receive(ctx, &pictures);
    }

    /// Everything steps aside when the settings open.
    fn scenery(&mut self, stage: &Stage) {
        let (ui, ctx) = (stage.ui, stage.ui.ctx());
        let id = ui.scope_id();
        let is_open = self.page != Page::Home;
        let slow = egui::emath::easing::cubic_out;
        let away = ctx.animate_bool_with_time_and_easing(id.with("away"), is_open, 0.45, slow);
        let seen = ctx.animate_bool_with_time(id.with("seen"), self.textures.has_the_game(), 0.3);
        let (mouse, time) = ui.input(|input| (input.pointer.hover_pos(), input.stable_dt));
        let wanted = mouse.map_or(self.lean, |at| (at - stage.at(0.0, 0.0)) / SIZE * 2.0 - Vec2::splat(1.0));
        // As fast on every screen, whatever its number of images each second.
        self.lean += (wanted - self.lean) * (1.0 - (-7.7 * time).exp());
        if (wanted - self.lean).length() > 0.004 && !is_open {
            ctx.request_repaint();
        }
        pages::scenery(stage, &self.textures, away, seen, self.lean);
    }

    fn home(&mut self, stage: &Stage) {
        let ctx = stage.ui.ctx();
        let is_starting = self.follow(ctx);
        if let Some(credit) = &self.texts.credit {
            pages::credit(stage, credit);
        }
        let (clicked, end) = pages::home(stage, &self.texts, !is_starting);
        match clicked {
            Some(Menu::Play) => {
                self.problem = of(&self.play).start().err().map(|_| self.texts.not_started.clone());
                ctx.request_repaint();
            }
            Some(Menu::Settings) => self.go(Page::Screen),
            Some(Menu::Quit) => ctx.send_viewport_cmd(ViewportCommand::Close),
            None => {}
        }
        if is_starting {
            stage.dial(stage.at(end + 36.0, 402.0), 28.0, STARTING);
        } else if let Some(problem) = &self.problem {
            pages::problem(stage, problem);
        }
    }

    fn settings(&mut self, stage: &Stage) {
        let ctx = stage.ui.ctx();
        let has_usual = match self.page {
            Page::Controller => self.chosen().is_some() && self.controller.is_some(),
            _ => self.settings.is_some(),
        };
        match pages::bar(stage, &self.texts, self.page, has_usual) {
            Some(Bar::Go(page)) => {
                self.go(page);
                if page == Page::Controller && self.search.is_none() {
                    self.look(ctx, false);
                }
                return;
            }
            Some(Bar::Usual) if self.page == Page::Screen => self.set_display(USUAL),
            Some(Bar::Usual) => self.change(Controller::reset),
            None => {}
        }
        match (&self.settings, self.page) {
            (None, _) => pages::no_settings(stage, &self.texts),
            (Some(settings), Page::Screen) => {
                let title = self.textures.title.as_ref();
                let new = pages::screen(stage, &self.texts, settings.display(), monitor(ctx), title);
                if let Some(new) = new {
                    self.set_display(new);
                }
            }
            (Some(_), _) => self.controller(stage),
        }
        if let Some(problem) = &self.problem {
            pages::sentence(&stage.moved(vec2(0.0, -40.0)), problem, PEACH);
        }
    }

    fn controller(&mut self, stage: &Stage) {
        let ctx = stage.ui.ctx();
        let chosen = self.chosen();
        let connected = self.connected.as_deref().unwrap_or_default();
        let name = match chosen {
            Some(rank) => &connected[rank].name,
            None if self.connected.is_none() => self.texts.searching.as_str(),
            None if connected.is_empty() => &self.texts.no_controller,
            None => &self.texts.choose_controller,
        };
        // A single controller that is already chosen does not open a list.
        let has_others = connected.len() > usize::from(chosen.is_some());
        let is_looking = self.connected.is_none() || self.search.as_ref().is_some_and(|search| search.is_wanted);
        let before = self.list;
        let mut is_new = false;
        let (asked, hint) = pages::controller_name(stage, &self.texts, name, has_others, is_looking);
        let hint = hint.map(str::to_owned);
        match asked {
            Some(Name::List) => (self.list, is_new) = (Some(List::Controllers), true),
            Some(Name::Look) => self.look(ctx, true),
            None => {}
        }
        if let Some(controller) = self.controller.as_ref().filter(|_| chosen.is_some()) {
            let open = if let Some(List::Actions(button)) = self.list { Some(button) } else { None };
            let notice = self.notice.as_deref().or(hint.as_deref());
            let clicked = pages::controller(stage, &self.texts, controller, open, notice);
            if let Some(button) = clicked {
                (self.list, is_new) = (Some(List::Actions(button)), true);
            }
        } else if let Some(hint) = &hint {
            pages::sentence(stage, hint, WHITE);
        }
        if is_new {
            self.notice = None;
            // A second click at the same place closes the list.
            if self.list == before {
                self.list = None;
            }
        }
        match self.list {
            Some(List::Controllers) => {
                let names: Vec<_> = self.connected.iter().flatten().map(|one| one.name.as_str()).collect();
                match stage.list(stage.at(58.0, 152.0), &names, chosen, is_new) {
                    Pick::Line(rank) => self.choose(rank),
                    Pick::Nothing => {}
                    Pick::Close => self.list = None,
                }
            }
            Some(List::Actions(button)) => {
                let actions = self.texts.actions.iter().map(|[name, _]| name.as_str());
                let names: Vec<_> = actions.chain([self.texts.nothing.as_str()]).collect();
                let action = self.controller.as_ref().and_then(|controller| controller.action(button));
                let at = stage.placed(pages::place_of_list(button));
                match stage.list(at, &names, Some(action.unwrap_or(ACTIONS)), is_new) {
                    Pick::Line(rank) => {
                        self.list = None;
                        self.change(|controller| controller.give(button, (rank < ACTIONS).then_some(rank)));
                    }
                    Pick::Nothing => {}
                    Pick::Close => self.list = None,
                }
            }
            None => {}
        }
    }

    fn set_display(&mut self, display: Display) {
        self.problem = None;
        if let Some(settings) = &mut self.settings {
            settings.set_display(display);
            let result = settings.save();
            self.saved(result);
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut Controller)) {
        self.problem = None;
        if let Some(controller) = &mut self.controller {
            change(controller);
            let result = controller.save();
            self.saved(result);
        }
    }

    /// The game reads the buttons of the controller of its settings.
    fn choose(&mut self, rank: usize) {
        self.list = None;
        self.problem = None;
        if let (Some(settings), Some(one)) = (&mut self.settings, self.connected.iter().flatten().nth(rank)) {
            settings.set_controller(&one.number);
            let result = settings.save();
            self.saved(result);
        }
        self.read_controller();
        self.change(|_| ());
    }

    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let origin = ui.ctx().viewport_rect().min;
        self.receive(ui.ctx());
        self.find();
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            if self.list.is_some() { self.list = None } else { self.go(Page::Home) }
        }
        self.scenery(&Stage::new(ui, origin));
        let page = self.page;
        let entered = |known: Page| {
            let time = if page == known { 0.25 } else { 0.0 };
            ui.ctx().animate_bool_with_time(ui.scope_id().with(("page", known)), page == known, time)
        };
        // Each page is asked, so that the others start again from nothing.
        let seen = [Page::Home, Page::Screen, Page::Controller].map(|known| (known, entered(known)));
        let seen = seen.into_iter().find(|(known, _)| *known == page).map_or(1.0, |(_, seen)| seen);
        let side = if page == Page::Home { -1.0 } else { 1.0 };
        ui.scope(|ui| {
            ui.multiply_opacity(seen);
            let stage = Stage::new(ui, origin + vec2((24.0 * side * (1.0 - seen)).round(), 0.0));
            if page == Page::Home { self.home(&stage) } else { self.settings(&stage) }
        });
    }

    /// On a small screen, everything is smaller.
    fn fit(&mut self, ctx: &egui::Context) {
        let Some(screen) = ctx.input(|input| input.viewport().monitor_size).filter(|_| !self.is_fitted) else { return };
        self.is_fitted = true;
        let zoom = (screen * vec2(0.96, 0.88) / SIZE).min_elem();
        if zoom > 0.2 && zoom < 1.0 {
            ctx.set_zoom_factor(zoom);
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(SIZE));
        }
    }
}

/// The size of the screen where the window is, in its own points.
fn monitor(ctx: &egui::Context) -> Vec2 {
    let size = ctx.input(|input| input.viewport().monitor_size).map(|size| size * ctx.pixels_per_point());
    size.filter(|size| size.min_elem() >= 1.0).unwrap_or(vec2(1920.0, 1080.0))
}

impl eframe::App for Window {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        Color32::from_rgb(79, 85, 166).to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.fit(ui.ctx());
        self.draw(ui);
    }
}
