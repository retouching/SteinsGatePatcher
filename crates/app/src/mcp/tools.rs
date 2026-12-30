//! The tools of the server, and what an agent gives them.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{Answer, Refusal, Server, pictures, texts, translation, videos};

pub struct Tool {
    pub name: &'static str,
    title: &'static str,
    description: &'static str,
    effect: Effect,
    fields: &'static [Field],
    pub run: fn(&mut Server, &Arguments) -> Answer,
}

/// What a tool can change. Agents ask the user before the worst ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    /// Nothing.
    None,
    /// It adds something, or changes a translation.
    Writes,
    /// It takes the place of something that does not come back.
    Replaces,
}

struct Field {
    name: &'static str,
    kind: Kind,
    is_needed: bool,
    description: &'static str,
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Text,
    Number,
    Flag,
    /// One of these words.
    Choice(&'static [&'static str]),
    /// Texts with their numbers.
    Texts,
    /// Numbers and ranges of numbers, in a text.
    Ranges,
    /// An image of a video, from 0.
    Image,
    /// Some images before or after.
    Shift,
    /// As many numbers.
    Numbers(usize),
    /// Places on the screen of the videos, and how many of them when this is known.
    Points(Option<usize>),
    /// Lines of a video, with their settings.
    Lines,
}

const fn needed(name: &'static str, kind: Kind, description: &'static str) -> Field {
    Field { name, kind, is_needed: true, description }
}

const fn optional(name: &'static str, kind: Kind, description: &'static str) -> Field {
    Field { name, kind, is_needed: false, description }
}

const FILE: Field =
    needed("file", Kind::Text, "Name of the file, such as names or story/00-prologue/SG00_01. SG00_01 is enough.");
const PICTURE: Field = needed("name", Kind::Text, "Name of the picture, such as system/CONFIG.");
const VIDEO: Field = needed("video", Kind::Text, "Name of the video, such as imv005, or its number in list_videos.");
const LANGUAGE: &str = "Code of its language, such as fr or pt-BR.";
const AUTHORS: &str = "Names separated by commas.";

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "status",
        title: "See where the translation is",
        description: "Call it first. Gives the translation that is open, how much of the game it covers, the next text to translate, and the notes of the translators.",
        effect: Effect::None,
        fields: &[],
        run: translation::status,
    },
    Tool {
        name: "guide",
        title: "Learn how the texts work",
        description: "Read it once before writing. Explains the files, the tags, the room that the texts have on the screen, the letters, the pictures and patch.toml. The lines of the videos have their own guide.",
        effect: Effect::None,
        fields: &[optional(
            "about",
            Kind::Choice(translation::GUIDES),
            "videos explains the lines that a translation adds to the videos. The default is texts.",
        )],
        run: translation::guide,
    },
    Tool {
        name: "list_files",
        title: "List the files of texts",
        description: "Lists the files of texts in the order of the game, with the number of texts that are translated, to review, or that have a problem.",
        effect: Effect::None,
        fields: &[optional("state", Kind::Choice(texts::STATES), "Lists only the files with such texts.")],
        run: texts::list_files,
    },
    Tool {
        name: "read_texts",
        title: "Read texts",
        description: "Reads the texts of a file, in the order of the game. Each one starts with its number:\n\n12 Rintaro: the original, with \\n for a line break\n  = the translation\n  ~ the translation, still to review: the game keeps the original\n  < what the original used to be, when the game changed it after the translation\n  ! what is wrong with the translation\n\nOutside of the story, what the text is comes in brackets instead of who speaks: the menu that shows it, for the files interface, pictures and launcher.",
        effect: Effect::None,
        fields: &[
            FILE,
            optional("from", Kind::Number, "Number of the first text. The default is 1."),
            optional("count", Kind::Number, "How many texts, 300 at most. The default is 100."),
            optional("state", Kind::Choice(texts::STATES), "Reads only such texts."),
        ],
        run: texts::read_texts,
    },
    Tool {
        name: "write_texts",
        title: "Write translations",
        description: "Writes translations in a file and saves it. The window of the program shows them at once. Answers with the problems to fix, if there are some. An empty translation removes the one that was there.",
        effect: Effect::Writes,
        fields: &[
            FILE,
            needed(
                "texts",
                Kind::Texts,
                "The number of each text with its translation: {\"12\": \"« Qui est là ? »\", \"13\": \"J’ouvre la porte.\"}. Keep the tags of the original.",
            ),
            optional(
                "to_review",
                Kind::Flag,
                "true marks them to review: the game keeps the original until someone approves them.",
            ),
        ],
        run: texts::write_texts,
    },
    Tool {
        name: "review_texts",
        title: "Approve translations, or mark them to review",
        description: "Approves translations that were to review, or marks some to review, without writing them again.",
        effect: Effect::Writes,
        fields: &[
            FILE,
            needed(
                "to_review",
                Kind::Flag,
                "false approves them. true marks them to review: the game keeps the original.",
            ),
            optional("texts", Kind::Text, "Numbers of the texts, such as 1-40, 52. The default is the whole file."),
        ],
        run: texts::review_texts,
    },
    Tool {
        name: "search",
        title: "Search the whole game",
        description: "Finds texts by their words, in the original or in the translation, by who says them, or both. Capitals and accents do not matter. Use it to translate the same thing the same way everywhere.",
        effect: Effect::None,
        fields: &[
            optional("words", Kind::Text, "Words that follow each other in the text."),
            optional("speaker", Kind::Text, "Name of a character in the original, as read_texts gives it."),
            optional("from", Kind::Number, "Number of the first result, to see the next ones. The default is 1."),
            optional("count", Kind::Number, "How many results, 300 at most. The default is 40."),
        ],
        run: texts::search,
    },
    Tool {
        name: "show_texts",
        title: "Look at texts on the screen",
        description: "Draws texts the way the game shows them. A text of the story comes with its scene: background, characters, dialogue box, line breaks. A text of a menu, of the phone, of the glossary, of the message boards or of the launcher comes with its screen, and a frame around it. One that no screen shows is alone, in the letters of the game.",
        effect: Effect::None,
        fields: &[
            FILE,
            needed("line", Kind::Number, "Number of the first text."),
            optional("count", Kind::Number, "How many texts, 6 at most. The default is 1."),
            optional("original", Kind::Flag, "true shows the official text instead of the translation."),
        ],
        run: texts::show_texts,
    },
    Tool {
        name: "list_pictures",
        title: "List the pictures",
        description: "Lists the pictures of the game with their size. Without any argument, gives those that have words to translate and those that the translation replaces.",
        effect: Effect::None,
        fields: &[
            optional(
                "archive",
                Kind::Choice(pictures::ARCHIVES),
                "system has the menus, manual the help, bg the backgrounds, chara the characters, mask the transitions.",
            ),
            optional("name", Kind::Text, "A part of their name."),
            optional("from", Kind::Number, "Number of the first result, to see the next ones. The default is 1."),
        ],
        run: pictures::list_pictures,
    },
    Tool {
        name: "show_picture",
        title: "Look at a picture",
        description: "Shows a picture of the game as the translation makes it: with the translated words, or with the picture that takes its place.",
        effect: Effect::None,
        fields: &[PICTURE, optional("original", Kind::Flag, "true shows the official picture.")],
        run: pictures::show_picture,
    },
    Tool {
        name: "save_picture",
        title: "Save a picture as a PNG file",
        description: "Saves a picture of the game in the originals folder of the translation, at its full size, to draw another one from it. This folder stays out of the file for the players.",
        effect: Effect::Writes,
        fields: &[
            PICTURE,
            optional("original", Kind::Flag, "true saves the official picture, without the translated words."),
        ],
        run: pictures::save_picture,
    },
    Tool {
        name: "replace_picture",
        title: "Replace a picture",
        description: "Puts a PNG file in the place of a picture of the game. It must have the same size. The program already writes the translated words in the pictures that have some, so this is only for the other changes.",
        effect: Effect::Replaces,
        fields: &[PICTURE, needed("png", Kind::Text, "Path of the PNG file. The translation keeps a copy.")],
        run: pictures::replace_picture,
    },
    Tool {
        name: "restore_picture",
        title: "Go back to the picture of the game",
        description: "Deletes the PNG file of the translation that takes the place of a picture.",
        effect: Effect::Replaces,
        fields: &[PICTURE],
        run: pictures::restore_picture,
    },
    Tool {
        name: "list_videos",
        title: "List the videos",
        description: "Lists the videos of the game with their length, and the lines that the translation adds to them. Many have nothing to read: the user decides which ones need lines.",
        effect: Effect::None,
        fields: &[],
        run: videos::list_videos,
    },
    Tool {
        name: "read_lines",
        title: "Read the lines of a video",
        description: "Reads the lines that the translation adds to a video, from the lowest to the highest, with all their settings: one JSON object on each row, as write_lines takes it. The problems of a line come under it, after a !.",
        effect: Effect::None,
        fields: &[
            VIDEO,
            optional("lines", Kind::Ranges, "Numbers of the lines, such as 1, 3-5. The default is all of them."),
            optional("times", Kind::Choice(videos::TIMES), "How the times are given. The default is seconds."),
            optional("paths", Kind::Flag, "true also gives the long paths of what the lines follow."),
        ],
        run: videos::read_lines,
    },
    Tool {
        name: "write_lines",
        title: "Write the lines of a video",
        description: "Adds, changes, removes or reorders the lines of a video. The window of the program shows them at once. Read the guide about videos first. Nothing is written when something is wrong. All the numbers are those of read_lines, before this call.",
        effect: Effect::Writes,
        fields: &[
            VIDEO,
            needed(
                "times",
                Kind::Choice(videos::TIMES),
                "How the times are given: seconds, or images from 0. In images, `to` is the last image that shows the line.",
            ),
            optional(
                "lines",
                Kind::Lines,
                "With its number, a line only changes the settings that are given, and null takes one away. Without a number, it is a new line.",
            ),
            optional("remove", Kind::Ranges, "Numbers of the lines to remove, such as 2, 5-7."),
            optional(
                "order",
                Kind::Ranges,
                "Every line in its new order, such as 3, 1-2. The last ones show above the others.",
            ),
            optional(
                "place",
                Kind::Numbers(2),
                "Where the words without {pos} go in this video: the middle of their bottom, [x, y] on 1920 × 1080.",
            ),
        ],
        run: videos::write_lines,
    },
    Tool {
        name: "show_video",
        title: "Look at a video",
        description: "Shows images of a video with its lines, drawn as in the game: one alone, or several on a sheet. Look at a part of the screen to put something precisely.",
        effect: Effect::None,
        fields: &[
            VIDEO,
            optional("images", Kind::Ranges, "Numbers of the images, from 0, such as 130 or 100-160."),
            optional("seconds", Kind::Ranges, "Or their times, such as 4.2 or 4-6.5."),
            optional(
                "count",
                Kind::Number,
                "How many of these images, 30 at most. The default is 12: they are spread.",
            ),
            optional(
                "lines",
                Kind::Choice(videos::LINES),
                "all is the default, game leaves out those that the game does not show yet, none shows the video alone.",
            ),
            optional("area", Kind::Numbers(4), "Only this part, larger: [left, top, right, bottom] on 1920 × 1080."),
            optional("grid", Kind::Flag, "true draws a grid with its places on 1920 × 1080."),
            optional(
                "colors",
                Kind::Points(None),
                "Places whose color in the video is given: [[x, y], …] on 1920 × 1080.",
            ),
            optional(
                "shift",
                Kind::Shift,
                "Draws the lines of another image on each image: 1 for the next one, -1 for the one before. The player of the game can be late by one.",
            ),
        ],
        run: videos::show_video,
    },
    Tool {
        name: "show_sound",
        title: "Look at the sound of a video",
        description: "Draws the sound of a video, or of a part of it, above its lines, and gives the images where something starts and stops being heard. It helps to time the lines on the voices, but does not say what they are.",
        effect: Effect::None,
        fields: &[
            VIDEO,
            optional("images", Kind::Ranges, "Only from an image to another one, from 0, such as 100-460."),
            optional("seconds", Kind::Ranges, "Or from a time to another one, such as 4-16. Under 15, it is larger."),
        ],
        run: videos::show_sound,
    },
    Tool {
        name: "track_video",
        title: "Follow something in a video",
        description: "Makes a line follow a point or a surface of its video, such as a screen that moves. Looks at each image where the line shows, from one where you say where it is, and writes the path in the line. What was found on the other side stays when only one side is searched.",
        effect: Effect::Writes,
        fields: &[
            VIDEO,
            needed("line", Kind::Number, "Number of the line."),
            needed("image", Kind::Image, "Number of the image where you saw it, from 0. The search starts there."),
            optional("point", Kind::Numbers(2), "A point to follow: [x, y] on 1920 × 1080, on something with details."),
            optional(
                "corners",
                Kind::Points(Some(4)),
                "Or a surface: its top left, top right, bottom right and bottom left, [[x, y], …] on 1920 × 1080.",
            ),
            optional(
                "side",
                Kind::Choice(videos::SIDES),
                "The images to search, before or after this one. The default is both.",
            ),
            optional("turn", Kind::Flag, "true turns the line with the point."),
            optional(
                "by_hand",
                Kind::Flag,
                "true searches nothing: it corrects the corners of a surface on this image, and those around go there little by little. Without corners, it keeps this image as it is during the next corrections.",
            ),
        ],
        run: videos::track_video,
    },
    Tool {
        name: "write_notes",
        title: "Write the notes",
        description: "Writes the notes of the translators: names, tone, words to always translate the same way, what is left to do. Without add, it replaces what the translators wrote. Players never see them, and status shows them.",
        effect: Effect::Replaces,
        fields: &[
            needed("notes", Kind::Text, "The notes, in Markdown."),
            optional(
                "add",
                Kind::Flag,
                "true writes them after the notes that exist. Otherwise they replace them all.",
            ),
        ],
        run: translation::write_notes,
    },
    Tool {
        name: "edit_details",
        title: "Edit the details",
        description: "Changes what players read about the translation. What is not given stays as it is. Raise the version before you share a new one. The name and the language must stay the same: this is how an update is recognized.",
        effect: Effect::Writes,
        fields: &[
            optional("name", Kind::Text, "Its name in the list of the players."),
            optional("language", Kind::Text, LANGUAGE),
            optional("version", Kind::Text, "Such as 0.2."),
            optional("authors", Kind::Text, AUTHORS),
            optional("description", Kind::Text, "What is translated, what is special about it."),
            optional("website", Kind::Text, "Address of its page."),
        ],
        run: translation::edit_details,
    },
    Tool {
        name: "check",
        title: "Check the whole translation",
        description: "Checks everything as an installation does: texts, files, pictures and font. Gives the share of the game that is translated and the list of what is wrong.",
        effect: Effect::None,
        fields: &[],
        run: translation::check,
    },
    Tool {
        name: "export_translation",
        title: "Make the file for the players",
        description: "Puts the translation in a .sgpatch file, that players open with SteinsGatePatcher. The notes and the originals folder stay out of it.",
        effect: Effect::Writes,
        fields: &[needed(
            "path",
            Kind::Text,
            "Where the user wants it: a folder that exists, or the path of the .sgpatch file.",
        )],
        run: translation::export_translation,
    },
    Tool {
        name: "install",
        title: "Install the translation in the game",
        description: "Installs the translation in the game of this computer. Only when the user asks for it. The game must be closed. It takes the place of the translation that was installed.",
        effect: Effect::Replaces,
        fields: &[optional(
            "videos",
            Kind::Choice(translation::WAYS),
            "How the lines get in the videos. `burned` writes them in the pictures of the videos: they are sharp and on time to the image, but the installation takes minutes when many videos have lines, and a copy of the original videos stays on the disk. `shown` is quick: the game draws them over the videos, less sharp. The default is the last choice of the user.",
        )],
        run: translation::install,
    },
    Tool {
        name: "restore_game",
        title: "Put the original game back",
        description: "Removes the translation that is installed in the game. Only when the user asks for it. The files of the translation stay as they are.",
        effect: Effect::Replaces,
        fields: &[],
        run: translation::restore_game,
    },
    Tool {
        name: "open_translation",
        title: "Open a translation",
        description: "Opens a translation. All the other tools then work on it. The texts of a .sgpatch file go in a draft of the studio, and the file does not change until export_translation.",
        effect: Effect::Writes,
        fields: &[needed("path", Kind::Text, "Its .sgpatch file, or the folder that has its patch.toml.")],
        run: translation::open_translation,
    },
    Tool {
        name: "create_translation",
        title: "Create a translation",
        description: "Creates a translation with all the texts of the game ready to translate, and opens it. They are in the language of the installed game, which only the user can change in Steam.",
        effect: Effect::Writes,
        fields: &[
            needed(
                "name",
                Kind::Text,
                "Its name in the list of the players, in its own language: STEINS;GATE en français.",
            ),
            needed("language", Kind::Text, LANGUAGE),
            optional("authors", Kind::Text, AUTHORS),
            optional(
                "folder",
                Kind::Text,
                "Where to write it, only if the user wants it in a place of their own, such as a Git repository. The folder must be empty, or not exist yet. The default is a draft of the studio.",
            ),
        ],
        run: translation::create_translation,
    },
    Tool {
        name: "set_game",
        title: "Say where the game is",
        description: "Only needed when status does not find the game in the Steam libraries of this computer.",
        effect: Effect::Writes,
        fields: &[needed("folder", Kind::Text, "The folder that has Game.exe.")],
        run: translation::set_game,
    },
];

impl Tool {
    /// What an agent knows about it.
    pub fn describe(&self) -> Value {
        let properties = self.fields.iter().map(|field| (field.name.to_owned(), field.describe()));
        let required = self.fields.iter().filter(|field| field.is_needed).map(|field| field.name);
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": {
                "type": "object",
                "properties": properties.collect::<Map<_, _>>(),
                "required": required.collect::<Vec<_>>(),
                "additionalProperties": false,
            },
            "annotations": {
                "title": self.title,
                "readOnlyHint": self.effect == Effect::None,
                "destructiveHint": self.effect == Effect::Replaces,
                "openWorldHint": false,
            },
        })
    }
}

/// The settings of a line of a video, in a few words. The guide has the rest.
fn line() -> Value {
    json!({
        "type": "object",
        "properties": {
            "number": { "type": "integer", "minimum": 1, "description": "To change this line. A new line has none." },
            "from": { "type": "number", "description": "When it starts to show." },
            "to": { "type": "number", "description": "When it stops." },
            "text": { "type": "string", "description": "Its words, with their tags." },
            "review": { "description": "true hides it from the game until someone accepts it." },
            "only": { "description": "Languages of the game that show it: [\"japanese\"]." },
            "draw": { "description": "The shapes under the words." },
            "fade": { "description": "How many seconds the words take to come and to go: [0.3, 0.5]." },
            "fade_box": { "description": "true makes the box and the shapes fade too." },
            "track": { "description": "The point that it follows. track_video writes it." },
            "surface": { "description": "The surface that it follows. track_video writes it." },
            "key": { "description": "What changes while it shows." },
        },
        "additionalProperties": false,
    })
}

impl Field {
    fn describe(&self) -> Value {
        let numbers = |count: usize| json!({ "type": "array", "items": { "type": "number" }, "minItems": count, "maxItems": count });
        let mut schema = match self.kind {
            Kind::Text => json!({ "type": "string" }),
            Kind::Number => json!({ "type": "integer", "minimum": 1 }),
            Kind::Flag => json!({ "type": "boolean" }),
            Kind::Choice(words) => json!({ "type": "string", "enum": words }),
            Kind::Texts => json!({ "type": "object", "additionalProperties": { "type": "string" } }),
            Kind::Ranges => json!({ "type": "string" }),
            Kind::Image => json!({ "type": "integer", "minimum": 0 }),
            Kind::Shift => json!({ "type": "integer" }),
            Kind::Numbers(count) => numbers(count),
            Kind::Points(None) => json!({ "type": "array", "items": numbers(2) }),
            Kind::Points(Some(count)) => {
                json!({ "type": "array", "items": numbers(2), "minItems": count, "maxItems": count })
            }
            Kind::Lines => json!({ "type": "array", "items": line() }),
        };
        schema["description"] = self.description.into();
        schema
    }

    /// Reads what an agent gave. Some of them write numbers, words and lists as texts.
    fn read(&self, given: &Value) -> Result<Argument, Refusal> {
        let is_a_list = matches!(self.kind, Kind::Numbers(_) | Kind::Points(_) | Kind::Lines);
        let list = given.as_str().filter(|_| is_a_list).and_then(|text| serde_json::from_str(text).ok());
        let given = list.as_ref().unwrap_or(given);
        let number = |value: &Value| match value {
            Value::Number(number) => number.as_u64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        };
        let image =
            |value: &Value| number(value).filter(|&image| u32::try_from(image).is_ok()).map(|image| image as usize);
        let number = |value: &Value| number(value).filter(|&number| number > 0).map(|number| number as usize);
        let numbers = |value: &Value| value.as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<_>>>();
        let read = match (self.kind, given) {
            (Kind::Text, Value::String(text)) => Some(Argument::Text(text.clone())),
            (Kind::Text, Value::Number(number)) => Some(Argument::Text(number.to_string())),
            (Kind::Number, _) => number(given).map(Argument::Number),
            (Kind::Flag, _) => match given.to_string().trim_matches('"') {
                "true" => Some(Argument::Flag(true)),
                "false" => Some(Argument::Flag(false)),
                _ => None,
            },
            (Kind::Choice(words), Value::String(text)) if words.contains(&text.as_str()) => {
                Some(Argument::Text(text.clone()))
            }
            (Kind::Texts, Value::Object(texts)) => {
                let read = |(at, text): (&String, &Value)| Some((at.trim().parse().ok()?, text.as_str()?.to_owned()));
                texts.iter().map(read).collect::<Option<_>>().map(Argument::Texts)
            }
            (Kind::Texts, Value::Array(texts)) => {
                let read = |item: &Value| Some((number(&item["line"])?, item["text"].as_str()?.to_owned()));
                texts.iter().map(read).collect::<Option<_>>().map(Argument::Texts)
            }
            (Kind::Ranges, Value::String(_) | Value::Number(_)) => {
                Some(Argument::Text(given.to_string().trim_matches('"').to_owned()))
            }
            (Kind::Ranges, Value::Array(given)) => {
                let all: Vec<_> = given.iter().map(|part| part.to_string().trim_matches('"').to_owned()).collect();
                Some(Argument::Text(all.join(", ")))
            }
            (Kind::Image, _) => image(given).map(Argument::Number),
            (Kind::Shift, _) => given.to_string().trim_matches('"').parse().ok().map(Argument::Shift),
            (Kind::Numbers(count), _) => numbers(given).filter(|numbers| numbers.len() == count).map(Argument::Numbers),
            (Kind::Points(count), Value::Array(points)) => {
                let points: Option<Vec<[f64; 2]>> =
                    points.iter().map(|point| numbers(point)?.try_into().ok()).collect();
                points.filter(|points| count.is_none_or(|count| points.len() == count)).map(Argument::Points)
            }
            (Kind::Lines, Value::Array(lines)) => {
                lines.iter().map(|line| line.as_object().cloned()).collect::<Option<_>>().map(Argument::Lines)
            }
            // One line alone.
            (Kind::Lines, Value::Object(line)) => Some(Argument::Lines(vec![line.clone()])),
            _ => None,
        };
        let wanted = match self.kind {
            Kind::Text => "a text".into(),
            Kind::Number => "a number, from 1".into(),
            Kind::Flag => "true or false".into(),
            Kind::Choice(words) => words.join(", or "),
            Kind::Texts => "the number of each text with its translation, such as {\"12\": \"…\"}".into(),
            Kind::Ranges => "numbers and ranges of numbers, such as 2, 5-7".into(),
            Kind::Image => "the number of an image, from 0".into(),
            Kind::Shift => "a number of images, such as 1 or -1".into(),
            Kind::Numbers(count) => format!("a list of {count} numbers"),
            Kind::Points(None) => "a list of places, such as [[960, 540]]".into(),
            Kind::Points(Some(count)) => format!("a list of {count} places, such as [[960, 540], …]"),
            Kind::Lines => "a list of lines, such as [{\"number\": 1, \"text\": \"…\"}]".into(),
        };
        read.ok_or_else(|| format!("`{}` must be {wanted}.", self.name).into())
    }
}

/// What an agent gave to a tool.
#[derive(Debug, Default)]
pub struct Arguments(BTreeMap<&'static str, Argument>);

#[derive(Debug)]
enum Argument {
    Text(String),
    Number(usize),
    Flag(bool),
    Texts(BTreeMap<usize, String>),
    Shift(i64),
    Numbers(Vec<f64>),
    Points(Vec<[f64; 2]>),
    Lines(Vec<Map<String, Value>>),
}

impl Arguments {
    /// An argument that the tool does not know is refused: the agent would think that it was followed.
    pub fn read(tool: &Tool, given: &Value) -> Result<Self, Refusal> {
        let nothing = Map::new();
        let given = given.as_object().unwrap_or(&nothing);
        let names = || tool.fields.iter().map(|field| field.name).collect::<Vec<_>>().join(", ");
        if let Some(unknown) = given.keys().find(|name| tool.fields.iter().all(|field| field.name != **name)) {
            let known = if tool.fields.is_empty() { "It takes none.".into() } else { format!("It takes {}.", names()) };
            return Err(format!("{} has no argument `{unknown}`. {known}", tool.name).into());
        }
        let mut arguments = Self::default();
        for field in tool.fields {
            match given.get(field.name).filter(|value| !value.is_null()) {
                Some(value) => _ = arguments.0.insert(field.name, field.read(value)?),
                None if field.is_needed => return Err(format!("{} needs `{}`.", tool.name, field.name).into()),
                None => {}
            }
        }
        Ok(arguments)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.0.get(name)? {
            Argument::Text(text) => Some(text),
            _ => None,
        }
    }

    /// A text that the tool cannot do without: `read` made sure that it is there.
    pub fn needed(&self, name: &str) -> &str {
        self.text(name).unwrap_or_default()
    }

    pub fn number(&self, name: &str) -> Option<usize> {
        match self.0.get(name)? {
            Argument::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn flag(&self, name: &str) -> bool {
        matches!(self.0.get(name), Some(Argument::Flag(true)))
    }

    pub fn texts(&self, name: &str) -> impl Iterator<Item = (usize, &str)> {
        let texts = match self.0.get(name) {
            Some(Argument::Texts(texts)) => Some(texts),
            _ => None,
        };
        texts.into_iter().flatten().map(|(&number, text)| (number, text.as_str()))
    }

    /// No images when it is not given.
    pub fn shift(&self, name: &str) -> i64 {
        match self.0.get(name) {
            Some(Argument::Shift(shift)) => *shift,
            _ => 0,
        }
    }

    pub fn numbers(&self, name: &str) -> Option<&[f64]> {
        match self.0.get(name)? {
            Argument::Numbers(numbers) => Some(numbers),
            _ => None,
        }
    }

    pub fn points(&self, name: &str) -> &[[f64; 2]] {
        match self.0.get(name) {
            Some(Argument::Points(points)) => points,
            _ => &[],
        }
    }

    pub fn lines(&self, name: &str) -> &[Map<String, Value>] {
        match self.0.get(name) {
            Some(Argument::Lines(lines)) => lines,
            _ => &[],
        }
    }
}
