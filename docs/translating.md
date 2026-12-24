# Guide for translators

The game has about 317,000 words: the story, Rintaro’s phone, the message boards, the glossary and the menus. You can share your translation before it is finished, because what is not translated stays in English.

## Start

Copy the [example](example). It is a small French translation with a few texts of each kind. SteinsGatePatcher cannot take all the texts out of the game yet, so for now the example is the only place to start from.

Change `patch.toml` first. It is what players see in the list:

```toml
format = 1
name = "STEINS;GATE em português"
language = "pt-BR"
version = "0.3"
authors = ["Ana", "Bruno"]
description = "The prologue and the first three chapters."
website = "https://example.org/steins-gate-pt"
```

- `format` is always `1`.
- `name` must stay the same from one version to the next. This is how an update is recognized.
- `language` is a code like `fr`, `pt-BR` or `zh-Hant`.
- `authors`, `description` and `website` are optional.

## Texts

The texts are `.po` files in the `text` folder. [Poedit](https://poedit.net) opens them, and so do Weblate and most translation tools.

| File | Content |
|---|---|
| `story/` | The story: one file per scene, one entry per dialogue box |
| `names.po` | Names of the characters, once each |
| `phone/mails.po` | Mails, with their contacts and subjects |
| `phone/boards.po` | Message boards |
| `tips.po` | Glossary, sorted in the game by your titles |
| `interface.po` | Menus, messages and chapter titles |

In a text editor, an entry looks like this:

```po
#. Rintaro
msgctxt "18"
msgid "“What!? {tip}The Organization{/tip} is already on the move!?”"
msgstr "« Quoi !? {tip}L’Organisation{/tip} est déjà en mouvement !? »"
```

Rintaro is speaking, `msgid` is the original and `msgstr` is your translation. Only change `msgstr`.

An entry marked **Needs work** in Poedit (`#, fuzzy` in the file) stays in English until you remove the mark.

## Tags

Some texts have tags between braces. Keep them, and translate what is inside.

| Tag | Meaning |
|---|---|
| `{tip}…{/tip}` | Color of the words explained in the glossary |
| `{em}…{/em}` | Color of the stressed words |
| `{color 14}…{/color}` | Another color |
| `{link}…{/link}` | Words that the player can pick to answer a mail. Keep the same number, in the same order |
| `{center}` `{left 120}` `{top 38}` `{size 120}` | Place and size of a text outside of the dialogue box |
| `{glyph 268}` `{code 15…}` | Symbol or effect of the game. Copy it as it is |
| `{{` | A real `{` |

## Length

| Where | Limit |
|---|---|
| Dialogue box | 4 lines, about 230 characters |
| Message boards | The number of lines is written above each text. A longer text stays in English |
| Glossary | 494 characters per page |

SteinsGatePatcher measures your texts with the letters of the game and lists those that are too long.

The game breaks lines at spaces. If your language has a space before `?` or `!`, use a no-break space, or the mark can end up alone on the next line.

## Letters

The game has the letters of English, Greek and Japanese. SteinsGatePatcher draws the accented letters for you, from `é` to `ễ`.

For Cyrillic, Chinese, Korean and other alphabets, put a `.ttf` or `.otf` font in a folder named `font`. Its license must allow you to share it. There is room for about 2,500 new characters.

Arabic, Hebrew, Hindi and Thai do not work: the game writes letters one by one, from left to right.

## Pictures

The title screen, the buttons and the manual are pictures. To replace one, put a PNG with the same name and the same size in the right folder:

| Folder | Pictures |
|---|---|
| `images/system` | Menus, buttons, title screen |
| `images/manual` | `PAGE1.png` and `PAGE2.png`, 1920 × 1080 |
| `images/bg` | Backgrounds |
| `images/chara` | Characters |
| `images/mask` | Transitions |

## Test

Add your folder in SteinsGatePatcher. It reads your files again each time you come back to its window.

If there are mistakes, a button opens the list, with the file and the line of each one. The first group is ignored and stays in English until you fix it. The second group is installed, but you should have a look.

Click **Install** and try it in the game.

## Share

Change `version`, zip the folder and send it. The `.zip` that GitHub makes of a project works too.

One `.zip` can contain several translations, each in its own folder.

Do not include files of the game.
