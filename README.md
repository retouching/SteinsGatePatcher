<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/hero-still.svg">
    <img src="docs/images/hero.svg" width="830" alt="SteinsGatePatcher">
  </picture>
</p>

<h3 align="center">El Psy Kongroo, in your language.</h3>

<p align="center">Install a fan translation into the Steam version of STEINS;GATE, or write your own.<br>The game can be in English, Japanese or Chinese. The program runs on Windows and Linux, in English and French.</p>

<!-- download -->
<p align="center">
  <a href="https://github.com/retouching/SteinsGatePatcher/releases/download/v1.2.0/SteinsGatePatcher.1.2.0.Win.x86_64.exe"><img src="docs/images/download-windows.svg" height="48" alt="Download for Windows"></a>
  <a href="https://github.com/retouching/SteinsGatePatcher/releases/download/v1.2.0/SteinsGatePatcher.1.2.0.Linux.x86_64"><img src="docs/images/download-linux.svg" height="48" alt="Download for Linux"></a>
</p>

<p align="center">Run the file, there is nothing to install. On Linux, make it executable first.<br>See <a href="CHANGELOG.md">what is new</a> in this version.</p>
<!-- /download -->

## Play

You need a translation. It is a `.sgpatch` file, and this project does not include any.

1. Click **Choose a .sgpatch file…** and open it. For the next ones, use **Add**.
2. Click **Install**, then start the game from Steam as usual.

<p align="center"><img src="docs/images/window.webp" width="830" alt="The window of SteinsGatePatcher before an installation. A French translation is selected. Under it, a Brazilian one has a warning: Better with the game in Japanese. 1 marks the Add button, 2 marks the Install button."></p>

The program finds the game in your Steam libraries. After the installation, the tubes show how much of the game is translated. `0.571046` means 57%, and the rest stays in the language of the game.

A translation works with the game in any of its languages. When it was made from another language than the one of your game, the list warns you, like **Better with the game in Japanese** in the picture: a few texts may stay in the language of your game. You can install it anyway, the program only asks you to confirm. The guide explains [how to change the language of the game](docs/playing.md#the-language-of-the-game).

When a translation has text for the videos, **Install** asks how they get it. Burned into the videos, the text is sharp and comes on the right image, but the installation can take several minutes. Shown by the game, it is quick to install and less sharp. The guide [compares the two](docs/playing.md#the-text-of-the-videos).

Steam opens the launcher of SteinsGatePatcher first, in the language of the translation. It sets the screen, the quality of the videos and the buttons of the controller, and it keeps the settings that you already had.

<p align="center"><img src="docs/images/launcher.webp" width="620" alt="The launcher with a French translation. Next to Kurisu, its menu says Jouer, Réglages and Quitter. The names of the translators are at the bottom right."></p>

**Restore the original** puts the game, its videos and its launcher back exactly as they were. The program never touches your saves.

When a newer version of SteinsGatePatcher is out, the window says so and can update itself.

See the [guide for players](docs/playing.md) if Windows blocks the program, if the game is not found or if you get an error message.

## Translate

You write in a studio that shows the original, your text, and the screen of the game with your words on it.

<p align="center"><img src="docs/images/studio.webp" width="830" alt="The studio with a scene in Akihabara. The original line is in English, its French translation is next to it and in the dialogue box of the game. In front, the menu of the phone and the title screen, both in French."></p>

1. Click **Start a translation…**, which is in the **Add** menu once you have a translation. The program copies all the texts of your game, about 317,000 words in English, into a draft. To start from the Japanese or the Chinese texts, choose this language in Steam first.
2. Write alone, with others or with an AI agent such as Claude Code. The studio saves as you type.
3. Try it in the game, then export a `.sgpatch` file for the players.

The studio warns you about broken `{tags}`, missing letters and lines too long for the dialogue box. It also redraws the pictures of the title screen, the options and the help with your words.

The videos can have your lines too. You choose which videos, when each line shows and where it goes. A line can fade, turn, or cover the words of a phone and move with them.

<p align="center"><img src="docs/images/videos.webp" width="830" alt="The page of the videos in the studio. A phone sends a mail, and the words on its screen are in French. Under the video, its sound, with the start and the end of the line, then the text of the line."></p>

| Letters | Support |
|---|---|
| English | Already in the game |
| Accents, from `é` to `ễ` | Drawn by the program |
| Greek, Cyrillic, Japanese, Chinese, Korean and others | With a `.ttf` or `.otf` font that you add to the translation |
| Arabic, Hebrew, Hindi, Thai | None, because the game writes the letters one by one, from left to right |

The [guide for translators](docs/translating.md) covers the keyboard shortcuts, the pictures, the videos, and how to work with others or with an AI agent.

## Credits

STEINS;GATE belongs to MAGES. and Nitroplus. This is a fan project, without any link to them, and you need your own copy of the game.

The window uses Red Hat Text and Red Hat Display, the pictures Noto Sans and Noto Serif, and the launcher IM FELL DW Pica, Courier Prime and a few others. All are under the SIL Open Font License ([Red Hat](crates/app/assets/fonts/LICENSE.txt), [Noto](crates/engine/assets/fonts/LICENSE.txt), [launcher](crates/launcher/assets/fonts/LICENSE.txt)).

## License

SteinsGatePatcher is under the [GNU AGPL 3.0](LICENSE), and no later version. Each translation belongs to its authors.
