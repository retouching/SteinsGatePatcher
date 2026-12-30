# Guide for players

## Starting it on Linux

A file that you download is not allowed to run. Open a terminal in its folder and type:

```sh
chmod +x SteinsGatePatcher.*
./SteinsGatePatcher.*
```

Most file managers can do it too, in the properties of the file.

## Windows says that it protected your PC

Windows shows this message for programs that it does not know yet. Click **More info**, then **Run anyway**.

If your antivirus removes the program, check that you took it from the [releases page](https://github.com/retouching/SteinsGatePatcher/releases/latest), update the antivirus and scan the file again. If it still finds something, [tell us](https://github.com/retouching/SteinsGatePatcher/issues) the name that it gives.

## The game is not found

SteinsGatePatcher looks in all your Steam libraries. If your game is somewhere else, it asks for the folder: right-click the game in Steam, then **Manage** > **Browse local files** to see where it is. Choose the folder that contains `Game.exe`.

To change it later, click **Change…** at the bottom of the window.

STEINS;GATE 0, STEINS;GATE ELITE and the other games of the series do not work.

## Adding a translation

A translation is a `.sgpatch` file. Click **Choose a .sgpatch file…**, or **Add** when your list already has one. You can also drop the file on the window, except on Linux with Wayland.

To open these files with a double-click, right-click one of them, then **Open with**, and choose SteinsGatePatcher. Do it again after the first update of the program, because its file gets another name.

Do not move the file afterwards: SteinsGatePatcher reads it from where it is. If the list says **Not found**, put the file back or add it again. The game keeps what is installed.

If you have several translations, you can put them in a folder named `translations` next to the program. They are added by themselves.

**Remove from the list**, in the **More** menu, does not delete any file.

## The language of the game

Steam has STEINS;GATE in English, Japanese, Simplified Chinese and Traditional Chinese. A translator starts from one of them, and you can install the translation on any of them. The program shows which one it was made from. When your game is in another language, the list warns you, for example with **Better with the game in Japanese**. You can install the translation anyway: click **Install**, then **Continue**. What is not translated stays in the language of your game. So do the words of the glossary that the version of the translator does not have, 52 at most.

To change the language of your game:

1. If a translation is installed, click **Restore the original**.
2. In Steam, right-click the game, then **Properties**, and choose the language. Steam downloads the files.
3. Come back to SteinsGatePatcher and click **Install**.

If Steam updates the game one day, SteinsGatePatcher may ask you for the language that the translation was made from, until a new version of the program knows this update.

## Installing and updating

Close the game, select a translation and click **Install**. The new translation replaces the one that was there.

To update a translation, replace the old file with the new one, or add the new one to the list. Then click **Update**. The button is there even if the author forgot to change the version number, and when a new version of the program has a newer launcher.

The tubes and the bars show how much is translated. `0.571046` means 57%, and the rest stays in the language of the game.

A button like **3 problems** lists mistakes for the translator. You can play anyway.

## The text of the videos

When a translation has text for the videos, **Install** asks how they get it:

<p align="center"><img src="images/ways.webp" width="620" alt="The window that asks how the videos get their text. Burned into the videos is chosen. Under it, Shown by the game. The buttons are Cancel and Install."></p>

- **Burned into the videos**: the text is sharp and comes on the right image. The program writes the videos again, which takes a few seconds for a short video, and several minutes when they all have text. It keeps the original ones, which takes up to 3.5 GB more on the disk of the game.
- **Shown by the game**: quick to install, and the videos do not change. The text is less sharp and moves less smoothly, and it can come one image too early or too late.

To change your mind, click **Reinstall**, in the **More** menu, and choose the other one. An update only writes the parts of the videos whose text changed. **Restore the original** puts the original videos back.

## The launcher

Start the game from Steam as usual. With a translation, the window that opens before the game is the one of SteinsGatePatcher, in the language of the translation. It starts the game, and changes the screen, the quality of the videos and the buttons of the controller. It keeps the settings that you already had. What the translation does not have stays in the language of your game.

<p align="center"><img src="images/launcher.webp" width="620" alt="The launcher with a French translation. Next to Kurisu, its menu says Jouer, Réglages and Quitter. The names of the translators are at the bottom right."></p>

It finds the controllers that are connected when it opens. If you plug one in later, click the round arrow next to its name.

If an antivirus removes it, the list says **Incomplete installation**. Restore the file in the antivirus, or click **Restore the original** to have the launcher of the game again.

If it has a problem, [send us](https://github.com/retouching/SteinsGatePatcher/issues) the file `SteinsGatePatcher/launcher.log`, which is in the game folder.

## Updating SteinsGatePatcher

When it opens, SteinsGatePatcher asks GitHub for the number of its latest version. If yours is older, **New version** appears at the bottom of the window. Click it, then **Update and relaunch**. Your translations, your drafts and the game stay as they are.

The first update also takes the version number out of the file name, which becomes `SteinsGatePatcher.exe`, or `SteinsGatePatcher` on Linux. If you had a shortcut to the old file, make it again.

If you do not want the program to ask, click **About** at the bottom of the window and turn off **Look for new versions when the program opens**.

## Going back to the original

Click **Restore the original**. The game is exactly as it was before.

Do it before you uninstall the game. If you forgot, delete the `SteinsGatePatcher` folder that is left in the game folder.

## The text is too small

Press Ctrl and + to make everything in the window larger, or Ctrl and − to make it smaller. Ctrl and 0 goes back to the usual size. The program remembers your choice.

## Error messages

| Message | What to do |
|---|---|
| The game or its launcher is open | Close it and try again. If it crashed, check that Steam does not show it as running anymore. |
| Incomplete installation | Steam replaced some files, usually after an update, or an installation was cut short. Click **Reinstall**, or restore the original. |
| The copy of the original files is gone | In Steam, right-click the game, then **Properties** > **Installed Files** > **Verify integrity of game files**. Steam downloads them again. |
| This translation is for another version of the game | Look for a newer version of the translation, or ask its author. |
| This translation was made from Japanese, or another language | Steam updated the game, or you want to open a draft in the studio. Choose this language in Steam, as in [The language of the game](#the-language-of-the-game). |
| This translation needs a newer version of SteinsGatePatcher | Click **Update SteinsGatePatcher…**. |
| SteinsGatePatcher was not updated | The window says why. You can always [download the new version](https://github.com/retouching/SteinsGatePatcher/releases/latest) and use it instead of the old file. |
| The window cannot open | The program needs OpenGL 2. Install the latest driver of your graphics card. A virtual machine or a remote desktop may not have it. |
| Not enough disk space | Free some space on the disk of the game. It takes 200 MB for most translations, and 1.7 GB for one that changes every picture. Text in all the videos needs 3.5 GB more to be burned into them, and 400 MB more when the game shows it. |

If the power goes out during an installation, nothing is lost. Start SteinsGatePatcher again, then install or restore.
