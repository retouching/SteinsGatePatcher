//! Every text of the window, in English and in French.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sgp_engine::{Error, Mistake, Problem, ProblemKind, Section};

use crate::system::Choice;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    English,
    French,
}

use Language::{English, French};

macro_rules! texts {
    ($($name:ident: $english:literal, $french:literal;)*) => {
        impl Language {
            $(pub fn $name(self) -> &'static str {
                match self {
                    English => $english,
                    French => $french,
                }
            })*
        }
    };
}

texts! {
    original: "Original version", "Version originale";
    nothing_installed: "No translation installed", "Aucune traduction installée";
    incomplete: "Incomplete installation", "Installation incomplète";
    incomplete_help: "Steam replaced some of the files. Install the translation again, or restore the original.",
        "Steam a remplacé une partie des fichiers. Réinstallez la traduction ou remettez la version originale.";
    restore: "Restore the original", "Remettre la version originale";

    where_is_the_game: "Where is STEINS;GATE?", "Où est STEINS;GATE ?";
    where_help: "It is not in your Steam libraries. Choose the folder that contains Game.exe.",
        "Il n’est pas dans vos bibliothèques Steam. Choisissez le dossier qui contient Game.exe.";
    game: "Game", "Jeu";
    change: "Change…", "Changer…";
    choose_game: "Choose the folder of the game…", "Choisir le dossier du jeu…";

    translations: "Translations", "Traductions";
    add: "Add", "Ajouter";
    add_first: "Add a translation", "Ajoutez une traduction";
    add_help: "A folder or a .zip file.", "Un dossier ou un fichier .zip.";
    add_help_drop: "A folder or a .zip file. Drop it here, or choose it.",
        "Un dossier ou un fichier .zip. Déposez-le ici, ou choisissez-le.";
    drop_here: "Drop the translation here", "Déposez la traduction ici";
    choose_zip: "Choose a .zip file…", "Choisir un fichier .zip…";
    choose_folder: "Choose a folder…", "Choisir un dossier…";
    unreadable: "Unreadable", "Illisible";
    installed: "Installed", "Installée";

    install: "Install", "Installer";
    install_again: "Install again", "Réinstaller";
    update: "Update", "Mettre à jour";
    cancel: "Cancel", "Annuler";
    close: "Close", "Fermer";
    installing: "Installing", "Installation";
    restoring: "Restoring", "Remise en place";
    checking: "Checking…", "Vérification…";
    nothing_translated: "Nothing is translated yet.", "Rien n’est encore traduit.";
    is_installed: "The translation is installed. El Psy Kongroo.", "La traduction est installée. El Psy Kongroo.";
    crashed: "SteinsGatePatcher ran into a bug and stopped the operation. Press F5 to look at the game again.",
        "SteinsGatePatcher a rencontré un bug et arrêté l’opération. Appuyez sur F5 pour examiner le jeu à nouveau.";
    already_open: "SteinsGatePatcher is already open", "SteinsGatePatcher est déjà ouvert";
    already_open_help: "Use the other window. Once it is closed, this one takes over.",
        "Utilisez l’autre fenêtre. Une fois qu’elle est fermée, celle-ci prend le relais.";
    open_folder: "Open the folder", "Ouvrir le dossier";
    forget: "Remove from the list", "Retirer de la liste";
    pictures: "Pictures", "Images";
    copy_list: "Copy the list", "Copier la liste";
    ignored: "Ignored: the original stays in the game", "Ignorés : l’original reste dans le jeu";
    to_check: "Installed, but worth a look", "Installés, mais à vérifier";
}

impl Language {
    pub const ALL: [Self; 2] = [English, French];

    /// French for the systems in French, English for the others.
    pub fn of_the_system() -> Self {
        let french = sys_locale::get_locale().is_some_and(|locale| locale.to_lowercase().starts_with("fr"));
        if french { French } else { English }
    }

    pub fn code(self) -> &'static str {
        match self {
            English => "EN",
            French => "FR",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            English => "English",
            French => "Français",
        }
    }

    /// Title of a file chooser.
    pub fn choice(self, choice: Choice) -> &'static str {
        let button = match choice {
            Choice::Game => self.choose_game(),
            Choice::TranslationZip => self.choose_zip(),
            Choice::TranslationFolder => self.choose_folder(),
        };
        button.trim_end_matches('…')
    }

    pub fn section(self, section: Section) -> &'static str {
        match (section, self) {
            (Section::Story, English) => "Story",
            (Section::Story, French) => "Histoire",
            (Section::Phone, English) => "Phone",
            (Section::Phone, French) => "Téléphone",
            (Section::Tips, English) => "Glossary",
            (Section::Tips, French) => "Glossaire",
            (Section::Interface, _) => "Interface",
        }
    }

    /// A share from 0 to 1. A text is never announced as complete before it is.
    pub fn percent(self, share: f64) -> String {
        // The margin makes up for numbers such as 0.57, a little smaller in memory.
        let value = (share * 100.0 + 1e-6).floor();
        let value = if share > 0.0 && value == 0.0 { "<1".to_owned() } else { value.to_string() };
        match self {
            English => format!("{value}%"),
            French => format!("{value} %"),
        }
    }

    pub fn translated(self, share: f64) -> String {
        match self {
            English => format!("{} translated", self.percent(share)),
            French => format!("{} traduit", self.percent(share)),
        }
    }

    pub fn by(self, authors: &[String]) -> String {
        match self {
            English => format!("by {}", authors.join(", ")),
            French => format!("par {}", authors.join(", ")),
        }
    }

    pub fn version(self, version: &str) -> String {
        format!("version\u{A0}{version}")
    }

    pub fn problems(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 point to review".into(),
            (English, _) => format!("{count} points to review"),
            (French, 1) => "1 point à revoir".into(),
            (French, _) => format!("{count} points à revoir"),
        }
    }

    pub fn and_others(self, count: usize) -> String {
        match self {
            English => format!("and {count} more, in the copied list"),
            French => format!("et {count} autres, dans la liste copiée"),
        }
    }

    fn size(self, bytes: u64) -> String {
        let (value, unit) = if bytes >= 1 << 30 { (bytes as f64 / 1e9, "G") } else { (bytes as f64 / 1e6, "M") };
        match self {
            English => format!("{value:.1} {unit}B"),
            French => format!("{value:.1} {unit}o").replace('.', ","),
        }
    }

    pub fn error(self, error: &Error) -> String {
        let shown = |path: &Path| path.display().to_string();
        match (error, self) {
            (Error::Io { path, source }, English) => format!("{}: {source}", shown(path)),
            (Error::Io { path, source }, French) => format!("{} : {source}", shown(path)),
            (Error::NotAGame(path), English) => format!("STEINS;GATE is not in {}", shown(path)),
            (Error::NotAGame(path), French) => format!("STEINS;GATE n’est pas dans {}", shown(path)),
            (Error::GameRunning, English) => "The game is open. Close it, then try again.".into(),
            (Error::GameRunning, French) => "Le jeu est ouvert. Fermez-le, puis réessayez.".into(),
            (Error::BadGameFile { file, reason }, English) => {
                format!(
                    "{file} is damaged or comes from an unknown version of the game ({reason}). Verify the game files in Steam, then try again."
                )
            }
            (Error::BadGameFile { file, reason }, French) => {
                format!(
                    "{file} est abîmé ou vient d’une version inconnue du jeu ({reason}). Vérifiez les fichiers du jeu dans Steam, puis réessayez."
                )
            }
            (Error::WrongGameVersion { matching, total }, English) => {
                format!(
                    "This translation is for another version of the game: only {matching} of its {total} texts match."
                )
            }
            (Error::WrongGameVersion { matching, total }, French) => {
                format!(
                    "Cette traduction vise une autre version du jeu : seuls {matching} de ses {total} textes correspondent."
                )
            }
            (Error::NotATranslation(path), English) => {
                format!("There is no translation in {}: it has no patch.toml file.", shown(path))
            }
            (Error::NotATranslation(path), French) => {
                format!("Il n’y a pas de traduction dans {} : le fichier patch.toml manque.", shown(path))
            }
            (Error::NewerFormat(_), English) => "This translation needs a newer version of SteinsGatePatcher.".into(),
            (Error::NewerFormat(_), French) => {
                "Cette traduction demande une version plus récente de SteinsGatePatcher.".into()
            }
            (Error::BadTranslation { file, reason }, English) => format!("{file}: {reason}"),
            (Error::BadTranslation { file, reason }, French) => format!("{file} : {reason}"),
            (Error::DiskFull { needed, available, .. }, English) => {
                format!("The disk of the game needs {} and has {}.", self.size(*needed), self.size(*available))
            }
            (Error::DiskFull { needed, available, .. }, French) => {
                format!("Il faut {} sur le disque du jeu, et il reste {}.", self.size(*needed), self.size(*available))
            }
            (Error::BackupMissing(_), English) => {
                "The copy of the original files is gone. Verify the game files in Steam to get them back.".into()
            }
            (Error::BackupMissing(_), French) => {
                "La copie des fichiers d’origine a disparu. Vérifiez les fichiers du jeu dans Steam pour les retrouver."
                    .into()
            }
            (Error::FolderNotEmpty(path), English) => format!("This folder is not empty: {}", shown(path)),
            (Error::FolderNotEmpty(path), French) => format!("Ce dossier n’est pas vide : {}", shown(path)),
            (Error::Cancelled, English) => "Cancelled".into(),
            (Error::Cancelled, French) => "Annulé".into(),
        }
    }

    pub fn problem(self, kind: &ProblemKind) -> String {
        match (kind, self) {
            (ProblemKind::NotUtf8, English) => "This file is not in UTF-8. Save it in this encoding.".into(),
            (ProblemKind::NotUtf8, French) => "Ce fichier n’est pas en UTF-8. Enregistrez-le dans cet encodage.".into(),
            (ProblemKind::Syntax(mistake), _) => self.mistake(*mistake).into(),
            (ProblemKind::UnknownFile, English) => "The game has no file of this name.".into(),
            (ProblemKind::UnknownFile, French) => "Le jeu n’a aucun fichier de ce nom.".into(),
            (ProblemKind::UnknownText, English) => {
                "The game does not have this text: its msgid or its msgctxt has changed.".into()
            }
            (ProblemKind::UnknownText, French) => "Le jeu n’a pas ce texte : son msgid ou son msgctxt a changé.".into(),
            (ProblemKind::OpenBrace, English) => "A { is never closed. Write {{ to show one.".into(),
            (ProblemKind::OpenBrace, French) => "Un { n’est jamais fermé. Écrivez {{ pour en afficher un.".into(),
            (ProblemKind::UnknownTag(tag), English) => format!("The tag {{{tag}}} does not exist."),
            (ProblemKind::UnknownTag(tag), French) => format!("La balise {{{tag}}} n’existe pas."),
            (ProblemKind::UnpairedTag(tag), English) => {
                format!("The tag {{{tag}}} has no counterpart, or is inside another one.")
            }
            (ProblemKind::UnpairedTag(tag), French) => {
                format!("La balise {{{tag}}} n’a pas sa paire, ou se trouve dans une autre.")
            }
            (ProblemKind::Links(count), English) => {
                format!("The original has {count} {{link}}…{{/link}}: keep them all.")
            }
            (ProblemKind::Links(count), French) => {
                format!("L’original a {count} {{link}}…{{/link}} : gardez-les tous.")
            }
            (ProblemKind::BoardTooLong { lines, room }, English) => {
                format!("This message takes {lines} lines and has room for {room}.")
            }
            (ProblemKind::BoardTooLong { lines, room }, French) => {
                format!("Ce message prend {lines} lignes et n’en a que {room}.")
            }
            (ProblemKind::DialogueTooLong { lines, room }, English) => {
                format!("This text takes {lines} lines, and the dialogue box has {room}.")
            }
            (ProblemKind::DialogueTooLong { lines, room }, French) => {
                format!("Ce texte prend {lines} lignes, et la boîte de dialogue en a {room}.")
            }
            (ProblemKind::PageTooLong(percent), English) => {
                format!("This page is {percent}% longer than the longest one of the game.")
            }
            (ProblemKind::PageTooLong(percent), French) => {
                format!("Cette page est plus longue de {percent} % que la plus longue du jeu.")
            }
            (ProblemKind::MissingCharacter(c), English) => {
                format!("The font has no “{c}”. Add a font file to the translation.")
            }
            (ProblemKind::MissingCharacter(c), French) => {
                format!("La police n’a pas de « {c} ». Ajoutez un fichier de police à la traduction.")
            }
            (ProblemKind::BadPicture(reason), English) => format!("This picture cannot be read: {reason}"),
            (ProblemKind::BadPicture(reason), French) => format!("Cette image est illisible : {reason}"),
            (ProblemKind::PictureSize(official, own), English) => {
                format!("This picture is {} × {}, the original is {} × {}.", own.0, own.1, official.0, official.1)
            }
            (ProblemKind::PictureSize(official, own), French) => {
                format!("Cette image fait {} × {}, l’originale {} × {}.", own.0, own.1, official.0, official.1)
            }
            (ProblemKind::PictureChanged(name), English) => {
                format!("The game has another version of the picture {name}. The official one is kept.")
            }
            (ProblemKind::PictureChanged(name), French) => {
                format!("Le jeu a une autre version de l’image {name}. L’officielle est gardée.")
            }
            (ProblemKind::WordsTooLong(percent), English) => {
                format!("These words are {percent}% too long: the letters get very small.")
            }
            (ProblemKind::WordsTooLong(percent), French) => {
                format!("Ces mots sont trop longs de {percent} % : les lettres deviennent très petites.")
            }
            (ProblemKind::BadFont, English) => "This font cannot be read. Use a TTF or OTF file.".into(),
            (ProblemKind::BadFont, French) => "Cette police est illisible. Utilisez un fichier TTF ou OTF.".into(),
        }
    }

    fn mistake(self, mistake: Mistake) -> &'static str {
        match (mistake, self) {
            (Mistake::Keyword, English) => {
                "The file is ignored: this line starts with something else than msgid, msgstr, msgctxt or #."
            }
            (Mistake::Keyword, French) => {
                "Le fichier est ignoré : cette ligne commence par autre chose que msgid, msgstr, msgctxt ou #."
            }
            (Mistake::Quotes, English) => {
                "The file is ignored: this line lacks a quote, or has a \" without \\ before it."
            }
            (Mistake::Quotes, French) => {
                "Le fichier est ignoré : il manque un guillemet à cette ligne, ou un \\ devant un \"."
            }
            (Mistake::Orphan, English) => "The file is ignored: this line comes before any msgid.",
            (Mistake::Orphan, French) => "Le fichier est ignoré : cette ligne vient avant tout msgid.",
        }
    }

    /// The problems as text, one per line, for the translators to share.
    pub fn problem_list(self, problems: &[Problem]) -> String {
        let line = |problem: &Problem| format!("{}: {}\n", place(problem), self.problem(&problem.kind));
        problems.iter().map(line).collect()
    }
}

/// A language in its own words, or its code if it is not a common one.
pub fn own_name(code: &str) -> &str {
    let common = [
        ("ar", "العربية"),
        ("cs", "Čeština"),
        ("de", "Deutsch"),
        ("el", "Ελληνικά"),
        ("en", "English"),
        ("es", "Español"),
        ("es-419", "Español (Latinoamérica)"),
        ("fi", "Suomi"),
        ("fr", "Français"),
        ("hu", "Magyar"),
        ("id", "Bahasa Indonesia"),
        ("it", "Italiano"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("nl", "Nederlands"),
        ("pl", "Polski"),
        ("pt", "Português"),
        ("pt-br", "Português (Brasil)"),
        ("ro", "Română"),
        ("ru", "Русский"),
        ("sv", "Svenska"),
        ("th", "ไทย"),
        ("tr", "Türkçe"),
        ("uk", "Українська"),
        ("vi", "Tiếng Việt"),
        ("zh", "中文"),
    ];
    let wanted = code.replace('_', "-").to_lowercase();
    common.into_iter().find(|(known, _)| *known == wanted).map_or(code, |(_, name)| name)
}

/// File and line of a problem.
pub fn place(problem: &Problem) -> String {
    if problem.line == 0 { problem.file.clone() } else { format!("{}:{}", problem.file, problem.line) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_do_not_flatter() {
        assert_eq!(
            [0.0, 0.001, 0.5, 0.9999, 1.0].map(|share| English.percent(share)),
            ["0%", "<1%", "50%", "99%", "100%"]
        );
        assert_eq!(French.percent(0.57), "57\u{A0}%");
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(English.size(204_800_000), "204.8\u{A0}MB");
        assert_eq!(French.size(1_500_000_000), "1,5\u{A0}Go");
    }
}
