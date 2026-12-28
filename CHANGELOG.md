# Changelog

## 1.1.1 (2026-12-28)

<p align="center"><img src="docs/images/1.1.1/version.webp" width="830" alt="Five Nixie tubes that show 1.1.1."></p>

The list now tells you which language your game should have, before you install a translation.

### For players

- When a translation was made from another language than the one of your game, the list has a warning under it, for example **Better with the game in Japanese**. You see it as soon as the program opens.
- You can still install the translation. The program asks you to confirm when you click **Install**.

The [guide for players](docs/playing.md#the-language-of-the-game) explains how to change the language of your game.

## 1.1.0 (2026-12-28)

<p align="center"><img src="docs/images/1.1.0/version.webp" width="830" alt="Five Nixie tubes that show 1.1.0."></p>

The game can now be in English, Japanese, Simplified Chinese or Traditional Chinese. A translation made from one of these languages installs on all of them.

### For players

- Keep your game in the language that you like. What is not translated stays in this language.
- The program shows the language that a translation was made from. When your game is in another one, it warns you, and you choose **Continue** or **Cancel**.
- The translations that you already have still work, and they now install on the other languages too.

### For translators

- You can start from the Japanese or the Chinese texts. Choose this language in Steam, then create your draft.
- A draft keeps its language: the studio opens it only with this version of the game. Your players can have any of them.
- The versions do not always cut the dialogues in the same way. When two of your texts are a single one in another version, its players get your sentence once both are translated.
- Seven pictures of the game are not laid out in the same way in every language. If you replaced one of them, some players get the usual picture with your words. The [page about the texts](docs/texts.md) names them.

### Good to know

- Up to 52 words of the glossary stay in the language of the game, when the version that the translation was made from does not have them.
- Version 1.0 of the program cannot install a translation made from Japanese or Chinese. It asks for an update.

The [guide for players](docs/playing.md#the-language-of-the-game) and the [guide for translators](docs/translating.md#choose-the-language-that-you-start-from) have the details.

## 1.0.1 (2026-12-26)

<p align="center"><img src="docs/images/1.0.1/version.webp" width="830" alt="Five Nixie tubes that show 1.0.1."></p>

This version is for translators. Discord shows your work in the studio, and two commands pack and install a translation from a terminal. Nothing changes for players.

### For translators

- While the studio is open, your Discord profile shows the scene or the menu that you are working on, how far it is, and how far your whole translation is. It never shows a text of the game.
- Discord shows it from the start. To turn it off, click **More**, then **Discord…**.
- `SteinsGatePatcher pack my-translation` makes the `.sgpatch` file of a folder. It does not need the game, so a server can run it. If a `.po` file is unreadable, it tells you the line and makes nothing.
- `SteinsGatePatcher install my-translation` puts a folder or a `.sgpatch` file in the game.

The [guide for translators](docs/translating.md) has the details.

## 1.0.0 (2026-12-26)

<p align="center"><img src="docs/images/1.0.0/version.webp" width="830" alt="Five Nixie tubes that show 1.0.0."></p>

This is the first version. It installs fan translations into the Steam version of STEINS;GATE, on Windows and Linux, and it has a studio to write them. It comes without any translation.

### For players

<p align="center"><img src="docs/images/1.0.0/window.webp" width="830" alt="The window of SteinsGatePatcher with a French translation installed. The tubes show 0.571046."></p>

- A translation is one `.sgpatch` file. One click installs it, another puts the original game back.
- The program finds the game in your Steam libraries, or asks where it is.
- The tubes and the bars show how much of the game is translated. The rest stays in English, so you can play with an unfinished translation.
- If an installation is cut short, the program repairs it or restores the original. It never touches your saves.
- When a newer version of the program is out, the window says so and can update itself.

### For translators

<p align="center"><img src="docs/images/1.0.0/screens.webp" width="830" alt="Six screens of the game in French: a dialogue, the options, a mail, the glossary, the menu and a page of the forums."></p>

- The studio draws the screens of the game with your words as you type, without starting the game.
- It has six parts: dialogue, menus, phone, glossary, forums and pictures.
- You translate the words of the menus like any other text, and the program redraws their pictures. You can also replace any picture with yours.
- It draws the accented letters that the game does not have. Greek, Cyrillic, Japanese, Chinese, Korean and others work with a font that you add.
- Under your text, it tells you about broken tags, missing letters and lines too long for their place.
- You can mark a text to review, keep notes, and search the whole game.
- Your draft is made of PO files, for those who use Git, Poedit or Weblate.
- An AI agent such as Claude Code can use the studio by itself (MCP).

### Good to know

- The program is not signed, so Windows may say that it protected your PC. The [guide for players](docs/playing.md) explains what to do.
- The studio imitates the game. Some colors and the exact place of the letters can differ a little.
- Arabic, Hebrew, Hindi and Thai do not work, because the game writes the letters one by one, from left to right.
