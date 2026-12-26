# Changelog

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
