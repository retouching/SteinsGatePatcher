# Lines of the videos

A translation can add lines to the videos of the game: subtitles, or words over those of the picture. The translation only has the lines, never the videos.

You do not decide what gets a line. Many videos have nothing to read, and in others the user may want to keep the original. Show them what you see, and ask which ones to do and how. You cannot hear the videos: ask what is said.

## How to work

1. `list_videos`, then `read_lines` for the video that the user chose.
2. `show_video` with several images finds when something shows. Go closer with `area` and `grid` to measure places, and with `colors` to take the color of the video.
3. `show_sound` draws the sound with the lines, and gives the images where something starts and stops being heard. Put the lines on the voices with it, once the user told you what they say.
4. `write_lines`, then `show_video` again on the first image, the last one, those just before and after, and those where something changes.
5. When the words are on something that moves, write the line first, then call `track_video` from an image where this thing is whole and sharp.
6. The player chooses how the lines get in the videos: burned into them, on the exact images, or shown by the game, which can be one image too early or too late. Look with `shift` at 1 and -1 where a line comes, goes, or hides words that move fast, and make its box large enough for these images too.

## Units

- Places are `[x, y]` on a screen of 1920 × 1080, whatever the size of the video is, to the hundredth.
- Times are seconds, or images from 0 when you ask for `times: "images"`. In images, `to` is the last image that shows the line. In seconds, the line is gone at `to`. The durations of `fade` are always seconds.
- Angles are degrees, clockwise. Opacities go from 0 to 1. Colors are `"#rrggbb"`, or `"#rrggbbaa"` with an opacity.

## A line

The last lines show above the others. Only `from` and `to` are needed, with something to show.

| Setting | Content |
|---|---|
| `from`, `to` | When it shows |
| `text` | Its words, with tags. `\n` starts a new row: nothing breaks a long one |
| `review` | `true`: the game does not show it until someone accepts it in the studio. Use it for what you are not sure of |
| `only` | Languages of the game that show it: `["english"]`, `["japanese"]`, `["simplified-chinese"]`. Without it, all of them |
| `draw` | Shapes under the words, from the lowest to the highest |
| `fade` | `[0.3, 0.5]`: seconds for the words to come, then to go |
| `fade_box` | `true`: the box and the shapes fade too |
| `track`, `surface` | What it follows, never both. See below |
| `key` | What changes while it shows. See below |

`write_lines` only changes the settings that you give. `null` takes one away. `draw` and `key` are replaced as a whole, and the parts of `track` and `surface` change alone.

## Tags of the text

| Tag | Meaning |
|---|---|
| `{pos 960 200}` | Middle of the bottom of the words. Without it, the place of the video, usually `[960, 1000]` |
| `{rot 12}`, `{rot 0 12}` | Turned, or turning from the first image to the last |
| `{box #ffffff}`, `{box}` | A box behind the words, of this color or black. It follows their size |
| `{edge #000000}`, `{edge none}` | Edge of the letters. The usual one is dark, and there is none in a box |
| `{size 40}…{/size}` | Size of the letters. The usual one is 54: a capital is about 0.7 times as high |
| `{color #ffd24a}…{/color}` | Color of the letters. The usual one is white |
| `{b}…{/b}`, `{i}…{/i}` | Bold, italics |
| `{{` | A real `{` |

`{pos}`, `{rot}`, `{box}` and `{edge}` are for the whole line, once each.

## Shapes

```json
"draw": [
  {"shape": "rect", "at": [664, 470], "size": [592, 84], "color": "#ffffff"},
  {"shape": "oval", "at": [100, 100], "size": [80, 80], "color": "#ffffff80", "turn": 30},
  {"shape": "pen", "points": [[300, 600], [800, 700]], "width": 14, "color": "#ffd24a", "opacity": 0.5},
  {"shape": "polygon", "points": [[0, 0], [50, 0], [0, 50]], "color": "#000000"}
]
```

`at` is the top left. `turn` is around the middle. A `rect` of the color of the video hides the words that are there.

## Keys

```json
"key": [
  {"at": 5.2, "opacity": 0.5, "pos": [960, 200], "size": 60, "rot": 12, "blur": [2, 0]},
  {"at": 6, "box": [664, 470, 1256, 554], "draw": [{"number": 1, "size": [592, 90]}], "hold": true}
]
```

A key says what something is at its time. Between two keys that have the same setting, it goes from one to the other, and before the first one it already has its value. With `hold`, it stays until the next key.

- `opacity` and `blur` are those of the words: the box stays whole. `box` is the left, the top, the right and the bottom of the `{box}`.
- In `draw`, `number` is the shape, from 1, with what changes in it: `at`, `size`, `points`, `width`, `turn`, `opacity`, `color`.

## Following something

Write the line where it is on one image, called `start`. The program moves it from there: nothing else in the line has to change.

- `surface` is for words on something flat: a screen, a sheet, a sign. The line leans, grows and gets blurred with it. The words must be where they belong on the image where the search starts.
- `track` is for words next to something: they only move, and turn with `turn: true`.

`track_video` writes them. It tells where it lost what it follows, and how much the images look like the one where it started. Look at those below 0.8 and those that were lost. When the corners drift, correct them with `by_hand` on the least sure image, or search again from there on one side. A correction also moves the images around, up to the one where the search started: first call `by_hand` without corners on the last image that is right, to keep it as it is. A line can show before what it follows comes, or after it is gone: `track_video` says which `from` or `to` to write.

You can also write them yourself:

- `track`: `start`, `turn`, and `path` with rows of time, x, y, angle.
- `surface`: `start`, `blur` (`false` keeps the words sharp), and `path` with rows of time, x and y of the top left, top right, bottom right and bottom left, then the blur along x and y, which can be left out. `fix` has rows of time and what is added to these eight numbers.
