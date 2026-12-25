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
| `images/` | Your pictures, in the place of those of the game |
| `font/` | Fonts for the letters that the game does not have |
| `notes.md` | Notes for the translators |
| `originals/` | Pictures saved from the game, to draw over them |

The studio sorts the texts by screen. Those of `interface.po` and `pictures.po` are in **Menus**, **Phone** or **Glossary**.

You can put the text files in other folders, but keep their names. If two of them have the same name, only one goes in the game, and the list of problems tells which one is left out.

The `.sgpatch` file for the players is a zip of this folder, without `notes.md`, `originals/` and what your other programs leave there. Never share `originals/`: these pictures belong to the game.

The texts are PO files. [Poedit](https://poedit.net) opens them, and so do Weblate and most translation tools:

```po
#. Rintaro
msgctxt "18"
msgid "“What!? {tip}The Organization{/tip} is already on the move!?”"
msgstr "« Quoi !? {tip}L’Organisation{/tip} est déjà en mouvement !? »"
```

Rintaro is speaking, `msgid` is the original and `msgstr` is the translation. Only change `msgstr`. A text marked `#, fuzzy`, “Needs work” in Poedit and “To review” in the studio, stays in English in the game until the mark is gone.

## Tags

Some texts have tags between braces. Keep them, and translate what is inside.

| Tag | Meaning |
|---|---|
| `{tip}…{/tip}` | Color of the words that the glossary explains |
| `{em}…{/em}` | Color of the stressed words |
| `{color 14}…{/color}` | Another color |
| `{link}…{/link}` | Words that the player can pick to answer a mail. Keep the same number of them, in the same order |
| `{center}` `{left 120}` `{top 38}` `{size 120}` | Place and size of a text outside of the dialogue box |
| `{glyph 268}` `{code 15…}` | A symbol or an effect of the game. Copy it as it is |
| `{{` | A real `{` |

## Length

| Where | Limit |
|---|---|
| Dialogue box | 4 lines, about 230 characters |
| Forums | The number of lines that each text gives. A longer text stays in English |
| Glossary | 494 characters per page |
| Words in pictures | The letters get smaller when the words are long. Below 70% of their usual size, they are hard to read |

The program measures every text with the letters of the game and lists those that are too long. For the menus, it does not know the limit: stay close to the length of the original.

The game breaks the lines at the spaces, and between Chinese or Japanese characters. A break that you write yourself stays where it is. The space before `?`, `!`, `:`, `;`, `%` and `»`, or after `«`, never breaks a line: type a normal one.

## Letters

The game has the letters of English. The program draws the accented ones, from `é` to `ễ`.

For Greek, Cyrillic, Japanese, Chinese, Korean and other alphabets, put a `.ttf` or `.otf` font in a folder named `font`, next to `patch.toml`. With several fonts, each letter comes from the first one that has it. Their licenses must allow you to share them. There is room for about 2,500 new characters. The words in pictures use them too, for the letters that their own fonts lack.

Arabic, Hebrew, Hindi and Thai do not work: the game writes the letters one by one, from left to right.

## Pictures

You translate the words of the menus like any other text. The program erases the English ones on the pictures of the player and writes yours, with the same look.

For anything else, put a PNG with the same name and the same size in one of these folders:

| Folder | Pictures |
|---|---|
| `images/system` | Menus, buttons, title screen |
| `images/manual` | The two pages of the help |
| `images/bg` | Backgrounds |
| `images/chara` | Characters, in pieces |
| `images/mask` | Transitions |

When you replace a picture in the studio, it remembers which version of the original it was made for, in `images/fingerprints.toml`. If the game changes this picture one day, yours is left out until you make it again from the new one and replace it.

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

- `format` is always `1`.
- `name` and `language` must stay the same from one version to the next: this is how an update is recognized.
- `language` is a code like `fr`, `pt-BR` or `zh-Hant`.
- `authors`, `description` and `website` are optional.
