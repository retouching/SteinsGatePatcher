# Tests

| Command | What it covers |
|---|---|
| `cargo test --workspace` | Everything that needs neither the game nor a screen |
| `cargo test -p sgp-engine -- --include-ignored` | Also reads the installed game: every script, archive and text goes through a round trip, a full translation is installed on a copy, and `docs/example/` is checked |
| `cargo test -p steins-gate-patcher pictures -- --ignored` | Draws the window in each of its states, as PNG files to look at |

The tests that need the game find it like the program does, or in `$STEINSGATE_DIR`. They only write in temporary folders, on copies.

`testing.rs` makes a very small game (one scene, one font, one picture) for the tests of both crates. It is behind the feature `testing`.

The window is tested with egui_kittest: `Bench` opens it on the small game, finds the buttons by their accessible name and clicks them.

## Pictures

- `SGP_PICTURES`: folder where they go. The default is the temporary folder
- `SGP_ONLY`: names to draw, separated by commas. The default is all of them

They need Vulkan, and Mesa's software driver is enough. One process draws its pictures one after the other: several Vulkan instances that start together crash.

`window` is the picture of the README, copied to `docs/images/window.png`.
