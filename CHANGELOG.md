# Changelog

## 1.3.0 (2026-12-30)

<p align="center"><img src="docs/images/1.3.0/version.webp" width="830" alt="Five Nixie tubes that show 1.3.0."></p>

The text of the videos can now be burned into them: it is sharp, and comes on the right image. You choose when you install a translation.

### For players

- When a translation has text for the videos, **Install** asks how they get it. **Burned into the videos** is new. **Shown by the game** is what version 1.2.0 did.
- Burning takes a few seconds for a short video, and several minutes when they all have text. The program keeps the original videos, which takes up to 3.5 GB more on the disk of the game.
- When you update a translation, only the parts of the videos whose text changed are written again.
- Your translation is already installed? Click **Reinstall**, in the **More** menu, to burn its text into the videos.
- **Restore the original** also puts the original videos back.

### For translators

- Your lines and your `.sgpatch` file stay the same: the computer of each player writes the videos.
- **Install** in the studio asks the same question. In a terminal, add `--videos burned` or `--videos shown` to `install`.
- An AI agent can choose too.

The [guide for players](docs/playing.md#the-text-of-the-videos) compares the two ways, and the [guide for translators](docs/translating.md#from-a-terminal) has the command.

## 1.2.0 (2026-12-29)

<p align="center"><img src="docs/images/1.2.0/version.webp" width="830" alt="Five Nixie tubes that show 1.2.0."></p>

Translators can now write over the videos of the game: the prologue, the openings, the endings and the shorter ones. A translation also has its own launcher, in its language.

### For players

- Start the game from Steam as usual. With a translation, the window that opens first is a new launcher, which changes the screen, the quality of the videos and the buttons of the controller. It keeps the settings that you already had.
- If you plug in a controller while the launcher is open, click the round arrow next to its name.
- When a translation has lines for the videos, they show during the game and in its gallery.
- Your translation is already installed? Click **Update** to get the launcher.
- **Restore the original** also puts the launcher of the game back.

### For translators

- The studio has a new part, **Videos**, with the 33 videos that the game shows. You choose which ones get lines, how many, and where they go.
- You place a line to the image, along the sound of the video. It can have its own size, colors, outline, background and fades, and it can turn, move or grow.
- To replace the words of a phone or a sheet, cover them with a background or a shape, then click **Track a surface**: your line moves with them.
- The new part **Launcher** has the texts of the launcher. What you do not translate stays in the language of the game.
- An AI agent can do all of this too.

### Good to know

- A translation with lines for the videos needs version 1.2.0. The older ones ask for an update.
- No native speaker has checked the Japanese and Chinese texts of the launcher yet. If one sounds wrong, [tell us](https://github.com/retouching/SteinsGatePatcher/issues).

The [guide for players](docs/playing.md#the-launcher), the [guide for translators](docs/translating.md#videos) and the [page about the texts](docs/texts.md#videos) have the details.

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
