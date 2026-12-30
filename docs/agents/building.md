# Building

Linux needs nothing more than Rust: the libraries of the desktop are loaded when the program starts.

On Windows, the usual build uses MSVC. `.cargo/config.toml` links the C runtime in the program, so it runs without the Visual C++ package. `build.rs` adds the icon and `windows.manifest`, with `rc.exe` or `windres`. The manifest says `asInvoker`: without it, Windows takes a program named “Patcher” for an installer and asks for administrator rights.

The program is not signed, so Windows Defender may take it for a virus. Publish the one that GitHub builds with MSVC, not one made with mingw-w64.

From Linux, the target `x86_64-pc-windows-gnu` works with mingw-w64 (`gcc`, `dlltool`, `windres`, `ar`). `rust-lld` cannot link it. The tests built that way run under Wine. Run them before a tag, or GitHub is the first Windows that they see:

```sh
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --workspace --no-fail-fast --target x86_64-pc-windows-gnu
```

Those of the window need a font named Arial that has `←` and `→`, like the one of Windows.

Under Wine, the window sometimes stops with “event handler is re-entrant”. `accesskit_windows` returns `S_OK` without writing a null result, and the `uiautomationcore` of Wine calls what the variable had before. `WINEDEBUG=err+seh` then shows “ignoring exception c0000005”. The tests of the window do not go through it.

Windows refuses to flush a file that was not opened for writing: call `sync_all` on the handle that wrote it.

macOS is not built or tested. The game does not exist there.

## Launcher

The program carries `Launcher.exe` and puts it in the game with a translation. The game is a Windows program everywhere, so the Linux program carries the same one. Build it first, then say where it is:

```sh
cargo build --release -p sgp-launcher --target x86_64-pc-windows-gnu
SGP_LAUNCHER=target/x86_64-pc-windows-gnu/release/Launcher.exe cargo run -p steins-gate-patcher
```

Without `SGP_LAUNCHER`, the program leaves the launcher of the game in its place. It is not compressed: antiviruses distrust a program that unpacks another one.

## Silent sound

`crates/engine/assets/silence.zip` has the 300 seconds of silence that are the clock of the lines in the videos. The number of bytes each second does not change, so the place in the file is the time, whatever the game counts. It is made with ffmpeg, then zipped alone:

```sh
ffmpeg -f lavfi -i anullsrc=r=44100:cl=mono -t 300 -map_metadata -1 -fflags +bitexact -flags:a +bitexact \
    -c:a libvorbis -b:a 64k -minrate 64k -maxrate 64k silence.ogg
```

## Licenses

The program shows the licenses of its libraries and of those of the launcher, from `crates/app/assets/licenses.txt`. After a change in `Cargo.lock`, a test fails until `scripts/licenses.py` writes this file again. It needs Python 3.

The code of others that is in the repository is in this file too. `COPIED`, in the script, has its name, its license and its folder: the text of the license is there, in `LICENSE`, and each file that comes from someone else starts with their notice. A test looks for these notices.

## Icon

`crates/app/assets/icon/`: `icon-1024.png` is the master, `icon.png` is the icon of the window, `icon.ico` goes in the Windows program. The sizes up to 32 of `icon.ico` are cropped closer to stay readable. So is `icon.png`, which the desktops show at these sizes.

## Each push

`.github/workflows/ci.yml` runs on GitHub for each push to a branch, on Windows and on Ubuntu 22.04: `cargo fmt`, clippy, where a warning is an error, then the tests. Wait for it before a tag. A commit with `[skip ci]` in its message does not start it.

## Release

1. Write what is new in `CHANGELOG.md`, in a new section at the top: `## 0.2.0`. This section is the page of the release: a picture, two sentences, then what changes for players and for translators. Its pictures go in `docs/images/0.2.0/`. Do not commit them.
2. Run `scripts/release.sh 0.2.0`. It writes the version in `Cargo.toml` and the date in the changelog, and puts the download buttons of this version in the README, between the comments `download`. Then it runs the tests, commits everything and puts the tag `v0.2.0`.
3. Push the branch and the tag, with the command that it prints.

The files exist once the tag is on GitHub: until then, the README has no download button and the project no changelog.

`.github/workflows/release.yml` then runs on GitHub. It builds the launcher on Windows, tests and builds the program on Windows and on Ubuntu 22.04, and publishes the programs under names that the README links to:

- `SteinsGatePatcher.0.2.0.Win.x86_64.exe`
- `SteinsGatePatcher.0.2.0.Linux.x86_64`

`scripts/release-notes.sh` writes the page, with the download buttons and the SHA-256 of the files. A tag that does not match the version, the README or the changelog is refused.

A version with a dash, like `0.2.0-beta.1`, gives a prerelease, and the README keeps its links to the version before.
