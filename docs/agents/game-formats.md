# Game files

Facts about the Steam game, build 4434295. Everything below was read in its files and is checked by the tests that need the game. What says nothing of a version is about the English one, and [the other versions](#versions) tell what they change.

Integers are little-endian unless said otherwise.

## Versions

Steam installs one of four versions, from the language in the properties of the game: `Edition` in `edition.rs`. They have the same archives and the same scenes. `script`, `system`, `manual` and `bg` are not the same. In `bg`, only artwork changes.

| | English | Japanese | Simplified Chinese | Traditional Chinese |
|---|---|---|---|---|
| Cells of the font | 64 × 46 | 64 × 46 | 64 × 72 | 64 × 72 |
| Texts of the story | 30,742 | 32,317 | 32,317 | 32,317 |
| Words of the glossary | 189 | 224 | 224 | 224 |

`Edition::of` tells them apart from string 25 of `_SYSTEM`, “Unread” in each language: only the right font gives the word.

- The first 663 glyphs are nearly the same everywhere, then each font has its own Chinese characters: `charset/*.txt`, one line per row of the sheet. In the traditional one, glyphs 190 to 193 are full-width
- Glyph 227 is an ellipsis at the height of the Chinese characters, 127 one at the height of a full stop
- A link that has the code `0A` in its middle is a word with its reading above it: `{ruby base|reading}`. One of the simplified version never ends, and stays `{code 09}`
- The strings of `_STARTUP_WIN`, `CLRFLG` and `MACROSYS2` do not have the same numbers: `menus/system.rs`
- In `_TIPS`, the alphabet of the index is in strings 20 to 29 in the Japanese and the traditional versions, and in 20 to 28 in the others
- Mails and message boards mix the two alphabets. The translations only use the fixed one there
- The pictures of `captions/*.toml` have other words, sometimes at another place. In `DATA01` and `CONFIG`, some bars of keys are wider in Japanese

### From one version to another

The three Asian versions have the same scenes, texts, mails and words, in the same order. The English one cuts some dialogues in another way: it lacks 1,679 texts of the others, which lack 104 of its own. 172 words of the glossary are in all the versions, 17 only in the English one and 52 only in the others.

`bridge/*.txt` has one file per version, without any text of the game: only numbers, positions in the code and hashes. Each line starts with what it lists. The names, the categories, the lines and the pages are in the same order in the four files.

| Line | Content |
|---|---|
| `build` | FNV-1a hash of the code of all the scripts, sorted by name |
| `scene SG00_01 9@60b…` | The texts that this version does not have. `9` is the number of the text if the scene had those of all the versions, `60b` its position in the code. Then `!` if the labels of this position show it, `*3` for the speaker at place 3 of `names`, from 0, and `=c0b4…` for the arguments of its voice, after the kind |
| `names`, `categories` | Hash of the source of each speaker name and category, or `-` |
| `words` | Number of each word in the list of all the versions, or `0`. Then `r` if it has a reading of its own, `:2` for two pages |
| `lines _STARTUP_WIN…` | Strings of each message, for the scripts where they are not the same: `4+5`, or `-` for none |
| `mails`, `interface` | Hash of each text, then the strings that have it |
| `page 34 /1:2 4:2:w…` | Number of lines of a page of the message boards, then its paragraphs: first line, number of lines, `w` for a full-width space before each line or a number of narrow ones. `/` starts a message |
| `pictures` | Start of the SHA-256 of the pictures that are not the same everywhere, then `!` when the game takes pieces of them |

A text of a scene is always the same instructions: `01 09 00` and the number of its save, `01 11 01 01 11 02`, then `01 0B 01 0C` with the voice and the number of the string, and `01 0D 00`. The table after the strings has the position of each save and of each return from a call.

## Archives (`USRDIR/*.mpk`)

| Offset | Content |
|---|---|
| `0x00` | `MPK\0` |
| `0x04` | u16 minor version 0, u16 major version 2 |
| `0x08` | u64 number of entries |
| `0x40` | Entries, `0x100` bytes each |

An entry: u32 compression (always 0), u32 index, u64 offset, u64 size, u64 size again, name padded with zeros. Data is aligned on `0x800` and padded with zeros. The file ends with its last entry.

| Archive | Content |
|---|---|
| `script` | 190 `.SCX` scripts |
| `system` | 29 DXT5 textures (`.DDS`, up to 4096 × 4096), `FONT.PNG`, `FONT2.PNG`, `WAVTABLE.DAT` |
| `manual` | `PAGE1.PNG` and `PAGE2.PNG`, 1920 × 1080 |
| `mask` | 20 PNG |
| `bg` | 507 PNG, 1.2 GB. No script loads 158, 161, 175, 176, 186 and 199 to 202 |
| `chara` | 165 PNG and their `.lay` |
| `se` | 199 Ogg Vorbis. No script plays 132 |
| `bgm`, `voice`, `movie`, `shader`, `mgsshader` | Not read |

The game finds an entry that is added after the last one, with the next index.

PNG files have 8 bits per channel, no palette and no interlacing. Many have a color profile before the pixels: the first 128 bytes give their size, but not their data.

## Scripts (`.SCX`)

`SC3\0`, u32 offset of the string table, u32 offset of the return address table, then the label offsets from `0x0C`. The strings follow each other up to the end of the file. The code points to them by number, so their length can change.

A string is a list of codes and glyphs, ended by `0xFF`. A glyph is a big-endian u16 with the bit `0x8000` set.

| Code | Meaning | Arguments |
|---|---|---|
| `00` | New line | |
| `01`, `02` | Start and end of the speaker name | |
| `03` | End of the page | |
| `04` | Color | Expression |
| `08` | End of a page placed on the screen | |
| `09`, `0B` | Start and end of a link | |
| `0C` | Size | u16 |
| `0F` | Centered | |
| `11`, `12` | Top, left | u16 |
| `15` | Expression | Expression |

A color is `80\|n 00 00` below 16 and `A0\|n>>8, n, 00 00` above. 0 is the default, 2 a word of the glossary, 10 a voice on the phone, 20 emphasis.

### Special scripts

| Script | Content |
|---|---|
| `SGcc_nn` | Scenes. `cc` is the chapter |
| `_SYSTEM` | Strings 0 and 1 list the glyphs that cannot start or end a line. 151 to 255 are music credits |
| `_STARTUP_WIN`, `MACROSYS`, `MACROSYS2`, `CLRFLG` | Messages and menus |
| `_TIPS` | Label 3 lists the glossary: `pages, category, title, reading, sort key, pages…`, ended by 255. Strings 20 to 28, 32 and 33 are the alphabet of its index and stay as they are |
| `_MAIL` | Label 90 lists 646 mails of 15 u16. The last three are the strings of the subject, the contact and the text. Strings 0 to 108 are the menus of the phone |
| `_ATCH` | Labels 2 to 28 are the pages of the message boards: consecutive strings, one per line on the screen, ended by `0xFFFF` |

The engine breaks a line at a space or next to a Japanese glyph, except where the two lists of `_SYSTEM` forbid it. New letters take the place of Japanese glyphs, so they are added to both lists. The longest list that the engine accepts is not known.

A mail with links must keep their number and order: the script answers by number.

## Scenes

The program never runs the code of a scene: `scene.rs` reads the instructions that change the picture, one after the other.

The screen has 1280 × 720 units, and one unit is 1.5 pixels of the pictures. The font is 32 units high, with 38 units between the lines.

| Bytes | Instruction |
|---|---|
| `01 0B 01 0C <kind>` | Shows a text: one expression, or three when the kind is 3, then the u16 number of the string |
| `10 01 <bit> <file>` | Loads a background |
| `10 02 <bit> <bit>` | Copies the second background to the first |
| `10 05 00 <16, 32, 64 or 128> <file>` | Loads a character |
| `00 12 <flag>`, `00 13 <flag>` | Sets or clears a flag: `0x960` + n shows the background n, `0x96A` + n the character n |
| `FE 28 0A <operand> 14 14 00 <expression>` | Sets a variable |
| `00 0D 86 00 00 <u16 label> <u16 return>` | Calls a macro of `MACROSYS` |

Each background and character has 40 variables: backgrounds 0 to 7 from `0x1194`, characters on the screen from `0x13EC`, characters getting ready from `0x148C`.

- Background: x, y, left, top, scale, width, height, file, priority, mode. Mode 0 shows the picture from (x, y), mode 1 stretches a part of it to the screen, mode 2 zooms on (x, y) by a scale in thousandths. The priority is 0 for the background 0 and 14 for the others.
- Character: x, y, then the scale at +5 and +6, the opacity at +7, the priority at +10, the expression at +12. The file is in the variable `0x166C` + n. On the screen, the priorities are 9, 7, 5 and 3: the first character is in front.

| Macros | Effect |
|---|---|
| 6 to 13 | Reset a background |
| 29 | Clears everything |
| 63 to 66, 606 to 609 | Remove a character |
| 67 to 70 | Reset a character getting ready |
| 159 to 236 | Bring characters |
| 248 to 337 | Remove characters |
| 415 to 440 | Background 1 takes the place of 0. From 425, the characters leave |
| 441 to 449 | Background 2 takes the place of 1 |
| 503 to 510, 525 to 532 | Show, hide a background |

`BG` entries are numbered by the scripts. In `chara`, an even entry is a picture and the next one is its `.lay`:

- u32 number of parts, u32 number of blocks
- parts: u32 id, u32 first block, u32 number of blocks. The id is 1 for the body, `0x20000000 \| e` for the expression e, `0x40000000 \| e << 8 \| m` for its mouth m
- blocks: 4 × f32, where a square of 30 pixels goes, then where it comes from

The exact place of the texts and of the name in the dialogue box, and the colors, are in `Game.exe`. Those of `letters.rs` are approximations.

### Videos

`Game.exe` has a list of 38 names, and the scripts call a video by its place in it, from 0. The program has the same list in `movies.rs`. Each number below is an expression.

| Bytes | Instruction |
|---|---|
| `01 22 <mode> <plane> <video> <can be skipped>` | Plays a video |
| `01 24 <video>`, then `01 26 <mode> <plane> <expression>` | The same in two steps |
| `01 23 00`, `01 23 02`, `01 23 03` | Waits for its end, stops it, draws its picture in the mode 1 |
| `00 23 02 00 <sound> <loops>`, `00 24 02` | Plays an entry of `se` on the channel 2, stops it |
| `00 01 <group> <script> <u16 label>`, `00 00` | Runs a label at the same time, and ends it |

- In the mode 1, the video has the screen for itself. In the modes 5 and 13, it has a priority among the backgrounds, in `0x18BA`, and an opacity in `0x18C2`: `0x18BB` and `0x18BC` when it starts in two steps, and then they are set after it. The mode 4 is only the one of `imv003`, whose scene shows backgrounds above it
- The plane 2 is the phone
- The flag 1851 says that a video plays, 1856 that the player clicked to end the opening. The flags 3000 and 3001 show the backgrounds and the words
- `0xEBA` and `0xEBB` are the length of the sound of the channel 2 and where it is, in a unit that the follower does not need to know
- A background also has its opacity at +10, up to 255, which only counts when +11 is 1
- A table of numbers is read with `2A <label> <place>`, at a multiple of four from the start of the file
- A thread has 32 variables, `2D` 47 to 78. No script uses 71 to 75

| Script | Videos |
|---|---|
| `SG00_01` | `prologue01`, `prologue02`, `imv005`, and `imv001` on the phone, as in `SG11_05` |
| `MAIN00`, `_STARTUP_WIN` | `op` |
| `MACROSYS2`, macro 375 | `imv002`, `imv006` to `imv010`, `imv018`, `imv023`, `imv027`, `imv034`, `imv034b`, `imv037`, `imv039`. The variable 1 has the number |
| `MACROSYS2`, macros 403 to 409 | `ending_c`, `ending_f`, `ending_m`, `ending_r`, `ending_s`, `imv041`, `imv042` |
| `SG05_01` | `imv003` |
| Many scenes | `imv004`, `imv038`, `imv047` and `timeleapbg`, behind the texts |
| `_STARTUP_WIN` | `title`, behind the title, and the gallery, whose video is in the variable `0x8FD`: `op`, the prologues, the seven endings, `ar` and `op2`. `Game.exe` has this list |

- Only `ZZZ`, the menu of those who made the game, plays `imv036`, `imv050` and `imv051`, and nothing plays `imv043`. This script is empty in the English version
- A save keeps the video that plays in `0x18BD`, its mode in `0x18BE` and its plane in `0x18BF`, or its number in `0x18C0` when it started in two steps. `_STARTUP_WIN` starts it again after a load, with the mode `63` and these variables. It also keeps the backgrounds, by their entries
- `_STARTUP_WIN` stops the video whenever someone leaves a scene, for the title or for a save
- The flag 1240 shows the title. 1810 shows the menu above it: `0x863` is how much of it came in, up to 32, `0x864` which one it is, and `0x865` its opacity

## Menus

The code that lays them out is in `Game.exe` too. `menus/` puts them together again from the pictures of `system`, in pixels. Their empty boxes, their lists and the size of their buttons tell most of the places. The others are approximations, and so are the sizes and the colors of the letters.

- `DATA01` has the menu of the scenes, and the bars of keys at the bottom of the menus
- `PHONE` has the phone, its bars and its icons, `PWCG` its wallpapers
- The pages of the message boards are @channel from 1 to 10 and from 24 to 27, and a site about RaiNet from 11 to 23. The last four are wide: a computer shows them, in the browser of the background 95
- 619 mails have a text that those before them do not have. The others are the steps of a mail that Okabe writes
- The 189 words of the glossary have 216 pages

## Words in pictures

`captions.toml` lists the words of 19 pictures of `system` and `manual`, with the size and the SHA-256 of each one. `captions/*.toml` has what the other versions change: 7 pictures each, whose words are in the order of the English ones. Left out on purpose: the large ghost words behind the titles, the Japanese words of the English version, the logos, the artwork of the galleries, `ACTIVE USER`, `DLC Ver.`, and the days of the phone.

## Font

`FONT.PNG` and `FONT2.PNG` have 64 cells of 48 pixels on each row, and only their alpha matters. A glyph number is a cell number. In `FONT2` the glyphs from 128 on are centered in their cell.

The width of each glyph is in `Game.exe`, and copied in the table `WIDTHS` of `charset.rs`. One unit is 1/32 of the font size, or 1.5 pixels of the sheet.

The other letters are Japanese ones, and symbols as wide as them: the Greek letters without the final sigma, `Å` and `Д`.

There are two alphabets, and a string of the English version uses only one:

- proportional, letters at 128 to 189: story, glossary, menus
- fixed, letters at 1 to 62, 17 units each: mails and message boards. Glyph 192 is a comma with its space

77 narrow glyphs and about 2,500 wide ones are not used by the English version. The missing letters go there.

## Room on the screen

| Place | Room |
|---|---|
| Dialogue box | 4 lines of 1097 units |
| Glossary page | 8586 units in all, the longest official one |
| Message board | 938 or 1346 units, depending on the page |

## Settings

`Launcher.exe` writes them and `Game.exe` reads them when it starts. Numbers are little-endian, on 4 bytes.

`config.dat` has 108 bytes:

| Offset | Content |
|---|---|
| 0 | 4 bytes, always 0 |
| 4 | Number of the controller, as `{B7ADDFE0-25D6-11F0-8001-444553540000}`, or zeros in this form |
| 44, 48 | Width and height of the window: 1024 × 576, 1280 × 720 or 1920 × 1080 |
| 52 | 1 for the full screen, 0 for the window |
| 56 | Rank of the size: 0, 1 or 2 |
| 60, 64 | Place of the window. The game writes it |
| 68 | 1 for the videos in standard quality, 0 for the high one |
| 72 | Unknown |

The buttons of a controller are in a file of 40 bytes that has its number for name:

| Offset | Content |
|---|---|
| 4 | 1 for the set XINPUT of the official launcher, 0 for buttons that the player chose |
| 8 | One byte for each action: the number of its button, or 255 |
| 19 | Unknown |

The actions are, in this order: confirm, cancel, auto, skip, menu, TIPS, skip all, backlog, quick save, zoom out, zoom in. The buttons 0 to 11 are A, B, X, Y, LB, RB, BACK, START, LS, RS, LT and RT.

## Volume

About 317,000 words: 30,742 texts in 175 scenes, 68 names, 990 texts of mails, 533 of message boards, 455 of the glossary, 214 of the interface.
