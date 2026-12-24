//! The window, used and looked at without a screen.

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{Key, UiBuilder, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use egui_kittest::wgpu::WgpuTestRenderer;
use egui_kittest::{Harness, LazyRenderer};
use sgp_engine::testing::{self, Folder};
use sgp_engine::{Coverage, Error, Game, Info, Installed, Location, Problem, ProblemKind, Report, Section, State};

use crate::app::{App, Notice};
use crate::config::Config;
use crate::language::Language;
use crate::task::{Found, Job};
use crate::theme;

const USUAL: Vec2 = vec2(980.0, 720.0);
const SCENE: &str = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";

struct Bench {
    folder: Folder,
    game: Game,
}

impl Bench {
    fn new() -> Self {
        let folder = Folder::temporary();
        let game = testing::game(&folder);
        Self { folder, game }
    }

    /// A window for the small game. Its settings are not saved.
    fn app(&self, language: Language, translations: Vec<PathBuf>) -> App {
        let mut config = Config::default();
        config.language = Some(language);
        config.game = Some(self.game.root().to_owned());
        config.translations = translations;
        App::new(config)
    }
}

/// A window that follows its work as the real one does, or that only shows the state it is given.
fn open(app: App, size: Vec2, is_live: bool) -> Harness<'static, App> {
    // Rendered like the real window: the gradients need the dithering.
    let renderer = LazyRenderer::new(|| WgpuTestRenderer::with_render_options(Default::default()));
    let builder = Harness::builder().with_size(size).renderer(renderer);
    let show = move |ui: &mut eframe::egui::Ui, app: &mut App| {
        if is_live {
            app.update(ui.ctx());
        }
        // Without the margin of the test window.
        let window = ui.ctx().content_rect();
        ui.scope_builder(UiBuilder::new().max_rect(window), |ui| {
            ui.set_clip_rect(window);
            app.show(ui);
        });
        if is_live {
            app.start_next(ui.ctx());
        }
    };
    builder.with_context_setup(theme::install).build_ui_state(show, app)
}

/// Runs until the window has nothing left to do.
fn settle(window: &mut Harness<'_, App>) {
    for _ in 0..2000 {
        window.step();
        if window.state().is_idle() {
            window.run_steps(8);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the work never ends");
}

#[test]
fn installs_and_restores_with_clicks() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    window.get_by_label("Original version");

    window.get_by_label("Install").click();
    settle(&mut window);
    assert!(
        matches!(window.state().state(), State::Translated(installed) if installed.translation.name == "Esperanto")
    );
    window.get_by_label("The translation is installed. El Psy Kongroo.");
    window.get_by_label("Install again");

    window.get_by_label("Restore the original").click();
    settle(&mut window);
    assert_eq!(*window.state().state(), State::Original);
}

/// What a window looks like in a given state.
struct Picture {
    name: &'static str,
    language: Language,
    size: Vec2,
    set: fn(&mut App),
    play: fn(&mut Harness<'_, App>),
}

/// Writes a picture of each state of the window in `$SGP_PICTURES`, or only those named in `$SGP_ONLY`.
#[test]
#[ignore = "pictures to look at"]
fn pictures() {
    use Language::{English, French};
    let still = |name, language, size, set| Picture { name, language, size, set, play: |_| {} };
    let played = |name, set, play| Picture { name, language: French, size: USUAL, set, play };
    let pictures = [
        still("installed-fr", French, USUAL, |_| {}),
        // The picture of the README.
        still("window", English, USUAL, |app| {
            app.found.as_mut().unwrap().translations.truncate(2);
        }),
        still("original-en", English, USUAL, |app| app.found.as_mut().unwrap().state = State::Original),
        still("small-fr", French, vec2(760.0, 560.0), |_| {}),
        still("large-fr", French, vec2(1920.0, 1080.0), |_| {}),
        still("failed-fr", French, USUAL, |app| app.notice = Some(Notice::Failed(Error::GameRunning))),
        still("success-fr", French, USUAL, |app| app.notice = Some(Notice::Installed)),
        still("unreadable-fr", French, USUAL, |app| app.selected = Some(place("Téléchargements/brouillon.zip"))),
        still("no-game-fr", French, USUAL, |app| app.found.as_mut().unwrap().game = None),
        still("no-translation-fr", French, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            found.translations.clear();
            found.state = State::Original;
        }),
        still("incomplete-fr", French, USUAL, |app| {
            let found = app.found.as_mut().unwrap();
            let State::Translated(installed) = &found.state else { unreachable!() };
            found.state = State::Incomplete(Some(installed.clone()));
        }),
        still("installing-fr", French, USUAL, |app| {
            let game = app.game().unwrap().clone();
            app.asked = Some(Job::Install(
                game,
                place("Traductions/steins-gate-fr"),
                sample("STEINS;GATE en français", "fr", "0.7"),
            ));
        }),
        played(
            "menu-fr",
            |_| {},
            |window| {
                window.get_by_label("Ajouter").click();
                window.run_steps(3);
            },
        ),
        played(
            "problems-fr",
            |app| {
                let Some(Ok(report)) = app.reports.get_mut(&place("Traductions/steins-gate-fr")) else {
                    unreachable!()
                };
                report.problems = problems();
            },
            |window| {
                window.get_by_label("3 points à revoir").click();
                window.run_steps(3);
            },
        ),
        played(
            "keyboard-fr",
            |_| {},
            |window| {
                for _ in 0..3 {
                    window.key_press(Key::Tab);
                    window.run_steps(2);
                }
            },
        ),
    ];

    let folder = std::env::var_os("SGP_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
    let bench = Bench::new();
    let only = std::env::var("SGP_ONLY").unwrap_or_default();
    // One after the other: the Vulkan loader does not stand several of them starting together.
    for picture in pictures.iter().filter(|picture| only.is_empty() || only.split(',').any(|name| name == picture.name))
    {
        draw(&bench, picture, &folder);
    }
}

fn draw(bench: &Bench, picture: &Picture, folder: &Path) {
    let french = sample("STEINS;GATE en français", "fr", "0.7");
    let list = ["Traductions", "Téléchargements/brouillon.zip"].map(|path| place(path).path);
    let mut app = bench.app(picture.language, list.to_vec());
    app.found = Some(Found {
        game: Some(testing::game_at(r"C:\Program Files (x86)\Steam\steamapps\common\STEINS;GATE")),
        state: State::Translated(Installed { translation: french.clone(), share: 0.571_046 }),
        translations: vec![
            (place("Traductions/steins-gate-fr"), Ok(french)),
            (place("Traductions/steins-gate-pt-br.zip"), Ok(sample("Tradução brasileira", "pt-BR", "1.2"))),
            (place("Téléchargements/brouillon.zip"), Err(Error::NewerFormat("patch.toml".into()))),
        ],
    });
    let share = |translated| Coverage { translated, total: 1000 };
    let sections = vec![
        (Section::Story, share(642)),
        (Section::Phone, share(903)),
        (Section::Tips, share(0)),
        (Section::Interface, share(1000)),
    ];
    app.selected = Some(place("Traductions/steins-gate-fr"));
    app.reports.insert(place("Traductions/steins-gate-fr"), Ok(Report { sections, pictures: 12, problems: vec![] }));
    (picture.set)(&mut app);
    let mut window = open(app, picture.size, false);
    while !window.state().meter.is_drawn() {
        window.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    // Long enough for the tubes to light up.
    window.run_steps(12);
    (picture.play)(&mut window);
    window.render().unwrap().save(folder.join(format!("{}.png", picture.name))).unwrap();
}

fn place(path: &str) -> Location {
    Location::new(std::env::home_dir().unwrap().join(path))
}

fn sample(name: &str, language: &str, version: &str) -> Info {
    Info {
        name: name.into(),
        language: language.into(),
        version: version.into(),
        authors: vec!["Okabe".into(), "Daru".into()],
        description: "Traduit l’histoire jusqu’au chapitre 6, le téléphone et les menus.\nLe glossaire arrive avec la version 0.8.".into(),
        website: Some("https://example.org/steins-gate-fr".into()),
    }
}

fn problems() -> Vec<Problem> {
    let problem = |file: &str, line, kind| Problem { file: file.into(), line, kind };
    vec![
        problem("text/story/01-prologue/SG01_02.po", 214, ProblemKind::UnknownTag("tp".into())),
        problem("images/system/TITLE.png", 0, ProblemKind::PictureSize((1920, 1080), (1280, 720))),
        problem("text/story/03-chapter-3/SG03_05.po", 88, ProblemKind::DialogueTooLong { lines: 5, room: 4 }),
    ]
}
