# SteinsGatePatcher

A desktop program for Windows and Linux. It installs a fan translation into STEINS;GATE (Steam, app 412830, in English, Japanese or Chinese) and puts the original back. Translations are separate projects: players get a `.sgpatch` file, and translators write in a folder, the draft.

## Layout

| Path | Content |
|---|---|
| `crates/engine` | `sgp-engine`: game files, translations, installation. No window, no network |
| `crates/app` | `steins-gate-patcher`, program `SteinsGatePatcher`: the window, made with egui |
| `crates/launcher` | `sgp-launcher`, program `Launcher`: the one that starts the game, in the language of the translation |
| `docs/example/` | The translation that translators copy. Tests read it |
| `README.md`, `docs/*.md` | For players and translators |
| `scripts/` | What prepares and presents a release |
| `docs/agents/` | For you |

Read before you change something:

- [docs/agents/architecture.md](docs/agents/architecture.md): how the modules work together, what is written in the game folder
- [docs/agents/game-formats.md](docs/agents/game-formats.md): archives, scripts, fonts and pictures of the game
- [docs/agents/testing.md](docs/agents/testing.md): what each kind of test covers, pictures of the window
- [docs/agents/building.md](docs/agents/building.md): Windows build, icon, release and its changelog

## Commands

```sh
cargo run -p steins-gate-patcher
cargo test --workspace
cargo test -p sgp-engine -- --include-ignored    # also reads the installed game
cargo clippy --workspace --all-targets
cargo fmt --all
```

Builds and tests must not slow the computer down: one at a time, with `-j` below the number of cores.

## Rules

- `Game.exe` is protected by SteamStub. Never unpack it, never modify it, never launch the game. Only the `.mpk` archives and the videos are rewritten, and `Launcher.exe` gives its place to ours.
- Tests never write in the installed game. Nothing reads or writes the saves.
- No file of the game and no translation in the repository, except `docs/example/`.
- Do not look at other patchers or translations of the game unless asked.
- Everything is written in English: code, comments, docs, commits. The window is in English and French, with every text in `crates/app/src/language.rs`.
- `README.md`, `docs/*.md` and the changelog are for people who use the program. How to build it or how it works inside goes in `docs/agents/`.
- `docs/agents/` describes the program as it is. No plans, no history.
- Texts that people read are short and concrete, without marketing words.
- Links go to `https://github.com/retouching/SteinsGatePatcher`.
- The user decides when a tag is put. Never put one without being told.
- The tag builds the files that people download, so the README cannot have download buttons without one.
- A changelog only makes sense for a tag. `scripts/release.sh` adds the changelog, the buttons and the tag together.
- Work on `master`. Commits follow Conventional Commits, on one short line without a body.
- `unsafe` is forbidden, and clippy must stay silent.
