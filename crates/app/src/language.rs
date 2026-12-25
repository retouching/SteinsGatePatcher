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
    more: "More", "Plus";
    pictures: "Pictures", "Images";
    copy_list: "Copy the list", "Copier la liste";
    edit: "Edit", "Modifier";
    edit_help: "Extract the .zip file first, then add its folder.",
        "Décompressez d’abord le fichier .zip, puis ajoutez son dossier.";
    new_translation: "New translation…", "Nouvelle traduction…";
    opening: "Opening", "Ouverture";
    studio: "Studio", "Studio";

    leave: "Back to the translations", "Retour aux traductions";
    saved: "Saved", "Enregistré";
    saving: "Saving…", "Enregistrement…";
    share: "Share", "Partager";
    search: "Search the whole game", "Chercher dans tout le jeu";
    clear: "Clear", "Effacer";
    files: "All the texts", "Tous les textes";
    all: "All", "Tout";
    to_do: "To do", "À traduire";
    to_review: "To review", "À revoir";
    with_problems: "Problems", "Problèmes";
    nothing_found: "No text has these words.", "Aucun texte ne contient ces mots.";
    nothing_to_do: "Everything is translated here.", "Tout est traduit ici.";
    nothing_to_review: "Nothing to review here.", "Rien à revoir ici.";
    no_problem: "No problem here.", "Aucun problème ici.";
    official: "Original", "Original";
    translation: "Translation", "Traduction";
    former: "The game used to say:", "Avant, le jeu disait :";
    next: "Next", "Suivant";
    next_help: "Enter. Shift + Enter breaks the line.", "Entrée. Maj + Entrée passe à la ligne.";
    copy_original: "Copy the original", "Copier l’original";
    insert_tag: "Insert this tag", "Insérer cette balise";
    to_review_help: "The game keeps the original until you are done with this text.",
        "Le jeu garde l’original tant que ce texte est à revoir.";
    enlarge: "Enlarge the screen", "Agrandir l’écran";
    reduce: "Reduce the screen", "Réduire l’écran";
    texts: "Texts", "Textes";

    search_picture: "Search a picture", "Chercher une image";
    with_words: "With words", "Avec du texte";
    replaced: "Replaced", "Remplacées";
    all_pictures: "All", "Toutes";
    no_picture: "No picture has this name.", "Aucune image n’a ce nom.";
    nothing_replaced: "No picture is replaced yet.", "Aucune image n’est encore remplacée.";
    has_words: "Has words", "Contient du texte";
    is_replaced: "Replaced", "Remplacée";
    to_look_at: "To look at", "À vérifier";
    replaced_help: "Your picture takes the place of this one.", "Votre image prend la place de celle-ci.";
    without_words: "This picture has no words to translate. You can put your own in its place.",
        "Cette image n’a pas de texte à traduire. Vous pouvez mettre la vôtre à sa place.";
    replace_picture: "Replace with a PNG…", "Remplacer par un PNG…";
    save_picture: "Save as a PNG", "Enregistrer en PNG";
    save_picture_help: "Goes in the “originals” folder of the translation, to draw over it.",
        "Va dans le dossier « originals » de la traduction, pour dessiner par-dessus.";
    restore_picture: "Back to the original", "Revenir à l’originale";

    export_zip: "Export as a .zip…", "Exporter en .zip…";
    details: "Details…", "Fiche de la traduction…";
    details_title: "Details", "Fiche de la traduction";
    notes: "Notes…", "Notes…";
    notes_title: "Notes", "Notes";
    notes_help: "Names, tone, words to keep the same. Players never see them, and agents read them first.",
        "Noms, ton, mots à garder identiques. Les joueurs ne les voient pas, et les agents les lisent en premier.";
    with_an_agent: "Translate with an agent…", "Traduire avec un agent…";
    agent_title: "Translate with an agent", "Traduire avec un agent";
    agent_help: "An agent such as Claude Code can use the studio by itself. It reads the scenes, writes the lines and looks at the screen to check them. What it writes shows here as it goes.",
        "Un agent comme Claude Code peut se servir du studio tout seul. Il lit les scènes, écrit les répliques et regarde l’écran pour les vérifier. Ce qu’il écrit apparaît ici au fur et à mesure.";
    for_claude_code: "Command for Claude Code", "Commande pour Claude Code";
    for_other_agents: "Settings for the others (MCP)", "Réglages pour les autres (MCP)";
    copy: "Copy", "Copier";
    save: "Save", "Enregistrer";
    new_title: "New translation", "Nouvelle traduction";
    new_help: "The program puts every text of the game in a new folder, ready to translate.",
        "Le programme met tous les textes du jeu dans un nouveau dossier, prêts à traduire.";
    choose_place: "Choose where to put it…", "Choisir où la mettre…";
    name_of_it: "Name", "Nom";
    name_hint: "STEINS;GATE in Esperanto", "STEINS;GATE en espéranto";
    language_of_it: "Language", "Langue";
    common_languages: "Common languages", "Langues courantes";
    version_of_it: "Version", "Version";
    authors: "Authors", "Auteurs";
    website: "Website", "Site web";
    description: "Description", "Description";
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
            Choice::NewTranslation => self.choose_place(),
            Choice::Export => self.export_zip(),
            Choice::Picture => self.replace_picture(),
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

    /// A file was written: only its name and its folder are of interest.
    pub fn written(self, path: &Path) -> String {
        let folder = path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match self {
            English => format!("{name} is in the folder {folder}."),
            French => format!("{name} est dans le dossier {folder}."),
        }
    }

    pub fn texts_found(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 text found".into(),
            (English, _) => format!("{count} texts found"),
            (French, 0 | 1) => format!("{count} texte trouvé"),
            (French, _) => format!("{count} textes trouvés"),
        }
    }

    /// A file of texts. The scenes keep the name that the game gives them.
    pub fn file(self, name: &str) -> String {
        let known = match (name, self) {
            ("names", English) => "Characters",
            ("names", French) => "Personnages",
            ("tips", English) => "Glossary",
            ("tips", French) => "Glossaire",
            ("phone/mails", _) => "Mails",
            ("phone/boards", English) => "Message boards",
            ("phone/boards", French) => "Forums",
            ("interface", _) => "Interface",
            ("pictures", English) => "Words in pictures",
            ("pictures", French) => "Mots des images",
            _ => name.rsplit('/').next().unwrap_or(name),
        };
        known.to_owned()
    }

    /// What tells a text from the others of its file: `98 title`, or the screen where a picture is.
    pub fn context(self, context: &str) -> String {
        let name = |name: &str| {
            let known = CONTEXTS.iter().find(|(known, ..)| *known == name);
            known.map_or(name, |&(_, english, french)| if self == English { english } else { french }).to_owned()
        };
        match (&context.split(' ').collect::<Vec<_>>()[..], self) {
            (["page", page, "line", line], English) => format!("Page {page}, line {line}"),
            (["page", page, "line", line], French) => format!("Page {page}, ligne {line}"),
            ([number, word, page], _) if is_number(number) => format!("{} {number}, page {page}", name(word)),
            ([number, word], _) if is_number(number) => format!("{} {number}", name(word)),
            _ => name(context),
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
            (ProblemKind::UnclosedTag(tag), English) => format!("{{/{tag}}} is missing after {{{tag}}}."),
            (ProblemKind::UnclosedTag(tag), French) => format!("Il manque {{/{tag}}} après {{{tag}}}."),
            (ProblemKind::UnopenedTag(tag), English) => format!("{{{tag}}} is missing before {{/{tag}}}."),
            (ProblemKind::UnopenedTag(tag), French) => format!("Il manque {{{tag}}} avant {{/{tag}}}."),
            (ProblemKind::NestedTag(outer, inner), English) => {
                format!("{{{inner}}} is inside {{{outer}}}. Write {{/{outer}}} before it.")
            }
            (ProblemKind::NestedTag(outer, inner), French) => {
                format!("{{{inner}}} est dans {{{outer}}}. Écrivez {{/{outer}}} avant.")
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

/// The names that the files of texts use to tell their texts apart.
const CONTEXTS: [(&str, &str, &str); 20] = [
    ("category", "Category", "Catégorie"),
    ("title", "Title", "Titre"),
    ("reading", "Reading", "Prononciation"),
    ("text", "Text", "Texte"),
    ("subject", "Subject", "Objet"),
    ("contact", "Contact", "Contact"),
    ("Title screen", "Title screen", "Écran titre"),
    ("Save screen", "Save screen", "Sauvegarde"),
    ("Load screen", "Load screen", "Chargement"),
    ("Quick load screen", "Quick load screen", "Chargement rapide"),
    ("Menu and key guide", "Menu and key guide", "Menu et touches"),
    ("Chapter list", "Chapter list", "Liste des chapitres"),
    ("Picture gallery", "Picture gallery", "Galerie d’images"),
    ("Movie gallery", "Movie gallery", "Galerie de vidéos"),
    ("Music player", "Music player", "Musiques"),
    ("Glossary", "Glossary", "Glossaire"),
    ("Backlog", "Backlog", "Historique"),
    ("Phone", "Phone", "Téléphone"),
    ("Help, keyboard and mouse", "Help, keyboard and mouse", "Aide, clavier et souris"),
    ("Help, controller", "Help, controller", "Aide, manette"),
];

/// The languages that most translations are in, in their own words. Arabic and Thai are not there: the
/// game writes the letters one by one, from left to right.
pub const COMMON: [(&str, &str); 24] = [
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
    ("pt-BR", "Português (Brasil)"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("sv", "Svenska"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh", "中文"),
];

/// A language in its own words, or its code if it is not a common one.
pub fn own_name(code: &str) -> &str {
    let wanted = code.replace('_', "-");
    COMMON.into_iter().find(|(known, _)| known.eq_ignore_ascii_case(&wanted)).map_or(code, |(_, name)| name)
}

/// Title of a chapter, from the name of its folder: `01-time-travel-paranoia`.
pub fn chapter(folder: &str) -> String {
    let (number, words) = folder.split_once('-').unwrap_or(("", folder));
    let word = |(at, word): (usize, &str)| {
        let mut letters = word.chars();
        match letters.next() {
            Some(first) if at == 0 || !matches!(word, "in" | "the" | "of") => {
                first.to_uppercase().chain(letters).collect()
            }
            _ => word.to_owned(),
        }
    };
    let title = words.split('-').enumerate().map(word).collect::<Vec<_>>().join(" ");
    match number.parse::<usize>() {
        Ok(number) if number > 0 => format!("{number}. {title}"),
        _ => title,
    }
}

fn is_number(text: &str) -> bool {
    text.parse::<u32>().is_ok()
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
    fn chapters_have_their_title() {
        assert_eq!(chapter("00-prologue"), "Prologue");
        assert_eq!(chapter("01-time-travel-paranoia"), "1. Time Travel Paranoia");
        assert_eq!(chapter("11-open-the-steins-gate"), "11. Open the Steins Gate");
        assert_eq!(chapter("other"), "Other");
    }

    #[test]
    fn contexts_are_words() {
        let names = ["98 title", "98 text 2", "subject", "page 9 line 62", "Options", "Title screen"];
        let french = names.map(|name| French.context(name));
        assert_eq!(french, ["Titre 98", "Texte 98, page 2", "Objet", "Page 9, ligne 62", "Options", "Écran titre"]);
        let english = names.map(|name| English.context(name));
        assert_eq!(english, ["Title 98", "Text 98, page 2", "Subject", "Page 9, line 62", "Options", "Title screen"]);
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(English.size(204_800_000), "204.8\u{A0}MB");
        assert_eq!(French.size(1_500_000_000), "1,5\u{A0}Go");
    }
}
