# Guide for translators

The game has about 317,000 words: the story, Rintaro’s phone, the message boards, the glossary and the menus. You can share your translation before it is finished. What is not translated stays in English.

## Create a translation

Click **Start a translation…**, write a name and a language, then click **Start**. When your list already has a translation, this button is in the **Add** menu. The program copies all the texts of your game into a draft and opens it in the studio. The draft stays on your computer. Players get a `.sgpatch` file, that you export when you want to.

To go on with a translation that exists, add its `.sgpatch` file to the list and click **Edit the texts**. The studio makes a draft from it, and leaves the file as it is.

## Translate

The buttons at the top left open the parts of the game: **Dialogue**, **Menus**, **Phone**, **Glossary**, **Boards** and **Pictures**. Each part opens where you left it.

### Dialogue

The list has the texts of one scene. An orange dot marks what is translated, a ring what you want to review, and a red **!** what has a problem. Click **All the chapters** above the list to open another scene. **Characters**, under the last chapter, is a good start, because these names are above every dialogue.

The original is at the bottom, and you write next to it. Above them, the studio draws the scene with its background, its characters and your text in the dialogue box. Click this screen to enlarge it.

### Menus, phone, glossary and boards

These parts open on small pictures of the screens of the game: the title screen, the options, a mail, a word of the glossary. They change as you write. Click one to see its texts.

On the screen, a frame shows the text that you translate. Click another text there to translate it. When a menu has several screens, the arrows under the picture go from one to the next.

The studio does not start the game. Some colors and the exact place of the letters can differ a little, mostly in the menus.

### While you write

The studio saves your draft as you type. It writes under your text what is wrong with it: too long for the box, a broken tag, a letter that the font lacks.

| Key | What it does |
|---|---|
| Enter | Goes to the next text |
| Ctrl + Enter | Accepts a text to review, then goes to the next one |
| Shift + Enter | Breaks the line |
| Ctrl + ↓ and Ctrl + ↑ | Next text, previous text |
| Ctrl + Page Down and Ctrl + Page Up | Next part, previous part |
| Ctrl + F | Searches the whole game |

The search looks in the original and in your translation. Use it to see how you translated a word three chapters ago.

If you are not sure about a text, click **To review**. The game keeps the original until you accept your text, with Ctrl + Enter or with another click. The filter **To review** finds it later, in any scene.

Some texts have `{tags}`, and each place on the screen has a limit. [Texts, pictures and files](texts.md) has the list, with what to do for Cyrillic, Chinese and other alphabets.

## Pictures

The words of the title screen, the options and the help are drawn in pictures. They are in **Menus** with the rest, and the program redraws the pictures with your words.

For anything else, open **Pictures**, choose a picture and click **Save as a PNG**. Draw yours from it at the same size, then click **Replace…**.

## Work with others

Click the name of your translation at the top of the studio, then **Notes…**. Write there what everyone must follow: names, tone, words to always translate the same way. Players never see it.

A draft is a folder of text files, one per scene, so it works well as a Git project. Poedit and Weblate open the files too. **Open the folder** shows it, next to **Edit the texts**. You can move it where you want, then add it again with **Add** > **Choose a translation folder…**. The others do the same with their copy.

The studio shows what the others change in the folder, and only writes the texts that you edit.

If a file is damaged, for example by a merge in Git, the studio shows the line to repair and leaves the file alone.

## Translate with an AI agent

An AI agent such as Claude Code can use the studio by itself. It reads the scenes with who speaks, writes the translations, looks at the screen to check the line breaks, searches the game, translates the pictures and makes the `.sgpatch` file.

1. Click the name of your translation at the top of the studio, then **Translate with an AI agent…**.
2. Copy the command for Claude Code and run it in a terminal. For another agent, copy the settings instead (MCP).
3. Ask it for something, for example “Translate the prologue, then show me its first scene”.

Its texts appear in the studio as it writes them, and you can translate others at the same time. If you want to read them before they go in the game, ask the agent to mark them to review.

Write your choices in the notes first. The agent reads them before it starts.

When you change to a newer version of SteinsGatePatcher, copy the command again: the file of the program has another name.

## Try it in the game

Close the game and click **Install** at the top of the studio. Then start the game from Steam.

In the list of translations, a button like **3 problems** shows what is wrong in the whole folder. The texts of the first group stay in English until you fix them. Those of the second group go in the game anyway, but they are worth a look.

## Share it

1. Click the name of your translation at the top of the studio, then **Details…**, and raise the version. Keep the same name and the same language, or players will not see it as an update.
2. Click **Export…** and send the `.sgpatch` file. In a small window, **Export…** is in the menu of the name too.

This file has all your texts and pictures, even those to review, so it is also a backup. Only the notes stay with you.

## When the game changes

If an update of the game changes a text, your translation goes to **To review**, with the old original under the new one. If it changes a picture that you replaced, the game keeps its own until you make yours again from the new one. The rest still works.
