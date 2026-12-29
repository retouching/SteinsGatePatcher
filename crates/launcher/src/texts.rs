//! The texts of the window: those of the translation, and those of the version of the game where it has none.

use sgp_engine::{Edition, LauncherWords, launcher_word, official_texts};

use crate::controller::ACTIONS;

macro_rules! texts {
    ($($name:ident)*) => {
        #[derive(Debug, Clone)]
        pub struct Texts {
            $(pub $name: String,)*
            /// In the order of the game: the name of an action, then what it is.
            pub actions: [[String; 2]; ACTIONS],
            pub title: String,
            /// Who made the translation, in a sentence.
            pub credit: Option<String>,
            pub edition: Edition,
        }

        impl Texts {
            pub fn new(edition: Edition, words: &LauncherWords) -> Self {
                let official = official_texts(edition);
                let text = |key: &str| words.text(key).unwrap_or(&official[key]).to_owned();
                Self {
                    $($name: text(stringify!($name)),)*
                    actions: ACTION_NAMES.map(|name| [text(name), text(&format!("{name}_help"))]),
                    title: words.title(),
                    credit: words.authors().map(|authors| fill(&text("translated_by"), "translated_by", &authors)),
                    edition,
                }
            }

            /// A text, from its name. The one about the authors is in `credit`.
            pub fn get(&self, key: &str) -> Option<&str> {
                match key {
                    $(stringify!($name) => Some(&self.$name),)*
                    _ => {
                        let (name, part) = key.strip_suffix("_help").map_or((key, 0), |name| (name, 1));
                        let action = ACTION_NAMES.iter().position(|action| *action == name)?;
                        Some(&self.actions[action][part])
                    }
                }
            }

            /// Everything that the window can write, to choose its fonts.
            pub fn letters(&self) -> String {
                let mut letters: String = [$(self.$name.as_str(),)*].concat();
                letters.extend(self.actions.as_flattened().iter().map(String::as_str));
                letters.extend(self.credit.as_deref());
                letters
            }
        }
    };
}

texts! {
    play settings quit
    screen controller back default
    display full_screen window size videos high standard
    nothing help not_set new_controller no_new_controller
    search searching change_controller choose_controller no_controller
    no_settings not_saved not_started closed
}

/// The names of the actions, in the order of the game.
pub const ACTION_NAMES: [&str; ACTIONS] =
    ["confirm", "cancel", "auto", "skip", "menu", "tips", "skip_all", "backlog", "quick_save", "zoom_out", "zoom_in"];

/// A text with the word that the launcher writes in it.
pub fn fill(text: &str, key: &str, with: &str) -> String {
    launcher_word(key).map_or_else(|| text.to_owned(), |word| text.replace(word, with))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_text_is_in_the_language_of_the_game() {
        let toml = "name = \"Patch FR\"\nauthors = [\"Okabe\"]\n[texts]\nplay = \"Jouer\"\nnot_set = \"Rien\"\n";
        let words = crate::tests::words(toml);
        let texts = Texts::new(Edition::Japanese, &words);
        assert_eq!([&texts.play, &texts.quit, &texts.not_set], ["Jouer", "終了", "未割り当て：{actions}"]);
        assert_eq!((texts.title.as_str(), texts.credit.as_deref()), ("Steins;Gate - Patch FR", Some("翻訳：Okabe")));
        let texts = Texts::new(Edition::English, &LauncherWords::default());
        assert_eq!((texts.title.as_str(), texts.credit, texts.play.as_str()), ("Steins;Gate", None, "Play"));
    }
}
