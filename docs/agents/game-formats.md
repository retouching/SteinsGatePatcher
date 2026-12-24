# Game files

Facts about the English Steam version, build 4434295. Everything below was read in its files and is checked by the tests that need the game.

Integers are little-endian unless said otherwise.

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
| `bg` | 507 PNG, 1.2 GB |
| `chara` | 165 PNG and their `.lay` |
| `bgm`, `se`, `voice`, `movie`, `shader`, `mgsshader` | Not read |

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

## Font

`FONT.PNG` and `FONT2.PNG` are 3072 × 2208, 64 × 46 cells of 48 pixels, and only their alpha matters. A glyph number is a cell number. In `FONT2` the glyphs from 128 on are centered in their cell.

The width of each glyph is in `Game.exe`, and copied in the table `WIDTHS` of `charset.rs`. One unit is 1/32 of the font size, or 1.5 pixels of the sheet.

There are two alphabets, and a string uses only one:

- proportional, letters at 128 to 189: story, glossary, menus
- fixed, letters at 1 to 62, 17 units each: mails and message boards. Glyph 192 is a comma with its space

77 narrow glyphs and about 2,500 wide ones are not used by the English version. The missing letters go there.

## Room on the screen

| Place | Room |
|---|---|
| Dialogue box | 4 lines of 1097 units |
| Glossary page | 8586 units in all, the longest official one |
| Message board | 938 or 1346 units, depending on the page |

## Volume

About 317,000 words: 30,742 texts in 175 scenes, 68 names, 990 texts of mails, 533 of message boards, 455 of the glossary, 214 of the interface.
