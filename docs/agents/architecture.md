# Architecture

## Engine

`crates/engine/src/lib.rs` lists the public API. Errors are values without wording (`Error`, `ProblemKind`): the window turns them into sentences.

| Module | Role |
|---|---|
| `steam`, `game` | Finds the game in the Steam libraries, or checks a folder chosen by hand |
| `mpk` | Reads and writes archives, one entry at a time |
| `sc3` | Splits a script into code and strings, and a string into tokens |
| `edition` | The version of the game: English, Japanese or one of the two Chinese ones |
| `charset` | Characters, widths and alphabets of the font of each version |
| `markup` | Turns a string into text with `{tags}`, and back |
| `catalog` | Lists every text to translate, as files, contexts and notes |
| `po` | Reads, writes and updates PO files |
| `translation` | Finds translations in a folder or a file, reads `patch.toml` and the files, makes the `.sgpatch` for the players |
| `bridge` | The way from the version of the game that a translation was made from to the installed one |
| `flow` | Adds texts to a scene and takes others away, with the instructions that show them |
| `texts` | Matches the entries with the game, checks them, writes the new strings |
| `drawing`, `glyphs` | Draws the missing letters, and chooses the glyphs that hold them |
| `image`, `format` | Images in memory, and how they are read and written: PNG, and DXT5 textures, a few rows at a time |
| `pictures` | The PNG files that take the place of pictures, and the versions that they were made for |
| `captions`, `retouch` | The words drawn in the pictures: `captions.toml` says where they are and what they look like, `captions/` what changes in the other versions of the game, `retouch` erases them and writes others |
| `patch` | Everything that a translation changes, archive by archive |
| `install` | Installs, restores, and says what is installed. Also writes the files of the translations |
| `snapshot` | Tells from sizes and dates whether files changed |
| `launcher` | The texts of the launcher, in each language of the game and in the one of the translation, and its pages for the studio |
| `template` | Writes a new folder, from the texts of the game or from a `.sgpatch` |
| `project` | A translation open in the studio: reads, checks, writes, searches |
| `scene`, `letters`, `screen`, `canvas` | Draws what the game shows for a text or a picture |
| `menus` | The screens outside of the scenes: which pictures and which texts they show, and where. One submodule for each part of the game |
| `videos` | The lines that a translation adds to the videos: their files, what is wrong in them, and what shows at each moment |
| `bink` | Reads a video: its pictures (`Film`), its sound (`Sound`). Writes its pictures again with something above them (`Rewriter`). See [Videos](#videos) |
| `movies` | The videos of the game and their files |
| `report`, `progress` | What the window shows after and during the work |

An installation goes through `Patch::prepare` (read the translation, check it, plan the letters), then writes the archives. `check` stops after the first part. `check_whole`, for the agents, also reads the pictures to their end: only their first bytes are known otherwise, except those of the captions.

An entry of a PO file belongs to a text when the file name, the context and the source are the same. The folders do not count. When two files have the same name, `Catalog::choose` takes the one in the usual folder, or else the one whose path is the shortest, and the other is reported as `SameTexts`.

When more than half of at least 100 entries match nothing, the translation is refused as made for another version of the game.

### Languages of the game

A translation is made from one `Edition`. `Catalog::read` finds the one of the game, and `create` writes it in `patch.toml`. The studio refuses another one with `WrongEdition`, before it looks at the texts. Two translations with the same name and the same language are not the same when their editions differ.

`patch.toml` has `format = 1` and no `game_language` for English, as before the other versions were known: the first patchers read it. The others have `format = 2`, which makes the first patchers ask for an update. The file for the players of a translation with lines in the videos has `format = 3`, for the same reason: `pack` writes it.

A check and an installation take a translation of any version. When one was made from another language than the one of the game (`App::other_language`), the list of the window has a warning under it, and the window asks before it installs it. Neither happens when the same translation is already there. `SteinsGatePatcher install` only says it. `Bridge::between` compares the code of the scripts with the hash of the build that its tables know: an unknown build gives `WrongEdition`. Then `Bridge::cross` makes a `Catalog` whose files have the texts of the other version, found by their hashes (`TextFile::push_key`), and whose scripts have a place for each of them. The rest of an installation is the same as for the version of the translation.

- Scenes: `rows` puts the texts of both versions side by side, and `groups` those that are not cut at the same places, with their neighbours. When all the texts of a group are translated, `flow::change` adds the missing ones and hides those that the other version does not have. Otherwise the group stays official. The texts that were there keep their numbers and their save numbers, so a save still opens at its text
- Glossary: a word gets as many pages as in the other version. The words that this version does not have are not changed
- Message boards: a message is laid out as in the other version when all its paragraphs are translated. When one is too long, it loses its end, since there is no official text for its place
- Menus: a message that has other lines is written again on those of this version (`Catalog::joins`)
- Pictures: the words go by their rank in the table of the captions. A PNG made from another version is left out (`PictureOfAnotherVersion`) when the game takes pieces of this picture
- Text with a wrong tag: it counts as not translated

[game-formats.md](game-formats.md#from-one-version-to-another) has the format of `bridge/*.txt`.

### When the game changes

- A text whose original is not the same any more: its entry matches nothing, and the official text stays. In a `Project`, the translation goes to the text that has the same context, as a draft with its former original.
- A picture with words: `captions.toml` has the SHA-256 of the picture that the words were measured on. With another picture, the words are not written.
- A picture that a PNG replaces: `images/fingerprints.toml` has the SHA-256 of the official one. With another one, the PNG is left out.

### Letters

`Composer` draws the accents on the letters of the game. The others come from the fonts of the translation (`Fonts`), each from the first one that has it. The Greek letters, `Å` and `Д` of the game are symbols, as wide as a Japanese character (`is_a_symbol`): they only stand in a word when nothing else draws them. New letters take the place of glyphs that no text shows once translated. A Japanese text that is not translated keeps its small kana, which leaves 34 narrow glyphs instead of 77: the letters of a translation that is not finished can be up to 15% too narrow, or as wide as a Japanese character for the rarest ones.

In a picture, all the words of one place have the same font. `retouch` writes them on the line of the official ones: longer words get narrower, then smaller, and an accent or a tail that has no room gets flatter.

### Project

`Project` holds the texts of the game and those of a translation folder. `write` changes a text in memory and checks it, `save` writes the changed entries in the files as they are now on the disk. Comments, references, unknown entries and what other programs changed stay. `refresh` reads again the files whose size or date changed, and keeps what is not saved. `patch.toml` goes through `toml_edit`, and `set_info` only writes the details that changed: its comments, its order and what another program wrote stay.

When the folder of the translation is away, nothing is read nor written: the texts stay in memory, and the folder is not made again.

`project/menus.rs` sorts the texts that are in no scene by screen. The section of a text is the one of the first menu that shows it, whatever its file is. The studio, the report of an installation and the agents all count this way.

`preview` gives what a text shows, `preview_of_menu` a screen of a menu with the place of its texts, `preview_to_point_at` a picture with the place of its words, and a `Screen` draws them on any thread. The archives are closed after each drawing: Windows does not replace a file that is open.

The engine cannot draw the launcher, which is another program. `launcher::open`, in the application, gives the project a `LauncherPainter` from `crates/launcher`: it draws the pages and tells where their texts are.

The PNG of a translation is checked from its first bytes. When the rest cannot be read, only its drawing tells: the studio then calls `leave_out`, and the original shows, as in the game. `import_picture` and `remove_picture` give back the drawing that they took away (`Kept`). The studio has it until the translation is closed, for whoever wants it back.

`Report::to_review` counts the translated texts that nobody has accepted yet. When there is nothing else, the translation cannot be installed, and the window says why.

### Drawings

A `Canvas` is a drawing at the size that it is shown. The pictures of the game are read a few rows at a time and reduced on the way: neither they nor a whole screen of the game are ever in memory. What a picture gives is a `Stamp`, laid on the canvas at its place. `Screen` keeps those of the last drawing, and 4 MB of others, because consecutive texts have the same ones.

A picture with translated words is the official one with a few parts in the place of others. Only these parts are drawn, both in the studio and in the archives.

### Lines of the videos

A video has one file, `videos/<name>.toml`, for all the versions of the game. The documentation of `videos.rs` has its format. Times are in seconds and places on a screen of 1920 × 1080, because the number of images and their size change from one version to another.

| Submodule | Role |
|---|---|
| `file` | Reads the TOML, region by region: a mistake in a line does not hide the others |
| `write` | Writes what changed. A region that nobody changed is copied byte for byte |
| `line` | What a line has, its checks, its keys, and how it is cut in two |
| `words` | The tags of a text |
| `block` | Puts the letters next to each other, as outlines |
| `plane` | Homographies: what turns, and what is on a surface of the video |
| `show` | Where everything is and how it looks at a time |
| `track` | Follows a point or a surface in the images of the video, for the `path` of a line |
| `ink`, `draw` | Fills the outlines, blurs, and lays everything on an image |
| `game` | Shows the lines in the game. See [below](#lines-in-the-game) |

`Video::read` never fails. What it cannot read is a problem of its line, with its row, and stays in the file until someone changes this key. A region with a mistake of syntax cannot be written: `text` answers `Error::BadText`. `save` writes nothing when the file is not the one that was read. `Line::read` and `Line::written` do the same for a line alone, without a file: there, a setting that nobody knows is a mistake.

`in_game` has the lines that a version of the game shows: accepted, made for this version, without any problem. `in_studio` also has those to review, and those with a problem when their numbers can be drawn. Both give a `Show`, which is the only one that decides what is seen:

- `draw`: the whole image at a time, in any size. The shapes and the boxes of all the lines are under the words of all of them. `draw_in` draws a part of the screen, larger
- `spots`: the corners of each text, box and shape. `on_screen` and `in_line` take a point from the file to the screen, and back
- `pieces`: the video cut where something appears, leaves, or starts to change in another way. In a piece, a part is `Still`, `Glides` when one drawing is enough, moved or more transparent, or is `Redrawn` at each step. `draw_part` makes these drawings

A fade is only for the words, unless the line has `fade_box`: a box that covers something in the video must stay opaque. The words on a surface are drawn flat, blurred, then put on it. Their box stays sharp, and is wider by 1.5 times the blur. Without blur, the outlines go straight to their place on the image.

`follow_point` and `follow_surface` put the image where the search starts on each of the others, as blurred as it, from a large blur to a small one, on 640 × 360 pixels. They get the images from `Images`, in gray and in an order that a video can be read in: forward from the start, then backward by groups of 64. The answer has the rows of the `path`, the quality of each image, and why the search ended on each side; `renew` puts the rows in a line, and keeps the side that was not searched when it starts again from a correction. `Surface::correct` puts the corners by hand on one image. Between two of these images, or one of them and the start, the correction changes little by little.

The four pixels around a drawing have its color without any opacity. The game mixes the pixels when it enlarges an image, and the edges would get gray.

### Two ways to the game

`Way` says how the lines get in the videos: `Burned` in their pictures, or `Shown` by the game. The window asks when the translation has lines (`Dialog::Videos`), `config.toml` keeps the answer, and `installed.toml` the way of what is installed. Installing again with the other way changes it. `GameLines::read` gets the way of an installation. A check has none, and tells what is wrong for both: `Mistake::NotShown` and `Mistake::TooMuch` only matter for `Shown`.

### Lines in the pictures

`videos/burn.rs` writes the videos that have a line, in both qualities. A passage goes from a key picture to the next one, and needs nothing from the others.

- `write` gives the passages to as many threads as the computer has. `Desk` puts the pictures in the file in their order, as they come. A passage without a line is copied
- `Show::scene` tells what shows at a picture: when two of them have the same one, nothing is drawn again
- `Film::seals` has a sum of the lines of each passage, in `installed.toml`. An update copies from the video that is there the passages whose sum is the same, and leaves alone the videos where all of them are. `WAY` in `burn.rs` is part of the sums: change it when the same lines give other pictures
- `bink/decoder/writer.rs` chooses for each macroblock between the bits of the official video, the same thing said again, and a new description, from what each one costs and how far it is from what is wanted. What is far from a line keeps its bits as long as its neighbours say the same thing: this is why it is fast, and why the rest of the picture does not change
- What it draws is what the decoder reads, not what was wanted: an error never goes from one picture to the next. A description that could not be read back is refused
- `Ink` multiplies the drawing by its opacity. In the four videos that have an opacity, the light of a transparent pixel is black

`install/videos.rs` puts them in the game. `identity` tells a video from another by the SHA-256 of its header, which has the size of each picture: reading gigabytes at each start would take too long. A missing or damaged video is `Mistake::NoVideo`, and leaves the others their lines.

### Lines shown by the game

The game has no text above its videos, but it has backgrounds. `GameLines::read` gives everything that the lines change in the archives: scripts, plates that are drawn when `bg.mpk` changes, and a silent sound. Without any line to show, the three archives are not touched. With one, the plates go at the end of `bg.mpk`: see [Files in the game folder](#files-in-the-game-folder).

| Submodule of `videos/game` | Role |
|---|---|
| `plates` | Puts the `pieces` of each video on plates, and says when each cell shows on which background: a `Reel` |
| `follower` | The part added to `MACROSYS`, which goes through the reel of the video that plays |
| `sites` | The places of the scripts that play a video, found by their bytes, and what each one needs |
| `code` | Writes instructions, and puts them in a script |
| `machine` | For the tests: runs these instructions, with a sound, a player and a window that someone moves |

- **Plates**: 1920 × 3240 pixels, cut in cells of the shape of the screen, from 1280 units wide to 384. A smaller cell is less sharp. What moves without changing has an area larger than its cell, which goes around in it, and what fades has a background of its own. Backgrounds 3 to 6 show the plates, and one of the four has to be free to load the next one. A drawing that changes at each image of the video takes a plate every 0.4 second. A plate is a PNG without any filter (`Fast::ToRead`), which the game reads in a quarter of the time: a load during the video would be seen. When the plates cannot be loaded in time, `Effort` gives up some of the sharpness, then of how often a drawing changes. More than 11 plates in all also cost some of the sharpness, and more than 400 make the drawings change less often, in the videos that have the most plates first. The first nine plates take entries of `bg.mpk` that no script loads, in any version of the game. The others come after the last entry. The game was seen with 333 of these, and with a plate every 0.4 second
- **Clock**: the pictures of the game do not come at a regular rate, so the follower asks where the silent sound is. It takes the place of an entry of `se.mpk` that no script plays. Behind a scene, the first plates load once this sound has started: a load takes some time, which would delay all the lines. When someone moves the window, the game and the video stop but not the sound: a jump of more than half a second is taken for this. Without a sound, the follower counts the pictures
- **Early**: the order to show a background takes effect two pictures later, and everything is 2/60 of a second early for this
- **Alone on the screen**: the game plays most of its videos in a mode where nothing shows above them. When they have lines, they are played in the one of the videos behind a scene, with a priority above everything. Without lines, each instruction is the one of the game
- **Loops**: `imv004`, `imv038`, `title` and `imv001` start again and again, until the player goes on. Their thread starts the reel again too
- **Saves**: someone can save during a video that is behind a scene, and the save has the numbers of its plates. `loaded` starts the reel again when the game starts the video again. The plates of these videos are the first ones, in entries that the game without a translation also has
- **Gallery**: the title and the menu leave the screen during the video, and come back after it
- A place that is not found makes the video `Mistake::NotShown`, and leaves the others. Without the place of the gallery, the lines still show in the scenes. A video whose file is missing or damaged is `Mistake::NoVideo`: its lines are checked, but no plate is made for them

### Videos

`bink` reads the Bink 2 files of the game, revision `KB2j`, and refuses the other revisions: only this one was compared with what the library of the game draws.

| Submodule | Role |
|---|---|
| `file` | The header, and the packets of each picture: the sound, then the picture |
| `decoder` | The planes of a picture, from its packet and the picture before |
| `plain` | The same rules without any speed. The tests compare `decoder` with it |
| `pixels` | From the planes to RGBA |
| `decoder/notes`, `describe`, `out`, `ink`, `writer` | Write a picture again: where each macroblock is in the bits, what it can say instead, its bits, what goes above it, and the choice |
| `rewriter` | One picture after the other of a video, with something above some of them |
| `file/copy` | A video that has the sound of another one, and other pictures |
| `film` | One picture after the other, or one alone, or a thumbnail. Also the `Images` of a search, which goes backward: it keeps a `Still` every 64 pictures |
| `sound`, `samples` | The packets of the sound, and all of them in memory |
| `trace` | What a sound looks like: its wave, its spectrum as an `Image`, and where something starts to be heard |
| `maker` | Small videos for the tests |

`movies` has the list of `Game.exe`, since the scripts call a video by its place in it, from 0. `Movie::all` leaves out the five that nobody sees: `imv049` has no file, and no scene plays the others. Each video has two files, for a screen of 720 or 1080 lines (`Quality`). They can differ by a picture, so what goes with a video is placed by its time, not by the number of a picture. The case of their names changes with the language of the game. When one of the two is missing, the other one is read.

`decoder.rs`, `picture`, `plain`, `file.rs`, `sound` and `tables` come from binkr, by another author: they keep their notice and the GPL 3, which goes with the AGPL of the program.

- A picture is made from the one before, except the key pictures. In the longest videos, these are minutes apart: going to a picture can mean drawing thousands of others. `Film::approach` takes the shortest way, also from a `Still` that someone kept
- A picture that cannot be read leaves the one before, and `Still::is_damaged` stays true until the next key picture. A sound that cannot be read is silent where it is. Neither is an error: only a file that cannot be opened or read is
- `Film::in_a_hurry` draws with several threads, for someone who waits for the picture. Without it, a picture takes one thread, and less work in all
- `Sound` keeps 16-bit samples, second by second. `Loading::read_on` reads one second more, in the thread of whoever wants it, and the others can listen to the start meanwhile

### What is read again

A `Snapshot` is made from the sizes and dates of the files. `of_a_check` has all those that `check` reads, the official archives included: the window does not check a translation again while it is the same. F5 checks anyway.

### Files that someone else holds

Every file but `bg.mpk` is written whole under another name, then renamed. Windows refuses it while another program reads the former file, so `install.rs` tries again every 50 ms: for 2 seconds with `write_whole`, and only 4 times with `write_soon`, which the studio uses, because its window waits meanwhile. The studio tries again by itself later.

### Files and drafts

A `.sgpatch` is a zip whose files are at the root, `patch.toml` first. `Files::shared` says what goes in it: only the kinds of files that the patcher reads or that go with them, never `notes.md` nor `originals/`. A file is read by its content, so a zip of a folder works too, but the window and the guides only speak of `.sgpatch`.

A draft is a folder, and the only place where texts are written. The program keeps them in `%LOCALAPPDATA%\SteinsGatePatcher\drafts` on Windows and `$XDG_DATA_HOME/SteinsGatePatcher/drafts` on Linux, by default `~/.local/share`. A folder that the user adds from elsewhere is a draft too. The program never deletes one.

**Edit the texts** on a file opens its draft: the one that has the same name, the same language, and the same version or a later one. A draft that left the list is looked for where the program keeps them, and comes back to it. Without any, `unpack` makes one. If the file has something that the draft may not have, the window asks: it is more recent, or it has the same version and other texts.

`Report::content` tells two states of a translation apart. It is the SHA-256 of what goes in the game: the accepted texts, the lines that the videos show, then the size of each picture and of each font. Comments, texts and lines to review do not count, and a folder has the same one as the file made from it.

- `installed.toml` keeps the one that is in the game. A translation with the same version and another content is not **Installed**: its button is **Update**. The first patchers did not write it, and then the version is enough
- `config.toml` keeps in `sources`, for each draft, those of its files: the one that it was made from, those that it was exported to, and those that it was opened for

### Files in the game folder

Everything is in `<game>/SteinsGatePatcher/`:

- `original/<archive>.mpk`, `original/Launcher.exe`: the official file, as a hard link when the file system has them. `bg.mpk` has none
- `original/movie/<quality>/<video>.bk2`: the official videos that have lines in their pictures
- `new/`: the files being written, and `bg.toml`, which says what `bg.mpk` was before something is added to it
- `installed.toml`: the translation, its share, its content, where it was, how the lines get in the videos, the size, date and SHA-256 of the files that the patcher wrote (of its header for a video, with the sums of its passages), and the SHA-256 of the new table of `bg.mpk`
- `launcher.toml`: the name of the translation, its authors and its texts for the launcher
- `launcher-font`: a font of the translation, when the texts of the launcher have letters that its own fonts lack
- `launcher.log`: what the launcher did the last time

A file of the game is only replaced by renaming a complete file over it, `bg.mpk` apart. A file that does not match `installed.toml` comes from Steam and counts as official. When nothing of ours is left in the game, the folder is deleted.

A copy of `bg.mpk` would take 1.2 to 1.6 GB. `mpk/in_place.rs` changes it where it is:

1. `append` writes the new pictures after the end of the official file, then the start of this one, with its table, its size and its date. The game sees nothing of it.
2. Once all of it is on the disk, `commit` writes the new table over the official one. The size and the date of `bg.mpk` change, and its official content stays where it was.
3. `put_back` writes the official start again, then cuts the end.

- `Archive::open_official` reads the official archive, whether there is something at its end or not. Everything that needs an official file goes through `install::open_official`.
- The table has room for four more entries before the first picture. A longer one goes over the first pictures: they are kept whole with the official start, and the new table leads there.
- The next installation does not touch what the game shows: it writes in what the one before left free, or at the end. `commit` cuts what is no longer used.
- When the operation stops before the new table, `Before::bring_back` cuts what was added, if the table is still the one of `bg.toml`. After that, the end of the file has all that `put_back` needs, even with half of a table.
- When Steam puts the official table back and leaves the end, `state` cuts it.
- An older patcher does not know the end of the file. It leaves it there when it restores the game, whose scripts show nothing of it, and the next `state` of this one takes it away. The copy that it made of `bg.mpk` is replaced by the official file at the next installation.

`Launcher.exe` is only replaced when its SHA-256 is one of the four official ones. An older patcher only knows the archives: it leaves our launcher, our videos and their backups when it restores the game, and the next `state` of this one puts the official files back.

`state` cleans up what an interrupted operation left. It must not run during an installation.

### Limits

`translation.rs` caps what it reads: 64 MB per file, 20,000 files, 8 levels of folders. Zip entries are read one by one. Only `unpack` writes them on the disk, in a new folder, 4 GB at most, and `is_plain` refuses the paths that leave it.

## Window

| Module | Role |
|---|---|
| `app` | The state of the window. `Action`s are the only way to change it |
| `view` | Draws the state and returns the actions |
| `studio` | The state of the studio. Its submodules draw it: `view` (bar, screen), `parts` (Dialogue, Menus…), `sets` (chapters and scenes), `menus` and `pictures` with their `cards`, `texts`, `videos` |
| `studio/viewer`, `studio/gallery` | A thread that draws the screen, the cards and the thumbnails, and what is known of each picture |
| `studio/watch` | A thread that looks at the files of the translation |
| `dialogs` | What opens in the middle of the window |
| `button`, `widgets` | The buttons, and the other controls that several pages share |
| `task` | One worker thread, one job at a time: `Look`, `Check`, `Install`, `Restore`, `Create`, `Unpack`, `Edit`, `Update` |
| `launcher` | The launcher for Windows, inside the program, and what draws its pages |
| `meter`, `nixie` | The divergence meter that shows the translated share |
| `theme` | Colors, fonts, light |
| `language` | Every text, in English and French |
| `system` | File choosers, file manager, drag and drop, wish for less motion |
| `config` | Settings, and the locks |
| `update` | The next version of the program: finds it, downloads it and puts it in the place of this one |
| `mcp` | The tools for agents |
| `cli`, `console` | The commands `pack` and `install`, and the lines that they write |
| `discord` | What Discord shows of the studio. `studio/activity` says what it is |
| `player` | Plays a video of the game, for the studio |
| `card` | The audio outputs of the computer |

The window does not repaint when nothing moves, and `tests/rest.rs` checks it. The tubes are drawn once by threads, then shown as textures. When the system asks for less motion, `theme::calm` stops the animations.

`Watch` looks at the files of the open translation every 1.5 seconds, and only wakes the window up when they changed. The studio saves the texts, the details and the notes 1.5 seconds after the last change, or when the window is left. What cannot be saved stays in memory: the studio says why and tries again, and the window asks before it closes.

After 10 seconds:

- without anything to draw, `Viewer` forgets its stamps
- without a key, the cursor of the text stops blinking
- behind the translations, the studio stops `Watch` and forgets its thumbnails. Its texts stay in memory

The window opens at 980 × 750 points (`USUAL`) the first time, then as it was left: the settings keep its size and whether it was maximized. Its place is up to the desktop. Under 640 × 420 (`SMALLEST`), everything scrolls together. egui makes everything larger with Ctrl and +, and the settings keep this zoom.

egui numbers the widgets in their order. What is not always there goes in its own `within`: otherwise the widgets after it get other numbers, and the keyboard loses its place.

Each part of the studio lists its texts by `Set`: a file of the story, or a menu. The studio draws the scene of a text when the scripts tell which one it is, or its menu. The other texts are alone on a band, in the font of the game.

The cards are drawn one at a time, from the last one that came into view, and again when one of their texts changes. At most 120 thumbnails of pictures stay in memory.

A picture with words has the name of its screen, from `SCREENS` in `language.rs`. The screens of `captions.toml` are the contexts of the entries in the PO files: they never change.

In a narrow list, the name and the marks of what is left to look at come before the translated share. A narrow card says its state in fewer words. Words that are cut, or left out, are in a tooltip.

The bright orange belongs to the tubes, the bars, what is translated or installed, and the next thing to click. Red is for problems. Each state also has its own shape. The tubes are weak when the installation is incomplete, and while a dialog is open.

### Videos of the studio

`studio/videos` has a `Reel` for each video of the game: its lines, those that are chosen, what is wrong in them and what can be undone. The video that is open is the `Booth`: its player and all that is drawn from it. It is only there while the page shows it. Leaving the page drops it, so the video stops and the audio output is free.

| Submodule | Role |
|---|---|
| `list`, `lines` | The list of the videos, and the lines of one of them |
| `page`, `line` | The picture and the heights of what is under it, then the line that is open: its times, its text, its buttons |
| `bar`, `options`, `hearing` | The playback with its keys, what shows and how fast, the volume and the output |
| `panel`, `style`, `place` | What **Style** and **Place** open |
| `keys` | What a line does at one image: the diamonds next to the settings, and which keys a change goes to |
| `screen` | The words on the picture, which someone drags and turns, and the edges of their box |
| `draw`, `follow` | The tools that take the place of the line under the picture: the shapes, then the point or the surface that a line follows |
| `pick` | The dropper |
| `frame`, `zoom` | Where the screen of the game is on the window, and the part of it that shows |
| `timeline` | The sound along the lines: moments, images, zoom, and what the mouse holds there |
| `reel`, `edit` | The changes of the lines |
| `overlay`, `sound`, `strip`, `scout` | What threads draw or read: the lines over the picture, the sound, the images one by one, the length and the thumbnail of each video |
| `worker` | A thread that does what it was asked last |

- Every change goes through `Studio::change_lines`, with what it is about: those that follow each other about the same thing are undone together. The ends of a line that someone moves go to the start of an image
- `Reel::change` tells which lines are not the same (`Changed`), and only those are checked again. A video can have hundreds of lines, and the mouse changes one of them at each picture of the window
- `Reel::take_back` undoes what the mouse has done since it took something: Escape. `Videos::let_go` makes the page forget what the mouse holds
- When a file changes outside, `Reel::refresh` looks for the line that is open among the new ones (`Refreshed`). A gesture stops only if that line has another number or is gone
- A line changes its text with `Line::set_look`, `set_pos` and the others, which write the tags. `videos/settings` in the tests has the control of each setting: a new one needs its own
- A setting changes for the whole line until it has a key at an image. Then it changes at the image that shows, and gets a key there. `Studio::give` decides it for the panels, the mouse and the arrows alike
- `Videos::mode` is the tool that someone uses, for one line: another line closes it. While one is there, the picture has the keyboard when nothing else does
- A search goes on in a thread with a film of its own, and its answer is one change. It is dropped with its tool. `Way::Usual` keeps what is on the side of the start when someone corrects another image
- `Frame` has all of the screen, larger than the picture when someone looks closely, and what shows of it. The lines are drawn for the part that shows, so they stay sharp
- The sound comes second by second, and only what shows is drawn: `Trace` asks for tiles of ten seconds of the spectrum. In a page that is too low, the sound gives its place to the picture
- `Strip` draws small images with a film of its own. It starts from the pictures that the player keeps (`Player::shelf`)
- `Language::shortcuts_of_the_videos` lists the keys by hand: change it with them

### Controls

`button.rs` has all the buttons, and `tests/buttons.rs` looks for others on every page.

- A button is a box with words, 36 points high. `Button::main` is orange: it is what there is to do next, at the end of its line, and a page has one at most. The others are brown. In a dialog, the way out is just before the orange button. What does something else starts on the left
- A sign next to the words tells where the button goes: `←` back, `⌄` a menu, `↗` the browser, a lamp something new. An icon is alone only where words have no room, and its name shows to whoever is on it
- `Button::unless` makes a button gray and says why. The keyboard can still come on it
- One choice among a few is words without a box, with the current one lit from below: `choice`, and the parts of the studio
- `switch` is for what is on or off, `link` for an address
- The lines of a list or of a menu have no box. A button inside a field is a part of the field
- The words of a button start with a verb. They end with `…` when it asks for something before it does it. A button that only opens something to read has its name (**About**, **3 problems**), and one that goes back can have the name of the place
- `is_one_click` instead of `clicked` where something else comes in the place of what was clicked: the second click of a double-click is not for it
- A dialog is 540 points wide when it asks something, and 620 when it has something to read. Its buttons take up to three lines in a narrow window, and the orange one ends the last

### Keyboard and screen readers

- `theme::focus_ring` outlines the control that the keyboard is on. It does not show after a click
- `Choices` is a list or a row of options: one stop for Tab, then the arrows. Screen readers get a list box or a radio group, and its current option. The chapters are a tree
- What a control says under the mouse shows for the keyboard too, above it, or beside the list of the chapters. Escape and the mouse take it away until the next key, and a click goes through it
- Enter or Space held down answers once, except in a field
- `announce` tells what changes by itself: the state of the game, a message, the number of results
- `dialog` keeps the keyboard until it closes. Then it goes to the text in the studio, or back to the button that opened the dialog
- Tab goes from left to right, then down: the controls of a line are added in this order
- A control drawn by hand needs a name (`widget_info`), and `theme::touch` for the hand of the mouse

### Next version of the program

`update.rs` asks `api.github.com` for the latest release 2 seconds after the window opens, unless the settings have `ignores_updates`. A debug build only asks when someone clicks. It is the only request that the program makes without a click.

`install` downloads the file next to the program, compares its size and its SHA-256 with what GitHub says of it, and runs it with `--version`. If it gives the right answer, it takes the place of the program. Windows does not replace the file of a program that runs, so this file becomes `SteinsGatePatcher.<version>.old.exe`, and the next start removes it. Then the window closes like for a click on its cross, and `on_exit` starts the new program.

A file named `SteinsGatePatcher.<version>.…` becomes `SteinsGatePatcher`, or `SteinsGatePatcher.exe`. Any other name stays.

The versions that are already out expect this from the next ones. Without it, their users get no more updates:

- a tag like `v1.2.3`, and releases that are not marked as prereleases
- the names of the files, as in [building.md](building.md#release)
- the answer `SteinsGatePatcher 1.2.3` to `--version`

Windows gives the TLS, the certificates and the proxy. On Linux they are in the program, with rustls and `ring`.

### Player

`Player` plays the file of a `Movie`, and each picture is the one of its clock. It draws nothing: `Player::picture` gives the pixels, or the last ones while the right picture is being drawn, and the `wake` that it was given is called when this one is ready.

| Submodule | Role |
|---|---|
| `pictures` | Two threads. One reads the video once and keeps whole pictures on the way, 64 MB at most: `Player::explored` tells how far it is. The other starts from them to draw what is asked for, and the four that follow while it plays |
| `line` | What the player and the output share: the samples to give, and the clock |
| `speaker` | The thread that opens the outputs, and looks for them when they are lost |
| `voice` | The sound at another speed, without making it higher or lower |

- The output is the clock while it plays: it says when each sample is heard, and the pictures follow. The clock of the computer takes over when the output is lost, or silent for 0.3 seconds, and the next output joins the video where it is. So a video never stops for its sound. When it starts, it waits one second at most for its output
- An output is opened when the video plays, and let go 3 seconds after a pause. A lost one is opened again at once, then every second
- `Player::set_output` takes the `Output::id` of `Cards::outputs`, or nothing for the usual output. When the chosen one is not there, the sound goes to the usual one, `is_elsewhere` is true, and the player looks for the chosen one every second
- `Player::sound` is the whole sound, to draw it. `Player::shelf` lends the pictures that are kept, to someone who draws others with a film of their own
- `silence` says why nothing is heard. `Language::silence` has the words
- Each card has a number in its `Plug`: one that was replaced gets no more samples
- Only `SPEEDS` other than 1 go through the pieces of `voice`. At 1, the samples are those of the video

`card` has one module for each system, behind `Cards`:

- Windows: WASAPI, with `cpal`. A stream on the usual output fails when Windows uses another one (`StreamInvalidated`), and `speaker` opens it again
- Linux: the socket of PulseAudio, with `pulseaudio`. PipeWire answers there too. The server itself moves the sound when its usual output changes. It also moves it when a chosen output goes away, so `follow` asks every second whether this one is still there. Without a server, the video plays without sound: the program does not look for ALSA

`outputs` and `open` can take two seconds, so they are not for the thread of the window.

### Discord

While the studio is in front, `Presence` tells the Discord of the computer what is open there. It never sends a text of the game or of the translation. The settings have `hides_from_discord` for those who do not want it.

| Shown | Content |
|---|---|
| Name | `SteinsGatePatcher - Studio`, the name of the application on Discord. `TITLE` repeats it in the preview |
| Picture | The icon of the program, everywhere |
| Title | `Prologue [SG00_01] (10%)`: what is open, and its share. The scenes come after their chapter, and the pages after the forums. The other menus and the lists have no brackets, and the pictures no share |
| Subtitle | `Progress: 2%`: the share of the whole translation |
| Time | Since the studio opened |
| Buttons | The repository, and its latest release |

- `APPLICATION` is the number of the program on discord.com/developers/applications. It is not a secret
- The conversation goes through a local socket, or a named pipe on Windows. The program sends nothing on the network, and Discord loads the picture from the repository, at the tag of this version
- One thread talks, from the opening of the studio until it leaves. It says a change after 4 seconds at least, because Discord takes five of them in 20 seconds. It says the same thing again every 30 seconds, which finds a Discord that was closed or opened meanwhile
- Discord forgets the activity when the conversation ends, even if the program crashes

## Launcher

`crates/launcher` is a program for Windows, under the name of the one that Steam starts: `Launcher.exe`. It starts `Game.exe mages_sgate`, waits for its end so that Steam counts the time, and changes the settings of the game. It has no text of its own: they are in the engine, in each language of the game, and `SteinsGatePatcher/launcher.toml` has those of the translation, with its name and its authors. `SteinsGatePatcher/launcher-font` is a font for the alphabets that it does not have.

| Module | Role |
|---|---|
| `window` | The state of the window, and what the player does |
| `pages`, `stage` | The three pages at their places, on 1040 × 620 points, and what they are drawn with |
| `fonts` | A word never has two fonts: when the old ones miss a letter of the translation, the others write everything |
| `pictures` | The logo, and what comes from the archives of the player: the blueprint and the title of the first screen, and Kurisu |
| `texts` | The texts of the translation, and those of the game where it has none |
| `settings` | `config.dat`: the screen, the videos and the number of the controller |
| `controller` | The buttons, and the controllers that are connected |
| `game` | Starts the game, follows it, and writes `SteinsGatePatcher/launcher.log`, new each time |
| `preview`, `raster` | The window as a picture, for the studio. `raster` replaces the graphics driver |

- `config.dat` and the files of the buttons are in `My Games/mages_steam/STEINS;GATE/<eng, jpn, zhc or zht>`, next to the saves, which are never read. [game-formats.md](game-formats.md#settings) has their format. What nobody understands in them stays as it is
- Nothing stops the game from starting: without a picture, a text or a setting, the window goes on, and the log says why
- Windows can take a second to list what is connected: a thread does it
- The game knows a controller by the number that DirectInput gave it. It is in the registry, and `hidapi` tells which ones are connected
- Outside of Windows, it only runs to be tried: `SGP_LAUNCHER_GAME` is the folder of the game, and `SGP_LAUNCHER_SETTINGS` the one of the settings

`crates/launcher/assets/fonts` has two old fonts for Western Europe, and pieces of others. `scripts/launcher-fonts.py` makes these with the letters of the Japanese and Chinese texts: run it when they change.

## Command line

`SteinsGatePatcher [translation]…` opens the window and adds the translations to the list: this is how a file manager opens a `.sgpatch`. `--help` and `--version` only answer. Any other option is an error, and no window opens. The program for Windows has no terminal: unless its output is read, the answer to `--help`, the end of a command and the errors show in a small window. So does the reason why the window of the program cannot open.

Two commands work without a window, in the language of the settings:

- `pack <folder> [file]` makes the `.sgpatch` of a draft, by default with its usual name in the current folder. It only takes the place of the same translation, and an unreadable `.po` stops it before it writes. The game is not needed: when it is there, the command also checks the texts, and remembers that the file comes from this draft
- `install <path> [--videos burned|shown]` puts a folder or a `.sgpatch` in the game that the window uses. Without the option, the `Way` is the last one chosen in the window

`Console` writes their lines: `12:04:31 [I] pack : Reading the translation`, with the time (UTC), the level (`I`, `W`, `E`) and the command. What comes out of a step is under it, after `[+]`, `[-]` for what was not done, or `[!]` for a problem. The lines go to the standard output and the errors to the standard error. The colors and the bar of an installation only show in a terminal, and `NO_COLOR` removes the colors. The program ends with 0, 1 when the command failed, or 2 when it is not written this way.

## Agents

`SteinsGatePatcher mcp [folder]` opens no window. It is a server of the Model Context Protocol over the standard input and output, one JSON message per line. One thread reads, so that an agent can cancel a request, and the main thread answers one request at a time.

- `mcp.rs`: the protocol, the instructions that an agent reads first (2,048 bytes at most), the open translation
- `mcp/tools.rs`: the table of the tools. The JSON schema and the checks of the arguments come from it
- `mcp/texts.rs`, `mcp/pictures.rs`, `mcp/translation.rs`, `mcp/videos.rs`: the tools. The texts of one screen are on one picture, with a frame around those that the agent asks for
- `mcp/videos/lines.rs`: the lines of a video as JSON. It has no list of the settings: a line goes through its TOML, so a new setting of `Line` is there at once
- `mcp/videos/sheet.rs`: the images of a video with their lines, a grid, and the colors of the video
- `mcp/videos/track.rs`: follows a point or a surface for a line, or puts its corners by hand
- `mcp/videos/hearing.rs`: the sound of a video as a picture, with its lines, and the images where something starts and stops being heard

Each call reads the files again before its work and saves before its answer. The answers are in English, and the pictures are JPEG files. A mistake of the agent is an answer with `isError` that says what to do.

The numbers of the lines of a video are those that the agent read last. When someone else changed the file since, nothing is written, and the answer has the lines as they are now. The images are counted from 0 in the file for a screen of 720 lines, as in the studio: the other one can be ahead by a picture.

The tool `guide` answers with `docs/texts.md`, which is part of the program, or with `mcp/videos.md` for the lines of the videos.

## Several programs at once

The window and the agents share the translation folder, the game and the settings. In the folder of the settings:

- `config.toml`: read again before each change, then written whole. `settings.lock` is held meanwhile
- `lock`: held by the window, so that a second one does not open. What the second one was asked to open goes in `given`, in the settings, and the first one takes it when it comes back to the front
- `game.lock`: held to look at the game, install, restore, open or create a translation
- `texts.lock`: held to write in a translation. After 3 seconds, the wait is over

This folder is `%APPDATA%\SteinsGatePatcher` on Windows and `$XDG_CONFIG_HOME/SteinsGatePatcher` on Linux.
