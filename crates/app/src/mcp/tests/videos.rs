//! An agent that writes the lines of the videos.

use super::*;

/// An agent whose game has videos: `imv005` with 45 images, and `prologue01` with 90.
fn at_the_movies() -> Agent {
    let folder = Folder::temporary();
    let game = testing::game_with_videos(&folder);
    let mut agent = Agent::with(folder, game);
    let place = agent.path("eo");
    agent.call("create_translation", json!({ "folder": place, "name": "Esperanto", "language": "eo" }));
    agent
}

impl Agent {
    fn file_of_the_lines(&self) -> PathBuf {
        self.folder.path.join("eo/videos/imv005.toml")
    }
}

#[test]
fn lists_the_videos() {
    let mut agent = at_the_movies();
    assert_has(&agent.call("status", json!({})), &["Videos: none has lines. Ask the user"]);
    let list = agent.call("list_videos", json!({}));
    assert_has(
        &list,
        &[
            "11 imv005: 1.502 s, 45 images, 29.97 each second; 0 lines\n",
            "35 prologue01: ",
            "12 imv006: 0 lines\n  ! imv006.bk2 is missing",
        ],
    );
    assert_eq!(list.lines().filter(|row| !row.starts_with(' ')).count(), 37);
    fs::create_dir(agent.path("eo/videos")).unwrap();
    fs::write(agent.file_of_the_lines(), "[[line]]\nfrom = 0\nto = 1\nreview = true\ntext = \"{b\"\n").unwrap();
    assert_has(&agent.call("list_videos", json!({})), &["; 1 line, 1 to review, 1 problem\n"]);
    assert_has(&agent.call("status", json!({})), &["Videos: 1 with lines (1 line, 1 to review, 1 problem)."]);
    // A damaged video says so, and the others stay.
    fs::write(agent.game.root().join("USRDIR/movie/1280x720/imv005.bk2"), "KB2j").unwrap();
    assert_has(
        &agent.call("list_videos", json!({})),
        &["11 imv005: 1 line, 1 to review, 1 problem\n  ! ", "imv005.bk2"],
    );
}
