# Texts, pictures and files

What a translation is made of, and what the game can show. The studio handles most of this for you. Read this page before you edit the files with something else.

## Files

A draft is a folder with these files:

| Path | Content |
|---|---|
| `patch.toml` | Name, language, version, authors |
| `text/names.po` | Names of the characters, once each |
| `text/story/` | The story: one file per scene, one text per dialogue box |
| `text/tips.po` | Glossary: categories, titles, texts |
| `text/phone/mails.po` | Mails, with their contacts and subjects |
| `text/phone/boards.po` | Forums |
| `text/interface.po` | Messages, menus, chapter titles |
| `text/pictures.po` | Words drawn in the pictures: title screen, options, help |
| `text/launcher.po` | The launcher: its first page, and the settings of the screen and of the controller |
| `videos/` | The lines that you add to the videos: one file per video |
| `images/` | Your pictures, in the place of those of the game |
| `font/` | Fonts for the letters that the game does not have |
| `notes.md` | Notes for the translators |
| `originals/` | Pictures saved from the game, to draw over them |

The studio sorts the texts by screen. Those of `interface.po` and `pictures.po` are in **Menus**, **Phone** or **Glossary**, and those of `launcher.po` in **Launcher**.

You can put the text files in other folders, but keep their names. If two of them have the same name, only one goes in the game, and the list of problems tells which one is left out.

The `.sgpatch` file for the players is a zip of this folder, without `notes.md`, `originals/` and what your other programs leave there. Never share `originals/`: these pictures belong to the game.

The texts are PO files. [Poedit](https://poedit.net) opens them, and so do Weblate and most translation tools:

```po
#. Rintaro
msgctxt "18"
msgid "“What!? {tip}The Organization{/tip} is already on the move!?”"
msgstr "« Quoi !? {tip}L’Organisation{/tip} est déjà en mouvement !? »"
```

Rintaro is speaking, `msgid` is the original and `msgstr` is the translation. Only change `msgstr`. When a text is marked `#, fuzzy`, “Needs work” in Poedit and “To review” in the studio, the game keeps the original until the mark is gone.

## Tags

Some texts have tags between braces. Keep them, and translate what is inside.

| Tag | Meaning |
|---|---|
| `{tip}…{/tip}` | Color of the words that the glossary explains |
| `{em}…{/em}` | Color of the stressed words |
| `{color 14}…{/color}` | Another color |
| `{link}…{/link}` | Words that the player can pick to answer a mail. Keep the same number of them, in the same order |
| `{ruby …}` | Japanese characters, then their reading, which goes above them in small letters. When you translate into another alphabet, write the word alone |
| `{center}` `{left 120}` `{top 38}` `{size 120}` | Place and size of a text outside of the dialogue box |
| `{authors}` `{actions}` `{controller}` | In the launcher: it writes something there |
| `{glyph 268}` `{code 15…}` | A symbol or an effect of the game. Copy it as it is |
| `{{` | A real `{` |

## Length

| Where | Limit |
|---|---|
| Dialogue box | 4 lines, about 230 characters |
| Forums | The number of lines that each text gives. With a longer text, the game keeps the original |
| Glossary | 494 characters per page |
| Launcher | None: the letters get smaller, or the sentence takes more lines |
| Words in pictures | The letters get smaller when the words are long. Below 70% of their usual size, they are hard to read |

The program measures every text with the letters of the game and lists those that are too long. For the menus, it does not know the limit: stay close to the length of the original.

The game breaks the lines at the spaces, and between Chinese or Japanese characters. A break that you write yourself stays where it is. The space before `?`, `!`, `:`, `;`, `%` and `»`, or after `«`, never breaks a line: type a normal one.

## Letters

The game has the letters of English. The program draws the accented ones, from `é` to `ễ`. The Japanese and the Chinese versions also have the characters of their own texts.

New letters take the place of characters that no text needs any more. In the Japanese version, some accented letters are a little too narrow or too far apart as long as many texts are still in Japanese.

For Greek, Cyrillic, Japanese, Chinese, Korean and other alphabets, put a `.ttf` or `.otf` font in a folder named `font`, next to `patch.toml`. With several fonts, each letter comes from the first one that has it. Their licenses must allow you to share them. There is room for about 2,500 new characters. The words in pictures use them too, for the letters that their own fonts lack. So does the launcher, whose fonts have the alphabets of Europe and Vietnamese.

Arabic, Hebrew, Hindi and Thai do not work: the game writes the letters one by one, from left to right.

## Pictures

You translate the words of the menus like any other text. The program erases the original ones on the pictures of the player and writes yours, with the same look.

For anything else, put a PNG with the same name and the same size in one of these folders:

| Folder | Pictures |
|---|---|
| `images/system` | Menus, buttons, title screen |
| `images/manual` | The two pages of the help |
| `images/bg` | Backgrounds |
| `images/chara` | Characters, in pieces |
| `images/mask` | Transitions |

When you replace a picture in the studio, it remembers which version of the original it was made for, in `images/fingerprints.toml`. If the game changes this picture one day, yours is left out until you make it again from the new one and replace it.

`CLEARLIST`, `CONFIG`, `DATA01`, `FONT`, `FONT2`, `MOVMENU` and `MUSIC`, in `images/system`, are not laid out in the same way in every language of the game. When you replace one of them, only the players whose game has the same one get yours. The others get the words of `pictures.po` on their own picture.

## Videos

The videos of the game never change. A translation adds lines over them, in `videos/<name>.toml`. The same file works with the game in any of its languages. A video without a line has no file.

```toml
[[line]]
from = 4.07
to = 8.15
text = "The first words"

[[line]]
from = 10.2
to = 13.4
text = "{pos 960 200}{box #000000}At the top, on a black box"
fade = [0.3, 0.5]
review = true
```

Times are in seconds, and places on a screen of 1920 × 1080, whatever the size of the video is. The last lines of the file show above the others.

| Setting | Content |
|---|---|
| `from`, `to` | When the line comes, and when it is gone |
| `text` | Its words, with tags. `\n` starts a new row: the program never breaks a long one |
| `review` | `true`: the game does not show it until you accept it |
| `only` | The languages of the game that show it, such as `["english"]` or `["japanese", "simplified-chinese"]`. Without it, all of them |
| `fade` | Seconds for the words to come, then to go |
| `fade_box` | `true`: the box and the shapes fade too |
| `draw` | Shapes under the words |
| `[line.track]`, `[line.surface]` | What the line follows in the video |
| `[[line.key]]` | What changes in the line at a precise time |

The studio writes the last three, because they have many numbers.

At the top of the file, `place = [960, 1000]` is where the words without `{pos}` go.

These tags are only for the videos:

| Tag | Meaning |
|---|---|
| `{pos 960 200}` | Middle of the bottom of the words |
| `{rot 12}` `{rot 0 12}` | Turned by 12 degrees, or turning from 0 to 12 |
| `{box #ffffff}` `{box}` | A box behind the words, of this color or black |
| `{edge #000000}` `{edge none}` | Edge of the letters |
| `{size 40}…{/size}` | Size of the letters. The usual one is 54 |
| `{color #ffd24a}…{/color}` | Color of the letters |
| `{b}…{/b}` `{i}…{/i}` | Bold, italics |
| `{{` | A real `{` |

The English and the Chinese versions already have subtitles in some videos, such as the prologue. They are part of the picture. Put your lines somewhere else, or cover them with a `{box}`.

Eight videos can have lines that the game does not show yet: `ar`, `imv001`, `imv036`, `imv043`, `imv050`, `imv051`, `op2` and `title`. The gallery of the game does not show any line.

## patch.toml

This is what players see in their list:

```toml
format = 1
name = "STEINS;GATE em português"
language = "pt-BR"
version = "0.3"
authors = ["Ana", "Bruno"]
description = "The prologue and the first three chapters."
website = "https://example.org/steins-gate-pt"
```

- `format` is `1` for a translation of the English version, and `2` for the others. In the file for the players, it is `3` when some videos have lines, so that the older versions of the program ask for an update.
- `game_language` is the version of the game that you translate from: `japanese`, `simplified-chinese` or `traditional-chinese`. The program writes it when it creates the draft. Without it, the version is the English one.
- `name` and `language` must stay the same from one version to the next: this is how an update is recognized.
- `language` is a code like `fr`, `pt-BR` or `zh-Hant`.
- `authors`, `description` and `website` are optional.
