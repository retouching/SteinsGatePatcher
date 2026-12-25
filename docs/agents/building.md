# Building

Linux needs nothing more than Rust: the libraries of the desktop are loaded when the program starts.

On Windows, the usual build uses MSVC. `.cargo/config.toml` links the C runtime in the program, so it runs without the Visual C++ package. `build.rs` adds the icon and `windows.manifest`, with `rc.exe` or `windres`. The manifest says `asInvoker`: without it, Windows takes a program named “Patcher” for an installer and asks for administrator rights.

The program is not signed, so Windows Defender may take it for a virus. Publish the one that GitHub builds with MSVC, not one made with mingw-w64.

From Linux, the target `x86_64-pc-windows-gnu` works with mingw-w64 (`gcc`, `dlltool`, `windres`, `ar`). `rust-lld` cannot link it. The tests built that way run under Wine.

Windows refuses to flush a file that was not opened for writing: call `sync_all` on the handle that wrote it.

macOS is not built or tested. The game does not exist there.

## Icon

`crates/app/assets/icon/`: `icon-1024.png` is the master, `icon.png` is the icon of the window, `icon.ico` goes in the Windows program. The sizes up to 32 are cropped closer to stay readable.

## Release

1. Set `version` in `Cargo.toml`, build once so that `Cargo.lock` follows, commit.
2. Tag the commit `v` and the version, for example `v0.2.0`, and push the tag.

`.github/workflows/release.yml` then runs on GitHub. It refuses a tag that does not match the version, tests and builds on Windows and Ubuntu 22.04, and publishes a release with `SteinsGatePatcher-windows.zip` and `SteinsGatePatcher-linux.tar.gz`. The README links to these names. A tag with a dash, like `v0.2.0-beta.1`, gives a prerelease.
