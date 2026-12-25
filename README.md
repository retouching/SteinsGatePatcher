<p align="center"><img src="crates/app/assets/icon/icon.png" width="128" alt=""></p>

# SteinsGatePatcher

Play STEINS;GATE in your language, or translate it.

![The window of SteinsGatePatcher, with a French translation installed](docs/images/window.png)

## Features

- Finds the game in your Steam libraries
- Installs a translation in one click, from a `.sgpatch` file
- Puts the original game back in one click
- Shows how much of the game is translated

And to translate:

- A studio with the original, your text, and the screen of the game: scenes, menus, phone, glossary, message boards
- The words drawn in the pictures: title screen, options, help
- Warnings for broken tags, missing letters and lines too long for the dialogue box
- The accented letters that the game does not have
- Tools for AI agents such as Claude Code (MCP)

It runs on Windows and Linux, in English and French.

## Download

Get the latest version for [Windows](https://github.com/retouching/SteinsGatePatcher/releases/latest/download/SteinsGatePatcher-windows.zip) or [Linux](https://github.com/retouching/SteinsGatePatcher/releases/latest/download/SteinsGatePatcher-linux.tar.gz), unzip it and run `SteinsGatePatcher`.

## Play

1. Download a translation: it is a `.sgpatch` file. This project does not include any.
2. Click **Add** and choose the file.
3. Click **Install**, then start the game.

**Restore the original** removes it. Your saves are never touched.

If something goes wrong, see the [guide for players](docs/playing.md).

## Translate

1. Click **Add** > **Start a translation…**. The program takes all the texts out of your copy of the game.
2. Write in the studio, alone, with others or with an AI agent. It saves as you type.
3. Try it in the game, then export a `.sgpatch` file for the players.

The [guide for translators](docs/translating.md) explains the rest.

## Credits

STEINS;GATE belongs to MAGES. and Nitroplus. This is a fan project, without any link to them, and you need your own copy of the game.

The window uses Red Hat Text and Red Hat Display, and the pictures Noto Sans and Noto Serif, all under the SIL Open Font License ([Red Hat](crates/app/assets/fonts/LICENSE.txt), [Noto](crates/engine/assets/fonts/LICENSE.txt)).

## License

SteinsGatePatcher is under the [GNU AGPL 3.0](LICENSE), and no later version. Each translation belongs to its authors.
