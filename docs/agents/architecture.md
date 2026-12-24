# Architecture

## Engine

`crates/engine/src/lib.rs` lists the public API. Errors are values without wording (`Error`, `ProblemKind`): the window turns them into sentences.

| Module | Role |
|---|---|
| `steam`, `game` | Finds the game in the Steam libraries, or checks a folder chosen by hand |
| `mpk` | Reads and writes archives, one entry at a time |
| `sc3` | Splits a script into code and strings, and a string into tokens |
| `charset` | Characters, widths and alphabets of the font |
| `markup` | Turns a string into text with `{tags}`, and back |
| `catalog` | Lists every text to translate, as files, contexts and notes |
| `po` | Reads and writes PO files |
| `translation` | Finds translations in a folder or a zip, reads `patch.toml` and the files |
| `texts` | Matches the entries with the game, checks them, writes the new strings |
| `drawing`, `glyphs` | Draws the missing letters, and chooses the glyphs that hold them |
| `image` | PNG, and DXT5 textures |
| `patch` | Everything that a translation changes, archive by archive |
| `install` | Installs, restores, and says what is installed |
| `template` | Writes a new translation from the texts of the game |
| `report`, `progress` | What the window shows after and during the work |

An installation goes through `Patch::prepare` (read the translation, check it, plan the letters), then writes the archives. `check` stops after the first part.

An entry of a PO file belongs to a text when the file name, the context and the source are the same. The folders do not count. When more than half of at least 100 entries match nothing, the translation is refused as made for another version of the game.

### Files in the game folder

Everything is in `<game>/SteinsGatePatcher/`:

- `original/<archive>.mpk`: the official archive, as a hard link when the file system has them
- `new/`: the archives being written
- `installed.toml`: the translation, its share, and the size, date and SHA-256 of the archives that the patcher wrote

An archive of the game is only replaced by renaming a complete file over it. An archive that does not match `installed.toml` comes from Steam and counts as official. When nothing of ours is left in the game, the folder is deleted.

`state` cleans up what an interrupted operation left. It must not run during an installation.

### Limits

`translation.rs` caps what it reads: 64 MB per file, 20,000 files, 8 levels of folders. Zip entries are read one by one and never extracted to the disk.

## Window

| Module | Role |
|---|---|
| `app` | The state of the window. `Action`s are the only way to change it |
| `view` | Draws the state and returns the actions |
| `task` | One worker thread, one job at a time: `Look`, `Check`, `Install`, `Restore` |
| `meter`, `nixie` | The divergence meter that shows the translated share |
| `theme` | Colors, fonts, buttons |
| `language` | Every text, in English and French |
| `system` | File choosers, file manager, drag and drop |
| `config` | Settings, and the lock that keeps a second window from opening |

The window does not repaint when nothing moves. The tubes are drawn once by threads, then shown as textures.

The bright orange belongs to the tubes, the bars and the main button.

Settings are in `config.toml`, in `%APPDATA%\SteinsGatePatcher` on Windows and `$XDG_CONFIG_HOME/SteinsGatePatcher` on Linux.
