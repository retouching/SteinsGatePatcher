<p align="center"><img src="crates/app/assets/icon/icon.png" width="128" alt=""></p>

# SteinsGatePatcher

Play STEINS;GATE in your language, or translate it.

![The window of SteinsGatePatcher, with a French translation installed](docs/images/window.png)

## Features

- Finds the game in your Steam libraries
- Installs a translation in one click, from a `.zip` or a folder
- Puts the original game back in one click
- Shows how much of the game is translated
- Checks a translation: broken tags, missing letters, lines too long for the dialogue box
- Draws the accented letters that the game does not have

It runs on Windows and Linux, in English and French.

## Download

Get the latest version for [Windows](https://github.com/retouching/SteinsGatePatcher/releases/latest/download/SteinsGatePatcher-windows.zip) or [Linux](https://github.com/retouching/SteinsGatePatcher/releases/latest/download/SteinsGatePatcher-linux.tar.gz), unzip it and run `SteinsGatePatcher`.

## Play

1. Download a translation. This project does not include any.
2. Click **Add** and select it.
3. Click **Install**, then start the game.

**Restore the original** removes it. Your saves are never touched.

If something goes wrong, see the [guide for players](docs/playing.md).

## Translate

1. Copy the [example translation](docs/example).
2. Edit the texts with [Poedit](https://poedit.net).
3. Add your folder in SteinsGatePatcher to check it and try it in the game.

The [guide for translators](docs/translating.md) explains the rest.

## Credits

STEINS;GATE belongs to MAGES. and Nitroplus. This is a fan project, without any link to them, and you need your own copy of the game.

The fonts are Red Hat Text and Red Hat Display, under the [SIL Open Font License](crates/app/assets/fonts/LICENSE.txt).
