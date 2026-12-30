//! The program without its window, for whoever writes a translation next to a terminal: it packs one in a file, and
//! puts one in the game.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use sgp_engine::{self as engine, Error, Game, Info, Location, Progress, Report, Way};

use crate::config::Config;
use crate::console::Console;
use crate::language::Language;
use crate::launcher::LAUNCHER;
use crate::task;
use crate::view::why_nothing;

/// What a command did, or why it did not. The terminal already has it.
pub type Answer = Result<String, String>;

/// Does what a command asks. Nothing if it is not written this way.
pub fn run(name: &str, arguments: &[PathBuf]) -> Option<Answer> {
    let (paths, way) = paths_and_way(arguments)?;
    // No other option is known, but a file can have such a name.
    if paths.iter().any(|path| path.to_string_lossy().starts_with('-') && !path.exists()) {
        return None;
    }
    // The file then gets its usual name, in the current folder.
    let nowhere = PathBuf::new();
    let (name, path, file) = match (name, &*paths) {
        ("pack", _) if way.is_some() => return None,
        ("pack", [folder]) => ("pack", folder, Some(&nowhere)),
        ("pack", [folder, file]) => ("pack", folder, Some(file)),
        ("install", [translation]) => ("install", translation, None),
        _ => return None,
    };
    let mut terminal = Terminal::new(Config::load(), Console::new(name));
    let end = match file {
        Some(file) => terminal.pack(path, file),
        None => terminal.install(path, way),
    };
    if let Err(reason) = &end {
        terminal.console.fail(reason);
    }
    Some(end)
}

/// What the arguments say of the videos, and the rest. Nothing if the way does not exist.
fn paths_and_way(arguments: &[PathBuf]) -> Option<(Vec<PathBuf>, Option<Way>)> {
    let mut paths = arguments.to_vec();
    let Some(at) = paths.iter().position(|argument| argument.as_os_str() == "--videos") else {
        return Some((paths, None));
    };
    let way = Way::named(paths.get(at + 1)?.to_str()?)?;
    paths.drain(at..at + 2);
    Some((paths, Some(way)))
}

struct Terminal {
    config: Config,
    console: Console,
    t: Language,
}

impl Terminal {
    fn new(config: Config, console: Console) -> Self {
        Self { t: config.language.unwrap_or_else(Language::of_the_system), config, console }
    }

    /// Puts the translation of a folder in a file for the players. `file` can be the folder where it goes.
    fn pack(&mut self, folder: &Path, file: &Path) -> Answer {
        let t = self.t;
        let (location, info) = self.find(folder)?;
        if !location.is_folder() {
            return Err(t.already_packed().to_owned());
        }
        let file = whole(file);
        let file = if file.is_dir() { file.join(info.file_name()) } else { file };
        if !task::is_a_translation(&file) {
            return Err(t.wrong_extension().to_owned());
        }
        if file.exists() && !info.is_in(&file) {
            return Err(t.export_error(&Error::Io { path: file, source: ErrorKind::AlreadyExists.into() }));
        }
        self.console.step(t.packing());
        // The players could do nothing about them.
        let unreadable = engine::unreadable_texts(&location).map_err(|error| self.error(&location, &error))?;
        if !unreadable.is_empty() {
            let list = t.problem_list(&unreadable).lines().map(|line| format!("\n- {line}")).collect::<String>();
            return Err(t.unreadable_texts().to_owned() + &list);
        }
        engine::pack(&location.path, &file).map_err(|error| t.export_error(&error))?;
        let written = t.written(&file, &location.path);
        self.console.done(&written);
        // Only the game tells how far the translation is. It is not needed to make the file.
        let Some(game) = self.config.find_game() else {
            self.console.left_out(t.no_game_to_check());
            return Ok(format!("{written} {}", t.no_game_to_check()));
        };
        self.console.step(t.checking_with_the_game());
        Ok(match self.check(&game, &location) {
            Ok(report) => {
                // The window then knows that this file comes from this draft.
                self.config.add_file(&location.path, &report.content);
                format!("{written} {}", self.tell(&report))
            }
            Err(reason) => {
                self.console.warn(&reason);
                format!("{written} {reason}")
            }
        })
    }

    /// Puts a translation in the game, in the place of the one that is there. Without a way for the lines of the videos,
    /// it is the last one that the player chose in the window.
    fn install(&mut self, translation: &Path, way: Option<Way>) -> Answer {
        let t = self.t;
        let (location, info) = self.find(translation)?;
        let game = self.config.find_game().ok_or(t.no_game_for_a_command())?;
        self.console.step(t.checking_with_the_game());
        let report = self.check(&game, &location)?;
        let share = self.tell(&report);
        if let Some(reason) = why_nothing(t, &report) {
            return Err(reason.to_owned());
        }
        let found = game.edition().map_err(|error| self.error(&location, &error))?;
        if found != info.edition {
            self.console.warn(&t.other_language_help(info.edition, found));
        }
        self.console.step(t.installing_in_the_game());
        let (config, way) = (&self.config, way.unwrap_or(self.config.way));
        let end = self.console.follow(|progress| {
            let _turn = config.turns().game(progress)?;
            engine::install(&game, &location, &info, LAUNCHER, way, progress)
        });
        end.map_err(|error| self.error(&location, &error))?;
        let name = format!("{}{} {}, {}.", t.is_installed(), t.colon(), info.name, t.version(&info.version));
        self.console.done(&name);
        Ok(format!("{name} {share}"))
    }

    /// The only translation of a folder or of a file.
    fn find(&self, path: &Path) -> Result<(Location, Info), String> {
        let path = whole(path);
        self.console.step(&self.t.reading(&path));
        let failed = |error: Error| self.error(&Location::unread(path.clone()), &error);
        let mut found = engine::find_translations(&path).map_err(failed)?;
        if found.len() > 1 {
            let name = |(location, info): &(Location, Result<Info, Error>)| {
                let name = info.as_ref().map_or_else(|_| location.name(), |info| info.name.clone());
                format!("\n- {name} ({})", location.path.display())
            };
            return Err(self.t.several_translations().to_owned() + &found.iter().map(name).collect::<String>());
        }
        let (location, info) = found.remove(0);
        let info = info.map_err(|error| self.error(&location, &error))?;
        let (version, from) = (self.t.version(&info.version), self.t.from(info.edition));
        self.console.done(&format!("{}, {version}, {from}", info.name));
        Ok((location, info))
    }

    fn check(&self, game: &Game, translation: &Location) -> Result<Report, String> {
        let progress = Progress::default();
        let turn = self.config.turns().game(&progress);
        let report = turn.and_then(|_turn| engine::check(game, translation, &progress));
        report.map_err(|error| self.error(translation, &error))
    }

    /// Whoever has the folder of a translation can repair it. The others download it again.
    fn error(&self, translation: &Location, error: &Error) -> String {
        if translation.is_folder() { self.t.error_in_the_studio(error) } else { self.t.error(error) }
    }

    /// Lists what is wrong with a translation, then says how far it is, and gives this back.
    fn tell(&self, report: &Report) -> String {
        let t = self.t;
        for problem in t.problem_list(&report.problems).lines() {
            self.console.warn(problem);
        }
        let left = t.left(report.to_review, report.problems.len());
        let lines = if report.lines > 0 { format!(", {}", t.lines_of_the_videos(report.lines)) } else { String::new() };
        let share = format!("{}{lines}{left}.", t.translated(report.coverage().share()));
        self.console.done(&share);
        share
    }
}

/// A path as the window writes it: the settings know the drafts by theirs.
fn whole(path: &Path) -> PathBuf {
    let path = if path.as_os_str().is_empty() { Path::new(".") } else { path };
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned()).components().collect()
}

#[cfg(test)]
mod tests {
    use sgp_engine::testing::{self, Folder};
    use sgp_engine::{Edition, State};

    use super::*;

    const SCENE: &str = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";
    const TEXTS: &str = "Esperanto/text/story/SG00_01.po";

    struct Bench {
        folder: Folder,
        game: Game,
        terminal: Terminal,
    }

    impl Bench {
        fn new() -> Self {
            let folder = Folder::temporary();
            let game = testing::game(&folder);
            testing::translation(&folder, "Esperanto", SCENE);
            let mut config = Config::default();
            (config.language, config.game) = (Some(Language::English), Some(game.root().to_owned()));
            Self { folder, game, terminal: Terminal::new(config, Console::new("test")) }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path.join(name)
        }

        fn pack(&mut self, folder: &str, file: &str) -> Answer {
            let [folder, file] = [folder, file].map(|name| self.path(name));
            self.terminal.pack(&folder, &file)
        }

        fn install(&mut self, translation: &str) -> Answer {
            self.install_this_way(translation, None)
        }

        fn install_this_way(&mut self, translation: &str, way: Option<Way>) -> Answer {
            let translation = self.path(translation);
            self.terminal.install(&translation, way)
        }

        fn state(&self) -> State {
            engine::state(&self.game).unwrap()
        }
    }

    #[test]
    fn packs_a_folder_then_installs_the_file() {
        let mut bench = Bench::new();
        let words = bench.pack("Esperanto", "fr.sgpatch").unwrap();
        assert!(words.starts_with("fr.sgpatch is in the folder “") && words.ends_with("% translated."), "{words}");
        // The file leaves the draft alone, and the window knows where it comes from.
        let draft = bench.path("Esperanto");
        assert!(bench.terminal.config.has_other_files(&draft, Some("another one")));
        assert_eq!(bench.state(), State::Original);

        let words = bench.install("fr.sgpatch").unwrap();
        assert!(words.starts_with("Translation installed: Esperanto, version\u{a0}1. "), "{words}");
        let State::Translated(installed) = bench.state() else { panic!("not installed") };
        assert_eq!(installed.source, Some(bench.path("fr.sgpatch")));
        // The folder has the same texts.
        let content = installed.content;
        bench.install("Esperanto").unwrap();
        let State::Translated(installed) = bench.state() else { panic!("not installed") };
        assert_eq!((installed.source, installed.content), (Some(draft), content));
    }

    /// A translation can have nothing but lines in the videos.
    #[test]
    fn installs_the_lines_of_a_video() {
        let mut bench = Bench::new();
        testing::game_with_videos(&bench.folder);
        testing::translation(&bench.folder, "videos", "");
        bench.folder.write("videos/videos/imv005.toml", "[[line]]\nfrom = 0.5\nto = 1\ntext = \"Jen\"\n");
        let words = bench.install("videos").unwrap();
        assert!(words.ends_with("0% translated, 1 line in the videos."), "{words}");
        let State::Translated(installed) = bench.state() else { panic!("not installed") };
        assert_eq!((installed.source, installed.way), (Some(bench.path("videos")), Some(Way::Burned)));
        // The last choice of the window, unless the command has its own.
        bench.terminal.config.way = Way::Shown;
        for (asked, way) in [(None, Way::Shown), (Some(Way::Burned), Way::Burned)] {
            bench.install_this_way("videos", asked).unwrap();
            let State::Translated(installed) = bench.state() else { panic!("not installed") };
            assert_eq!(installed.way, Some(way));
        }
    }

    #[test]
    fn reads_the_way_of_the_videos_anywhere() {
        let read = |words: &str| {
            let words: Vec<_> = words.split(' ').map(PathBuf::from).collect();
            paths_and_way(&words).map(|(paths, way)| (paths.len(), way))
        };
        assert_eq!(read("fr.sgpatch"), Some((1, None)));
        assert_eq!(read("fr.sgpatch --videos shown"), Some((1, Some(Way::Shown))));
        assert_eq!(read("--videos burned fr.sgpatch"), Some((1, Some(Way::Burned))));
        assert_eq!(read("fr.sgpatch --videos"), None);
        assert_eq!(read("fr.sgpatch --videos both"), None);
        assert!(
            run("pack", &["a", "--videos", "shown"].map(PathBuf::from)).is_none(),
            "it packs the lines as they are"
        );
    }

    /// The file gets its usual name in a folder, and only takes the place of the same translation.
    #[test]
    fn never_packs_over_something_else() {
        let mut bench = Bench::new();
        for _ in 0..2 {
            bench.pack("Esperanto", "").unwrap();
        }
        let file = bench.path("steins-gate-fr-1.sgpatch");
        assert_eq!(engine::find_translations(&file).unwrap()[0].1.as_ref().unwrap().name, "Esperanto");
        bench.folder.write("other.sgpatch", "something else");
        assert!(bench.pack("Esperanto", "other.sgpatch").unwrap_err().contains("Another file has this name"));
        assert_eq!(bench.folder.read("other.sgpatch"), b"something else");
        assert!(bench.pack("Esperanto", "fr.zip").unwrap_err().contains(".sgpatch"));
        assert!(!bench.path("fr.zip").exists());
        assert!(bench.pack("Esperanto", "missing/fr.sgpatch").unwrap_err().contains("does not exist"));
        assert_eq!(bench.pack("steins-gate-fr-1.sgpatch", ""), Err(Language::English.already_packed().to_owned()));
    }

    /// A server that builds the files of a translation does not have the game.
    #[test]
    fn packs_without_the_game() {
        let mut bench = Bench::new();
        bench.terminal.config.game = None;
        let words = bench.pack("Esperanto", "fr.sgpatch").unwrap();
        assert!(words.starts_with("fr.sgpatch is in the folder “") && words.ends_with("were not checked."), "{words}");
        let file = bench.path("fr.sgpatch");
        assert_eq!(engine::find_translations(&file).unwrap()[0].1.as_ref().unwrap().name, "Esperanto");
        assert_eq!(bench.install("fr.sgpatch"), Err(Language::English.no_game_for_a_command().to_owned()));
    }

    /// Nothing tells the players that a part of the translation is missing: the file is not made.
    #[test]
    fn never_packs_an_unreadable_file() {
        let mut bench = Bench::new();
        bench.pack("Esperanto", "fr.sgpatch").unwrap();
        let former = bench.folder.read("fr.sgpatch");
        bench.folder.write("Esperanto/text/names.po", "msgid \"Mayuri\"\nmsgstr \"Mayuri\n");
        for game in [bench.terminal.config.game.clone(), None] {
            bench.terminal.config.game = game;
            for file in ["fr.sgpatch", "new.sgpatch"] {
                let reason = bench.pack("Esperanto", file).unwrap_err();
                assert!(reason.contains("was not made") && reason.contains("\n- text/names.po:2: "), "{reason}");
            }
        }
        assert_eq!(bench.folder.read("fr.sgpatch"), former);
        assert!(!bench.path("new.sgpatch").exists());
    }

    #[test]
    fn says_why_nothing_is_installed() {
        let mut bench = Bench::new();
        bench.folder.write(TEXTS, SCENE.replace("msgctxt", "#, fuzzy\nmsgctxt"));
        assert_eq!(bench.install("Esperanto"), Err(Language::English.all_to_review().to_owned()));
        bench.folder.write(TEXTS, SCENE.replace("là", "là {tp}"));
        assert_eq!(bench.install("Esperanto"), Err(Language::English.all_is_wrong().to_owned()));
        assert!(bench.install("STEINS;GATE").unwrap_err().contains("no translation in this folder"));
        assert!(bench.install("missing").unwrap_err().contains("missing cannot be read"));
        testing::translation(&bench.folder, "Klingon", SCENE);
        let several = bench.install("").unwrap_err();
        assert!(several.contains("- Esperanto (") && several.contains("- Klingon ("), "{several}");
        assert_eq!(bench.state(), State::Original);
    }

    /// The texts of this small game are not those of any version: nothing says where the ones of another version go.
    #[test]
    fn an_unknown_game_only_takes_the_translations_of_its_version() {
        let mut bench = Bench::new();
        let info = engine::find_translations(&bench.path("Esperanto")).unwrap().remove(0).1.unwrap();
        let info = Info { edition: Edition::Japanese, ..info };
        bench.folder.write("Esperanto/patch.toml", info.to_toml());
        let reason = bench.install("Esperanto").unwrap_err();
        assert!(reason.contains("needs the game in Japanese") && reason.contains("yours is in English"), "{reason}");
        assert_eq!(bench.state(), State::Original);
        // The players of the other version can have it.
        let words = bench.pack("Esperanto", "").unwrap();
        assert!(
            words.starts_with("steins-gate-fr-from-japanese-1.sgpatch") && words.contains("in Japanese"),
            "{words}"
        );
    }

    #[test]
    fn a_command_is_written_one_way() {
        for (name, paths) in [
            ("pack", &[][..]),
            ("pack", &["a", "b", "c"]),
            ("pack", &["--help"]),
            ("install", &[]),
            ("install", &["a", "b"]),
            ("install", &["a", "--game"]),
        ] {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            assert_eq!(run(name, &paths), None, "{name} {paths:?}");
        }
    }
}
