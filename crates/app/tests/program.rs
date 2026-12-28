//! The program as other programs start it.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use sgp_engine::State;
use sgp_engine::testing::{self, Folder};

/// The version that comes before this one only leaves its place if it knows the answer.
#[test]
fn says_its_version() {
    let answer = Command::new(env!("CARGO_BIN_EXE_SteinsGatePatcher")).arg("--version").output().unwrap();
    let words = String::from_utf8(answer.stdout).unwrap();
    assert_eq!(words.trim(), format!("SteinsGatePatcher {}", env!("CARGO_PKG_VERSION")));
}

/// Neither opens the window, which would look for a translation of that name.
#[test]
fn explains_how_it_is_started() {
    let program = |argument| Command::new(env!("CARGO_BIN_EXE_SteinsGatePatcher")).arg(argument).output().unwrap();
    let help = program("--help");
    assert!(help.status.success() && help.stderr.is_empty());
    let help = String::from_utf8(help.stdout).unwrap();
    for command in ["mcp [draft]", "pack <folder> [file]", "install <path>"] {
        assert!(help.contains(&format!("SteinsGatePatcher {command}")), "{help}");
    }
    let unknown = program("--halp");
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8(unknown.stderr).unwrap().starts_with("SteinsGatePatcher does not know --halp."));
}

/// A computer without a driver for its graphics card, or without a screen as here.
#[cfg(target_os = "linux")]
#[test]
fn says_why_no_window_opens() {
    let folder = Folder::temporary();
    folder.write("SteinsGatePatcher/config.toml", "language = \"french\"\n");
    // Nothing of the desktop is left: no message can show there either.
    let folders = ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"].map(|name| (name, &folder.path));
    let mut program = Command::new(env!("CARGO_BIN_EXE_SteinsGatePatcher"));
    let end = program.env_clear().envs(folders).output().unwrap();
    assert_eq!(end.status.code(), Some(1));
    let words = String::from_utf8(end.stderr).unwrap();
    assert!(words.starts_with("La fenêtre ne peut pas s’ouvrir. "), "{words}");
}

/// Each line has its time, its level and the name of the command. The errors are apart.
#[test]
fn packs_and_installs_from_a_terminal() {
    let folder = Folder::temporary();
    let game = testing::game(&folder);
    let scene = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";
    testing::translation(&folder, "Esperanto", scene);
    folder.write("Esperanto/text/names.po", "msgctxt \"0\"\nmsgid \"Nobody\"\nmsgstr \"Personne\"\n");
    // Its own settings and drafts, away from those of the user.
    let settings = format!("language = \"english\"\ngame = '{}'\n", game.root().display());
    folder.write("settings/SteinsGatePatcher/config.toml", settings);
    // What a command answers, and its lines without their time.
    let run = |arguments: &[&str]| {
        let end = Command::new(env!("CARGO_BIN_EXE_SteinsGatePatcher"))
            .args(arguments)
            .current_dir(&folder.path)
            .envs(["XDG_CONFIG_HOME", "APPDATA"].map(|name| (name, folder.path.join("settings"))))
            .envs(["XDG_DATA_HOME", "LOCALAPPDATA"].map(|name| (name, folder.path.join("data"))))
            .output()
            .unwrap();
        let [words, errors] = [end.stdout, end.stderr].map(|words| {
            let words = String::from_utf8(words).unwrap();
            words.lines().map(|line| line.split_at_checked(9).map_or(line, |(_, line)| line).to_owned()).collect()
        });
        (end.status.code(), words, errors)
    };
    let assert_lines = |lines: Vec<String>, expected: &[&str]| {
        let is_right = |(line, expected): (&String, &&str)| line.starts_with(expected);
        assert!(lines.len() == expected.len() && lines.iter().zip(expected).all(is_right), "{lines:#?}");
    };

    let (code, words, errors) = run(&["pack", "Esperanto"]);
    assert_eq!((code, errors), (Some(0), Vec::<String>::new()));
    assert_lines(
        words,
        &[
            "[I] pack : Reading ",
            "[I] pack :   [+] Esperanto, version\u{a0}1",
            "[I] pack : Making the file for the players",
            "[I] pack :   [+] steins-gate-fr-1.sgpatch is in the folder ",
            "[I] pack : Checking with the texts of the game",
            "[W] pack :   [!] text/names.po:2: The game does not have this text",
            "[I] pack :   [+] 2% translated, 1 problem.",
        ],
    );
    assert_eq!(sgp_engine::state(&game).unwrap(), State::Original);

    let (code, words, errors) = run(&["install", "steins-gate-fr-1.sgpatch"]);
    assert_eq!((code, errors), (Some(0), Vec::<String>::new()));
    assert_lines(
        words,
        &[
            "[I] install : Reading ",
            "[I] install :   [+] Esperanto, version\u{a0}1",
            "[I] install : Checking with the texts of the game",
            "[W] install :   [!] text/names.po:2: The game does not have this text",
            "[I] install :   [+] 2% translated, 1 problem.",
            "[I] install : Installing in the game",
            "[I] install :   [+] Translation installed: Esperanto, version\u{a0}1.",
        ],
    );
    assert!(matches!(sgp_engine::state(&game).unwrap(), State::Translated(_)));

    let (code, words, errors) = run(&["install", "missing"]);
    assert_eq!(code, Some(1));
    assert_lines(words, &["[I] install : Reading "]);
    assert_lines(errors, &["[E] install :   [!] missing cannot be read"]);
    let (code, words, errors) = run(&["install"]);
    assert_eq!((code, words.len()), (Some(2), 0));
    assert!(errors.len() > 2);
}

/// An agent writes requests on its input, and reads the answers on its output.
#[test]
fn answers_an_agent() {
    let folder = Folder::temporary();
    let game = testing::game(&folder);
    let translation = testing::translation(&folder, "Esperanto", "");
    // Its own settings and drafts, away from those of the user.
    let settings = format!("game = '{}'\n", game.root().display());
    folder.write("settings/SteinsGatePatcher/config.toml", settings);
    let mut program = Command::new(env!("CARGO_BIN_EXE_SteinsGatePatcher"))
        .arg("mcp")
        .arg(&translation.path)
        .envs(["XDG_CONFIG_HOME", "APPDATA"].map(|name| (name, folder.path.join("settings"))))
        .envs(["XDG_DATA_HOME", "LOCALAPPDATA"].map(|name| (name, folder.path.join("data"))))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = program.stdin.take().unwrap();
    let mut answers = BufReader::new(program.stdout.take().unwrap()).lines();
    let mut ask = |requests: &str| {
        writeln!(input, "{requests}").unwrap();
        answers.next().unwrap().unwrap()
    };

    let hello = ask(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#);
    assert!(hello.contains(r#""name":"steins-gate-patcher""#), "{hello}");
    // Neither the notifications nor the empty lines have an answer.
    let status = ask(concat!(
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\r\n\n",
        r#"{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"status"}}"#
    ));
    assert!(
        status.contains(r#""id":"a""#) && status.contains("Translation: Esperanto (fr, from English), version 1"),
        "{status}"
    );
    let broken = ask("{ not JSON");
    assert!(broken.contains("-32700"), "{broken}");
    drop(input);
    assert!(program.wait().unwrap().success());

    // The user finds the translation in the window.
    let settings = String::from_utf8(folder.read("settings/SteinsGatePatcher/config.toml")).unwrap();
    assert!(settings.contains("Esperanto"), "{settings}");
}
