# Tests

| Command | What it covers |
|---|---|
| `cargo test --workspace` | Everything that needs neither the game, nor a screen, nor a graphics driver. GitHub runs them at each push and before a release |
| `cargo test -p sgp-engine -- --include-ignored` | Also reads the installed game: every script, archive and text goes through a round trip, a full translation is installed on a copy, and `docs/example/` is checked |
| `cargo test -p steins-gate-patcher pictures_of_the_window -- --ignored` | Draws the window in each of its states, as PNG files to look at |
| `cargo test -p steins-gate-patcher pictures_of_the_studio -- --ignored` | The same for the studio, with the installed game and a copy of the translation of `$SGP_TRANSLATION` |
| `cargo test -p sgp-launcher pictures_of_the_launcher -- --ignored` | Draws each page of the launcher in each language, with the pictures of the game of `$STEINSGATE_DIR`. `$SGP_WORDS` adds the texts of a translation: the `launcher.toml` of its installation |
| `cargo test -p sgp-launcher the_studio -- --ignored` | Compares the pictures that the studio shows with the window, and draws them |

The tests that need the game find it like the program does, or in `$STEINSGATE_DIR`. The game can be in any of its four languages, and each one is worth a run. `docs/example/` is only checked with the English one. `takes_the_translations_of_the_other_versions` gives the installed version all the texts of the three others. When a translation is installed there, they read the official archives that the program kept. They only write in temporary folders, on copies. The tests of the window never look for this game.

`the_videos_look_as_in_the_game` compares the pictures of the 66 files of the videos with those of the library of the game, whose sums are in `crates/engine/src/bink/sums.txt`: the first 60 of each, or all of them with `--release`, which takes a minute. The other versions of the game have twenty other files, which only have to be read without damage.

What is written in the videos is read again by `bink/plain.rs`, the rules without any speed. `draws_what_it_writes` does it with pictures that look like nothing, and `something_can_be_written_on_each_video` with a square on the first pictures of each video of the game. `videos/burn.rs` and `install/videos.rs` test the rest on the small game: passages, updates, what Steam or an older patcher does, and an installation cut short.

The lines of the videos are tested without the game: `videos/game/machine.rs` runs the instructions that are around a video, on small scripts that have the ones of the game. The tests compare what the backgrounds show at each picture with the table, whatever the sound, the rate of the pictures and the player do, then the plates with what `Show` draws. `the_scripts_of_the_game_play_the_videos_where_they_should` puts a line in each video of the installed game: run it on the four versions after a change in `sites.rs`. What the real game does with it can only be seen by playing.

`testing.rs` makes a very small game (one scene, one font, a few pictures) for the tests of both crates. `game_with_a_phone` adds mails, words of the glossary, a page of the forums, the messages of the system and an official launcher. `game_with_videos` adds two videos, one of them with a sound: each picture is brighter than the one before, so `brightness_of_a_picture` tells which one is shown. The scene plays both. `put_squares_in_a_video` replaces one by squares that move to the left, for what follows something, and `put_squares_until` takes them away from a picture on. It is behind the feature `testing`, which also adds the picture `system/SIGN` to the table of the captions.

The window is tested with egui_kittest: `Bench` opens it on the small game, finds the buttons by their accessible name and clicks them. A text that is only painted has no such name.

| File of `crates/app/src/tests/` | What it covers |
|---|---|
| `page` | The page of the translations with quick hands, unexpected files and bad luck |
| `files` | A file, its draft and the game when their texts are not the same |
| `studio` | The studio when a folder moves, a disk refuses, or someone else writes |
| `ways` | How the lines get in the videos: what the window and the studio ask |
| `drawings` | The drawings that replace a picture of the game, none of which is ever lost |
| `videos` | The page of the videos: playback, lines, style, place, what is dragged on the picture, and files that change outside. `videos/sound` drags the lines along the sound, `videos/draw`, `videos/follow`, `videos/keys` and `videos/zoom` use the tools. In `videos/gestures`, someone does one thing in the middle of another; in `videos/agents`, the files change meanwhile; in `videos/limits`, lines and numbers go as far as they can. `videos/settings` fails when a setting of the engine has no control in the page |
| `buttons` | One look for all the buttons, on each page, in each dialog, in both languages and in narrow windows |
| `sizes` | Words that are whole and that nothing covers, from the smallest window to a large screen |
| `keyboard` | Tab, the arrows, Escape and the menus, without a mouse |
| `rest` | What is not done twice, and a window that sleeps when nobody uses it |
| `update` | The next version of the program |
| `discord` | What Discord gets from the studio, with a socket that answers like it. Not on Windows |

`pictures()` lists the states of the window and `visit_the_studio` goes through those of the studio. `buttons` and `sizes` use both: a new page that is in them is tested too. `settle` waits for the work of the window, `wait_for_the_studio` for its drawings, and `let_it_look` for the next look at the files.

`player/tests.rs` plays the small videos with outputs that are plugged in and taken away, and checks that the clock never stops. `card/pulse/tests.rs` has a sound server that is a thread. `card/desk.rs` is a card of the tests with the outputs that they give it: `Bench` has one. No test plays on the outputs of the computer, and none covers `card/windows.rs`: listen to a video on Windows after a change there, and change the usual output while it plays.

`mcp/tests.rs` is an agent that translates the small game, and `mcp/tests/videos.rs` one that writes lines on its videos. There, `every_setting_goes_through_the_tools` fails when `KEYS` has a setting that its line does not use. `crates/app/tests/program.rs` starts the program itself and talks to it. `crates/app/tests/release.rs` compares the version with the links of the README and with the changelog. `crates/app/tests/licenses.rs` looks for each library in the list of the licenses.

No test goes on the network, or talks to the Discord of the computer. Those of the updates ask a server that they open on `127.0.0.1`, whose programs are scripts. A test that clicks on **Update and relaunch** gives a file of its own to `App::program`: otherwise the program of the tests is replaced.

## Pictures

- `SGP_PICTURES`: folder where they go. The default is the temporary folder
- `SGP_ONLY`: names to draw, separated by commas. The default is all of them
- `SGP_SCALE`: scale of the display, for example `1.5`. The default is `1`, and `1.5` for the launcher

Four tests of the engine use them too: `pictures_of_the_scenes` draws texts of the game (`SGP_ONLY=SG01_13:10,SG05_03:120`), `pictures_of_the_menus` the screens outside of the scenes, `pictures_with_words` the pictures of the captions with other words, and `pictures_of_the_lines` lines of videos over a background that is not from the game. The last one needs no game, ignores `SGP_ONLY`, and says how long each image takes.

Those of the window need Vulkan, and Mesa's software driver is enough. One process draws its pictures one after the other: several Vulkan instances that start together crash.

The pictures of the README, of the guides and of the changelog come from the scenes `readme-window`, `readme-ways`, `installed-en`, `readme-studio`, `readme-menus`, `readme-phone` and `readme-videos`, and from the first page of the launcher with `$SGP_WORDS`. They are drawn at twice their size and put together outside of the project.
