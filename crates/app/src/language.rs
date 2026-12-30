//! Every text of the window, in English and in French.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sgp_engine::{Edition, Error, MenuKind, Mistake, Problem, ProblemKind, Section, is_held, videos};

use crate::card::Silence;
use crate::system::Choice;
use crate::update::{Failure, Release, Update};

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

        #[cfg(test)]
        pub const TEXTS: &[[&str; 2]] = &[$([$english, $french]),*];
    };
}

texts! {
    original: "Original version", "Version originale";
    nothing_installed: "No translation installed", "Aucune traduction installée";
    incomplete: "Incomplete installation", "Installation incomplète";
    is_incomplete: "Incomplete", "Incomplète";
    incomplete_help: "Steam replaced some of the files, or an installation was cut short. Reinstall the translation, or restore the original.",
        "Steam a remplacé des fichiers, ou une installation a été coupée. Réinstallez la traduction ou remettez la version originale.";
    restore: "Restore the original", "Remettre la version originale";

    where_is_the_game: "Where is STEINS;GATE?", "Où est STEINS;GATE ?";
    where_help: "It was not found in your Steam libraries. Choose the folder that contains Game.exe.",
        "Il n’a pas été trouvé dans vos bibliothèques Steam. Choisissez le dossier qui contient Game.exe.";
    where_help_drop: "It was not found in your Steam libraries. Choose the folder that contains Game.exe, or drop it here.",
        "Il n’a pas été trouvé dans vos bibliothèques Steam. Choisissez le dossier qui contient Game.exe, ou déposez-le ici.";
    drop_the_game: "Drop the game folder here", "Déposez le dossier du jeu ici";
    drop_the_game_help: "The one that contains Game.exe.", "Celui qui contient Game.exe.";
    game: "Game", "Jeu";
    change: "Change…", "Changer…";
    change_game: "Change the game folder…", "Changer le dossier du jeu…";
    choose_game: "Choose the game folder…", "Choisir le dossier du jeu…";

    translations: "Translations", "Traductions";
    add: "Add", "Ajouter";
    add_first: "Add a translation", "Ajoutez une traduction";
    add_help: "SteinsGatePatcher comes without any. Download one, then choose its\u{a0}.sgpatch file.",
        "SteinsGatePatcher n’en contient aucune. Téléchargez-en\u{a0}une, puis choisissez son fichier\u{a0}.sgpatch.";
    add_help_drop: "SteinsGatePatcher comes without any. Download one, then drop its\u{a0}.sgpatch file here.",
        "SteinsGatePatcher n’en contient aucune. Téléchargez-en\u{a0}une, puis déposez ici son fichier\u{a0}.sgpatch.";
    drop_here: "Drop the translation here", "Déposez la traduction ici";
    drop_help: "Its .sgpatch file.", "Son fichier .sgpatch.";
    choose_translation: "Choose a .sgpatch file…", "Choisir un fichier .sgpatch…";
    choose_folder: "Choose a translation folder…", "Choisir un dossier de traduction…";
    a_draft: "draft", "brouillon";
    unreadable: "Unreadable", "Illisible";
    not_found: "Not found", "Introuvable";
    no_window: "The window cannot open. Install the latest driver of your graphics card, then try again.",
        "La fenêtre ne peut pas s’ouvrir. Installez le dernier pilote de votre carte graphique, puis réessayez.";
    no_game_for_a_command: "STEINS;GATE was not found in your Steam libraries. Open the window of SteinsGatePatcher to choose its folder, then try again.",
        "STEINS;GATE n’a pas été trouvé dans vos bibliothèques Steam. Ouvrez la fenêtre de SteinsGatePatcher pour choisir son dossier, puis réessayez.";
    no_game_to_check: "The file is ready. STEINS;GATE was not found, so the texts were not checked.",
        "Le fichier est prêt. STEINS;GATE n’a pas été trouvé, donc les textes n’ont pas été vérifiés.";
    unreadable_texts: "The .sgpatch file was not made. Repair these files first:",
        "Le fichier .sgpatch n’a pas été créé. Corrigez d’abord ces fichiers\u{a0}:";
    packing: "Making the file for the players", "Création du fichier pour les joueurs";
    checking_with_the_game: "Checking with the texts of the game", "Vérification avec les textes du jeu";
    installing_in_the_game: "Installing in the game", "Installation dans le jeu";
    several_translations: "There are several translations there. Choose one of them:",
        "Il y a plusieurs traductions ici. Choisissez-en une\u{a0}:";
    already_packed: "This translation is already in a file. Give its folder.", "Cette traduction est déjà dans un fichier. Donnez son dossier.";
    wrong_extension: "The name of the file must end with .sgpatch.", "Le nom du fichier doit finir par .sgpatch.";
    too_recent: "Update the program", "Mettez le programme à jour";
    update_the_program: "Update SteinsGatePatcher…", "Mettre SteinsGatePatcher à jour…";
    installed: "Installed", "Installée";

    install: "Install", "Installer";
    install_again: "Reinstall", "Réinstaller";
    update: "Update", "Mettre à jour";
    cancel: "Cancel", "Annuler";
    close: "Close", "Fermer";
    wait: "Wait until the work is done.", "Attendez la fin de l’opération.";
    installing: "Installing", "Installation";
    is_installing: "Installing…", "Installation…";
    restoring: "Restoring", "Remise en place";
    checking: "Checking…", "Vérification…";
    nothing_translated: "Nothing is translated yet.", "Rien n’est encore traduit.";
    all_to_review: "All that is translated is still to review. The game only gets accepted texts.",
        "Tout ce qui est traduit est encore à revoir. Seuls les textes acceptés vont dans le jeu.";
    all_is_wrong: "What is accepted has a problem, and the game keeps the original: repair it first.",
        "Les textes acceptés ont un problème, et le jeu garde l’original : corrigez-les d’abord.";
    is_installed: "Translation installed", "Traduction installée";
    is_installed_help: "Start the game from Steam. El Psy Kongroo.", "Lancez le jeu depuis Steam. El Psy Kongroo.";
    crashed: "SteinsGatePatcher ran into a bug", "SteinsGatePatcher a rencontré un bug";
    crashed_help: "The operation stopped. Press F5 to look at the game again.",
        "L’opération s’est arrêtée. Appuyez sur F5 pour examiner le jeu à nouveau.";
    no_chooser: "The file chooser does not open", "Le sélecteur de fichiers ne s’ouvre pas";
    no_chooser_help: "A program to choose files is missing. Install zenity or xdg-desktop-portal-gtk, then try again.",
        "Il manque un programme pour choisir les fichiers. Installez zenity ou xdg-desktop-portal-gtk, puis réessayez.";
    already_open: "SteinsGatePatcher is already open", "SteinsGatePatcher est déjà ouvert";
    already_open_help: "Use the other window. Once it is closed, this one takes over.",
        "Utilisez l’autre fenêtre. Une fois qu’elle est fermée, celle-ci prend le relais.";
    given_to_the_other: "The translation is in the list of the other window. Once it is closed, this one takes over.",
        "La traduction est dans la liste de l’autre fenêtre. Une fois qu’elle est fermée, celle-ci prend le relais.";
    open_folder: "Open the folder", "Ouvrir le dossier";
    forget: "Remove from the list", "Retirer de la liste";
    more: "More", "Plus";
    more_actions: "More actions", "Plus d’actions";
    window_language: "Language of the window", "Langue de la fenêtre";
    about: "About", "À propos";
    about_help: "© 2026 retouching. You can copy, change and share this program under its license, the GNU AGPL version 3. It comes without any warranty.",
        "© 2026 retouching. Vous pouvez copier, modifier et partager ce programme selon sa licence, la GNU AGPL version 3. Il est fourni sans aucune garantie.";
    zoom_help: "Ctrl\u{a0}+\u{a0}+ makes everything larger, Ctrl\u{a0}+\u{a0}− smaller. Ctrl\u{a0}+\u{a0}0 goes back to the usual size.",
        "Ctrl\u{a0}+\u{a0}+ agrandit tout, Ctrl\u{a0}+\u{a0}− réduit tout. Ctrl\u{a0}+\u{a0}0 revient à la taille habituelle.";
    source_code: "Source code", "Code source";
    new_version: "New version", "Nouvelle version";
    what_is_new: "What’s new", "Nouveautés";
    look_for_updates: "Look for a new version", "Chercher une nouvelle version";
    follow_the_updates: "Look for new versions when the program opens", "Chercher les nouvelles versions à l’ouverture";
    update_and_relaunch: "Update and relaunch", "Mettre à jour et relancer";
    relaunch: "Relaunch", "Relancer";
    downloading: "Downloading", "Téléchargement";
    download_page: "Download page", "Page de téléchargement";
    licenses: "Licenses", "Licences";
    back: "Back", "Retour";
    fonts: "Fonts", "Polices";
    libraries: "Libraries", "Bibliothèques";
    pictures: "Pictures", "Images";
    videos: "Videos", "Vidéos";
    problems_help: "This list is for the author of the translation. You can play anyway.",
        "Cette liste est pour l’auteur de la traduction. Vous pouvez jouer quand même.";
    copy_list: "Copy the list", "Copier la liste";
    list_copied: "List copied", "Liste copiée";
    edit: "Edit the texts", "Modifier les textes";
    other_language: "Your game is in another language", "Votre jeu est dans une autre langue";
    go_on: "Continue", "Continuer";
    text_of_the_videos: "The text in the videos", "Le texte dans les vidéos";
    burned_in_the_videos: "Burned into the videos", "Incrusté dans les vidéos";
    burned_in_the_videos_help: "Sharp, and on time to the frame. The installation can take several minutes. It keeps a copy of the original videos: up to 3.5 GB more on the disk.",
        "Net, et calé à l’image près. L’installation peut prendre plusieurs minutes. Elle garde une copie des vidéos d’origine : jusqu’à 3,5 Go de plus sur le disque.";
    shown_by_the_game: "Shown by the game", "Affiché par le jeu";
    shown_by_the_game_help: "Quick to install, and the videos do not change. The text is less sharp, and moves less smoothly.",
        "Installation rapide, et les vidéos ne changent pas. Le texte est moins net, et bouge de façon moins fluide.";
    other_draft: "You already have a draft", "Vous avez déjà un brouillon";
    open_draft: "Open my draft", "Ouvrir mon brouillon";
    start_from_file: "Start from the file", "Partir du fichier";
    new_translation: "Start a translation…", "Commencer une traduction…";
    opening: "Opening", "Ouverture";
    studio: "Studio", "Studio";

    leave: "Back to the translations", "Retour aux traductions";
    saved: "Saved", "Enregistré";
    saved_with_the_name: "Saved with the former name", "Enregistré avec l’ancien nom";
    saved_with_the_language: "Saved with the former language", "Enregistré avec l’ancienne langue";
    saved_with_the_version: "Saved with the former version", "Enregistré avec l’ancienne version";
    saving: "Saving…", "Enregistrement…";
    not_saved: "Not saved", "Non enregistré";
    not_saved_title: "Your last changes are not saved", "Vos derniers changements ne sont pas enregistrés";
    try_again: "Try again", "Réessayer";
    quit_anyway: "Quit without saving", "Quitter sans enregistrer";
    back_to_the_studio: "Back to the studio", "Revenir au studio";
    export: "Export…", "Exporter…";
    search: "Search the whole game", "Chercher dans tout le jeu";
    search_keys: "Ctrl\u{a0}+\u{a0}F", "Ctrl\u{a0}+\u{a0}F";
    clear: "Clear", "Effacer";
    shown_texts: "Texts to show", "Textes à afficher";
    found_texts: "Texts found", "Textes trouvés";
    all: "All", "Tout";
    to_do: "To do", "À faire";
    to_review: "To review", "À revoir";
    with_problems: "Problems", "Problèmes";
    nothing_found: "No text has these words.", "Aucun texte ne contient ces mots.";
    look_in_all: "Search all texts", "Chercher dans tous les textes";
    nothing_to_do: "Nothing left to translate here.", "Plus rien à traduire ici.";
    nothing_to_review: "Nothing to review here.", "Rien à revoir ici.";
    no_problem: "No problem here.", "Aucun problème ici.";
    go_there: "Go to the first one", "Aller au premier";
    official: "Original", "Original";
    translation: "Translation", "Traduction";
    an_address: "An address stays as it is: start from the original.",
        "Une adresse reste telle quelle\u{a0}: partez de l’original.";
    former: "The game used to say:", "Avant, le jeu disait :";
    next: "Next", "Suivant";
    next_help: "Enter or Ctrl\u{a0}+\u{a0}↓\nCtrl\u{a0}+\u{a0}↑: previous text\nShift\u{a0}+\u{a0}Enter: new line",
        "Entrée ou Ctrl\u{a0}+\u{a0}↓\nCtrl\u{a0}+\u{a0}↑\u{a0}: texte précédent\nMaj\u{a0}+\u{a0}Entrée\u{a0}: nouvelle ligne";
    last_text: "This is the last text.", "C’est le dernier texte.";
    last_kept: "No text of this filter after this one.", "Aucun texte de ce filtre après celui-ci.";
    last_found: "No text found after this one.", "Aucun texte trouvé après celui-ci.";
    copy_original: "Start from the original", "Partir de l’original";
    copy_original_help: "Replaces what you wrote with the original, for you to change. Ctrl\u{a0}+\u{a0}Z goes back.",
        "Remplace ce que vous avez écrit par l’original, à vous de le modifier. Ctrl\u{a0}+\u{a0}Z revient en arrière.";
    insert_tag: "Insert this tag", "Insérer cette balise";
    insert: "Insert", "Insérer";
    tags: "Insert a tag", "Insérer une balise";
    more_tags: "Other tags", "Autres balises";
    to_review_help: "The game keeps the original as long as this text is to review. Ctrl\u{a0}+\u{a0}Enter accepts it and goes to the next one.",
        "Le jeu garde l’original tant que ce texte est à revoir. Ctrl\u{a0}+\u{a0}Entrée l’accepte et passe au suivant.";
    accept_help: "The game keeps the original as long as this text is to review. A click accepts it.",
        "Le jeu garde l’original tant que ce texte est à revoir. Un clic l’accepte.";
    write_first: "Write a translation first.", "Écrivez d’abord une traduction.";
    unreadable_file: "Unreadable file", "Fichier illisible";
    unreadable_file_help: "Repair it in a text editor. The studio will read it again.",
        "Réparez-le dans un éditeur de texte. Le studio le relira.";
    on_screen: "On screen", "À l’écran";
    game_font: "Game font", "Police du jeu";
    enlarge: "Enlarge the screen", "Agrandir l’écran";
    reduce: "Reduce (Esc)", "Réduire (Échap)";
    large_help: "Ctrl\u{a0}+\u{a0}↓ or ↑: next or previous text", "Ctrl\u{a0}+\u{a0}↓ ou ↑\u{a0}: texte suivant ou précédent";
    screen: "Screen", "Écran";
    text: "Text", "Texte";
    previous_screen: "Previous screen", "Écran précédent";
    next_screen: "Next screen", "Écran suivant";

    search_picture: "Find a picture", "Chercher une image";
    with_words: "With text", "Avec du texte";
    replaced: "Replaced", "Remplacées";
    all_pictures: "All", "Toutes";
    shown_pictures: "Pictures to show", "Images à afficher";
    list_of_pictures: "List of pictures", "Liste des images";
    no_picture: "No picture has this name.", "Aucune image n’a ce nom.";
    look_in_all_pictures: "Search all pictures", "Chercher partout";

    search_video: "Find a video", "Chercher une vidéo";
    all_videos: "All", "Toutes";
    with_lines: "With lines", "Avec des lignes";
    shown_videos: "Videos to show", "Vidéos à afficher";
    list_of_videos: "List of videos", "Liste des vidéos";
    no_video: "No video here.", "Aucune vidéo ici.";
    look_in_all_videos: "Search all videos", "Chercher partout";
    missing_video: "missing", "manquante";
    damaged_video: "unreadable", "illisible";

    play: "Play", "Lecture";
    pause: "Pause", "Pause";
    play_help: "Space, or Ctrl\u{a0}+\u{a0}Space in a text.", "Espace, ou Ctrl\u{a0}+\u{a0}Espace dans un texte.";
    previous_image: "Previous image", "Image précédente";
    previous_image_help: "Alt\u{a0}+\u{a0}←. With Shift, 5 seconds.", "Alt\u{a0}+\u{a0}←. Avec Maj, 5 secondes.";
    next_image: "Next image", "Image suivante";
    next_image_help: "Alt\u{a0}+\u{a0}→. With Shift, 5 seconds.", "Alt\u{a0}+\u{a0}→. Avec Maj, 5 secondes.";
    place_in_the_video: "Place in the video", "Position dans la vidéo";
    how_it_shows: "Display and speed", "Affichage et vitesse";
    volume: "Volume", "Volume";
    audio_output: "Audio output", "Sortie audio";
    usual_output: "Default", "Par défaut";
    unplugged: "unplugged", "débranchée";
    is_elsewhere: "The chosen audio output is unplugged. The sound goes to the default one.",
        "La sortie audio choisie est débranchée. Le son passe par celle par défaut.";
    damaged_images: "Some images of this video are damaged.", "Des images de cette vidéo sont abîmées.";
    my_texts: "My texts", "Mes textes";
    lines: "Lines of the video", "Lignes de la vidéo";
    shown_lines: "Lines to show", "Lignes à afficher";
    all_lines: "All", "Toutes";
    no_line: "No line.\nA video can stay as it is.", "Aucune ligne.\nUne vidéo peut rester comme elle est.";
    no_line_here: "No line here.", "Aucune ligne ici.";
    new_line: "New line", "Nouvelle ligne";
    new_line_help: "Starts at the image on the screen.\nA double-click along the sound does the same.",
        "Commence à l’image affichée.\nUn double-clic le long du son fait pareil.";
    sound_of_the_video: "Sound and lines", "Son et lignes";
    write_along_the_sound: "Double-click along the sound to write a line.", "Double-cliquez le long du son pour écrire une ligne.";
    no_sound: "This video has no sound.", "Cette vidéo n’a pas de son.";
    reading_the_sound: "Reading the sound…", "Lecture du son…";
    wave: "Wave", "Onde";
    spectrum: "Spectrogram", "Spectrogramme";
    follow: "Follow the playback", "Suivre la lecture";
    zoom_of_the_sound: "Zoom on the sound", "Zoom du son";
    zoom_of_the_video: "Zoom on the video", "Zoom de la vidéo";
    all_of_the_video: "Show all of the video", "Voir toute la vidéo";
    as_in_the_game: "As in the game", "Comme dans le jeu";
    exact: "On time", "À l’heure";
    too_early: "Early", "En avance";
    too_late: "Late", "En retard";
    shortcuts: "Keyboard shortcuts", "Raccourcis clavier";
    only_a_drawing: "Drawing", "Dessin";
    line_start: "Start", "Début";
    line_start_help: "First image where the line shows", "Première image où la ligne se voit";
    line_end: "End", "Fin";
    line_end_help: "Last image where the line shows", "Dernière image où la ligne se voit";
    count_in: "Count in", "Compter en";
    in_time: "Time", "Temps";
    in_images: "Images", "Images";
    earlier: "One image earlier (↓)", "Une image plus tôt (↓)";
    later: "One image later (↑)", "Une image plus tard (↑)";
    play_again: "Play the line again (F5)", "Rejouer la ligne (F5)";
    line_actions: "More actions on the line", "Autres actions sur la ligne";
    text_of_the_line: "Text of the line", "Texte de la ligne";
    write_the_line: "Write the text of this line", "Écrivez le texte de cette ligne";
    next_line: "Next", "Suivante";
    next_line_help: "Enter or Ctrl\u{a0}+\u{a0}↓\nCtrl\u{a0}+\u{a0}↑: previous line\nShift\u{a0}+\u{a0}Enter: new line in the text",
        "Entrée ou Ctrl\u{a0}+\u{a0}↓\nCtrl\u{a0}+\u{a0}↑\u{a0}: ligne précédente\nMaj\u{a0}+\u{a0}Entrée\u{a0}: retour à la ligne dans le texte";
    last_line: "This is the last line.", "C’est la dernière ligne.";
    line_to_review_help: "The game does not show a line that is to review. Ctrl\u{a0}+\u{a0}Enter accepts it and goes to the next one.",
        "Le jeu ne montre pas une ligne à revoir. Ctrl\u{a0}+\u{a0}Entrée l’accepte et passe à la suivante.";
    mark_to_review: "Mark to review", "Marquer à revoir";
    accept_the_line: "Accept", "Accepter";
    versions: "Versions of the game", "Versions du jeu";
    versions_help: "Show this line to the players who have the game in:",
        "Montrer cette ligne chez les joueurs qui ont le jeu en version\u{a0}:";
    all_versions: "all", "toutes";
    duplicate: "Duplicate", "Dupliquer";
    cut_here: "Cut here", "Couper ici";
    remove_line: "Delete", "Supprimer";
    undo: "Undo", "Annuler";
    redo: "Redo", "Rétablir";
    speed: "Speed", "Vitesse";
    style: "Style", "Style";
    style_help: "Of the words that are chosen in the text, or of all of them.",
        "Des mots choisis dans le texte, ou de tout le texte.";
    size_of_the_letters: "Size", "Taille";
    color: "Color", "Couleur";
    edge: "Outline", "Contour";
    background: "Background", "Fond";
    letters: "Letters", "Lettres";
    bold: "Bold", "Gras";
    italic: "Italic", "Italique";
    fade_in: "Fade in", "Fondu d’entrée";
    fade_out: "Fade out", "Fondu de sortie";
    fade_the_box: "Fade the background too", "Fondre aussi le fond";
    only_the_chosen_words: "Size, color, bold and italic are for the words that are chosen in the text.",
        "Taille, couleur, gras et italique vont aux mots choisis dans le texte.";
    black: "Black", "Noir";
    white: "White", "Blanc";
    none: "None", "Aucun";
    place: "Place", "Place";
    place_help: "Where the text is on the screen, and how it leans.",
        "Où est le texte sur l’écran, et comment il penche.";
    like_the_line_before: "Same as the line before", "Comme la ligne d’avant";
    first_line: "This is the first line.", "C’est la première ligne.";
    same_place: "The line is already at the same place.", "La ligne est déjà à la même place.";
    place_for_all: "Use for the whole video", "Prendre pour toute la vidéo";
    place_for_all_help: "The lines without a {pos} tag all go there.", "Les lignes sans balise {pos} y vont toutes.";
    already_there: "The line is already at the usual place of the video.",
        "La ligne est déjà à la place habituelle de la vidéo.";
    angle: "Angle", "Angle";
    first_angle: "Angle at the start", "Angle au début";
    first_angle_help: "↑ ↓: 1 degree\nWith Shift: 10", "↑ ↓\u{a0}: 1 degré\nAvec Maj\u{a0}: 10";
    last_angle: "Angle at the end", "Angle à la fin";
    last_angle_help: "If it is not the same, the text turns during the line.",
        "S’il est différent, le texte tourne pendant la ligne.";
    draw: "Draw", "Dessin";
    draw_help: "Draws on the video, for example to cover a text of the picture.",
        "Dessine sur la vidéo, par exemple pour couvrir un texte de l’image.";
    tool: "Tool", "Outil";
    choose_a_shape: "Choose", "Choisir";
    choose_a_shape_help: "To move a shape, turn it or change its size.", "Pour déplacer une forme, la tourner ou changer sa taille.";
    rectangle: "Rectangle", "Rectangle";
    rectangle_help: "With Shift: a square.", "Avec Maj\u{a0}: un carré.";
    oval: "Oval", "Ovale";
    oval_help: "With Shift: a circle.", "Avec Maj\u{a0}: un cercle.";
    pen: "Stroke", "Trait";
    pen_help: "Freehand. With Shift: a straight line.", "À main levée. Avec Maj\u{a0}: un trait droit.";
    polygon: "Free shape", "Forme libre";
    polygon_help: "One click for each point. Enter or a double-click closes it.",
        "Un clic par point. Entrée ou un double-clic la ferme.";
    width_of_the_pen: "Width", "Épaisseur";
    opacity: "Opacity", "Opacité";
    dimensions: "Size", "Taille";
    points: "Points", "Points";
    numbers: "Numbers", "Nombres";
    numbers_help: "Place, size and angle of the shape, to the hundredth.\nEach of them can change during the line.",
        "Place, taille et angle de la forme, au centième.\nChacun peut changer pendant la ligne.";
    number_help: "↑ ↓: 1\nWith Shift: 10", "↑ ↓\u{a0}: 1\nAvec Maj\u{a0}: 10";
    written_color: "Written color", "Couleur écrite";
    written_color_help: "In the form #rrggbb.", "Sous la forme #rrvvbb.";
    take_a_color: "Take a color in the video", "Prendre une couleur dans la vidéo";
    take_a_color_help: "Then click it on the picture. Escape cancels.", "Cliquez ensuite dessus dans l’image. Échap annule.";
    take_the_color_of_the_letters: "Take the color of the letters in the video", "Prendre la couleur des lettres dans la vidéo";
    take_the_color_of_the_background: "Take the color of the background in the video",
        "Prendre la couleur du fond dans la vidéo";
    coordinates_of_the_text: "X, Y", "X, Y";
    or_drag_the_text: "Or drag the text on the video.", "Ou faites glisser le texte sur la vidéo.";
    sides_of_the_box: "Edges", "Bords";
    side_of_the_box_help: "↑ ↓: 1\nWith Shift: 10\nEmpty: around the text", "↑ ↓\u{a0}: 1\nAvec Maj\u{a0}: 10\nVide\u{a0}: autour du texte";
    blur: "Blur", "Flou";
    blur_across: "Blur across", "Flou horizontal";
    blur_down: "Blur up and down", "Flou vertical";
    click_a_color: "Click a color in the video.", "Cliquez sur une couleur de la vidéo.";
    drag_to_draw: "Drag on the video to draw.", "Faites glisser la souris sur la vidéo pour dessiner.";
    click_each_point: "Click each point, then Enter.", "Cliquez pour poser chaque point, puis Entrée.";
    click_a_shape: "Click a shape to choose it.", "Cliquez sur une forme pour la choisir.";
    not_at_this_image: "The line does not show at this image.", "La ligne ne se voit pas à cette image.";
    shape_actions: "More actions on the shape", "Autres actions sur la forme";
    add_in_the_middle: "Add in the middle", "Ajouter au milieu";
    shape_up: "Bring forward", "Mettre devant";
    shape_down: "Send backward", "Mettre derrière";
    remove_shape: "Delete", "Supprimer";
    done: "Done", "Terminé";
    done_help: "Enter or Escape", "Entrée ou Échap";
    tracking_on_the_screen: "Tracking on the screen", "Suivi à l’écran";
    follow_a_point: "Track a point", "Suivre un point";
    follow_a_point_help: "The text moves with a point of the video.", "Le texte bouge avec un point de la vidéo.";
    follow_a_surface: "Track a surface", "Suivre une surface";
    follow_a_surface_help: "The text stays on a screen, a sheet or a sign that moves, turns or gets blurred.",
        "Le texte reste posé sur un écran, une feuille ou une pancarte qui bouge, tourne ou devient floue.";
    change_the_point: "Tracked point", "Point suivi";
    change_the_surface: "Tracked surface", "Surface suivie";
    stop_following: "Stop tracking", "Ne plus suivre";
    stop_following_help: "The text stays still again.", "Le texte ne bouge plus.";
    tracking: "Tracking", "Suivi";
    stop: "Stop", "Arrêter";
    stop_help: "Escape", "Échap";
    follow_it: "Track", "Suivre";
    follow_from_here: "Track again", "Reprendre";
    follow_it_help: "Looks for it on the other images of the line, from this one.\nWhat was found between the start and this image stays.",
        "Cherche la suite dans les autres images de la ligne, depuis celle-ci.\nGarde ce qui a été trouvé entre le départ et cette image.";
    search_actions: "More actions on the tracking", "Autres actions sur le suivi";
    only_before: "Track before this image only", "Suivre seulement avant cette image";
    only_after: "Track after this image only", "Suivre seulement après cette image";
    least_sure_image: "Go to the least sure image", "Aller à l’image la moins sûre";
    range_of_the_path: "Use as start and end", "Prendre comme début et fin";
    corners: "Corners", "Coins";
    corners_help: "Place of the corners at this image, to the hundredth.", "Place des coins à cette image, au centième.";
    placed_by_hand: "Placed by hand at this image", "Posés à la main à cette image";
    placed_by_hand_help: "What you correct on other images does not move this one any more.",
        "Ce que vous corrigez à d’autres images ne bouge plus celle-ci.";
    blur_of_the_surface: "Blurred like the video", "Flou comme la vidéo";
    blur_of_the_surface_help: "The text gets blurred when the surface does.", "Le texte devient flou quand la surface l’est.";
    turn_with_the_point: "Turn with the point", "Tourner avec le point";
    turn: "Turn", "Tourner";
    start_of_the_path: "start", "départ";
    corrected: "corrected", "corrigée";
    lost: "lost", "perdue";
    placed_before: "Previous image placed by hand", "Image posée à la main précédente";
    placed_after: "Next image placed by hand", "Image posée à la main suivante";
    no_other_image: "There is none on this side.", "Il n’y en a pas de ce côté.";
    remove_the_correction: "Remove", "Enlever";
    remove_the_correction_help: "Removes what was corrected at this image.", "Enlève la correction de cette image.";
    click_a_point: "Click what the text has to follow: a corner, a letter, a stain.",
        "Cliquez sur ce que le texte doit suivre\u{a0}: un coin, une lettre, une tache.";
    point_in_the_middle: "Point in the middle", "Point au milieu";
    point_in_the_middle_help: "The arrows then move it on the picture.", "Les flèches le déplacent ensuite sur l’image.";
    move_the_point: "The arrows move the circle, by ten pixels with Shift. Enter starts the tracking.",
        "Les flèches déplacent le cercle, de dix pixels avec Maj. Entrée lance le suivi.";
    correct_the_point: "If the circle moves away from the point, click the point again.",
        "Si le cercle s’écarte du point, cliquez de nouveau sur le point.";
    drag_a_surface: "Drag a frame over what the text has to follow: a screen, a sheet, a sign.",
        "Dessinez un cadre sur ce que le texte doit suivre\u{a0}: un écran, une feuille, une pancarte.";
    frame_in_the_middle: "Frame in the middle", "Cadre au milieu";
    frame_in_the_middle_help: "Its corners can then be moved with their numbers.",
        "Ses coins se déplacent ensuite avec leurs nombres.";
    place_the_corners: "Put the corners on the surface, then click Track. You can also put them yourself on another image.",
        "Posez les coins sur la surface, puis cliquez sur Suivre. Vous pouvez aussi les poser vous-même à une autre image.";
    correct_the_surface: "If the frame moves away from the surface, drag a corner.",
        "Si le cadre s’écarte de la surface, faites glisser un coin.";
    search_was_dropped: "What the line tracks has changed. The search has stopped.",
        "Ce que suit la ligne a changé. La recherche s’est arrêtée.";
    nothing_to_follow: "Nothing can be tracked there: it all looks the same. Take a place with edges.",
        "Rien à suivre à cet endroit\u{a0}: tout se ressemble. Prenez un endroit avec des bords.";
    nothing_there: "These corners are not around something of the screen.", "Ces coins n’entourent rien à l’écran.";
    drawing_on_the_screen: "Drawing on the screen", "Dessin à l’écran";
    put_a_key: "Click: the value of this image is set here, and goes little by little to the next one.",
        "Un clic fixe la valeur de cette image. Elle va ensuite peu à peu vers la suivante.";
    take_the_key: "A key is at this image. Click to take it away.", "Un réglage est à cette image. Un clic l’enlève.";
    hold_help: "The value does not move until the next key.", "La valeur ne bouge pas jusqu’au réglage suivant.";
    key_before: "Previous key", "Réglage précédent";
    key_after: "Next key", "Réglage suivant";
    no_other_key: "There is none on this side.", "Il n’y en a pas de ce côté.";
    words_on_the_screen: "Text on the screen", "Texte à l’écran";
    words_on_the_screen_help: "Arrows: 1 pixel. With Shift: 10.", "Flèches\u{a0}: 1 pixel. Avec Maj\u{a0}: 10.";
    nothing_replaced: "No picture is replaced yet.", "Aucune image n’est encore remplacée.";
    is_replaced: "Replaced", "Remplacée";
    is_ignored: "Ignored", "Ignorée";
    replaced_help: "Your picture takes the place of the original.",
        "Votre image prend la place de l’originale.";
    same_words: "If other pictures use these words, they change there too.",
        "Si d’autres images ont ces mots, ils y changent aussi.";
    without_words: "This picture has no words to translate. You can put your own in its place.",
        "Cette image n’a pas de texte à traduire. Vous pouvez mettre la vôtre à sa place.";
    replace_picture: "Replace…", "Remplacer…";
    replace_with: "Replace with a PNG", "Remplacer par un PNG";
    save_picture: "Save as a PNG", "Enregistrer en PNG";
    save_picture_help: "Goes in the “originals” folder of the translation, to draw over it.",
        "Va dans le dossier « originals » de la traduction, pour dessiner par-dessus.";
    restore_picture: "Restore the original", "Remettre l’originale";
    original_is_back: "The original is back.", "L’originale est de retour.";
    put_yours_back: "Put yours back", "Remettre la vôtre";
    another_picture: "Your new picture has taken the place of the former one.", "Votre nouvelle image a pris la place de l’ancienne.";
    put_former_back: "Put the former one back", "Remettre l’ancienne";
    not_put_back: "Your picture could not be put back", "Votre image n’a pas pu être remise";
    only_here: "It is only in this window now.", "Elle n’est plus que dans cette fenêtre.";
    picture_would_be_lost: "If you quit now, your picture is lost.",
        "Si vous quittez maintenant, votre image est perdue.";
    one_picture: "Drop one picture at a time.", "Déposez une seule image à la fois.";
    nothing_to_drop: "You can’t drop a file here", "Vous ne pouvez pas déposer de fichier ici";
    nothing_to_drop_help: "To replace a picture, open Pictures first.", "Pour remplacer une image, ouvrez d’abord Images.";
    close_first: "Close this dialog first.", "Fermez d’abord cette boîte de dialogue.";

    export_title: "Export for the players", "Exporter pour les joueurs";
    details: "Details…", "Fiche de la traduction…";
    details_title: "Details", "Fiche de la traduction";
    notes: "Notes…", "Notes…";
    notes_title: "Notes", "Notes";
    notes_help: "Names, tone, words to always translate the same way. Players never see them. An AI agent reads them before it translates.",
        "Noms, ton, mots à traduire toujours de la même façon. Les joueurs ne les voient pas. Un agent IA les lit avant de traduire.";
    with_an_agent: "Translate with an AI agent…", "Traduire avec un agent IA…";
    agent_title: "Translate with an AI agent", "Traduire avec un agent IA";
    agent_help: "An AI agent such as Claude Code can use the studio by itself. Copy the commands, run them in a terminal, then ask the agent to translate. Its translations appear here as it works.",
        "Un agent IA comme Claude Code peut se servir du studio tout seul. Copiez les commandes, lancez-les dans un terminal, puis demandez-lui de traduire. Ses traductions apparaissent ici au fur et à mesure.";
    for_claude_code: "Commands for Claude Code", "Commandes pour Claude Code";
    for_claude_code_help: "The first one removes the former settings. When there are none, it answers with an error that you can ignore.",
        "La première efface l’ancien réglage. S’il n’y en a pas, elle répond par une erreur que vous pouvez ignorer.";
    for_other_agents: "Settings for another agent (MCP)", "Réglages pour un autre agent (MCP)";
    discord: "Discord…", "Discord…";
    discord_title: "Discord", "Discord";
    discord_help: "While the studio is open, your Discord profile shows what you translate and how far you are. It never shows a text of the game.",
        "Tant que le studio est ouvert, votre profil Discord montre ce que vous traduisez et votre progression. Il ne montre jamais un texte du jeu.";
    show_on_discord: "Show the studio on my profile", "Montrer le studio sur mon profil";
    on_discord: "What the others see", "Ce que les autres voient";
    progress: "Progress", "Progression";
    go_to_the_repo: "Go to the repo", "Aller au repo";
    download_the_release: "Download the release", "Télécharger la release";
    copy: "Copy", "Copier";
    copied: "Copied", "Copié";
    new_title: "Start a translation", "Commencer une traduction";
    new_help: "All the texts of the game go in a draft, and the studio saves it as you write. Export it when you want to share it.",
        "Tous les textes du jeu vont dans un brouillon, que le studio enregistre au fur et à mesure. Exportez-le quand vous voulez le partager.";
    start: "Start", "Commencer";
    name_of_it: "Name", "Nom";
    name_hint: "STEINS;GATE in Esperanto", "STEINS;GATE en espéranto";
    write_a_name: "Write a name.", "Écrivez un nom.";
    language_of_it: "Language", "Langue";
    write_a_code: "Write a code, such as fr.", "Écrivez un code, comme fr.";
    common_languages: "Common languages", "Langues courantes";
    version_of_it: "Version", "Version";
    write_a_version: "Write a number.", "Écrivez un numéro.";
    same_name_help: "Keep this name and this language: SteinsGatePatcher uses them to recognize your updates.",
        "Gardez ce nom et cette langue : ils servent à reconnaître vos mises à jour.";
    authors: "Authors", "Auteurs";
    website: "Website", "Site web";
    description: "Description", "Description";
    ignored: "Ignored: the original stays in the game", "Ignorés : l’original reste dans le jeu";
    to_check: "Worth a look: these texts go in the game anyway", "À vérifier : ces textes vont quand même dans le jeu";
}

impl Language {
    pub const ALL: [Self; 2] = [English, French];

    /// French for the systems in French, English for the others.
    pub fn of_the_system() -> Self {
        let french = sys_locale::get_locale().is_some_and(|locale| locale.to_lowercase().starts_with("fr"));
        if french { French } else { English }
    }

    /// What comes before what a name is about, at the end of the name.
    pub fn colon(self) -> &'static str {
        match self {
            English => ":",
            French => "\u{a0}:",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            English => "English",
            French => "Français",
        }
    }

    /// The language of a version of the game.
    pub fn edition(self, edition: Edition) -> &'static str {
        match (edition, self) {
            (Edition::English, English) => "English",
            (Edition::English, French) => "anglais",
            (Edition::Japanese, English) => "Japanese",
            (Edition::Japanese, French) => "japonais",
            (Edition::SimplifiedChinese, English) => "Simplified Chinese",
            (Edition::SimplifiedChinese, French) => "chinois simplifié",
            (Edition::TraditionalChinese, English) => "Traditional Chinese",
            (Edition::TraditionalChinese, French) => "chinois traditionnel",
        }
    }

    /// What a translation was made from.
    pub fn from(self, edition: Edition) -> String {
        let name = self.edition(edition);
        match (self, edition) {
            (English, _) => format!("from {name}"),
            (French, Edition::English) => format!("depuis l’{name}"),
            (French, _) => format!("depuis le {name}"),
        }
    }

    /// The language that the game should have for a translation, when it has another one.
    pub fn better_in(self, wanted: Edition) -> String {
        let wanted = self.edition(wanted);
        match self {
            English => format!("Better with the game in {wanted}"),
            French => format!("Mieux avec le jeu en {wanted}"),
        }
    }

    /// Warns that a translation was made from another version of the game than the installed one.
    pub fn other_language_help(self, wanted: Edition, found: Edition) -> String {
        let (from, [wanted, found]) = (self.from(wanted), [wanted, found].map(|edition| self.edition(edition)));
        match self {
            English => format!(
                "This translation was made {from}, and your game is in {found}. It works, but a few texts may stay in {found}. To have them all, first choose {wanted} in the properties of the game in Steam."
            ),
            French => format!(
                "Cette traduction est faite {from}, et votre jeu est en {found}. Elle fonctionne, mais quelques textes peuvent rester en {found}. Pour les avoir tous, choisissez d’abord {wanted} dans les propriétés du jeu sur Steam."
            ),
        }
    }

    /// What a new translation is made from.
    pub fn starts_from(self, edition: Edition) -> String {
        let from = self.from(edition);
        match self {
            English => format!(
                "You translate {from}, the language of your game. To start from another one, change it in Steam first."
            ),
            French => format!(
                "Vous traduisez {from}, la langue de votre jeu. Pour partir d’une autre, changez-la d’abord dans Steam."
            ),
        }
    }

    /// Title of a file chooser.
    pub fn choice(self, choice: Choice) -> &'static str {
        let button = match choice {
            Choice::Game => self.choose_game(),
            Choice::Translation => self.choose_translation(),
            Choice::Folder => self.choose_folder(),
            Choice::Export => self.export_title(),
            Choice::Picture => self.replace_with(),
        };
        button.trim_end_matches('…')
    }

    /// The game can do the same with the lines of its videos.
    pub fn shifted_texts(self, is_early: bool) -> &'static str {
        match (is_early, self) {
            (true, English) => "The texts are one image early, which can happen in the game.",
            (true, French) => "Les textes ont une image d’avance, ce qui peut arriver dans le jeu.",
            (false, English) => "The texts are one image late, which can happen in the game.",
            (false, French) => "Les textes ont une image de retard, ce qui peut arriver dans le jeu.",
        }
    }

    /// Why a video is silent.
    pub fn silence(self, silence: Silence) -> &'static str {
        match (silence, self) {
            #[cfg(target_os = "linux")]
            (Silence::NoServer, English) => "No sound: neither PulseAudio nor PipeWire was found.",
            #[cfg(target_os = "linux")]
            (Silence::NoServer, French) => "Pas de son : PulseAudio et PipeWire sont introuvables.",
            (Silence::NoOutput, English) => "No sound: no audio output is plugged in.",
            (Silence::NoOutput, French) => "Pas de son : aucune sortie audio n’est branchée.",
            #[cfg(target_os = "linux")]
            (Silence::NoAnswer, English) => "No sound: the audio output does not answer.",
            #[cfg(target_os = "linux")]
            (Silence::NoAnswer, French) => "Pas de son : la sortie audio ne répond pas.",
            (Silence::Refused, English) => "No sound: the audio output refused it.",
            (Silence::Refused, French) => "Pas de son : la sortie audio l’a refusé.",
            (Silence::Unreadable, English) => "No sound: the one of this video is damaged.",
            (Silence::Unreadable, French) => "Pas de son : celui de cette vidéo est abîmé.",
        }
    }

    pub fn section(self, section: Section) -> &'static str {
        match (section, self) {
            (Section::Story, English) => "Dialogue",
            (Section::Story, French) => "Dialogues",
            (Section::Interface, _) => "Menus",
            (Section::Phone, English) => "Phone",
            (Section::Phone, French) => "Téléphone",
            (Section::Tips, English) => "Glossary",
            (Section::Tips, French) => "Glossaire",
            (Section::Boards, _) => "Forums",
            (Section::Launcher, _) => "Launcher",
        }
    }

    /// The list of the files of a section, or of its menus.
    pub fn all_of(self, section: Section) -> &'static str {
        match (section, self) {
            (Section::Story, English) => "All chapters",
            (Section::Story, French) => "Tous les chapitres",
            (Section::Interface, English) => "All menus",
            (Section::Interface, French) => "Tous les menus",
            (Section::Phone, English) => "Phone screens",
            (Section::Phone, French) => "Écrans du téléphone",
            (Section::Tips, English) => "The whole glossary",
            (Section::Tips, French) => "Tout le glossaire",
            (Section::Boards, English) => "All pages",
            (Section::Boards, French) => "Toutes les pages",
            (Section::Launcher, English) => "Launcher screens",
            (Section::Launcher, French) => "Écrans du launcher",
        }
    }

    /// A menu of the game.
    pub fn menu(self, kind: MenuKind) -> String {
        let names = match kind {
            MenuKind::Title => ["Title screen", "Écran titre"],
            MenuKind::Game => ["In-game menu", "Menu en jeu"],
            MenuKind::Options => ["Options", "Options"],
            MenuKind::Saves => ["Saves", "Sauvegardes"],
            MenuKind::Endings => ["Ending list", "Liste des fins"],
            MenuKind::Album => ["Picture gallery", "Galerie d’images"],
            MenuKind::Movies => ["Movie gallery", "Galerie de vidéos"],
            MenuKind::Music => ["Music player", "Musiques"],
            MenuKind::Log => ["Backlog", "Historique"],
            MenuKind::Messages => ["System messages", "Messages système"],
            MenuKind::Route => ["End of a route", "Fin d’une route"],
            MenuKind::Help => ["Help", "Aide"],
            MenuKind::Mails => ["Mails", "Mails"],
            MenuKind::Phone => ["Phone menu", "Menu du téléphone"],
            MenuKind::Mailbox => ["Mailbox", "Boîte mail"],
            MenuKind::Settings => ["Settings", "Réglages"],
            MenuKind::Ringtones => ["Ringtones", "Sonneries"],
            MenuKind::Wallpapers => ["Wallpapers", "Fonds d’écran"],
            MenuKind::Contacts => ["Contacts", "Contacts"],
            MenuKind::Calls => ["Calls", "Appels"],
            MenuKind::Words => ["Terms", "Termes"],
            MenuKind::Glossary => ["Glossary screen", "Écran du glossaire"],
            MenuKind::Page(number) => return format!("Page {number}"),
            MenuKind::LauncherHome => ["First page", "Accueil"],
            MenuKind::LauncherScreen => ["Screen settings", "Réglages de l’écran"],
            MenuKind::LauncherController => ["Controller settings", "Réglages de la manette"],
            MenuKind::Others => ["Other texts", "Autres textes"],
        };
        names[usize::from(self == French)].to_owned()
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
            French => format!("Traduit à {}", self.percent(share)),
        }
    }

    /// A number whose thousands are apart: `33,170`.
    pub fn number(self, number: usize) -> String {
        let digits = number.to_string();
        let separator = if self == English { "," } else { "\u{A0}" };
        let groups: Vec<_> = digits.as_bytes().rchunks(3).rev().map(String::from_utf8_lossy).collect();
        groups.join(separator)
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

    /// What is known of the next version of the program.
    pub fn update_state(self, update: &Update) -> Option<String> {
        let words = match (update, self) {
            (Update::Unknown, _) => return None,
            (Update::Looking(_), English) => "Looking for a new version…",
            (Update::Looking(_), French) => "Recherche d’une nouvelle version…",
            (Update::Latest, English) => "This is the latest version.",
            (Update::Latest, French) => "C’est la dernière version.",
            (Update::Unreachable, English) => "Can’t reach GitHub. Check your connection.",
            (Update::Unreachable, French) => "GitHub ne répond pas. Vérifiez votre connexion.",
            (Update::Out(Release { version, .. }), English) => return Some(format!("Version\u{A0}{version} is out.")),
            (Update::Out(Release { version, .. }), French) => {
                return Some(format!("La version\u{A0}{version} est sortie."));
            }
            (Update::InPlace { version, .. }, English) => {
                return Some(format!("Version\u{A0}{version} is ready. Relaunch SteinsGatePatcher to open it."));
            }
            (Update::InPlace { version, .. }, French) => {
                return Some(format!("La version\u{A0}{version} est prête. Relancez SteinsGatePatcher pour l’ouvrir."));
            }
        };
        Some(words.to_owned())
    }

    /// Why the next version of the program did not take its place, and what to do.
    pub fn update_failure(self, failure: &Failure) -> [String; 2] {
        let title = match self {
            English => "SteinsGatePatcher was not updated",
            French => "SteinsGatePatcher n’a pas été mis à jour",
        };
        let help = match (failure, self) {
            (Failure::Folder(path, error), _) if error.kind() == ErrorKind::PermissionDenied => {
                let folder = short(path.parent().unwrap_or(path));
                match self {
                    English => format!("Its folder is protected: {folder}. Download the new version yourself."),
                    French => {
                        format!("Son dossier est protégé\u{A0}: {folder}. Téléchargez vous-même la nouvelle version.")
                    }
                }
            }
            (Failure::Folder(path, error), _) => self.whole_refusal(path, error),
            (Failure::Offline | Failure::Cancelled, English) => {
                "Can’t reach GitHub. Check your connection, then try again.".to_owned()
            }
            (Failure::Offline | Failure::Cancelled, French) => {
                "GitHub ne répond pas. Vérifiez votre connexion, puis réessayez.".to_owned()
            }
            (Failure::Damaged, English) => "What came is not the right file. Try again.".to_owned(),
            (Failure::Damaged, French) => "Le fichier reçu n’est pas le bon. Réessayez.".to_owned(),
            (Failure::Broken, English) => {
                "The new version does not start on this computer. You still have this one.".to_owned()
            }
            (Failure::Broken, French) => {
                "La nouvelle version ne démarre pas sur cet ordinateur. Vous gardez celle-ci.".to_owned()
            }
        };
        [title.to_owned(), help]
    }

    pub fn problems(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 problem".into(),
            (English, _) => format!("{} problems", self.number(count)),
            (French, 1) => "1 problème".into(),
            (French, _) => format!("{} problèmes", self.number(count)),
        }
    }

    pub fn pictures_replaced(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 picture replaced".into(),
            (English, _) => format!("{} pictures replaced", self.number(count)),
            (French, 1) => "1 image remplacée".into(),
            (French, _) => format!("{} images remplacées", self.number(count)),
        }
    }

    /// The lines that show in the game.
    pub fn lines_of_the_videos(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 line in the videos".into(),
            (English, _) => format!("{} lines in the videos", self.number(count)),
            (French, 1) => "1 ligne dans les vidéos".into(),
            (French, _) => format!("{} lignes dans les vidéos", self.number(count)),
        }
    }

    /// The texts of a picture.
    pub fn words(self, count: usize, translated: usize) -> String {
        let plural = |count| if count > 1 { "s" } else { "" };
        match self {
            English => format!("{translated} of {count} translated"),
            French => format!("{count} texte{}, {translated} traduit{}", plural(count), plural(translated)),
        }
    }

    /// The same in a few signs, for the eye.
    pub fn words_done(self, count: usize, translated: usize) -> String {
        match self {
            English => format!("{translated}/{count} translated"),
            French => format!("{translated}/{count} traduit{}", if translated > 1 { "s" } else { "" }),
        }
    }

    /// A file was written: only its name and its folder are of interest. A folder of the translation shows with
    /// those around it, since several can have the same name.
    pub fn written(self, path: &Path, translation: &Path) -> String {
        let folder = path.parent().unwrap_or(path);
        // The top of a disk has no name.
        let last = folder.file_name().map_or(folder, Path::new);
        let inside = folder.strip_prefix(translation).ok().filter(|inside| !inside.as_os_str().is_empty());
        let folder = inside.unwrap_or(last).display().to_string();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match self {
            English => format!("{name} is in the folder “{}”.", folder.replace('\\', "/")),
            French => format!("{name} est dans le dossier «\u{A0}{}\u{A0}».", folder.replace('\\', "/")),
        }
    }

    pub fn texts_found(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 text found".into(),
            (English, _) => format!("{} texts found", self.number(count)),
            (French, 0 | 1) => format!("{count} texte trouvé"),
            (French, _) => format!("{} textes trouvés", self.number(count)),
        }
    }

    /// A search found nothing among the texts that a filter keeps.
    pub fn nothing_found_in(self, filter: &str) -> String {
        match self {
            English => format!("No text in “{filter}” has these words."),
            French => format!("Aucun texte ne contient ces mots dans «\u{A0}{filter}\u{A0}»."),
        }
    }

    pub fn no_picture_in(self, filter: &str) -> String {
        match self {
            English => format!("No picture in “{filter}” has this name."),
            French => format!("Aucune image n’a ce nom dans «\u{A0}{filter}\u{A0}»."),
        }
    }

    pub fn pictures_found(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 picture found".into(),
            (English, _) => format!("{} pictures found", self.number(count)),
            (French, 0 | 1) => format!("{count} image trouvée"),
            (French, _) => format!("{} images trouvées", self.number(count)),
        }
    }

    /// The lines that a translation adds to a video.
    pub fn count_of_lines(self, count: usize) -> String {
        match (self, count) {
            (English, 0) => "no line".into(),
            (English, 1) => "1 line".into(),
            (English, _) => format!("{} lines", self.number(count)),
            (French, 0) => "aucune ligne".into(),
            (French, 1) => "1 ligne".into(),
            (French, _) => format!("{} lignes", self.number(count)),
        }
    }

    /// Several lines change together.
    pub fn chosen_lines(self, count: usize) -> String {
        match self {
            English => format!("{} lines chosen", self.number(count)),
            French => format!("{} lignes choisies", self.number(count)),
        }
    }

    /// Lines have just left.
    pub fn removed_lines(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "Line deleted. Ctrl\u{a0}+\u{a0}Z brings it back.".into(),
            (English, _) => format!("{count} lines deleted. Ctrl\u{a0}+\u{a0}Z brings them back."),
            (French, 1) => "Ligne supprimée. Ctrl\u{a0}+\u{a0}Z la remet.".into(),
            (French, _) => format!("{count} lignes supprimées. Ctrl\u{a0}+\u{a0}Z les remet."),
        }
    }

    /// How long a line shows, with the unit: in seconds, or in images of the video.
    pub fn seconds(self, seconds: f64) -> String {
        format!("{seconds:.2}\u{a0}s").replace('.', &self.point().to_string())
    }

    pub fn images(self, count: u32) -> String {
        format!("{count}\u{a0}{}", if count == 1 { "image" } else { "images" })
    }

    /// How fast someone has to read a line.
    pub fn letters_per_second(self, letters: usize) -> String {
        match self {
            English => format!("{letters}\u{a0}{}/s", if letters == 1 { "letter" } else { "letters" }),
            French => format!("{letters}\u{a0}{}/s", if letters < 2 { "signe" } else { "signes" }),
        }
    }

    /// The moment that someone wrote, in seconds. The minutes can be left out.
    pub fn read_time(self, text: &str) -> Option<f64> {
        let (minutes, seconds) = text.trim().rsplit_once(':').unwrap_or(("0", text.trim()));
        let seconds: f64 = seconds.replace(',', ".").parse().ok()?;
        let minutes = minutes.split(':').try_fold(0, |all, part| Some(60 * all + part.trim().parse::<u32>().ok()?))?;
        (seconds >= 0.0).then(|| 60.0 * f64::from(minutes) + seconds)
    }

    /// Takes the image on the screen for the start of a line, or for its end. `key` does it too.
    pub fn image_of_the_screen(self, key: &str) -> String {
        match self {
            English => format!("Image on the screen ({key})"),
            French => format!("Image de l’écran ({key})"),
        }
    }

    /// Keys pressed together.
    pub fn keys(self, keys: &str) -> String {
        let keys = keys.replace('+', "\u{a0}+\u{a0}");
        match self {
            English => keys,
            French => keys.replace("Shift", "Maj").replace("Delete", "Suppr").replace("Enter", "Entrée"),
        }
    }

    /// What someone presses in the page of a video, and what it does.
    pub fn shortcuts_of_the_videos(self) -> impl Iterator<Item = [String; 2]> {
        const LIST: [[[&str; 2]; 2]; 20] = [
            [
                ["Space", "Espace"],
                ["Play or pause. In the text: Ctrl+Space", "Lecture ou pause. Dans le texte : Ctrl+Espace"],
            ],
            [["Alt+← →", "Alt+← →"], ["One image before or after", "Image précédente ou suivante"]],
            [["Alt+Shift+← →", "Alt+Maj+← →"], ["5 seconds", "5 secondes"]],
            [["F5", "F5"], ["Play the line again", "Rejouer la ligne"]],
            [
                ["F7 held down", "F7 maintenue"],
                [
                    "New line, from the moment you press to the moment you release",
                    "Nouvelle ligne, du moment où vous appuyez au moment où vous relâchez",
                ],
            ],
            [
                ["F8, F9", "F8, F9"],
                [
                    "The image on the screen becomes the first one of the line, or the last one",
                    "L’image de l’écran devient la première de la ligne, ou la dernière",
                ],
            ],
            [
                ["↑ ↓", "↑ ↓"],
                ["In Start and End: 1 image. With Shift: 10", "Dans Début et Fin : 1 image. Avec Maj : 10"],
            ],
            [["Enter", "Entrée"], ["Next line", "Ligne suivante"]],
            [["Shift+Enter", "Maj+Entrée"], ["New line in the text", "Retour à la ligne dans le texte"]],
            [
                ["Ctrl+Enter", "Ctrl+Entrée"],
                ["Accept the line and go to the next one", "Accepter la ligne et passer à la suivante"],
            ],
            [["Ctrl+↑ ↓", "Ctrl+↑ ↓"], ["Previous or next line", "Ligne précédente ou suivante"]],
            [["Ctrl+D, K, Delete", "Ctrl+D, K, Suppr"], ["Duplicate, cut, delete", "Dupliquer, couper, supprimer"]],
            [["Ctrl+Z, Y", "Ctrl+Z, Y"], ["Undo, redo", "Annuler, rétablir"]],
            [["Escape", "Échap"], ["Put back what you are dragging", "Remettre en place ce que vous faites glisser"]],
            [["Shift or Ctrl+click", "Maj ou Ctrl+clic"], ["Choose several lines", "Choisir plusieurs lignes"]],
            [
                ["Arrows", "Flèches"],
                [
                    "On the text of the screen: 1 pixel. With Shift: 10",
                    "Sur le texte de l’écran : 1 pixel. Avec Maj : 10",
                ],
            ],
            [
                ["Alt held down", "Alt maintenue"],
                [
                    "What you drag goes anywhere, without guides",
                    "Ce que vous faites glisser va n’importe où, sans repères",
                ],
            ],
            [
                ["Shift held down", "Maj maintenue"],
                ["The text turns by 15 degrees", "Le texte tourne de 15 en 15 degrés"],
            ],
            [["Ctrl+wheel", "Ctrl+molette"], ["Zoom on the video, or on the sound", "Zoom de la vidéo, ou du son"]],
            [
                ["Middle button", "Bouton du milieu"],
                ["Goes along a video with a zoom", "Se déplacer dans une vidéo agrandie"],
            ],
        ];
        let said = move |texts: [&str; 2]| match self {
            English => texts[0].replace('+', "\u{a0}+\u{a0}"),
            French => texts[1].replace('+', "\u{a0}+\u{a0}").replace(" :", "\u{a0}:"),
        };
        LIST.into_iter().map(move |shortcut| shortcut.map(said))
    }

    /// A version of the game, alone on a line.
    pub fn version_of_the_game(self, edition: Edition) -> &'static str {
        match (edition, self) {
            (Edition::English, English) => "English",
            (Edition::English, French) => "Anglaise",
            (Edition::Japanese, English) => "Japanese",
            (Edition::Japanese, French) => "Japonaise",
            (Edition::SimplifiedChinese, English) => "Simplified Chinese",
            (Edition::SimplifiedChinese, French) => "Chinoise simplifiée",
            (Edition::TraditionalChinese, English) => "Traditional Chinese",
            (Edition::TraditionalChinese, French) => "Chinoise traditionnelle",
        }
    }

    pub fn videos_found(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 video found".into(),
            (English, _) => format!("{} videos found", self.number(count)),
            (French, 0 | 1) => format!("{count} vidéo trouvée"),
            (French, _) => format!("{} vidéos trouvées", self.number(count)),
        }
    }

    /// How long a video is, in a list.
    pub fn minutes(self, seconds: f64) -> String {
        let seconds = seconds.round() as u32;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    /// A moment of a video, or how long something lasts there.
    pub fn time(self, seconds: f64) -> String {
        let hundredths = (seconds * 100.0).round() as u32;
        let (minutes, seconds, rest) = (hundredths / 6000, hundredths / 100 % 60, hundredths % 100);
        format!("{minutes}:{seconds:02}{}{rest:02}", self.point())
    }

    /// The seconds of a moment, without the minutes.
    pub fn decimal_of_a_second(self, seconds: f64) -> String {
        format!("{:.2}", seconds % 60.0).replace('.', &self.point().to_string())
    }

    /// Between the units and the tenths.
    fn point(self) -> char {
        match self {
            English => '.',
            French => ',',
        }
    }

    /// How fast a video plays.
    pub fn speed_of(self, speed: f64) -> String {
        self.decimal(speed) + "×"
    }

    pub fn decimal(self, value: f64) -> String {
        value.to_string().replace('.', &self.point().to_string())
    }

    /// The number that someone has written.
    pub fn read_number(self, text: &str) -> Option<f64> {
        text.trim().replace(',', ".").parse().ok().filter(|value: &f64| value.is_finite())
    }

    pub fn degrees(self, angle: f64) -> String {
        self.decimal(angle) + "°"
    }

    /// A place on the screen of the game, in pixels.
    pub fn coordinates(self, [x, y]: [f64; 2]) -> String {
        format!("{x:.0}, {y:.0}")
    }

    /// The mark of a setting that can have a value of its own at an image.
    pub fn key_of(self, setting: &str) -> String {
        match self {
            English => format!("{setting}: key at this image"),
            French => format!("{setting}\u{a0}: réglage à cette image"),
        }
    }

    pub fn hold_of(self, setting: &str) -> String {
        match self {
            English => format!("{setting}: hold until the next key"),
            French => format!("{setting}\u{a0}: tenir jusqu’au réglage suivant"),
        }
    }

    /// Where someone is among the keys, or how many there are.
    pub fn keys_of_the_line(self, current: Option<usize>, count: usize) -> String {
        match (current, self) {
            (Some(current), English) => format!("Key {} of {count}", current + 1),
            (Some(current), French) => format!("Réglage {} sur {count}", current + 1),
            (None, English) if count == 1 => "1 key in the line".into(),
            (None, English) => format!("{count} keys in the line"),
            (None, French) if count == 1 => "1 réglage dans la ligne".into(),
            (None, French) => format!("{count} réglages dans la ligne"),
        }
    }

    /// What a field changes in a shape.
    pub fn number_of_a_shape(self, what: videos::Aspect, side: usize) -> String {
        let name = match (what, side) {
            (videos::Aspect::Place, 0) => ["X of the shape", "X de la forme"],
            (videos::Aspect::Place, _) => ["Y of the shape", "Y de la forme"],
            (videos::Aspect::Size, 0) => ["Width of the shape", "Largeur de la forme"],
            (videos::Aspect::Size, _) => ["Height of the shape", "Hauteur de la forme"],
            (videos::Aspect::Angle, _) => ["Angle of the shape", "Angle de la forme"],
            (videos::Aspect::Opacity, _) => ["Opacity of the shape", "Opacité de la forme"],
            (videos::Aspect::Color, _) => ["Color of the shape", "Couleur de la forme"],
            (videos::Aspect::Points, _) => ["Points of the shape", "Points de la forme"],
            (videos::Aspect::Width, _) => ["Width of the stroke", "Épaisseur du trait"],
        };
        name[usize::from(self == French)].to_owned()
    }

    /// How far a search is.
    pub fn searching(self, image: u32, count: u32) -> String {
        match self {
            English => format!("Tracking: image {image} of {count}"),
            French => format!("Suivi\u{a0}: image {image} sur {count}"),
        }
    }

    /// The image of the screen, and what is special about it.
    pub fn image_and_state(self, image: u32, state: Option<&str>) -> String {
        format!("Image {image}") + &state.map_or(String::new(), |state| format!(" · {state}"))
    }

    pub fn range_of_the_path_help(self, first: u32, last: u32) -> String {
        match self {
            English => format!("The line goes from the image {first} to the image {last}."),
            French => format!("La ligne va de l’image {first} à l’image {last}."),
        }
    }

    /// How many images have what is followed, how many do not between them, the least sure of them, and where it is not
    /// there any more: an image, after the others or before them.
    pub fn what_was_followed(
        self,
        [found, lost]: [usize; 2],
        least: Option<u32>,
        gone: Option<(u32, bool)>,
        is_a_point: bool,
    ) -> String {
        let mut said = match (self, found, lost) {
            (English, 1, 0) => "Found on 1 image.".to_owned(),
            (English, _, 0) => format!("Found on {found} images."),
            (English, ..) => format!("Found on {found} images, lost on {lost}."),
            (French, 1, 0) => "1 image trouvée.".to_owned(),
            (French, _, 0) => format!("{found} images trouvées."),
            (French, _, 1) => format!("{found} images trouvées, 1 perdue."),
            (French, ..) => format!("{found} images trouvées, {lost} perdues."),
        };
        if let Some(image) = least {
            said += &match self {
                English => format!(" The least sure is {image}."),
                French => format!(" La moins sûre est la {image}."),
            };
        }
        let Some((image, is_after)) = gone else { return said };
        said += &match (self, is_after) {
            (English, true) => format!(" Lost from the image {image}: "),
            (English, false) => format!(" Lost up to the image {image}: "),
            (French, true) => format!(" Perdue à partir de l’image {image}\u{a0}: "),
            (French, false) => format!(" Perdue jusqu’à l’image {image}\u{a0}: "),
        };
        said + match (self, is_a_point) {
            (English, true) => "click the point to go on.",
            (English, false) => "put the corners back to go on.",
            (French, true) => "cliquez sur le point pour reprendre.",
            (French, false) => "reposez les coins pour reprendre.",
        }
    }

    /// Top left, top right, bottom right and bottom left.
    pub fn each_corner(self) -> [&'static str; 4] {
        match self {
            English => ["Top left corner", "Top right corner", "Bottom right corner", "Bottom left corner"],
            French => ["Coin haut gauche", "Coin haut droit", "Coin bas droit", "Coin bas gauche"],
        }
    }

    /// The same as [`Self::coordinates`], to the hundredth.
    pub fn precise_coordinates(self, place: [f64; 2]) -> String {
        let [x, y] = place.map(|side| format!("{side:.2}").replace('.', &self.point().to_string()));
        format!("{x} · {y}")
    }

    pub fn take_the_color_of(self, is_background: bool) -> &'static str {
        if is_background { self.take_the_color_of_the_background() } else { self.take_the_color_of_the_letters() }
    }

    /// Left, top, right and bottom.
    pub fn each_side_of_the_box(self) -> [&'static str; 4] {
        match self {
            English => ["Left edge", "Top edge", "Right edge", "Bottom edge"],
            French => ["Bord gauche", "Bord haut", "Bord droit", "Bord bas"],
        }
    }

    /// Width and height.
    pub fn sides(self, [width, height]: [f64; 2]) -> String {
        format!("{width:.0} × {height:.0}")
    }

    /// The usual place of the lines of a video has changed.
    pub fn new_place(self, place: &str) -> String {
        match self {
            English => format!("The lines without {{pos}} now go to {place}."),
            French => format!("Les lignes sans {{pos}} vont maintenant à {place}."),
        }
    }

    /// Nine places on the screen, from the top left to the bottom right.
    pub fn places(self) -> [&'static str; 9] {
        match self {
            English => [
                "Top left",
                "Top center",
                "Top right",
                "Left",
                "Center",
                "Right",
                "Bottom left",
                "Bottom center",
                "Bottom right",
            ],
            French => [
                "En haut à gauche",
                "En haut, au milieu",
                "En haut à droite",
                "À gauche",
                "Au centre",
                "À droite",
                "En bas à gauche",
                "En bas, au milieu",
                "En bas à droite",
            ],
        }
    }

    /// One of the colors that are offered, or how it is written.
    pub fn name_of_a_color(self, color: videos::Color) -> String {
        let named = match color.0 {
            [0, 0, 0, 255] => [self.black(); 2],
            [255, 255, 255, 255] => [self.white(); 2],
            [255, 210, 74, 255] => ["Yellow", "Jaune"],
            [255, 122, 26, 255] => ["Orange", "Orange"],
            [216, 24, 24, 255] => ["Red", "Rouge"],
            [106, 200, 255, 255] => ["Light blue", "Bleu clair"],
            [143, 224, 138, 255] => ["Green", "Vert"],
            [27, 21, 17, 255] => ["Dark brown", "Brun foncé"],
            [43, 79, 168, 255] => ["Blue", "Bleu"],
            _ => return color.to_string(),
        };
        named[usize::from(self == French)].to_owned()
    }

    /// Why a video cannot be shown, in a word.
    pub fn trouble(self, error: &Error) -> &'static str {
        match error {
            Error::BadGameFile { reason, .. } if reason == "missing" => self.missing_video(),
            _ => self.damaged_video(),
        }
    }

    /// Name of the list of the texts of a file or of a menu.
    pub fn texts_of(self, name: &str) -> String {
        match self {
            English => format!("Texts: {name}"),
            French => format!("Textes\u{A0}: {name}"),
        }
    }

    /// What a filter keeps is among the lines of the videos.
    pub fn in_the_videos(self, lines: usize) -> String {
        let count = self.number(lines);
        match (self, lines) {
            (English, 1) => "1 line is in the videos.".into(),
            (English, _) => format!("{count} lines are in the videos."),
            (French, 1) => "1 ligne est dans les vidéos.".into(),
            (French, _) => format!("{count} lignes sont dans les vidéos."),
        }
    }

    /// The texts that a filter keeps are not among those that are listed.
    pub fn elsewhere(self, texts: usize) -> String {
        let count = self.number(texts);
        match (self, texts) {
            (English, 1) => "1 text is elsewhere in the game.".into(),
            (English, _) => format!("{count} texts are elsewhere in the game."),
            (French, 1) => "1 texte est ailleurs dans le jeu.".into(),
            (French, _) => format!("{count} textes sont ailleurs dans le jeu."),
        }
    }

    /// What is left to look at among some texts.
    pub fn left(self, to_review: usize, wrong: usize) -> String {
        let mut left = String::new();
        if to_review > 0 {
            left += &match self {
                English => format!(", {} to review", self.number(to_review)),
                French => format!(", {} à revoir", self.number(to_review)),
            };
        }
        if wrong > 0 {
            left += &format!(", {}", self.problems(wrong));
        }
        left
    }

    /// Why a translation has nothing for the game: the accepted texts all have a problem, or there is none.
    pub fn nothing_to_install(self, accepted: usize, to_review: usize) -> &'static str {
        match (accepted, to_review) {
            (0, 0) => self.nothing_translated(),
            (0, _) => self.all_to_review(),
            _ => self.all_is_wrong(),
        }
    }

    /// What is lost if the window closes now: some texts, and maybe the last changes of some videos, of the details and
    /// of the notes.
    pub fn would_be_lost(self, texts: usize, videos: usize, [has_details, has_notes]: [bool; 2]) -> String {
        let [one, several, details, notes, and] = match self {
            English => ["text", "texts", "your changes in the details", "your last notes", "and"],
            French => ["texte", "textes", "vos changements dans la fiche", "vos dernières notes", "et"],
        };
        let lines = match (self, videos) {
            (English, 1) => "your changes in 1 video".into(),
            (English, _) => format!("your changes in {videos} videos"),
            (French, 1) => "vos changements dans 1 vidéo".into(),
            (French, _) => format!("vos changements dans {videos} vidéos"),
        };
        let count = format!("{} {}", self.number(texts), if texts == 1 { one } else { several });
        let all = [(texts > 0, &*count), (videos > 0, &*lines), (has_details, details), (has_notes, notes)];
        let mut lost: Vec<_> = all.into_iter().filter(|(is_lost, _)| *is_lost).map(|(_, name)| name).collect();
        let last = lost.pop().unwrap_or_default();
        let is_alone = lost.is_empty();
        let verb = match self {
            English if is_alone && texts == 1 => "is",
            English => "are",
            French if is_alone && texts == 1 => "est perdu",
            French if is_alone && texts == 0 && has_notes => "sont perdues",
            French => "sont perdus",
        };
        let lost = if is_alone { last.to_owned() } else { format!("{} {and} {last}", lost.join(", ")) };
        match self {
            English => format!("If you quit now, {lost} {verb} lost."),
            French => format!("Si vous quittez maintenant, {lost} {verb}."),
        }
    }

    /// The game is still to be found, but some translations are already there.
    pub fn already_listed(self, count: usize) -> String {
        match (self, count) {
            (English, 1) => "1 translation is already in the list.".into(),
            (English, _) => format!("{count} translations are already in the list."),
            (French, 1) => "1 traduction est déjà dans la liste.".into(),
            (French, _) => format!("{count} traductions sont déjà dans la liste."),
        }
    }

    /// A folder or a file leaves the list with all its translations.
    pub fn forget_all(self, count: usize, is_folder: bool) -> String {
        match (self, is_folder) {
            _ if count < 2 => self.forget().to_owned(),
            (English, true) => format!("Remove the {count} translations of this folder"),
            (English, false) => format!("Remove the {count} translations of this file"),
            (French, true) => format!("Retirer les {count} traductions de ce dossier"),
            (French, false) => format!("Retirer les {count} traductions de ce fichier"),
        }
    }

    /// The draft of a translation does not have all that the file that someone wants to change has.
    pub fn other_draft_help(self, draft: &str, file: &str) -> String {
        match self {
            English if draft == file => format!(
                "Your draft and this file are both version\u{a0}{file}, but your draft was not made from this file. If you start from the file, your draft stays in the list."
            ),
            French if draft == file => format!(
                "Votre brouillon et ce fichier sont tous les deux en version\u{a0}{file}, mais votre brouillon ne vient pas de ce fichier. Si vous partez du fichier, votre brouillon reste dans la liste."
            ),
            English => format!(
                "Your draft of this translation is version\u{a0}{draft}, and this file is version\u{a0}{file}. If you start from the file, your draft stays in the list."
            ),
            French => format!(
                "Votre brouillon de cette traduction est en version\u{a0}{draft}, et ce fichier en version\u{a0}{file}. Si vous partez du fichier, votre brouillon reste dans la liste."
            ),
        }
    }

    /// Some translations have left the list, and still are in these places.
    pub fn forgotten(self, count: usize, places: &[PathBuf]) -> [String; 2] {
        let title = match (self, count) {
            (English, _) => "Removed from the list",
            (French, 0 | 1) => "Retirée de la liste",
            (French, _) => "Retirées de la liste",
        };
        let help = match (self, places) {
            (English, [place]) => format!("Nothing was deleted: {}", short(place)),
            (French, [place]) => format!("Rien n’a été supprimé\u{a0}: {}", short(place)),
            (English, _) => "Nothing was deleted from your computer.".into(),
            (French, _) => "Rien n’a été supprimé de votre ordinateur.".into(),
        };
        [title.to_owned(), help]
    }

    pub fn put_back(self, count: usize) -> &'static str {
        match (self, count) {
            (English, 0 | 1) => "Put it back",
            (English, _) => "Put them back",
            (French, 0 | 1) => "La remettre",
            (French, _) => "Les remettre",
        }
    }

    /// Someone holds a file above the pictures: the one that it would replace.
    pub fn drop_a_picture(self, name: &str) -> String {
        match self {
            English => format!("Drop a PNG here to replace {}", self.quoted(name)),
            French => format!("Déposez un PNG ici pour remplacer {}", self.quoted(name)),
        }
    }

    /// What is said over a text: the term that a definition is about, or whom a mail is with.
    pub fn note(self, section: Section, note: &str) -> String {
        let about = match section {
            Section::Tips => "title",
            Section::Phone => "contact",
            _ => return note.to_owned(),
        };
        format!("{}{} {note}", self.kind(section, about).unwrap_or_default(), self.colon())
    }

    /// Under a text that is drawn in the pictures of the game that have these names.
    pub fn in_pictures(self, names: &[String]) -> String {
        let names: Vec<_> = names.iter().map(|name| self.quoted(name)).collect();
        match (self, &names[..]) {
            (English, [first @ .., last]) if !first.is_empty() => {
                format!("Drawn in the pictures {} and {last}", first.join(", "))
            }
            (French, [first @ .., last]) if !first.is_empty() => {
                format!("Dessiné dans les images {} et {last}", first.join(", "))
            }
            (English, _) => format!("Drawn in the picture {}", names.concat()),
            (French, _) => format!("Dessiné dans l’image {}", names.concat()),
        }
    }

    fn quoted(self, name: &str) -> String {
        match self {
            English => format!("“{name}”"),
            French => format!("«\u{a0}{name}\u{a0}»"),
        }
    }

    /// The size that a picture must have.
    pub fn size_of_the_picture(self, (width, height): (usize, usize)) -> String {
        match self {
            English => format!("A PNG of {width} × {height}, like the original."),
            French => format!("Un PNG de {width} × {height}, comme l’originale."),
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
            ("phone/boards", _) => "Forums",
            ("interface", _) => "Interface",
            ("pictures", English) => "Words in pictures",
            ("pictures", French) => "Mots des images",
            _ => name.rsplit('/').next().unwrap_or(name),
        };
        known.to_owned()
    }

    /// What tells a text from the others of its file: `98 title`, or the screen where a picture is.
    pub fn context(self, section: Section, context: &str) -> String {
        let name = |name: &str| self.kind(section, name).unwrap_or(name).to_owned();
        match (&context.split(' ').collect::<Vec<_>>()[..], self) {
            (["page", page, "line", line], English) => format!("Page {page}, line {line}"),
            (["page", page, "line", line], French) => format!("Page {page}, ligne {line}"),
            ([number, word, page], _) if is_number(number) => format!("{} {number}, page {page}", name(word)),
            ([number, word], _) if is_number(number) => format!("{} {number}", name(word)),
            _ => self.screen_named(context).map_or_else(|| name(context), str::to_owned),
        }
    }

    /// What a text of the launcher has to keep between braces.
    pub fn word_of_the_launcher(self, name: Option<&str>) -> &'static str {
        match (name, self) {
            (Some("translated_by"), English) => "{authors} is the list of the authors.",
            (Some("translated_by"), French) => "{authors} est la liste des auteurs.",
            (Some("not_set"), English) => "{actions} is the list of what no button does.",
            (Some("not_set"), French) => "{actions} est la liste de ce qu’aucun bouton ne fait.",
            (Some("new_controller"), English) => "{controller} is the name of the controller.",
            (Some("new_controller"), French) => "{controller} est le nom de la manette.",
            _ => "",
        }
    }

    /// A screen of the game that has some words in its pictures, as the menus are named.
    fn screen_named(self, name: &str) -> Option<&'static str> {
        let (_, names) = SCREENS.iter().find(|(known, _)| *known == name)?;
        Some(names[usize::from(self == French)])
    }

    /// A picture of the game: the screen where it is, or else the name of its file.
    pub fn picture(self, name: &str, screen: Option<&str>) -> String {
        let file = name.rsplit('/').next().unwrap_or(name);
        let Some(screen) = screen else { return file.to_owned() };
        let screen = self.screen_named(screen).unwrap_or(screen);
        // The phone has a picture for each of its colors.
        match file.rsplit_once('_') {
            Some((_, letter)) if letter.len() == 1 => format!("{screen} {letter}"),
            _ => screen.to_owned(),
        }
    }

    /// How long a message of the forums can be.
    pub fn room(self, lines: usize, letters: u32) -> String {
        match (self, lines) {
            (English, 1) => format!("1 line of {letters} characters at most"),
            (English, _) => format!("{lines} lines of {letters} characters at most"),
            (French, 1) => format!("1 ligne de {letters} caractères au plus"),
            (French, _) => format!("{lines} lignes de {letters} caractères au plus"),
        }
    }

    /// What a text is among those of the glossary and of the phone: a term, a definition, a contact.
    pub fn kind(self, section: Section, context: &str) -> Option<&'static str> {
        let word = context.split(' ').find(|word| !is_number(word))?;
        let known = match (word, section) {
            ("category", _) => ["Category", "Catégorie"],
            ("title", _) => ["Term", "Terme"],
            ("reading", _) => ["Reading", "Prononciation"],
            ("text", Section::Tips) => ["Definition", "Définition"],
            ("text", _) => ["Message", "Message"],
            ("subject", _) => ["Subject", "Objet"],
            ("contact", _) => ["Contact", "Contact"],
            _ => return None,
        };
        Some(known[usize::from(self == French)])
    }

    pub fn and_others(self, count: usize) -> String {
        match self {
            English if count == 1 => "and 1 more: copy the list to see it".into(),
            English => format!("and {} more: copy the list to see them", self.number(count)),
            French if count == 1 => "et 1 autre : copiez la liste pour le voir".into(),
            French => format!("et {} autres : copiez la liste pour les voir", self.number(count)),
        }
    }

    fn size(self, bytes: u64) -> String {
        let bytes = bytes as f64;
        let size = if bytes < 1e9 { format!("{:.0} M", bytes / 1e6) } else { format!("{:.1} G", bytes / 1e9) };
        match self {
            English => size + "B",
            French => size.replace('.', ",") + "o",
        }
    }

    /// What went wrong, in one text.
    pub fn error(self, error: &Error) -> String {
        in_one_text(self.failure(error))
    }

    /// The same for the author of the translation, who can repair it.
    pub fn error_in_the_studio(self, error: &Error) -> String {
        in_one_text(self.failure_in_the_studio(error))
    }

    pub fn failure_in_the_studio(self, error: &Error) -> [String; 2] {
        let [title, help] = self.failure(error);
        // Nobody repairs a file for the players: it has to be downloaded again.
        if let Error::BadTranslation { file, .. } = error
            && Path::new(file).ancestors().any(crate::task::is_a_translation)
        {
            return [title, help];
        }
        let title = match (error, self) {
            (Error::BadTranslation { file, .. }, English) if is_a_picture(file) => "This picture cannot be read".into(),
            (Error::BadTranslation { file, .. }, French) if is_a_picture(file) => "Cette image est illisible".into(),
            _ => title,
        };
        let help = match (error, self) {
            (Error::BadTranslation { file, reason }, English) if is_a_picture(file) => {
                format!(
                    "Save it again from your drawing program, and it comes back by itself: {}, {reason}",
                    short_name(file)
                )
            }
            (Error::BadTranslation { file, reason }, French) if is_a_picture(file) => {
                format!(
                    "Enregistrez-la à nouveau depuis votre logiciel de dessin, et elle revient toute seule : {}, {reason}",
                    short_name(file)
                )
            }
            (Error::BadTranslation { file, reason }, English) => {
                format!(
                    "Repair this file in a text editor, and SteinsGatePatcher reads it again by itself: {}, {reason}",
                    short_name(file)
                )
            }
            (Error::BadTranslation { file, reason }, French) => {
                format!(
                    "Réparez ce fichier dans un éditeur de texte, et SteinsGatePatcher le relit tout seul : {}, {reason}",
                    short_name(file)
                )
            }
            _ => help,
        };
        [title, help]
    }

    /// What went wrong in a few words, then what to do, and the details last: they are cut if there is no room.
    pub fn failure(self, error: &Error) -> [String; 2] {
        let texts = |title: &str, help: &str| [title.to_owned(), help.to_owned()];
        match (error, self) {
            (Error::Io { path, source }, _) => [self.out_of_reach(path), self.refusal(path, source)],
            (Error::NotAGame(path), English) if path.join("Game.exe").is_file() => texts(
                "Some of the game is missing",
                &format!("In Steam, verify the integrity of the game files, then try again: {}", short(path)),
            ),
            (Error::NotAGame(path), French) if path.join("Game.exe").is_file() => texts(
                "Il manque des fichiers au jeu",
                &format!("Dans Steam, vérifiez l’intégrité des fichiers du jeu, puis réessayez\u{a0}: {}", short(path)),
            ),
            (Error::NotAGame(path), English) => texts(
                "The game was not found here",
                &format!("There is no Game.exe in {}. Choose the folder of STEINS;GATE.", short(path)),
            ),
            (Error::NotAGame(path), French) => texts(
                "Le jeu est introuvable ici",
                &format!("Il n’y a pas de Game.exe dans {}. Choisissez le dossier de STEINS;GATE.", short(path)),
            ),
            (Error::GameRunning, English) => texts("The game or its launcher is open", "Close it, then try again."),
            (Error::GameRunning, French) => texts("Le jeu ou son launcher est ouvert", "Fermez-le, puis réessayez."),
            (Error::BadGameFile { file, .. }, English) => texts(
                "A game file is damaged",
                &format!(
                    "{file} is unreadable, or comes from an unknown version of the game. In Steam, verify the integrity of the game files, then try again."
                ),
            ),
            (Error::BadGameFile { file, .. }, French) => texts(
                "Un fichier du jeu est abîmé",
                &format!(
                    "{file} est illisible, ou vient d’une version inconnue du jeu. Dans Steam, vérifiez l’intégrité des fichiers du jeu, puis réessayez."
                ),
            ),
            (Error::WrongGameVersion { matching, total }, English) => texts(
                "This translation is for another version of the game",
                &format!(
                    "Look for a newer version of this translation, or ask its author. Texts that match: {} of {}.",
                    self.number(*matching),
                    self.number(*total)
                ),
            ),
            (Error::WrongGameVersion { matching, total }, French) => texts(
                "Cette traduction vise une autre version du jeu",
                &format!(
                    "Cherchez une version plus récente de cette traduction, ou demandez à son auteur. Textes qui correspondent : {} sur {}.",
                    self.number(*matching),
                    self.number(*total)
                ),
            ),
            (Error::WrongEdition { wanted, found }, English) => {
                let (title, [wanted, found]) =
                    (self.from(*wanted), [wanted, found].map(|edition| self.edition(*edition)));
                texts(
                    &format!("This translation was made {title}"),
                    &format!(
                        "It needs the game in {wanted}, and yours is in {found}. Choose {wanted} in its properties in Steam, wait for the end of the download, then try again."
                    ),
                )
            }
            (Error::WrongEdition { wanted, found }, French) => {
                let (title, [wanted, found]) =
                    (self.from(*wanted), [wanted, found].map(|edition| self.edition(*edition)));
                texts(
                    &format!("Cette traduction est faite {title}"),
                    &format!(
                        "Il lui faut le jeu en {wanted}, et le vôtre est en {found}. Choisissez {wanted} dans ses propriétés sur Steam, attendez la fin du téléchargement, puis réessayez."
                    ),
                )
            }
            (Error::NotATranslation(path), English) if path.is_dir() => texts(
                "There is no translation in this folder",
                &format!("Choose the one that contains patch.toml. It is not in {}.", short(path)),
            ),
            (Error::NotATranslation(path), French) if path.is_dir() => texts(
                "Il n’y a pas de traduction dans ce dossier",
                &format!("Choisissez celui qui contient patch.toml. Il n’est pas dans {}.", short(path)),
            ),
            (Error::NotATranslation(path), English) => texts(
                "This is not a translation",
                &format!(
                    "Choose a .sgpatch file. If this is one, download it again: no translation was found in {}.",
                    short(path)
                ),
            ),
            (Error::NotATranslation(path), French) => texts(
                "Ce n’est pas une traduction",
                &format!(
                    "Choisissez un fichier .sgpatch. Si c’en est un, téléchargez-le à nouveau\u{a0}: aucune traduction n’a été trouvée dans {}.",
                    short(path)
                ),
            ),
            (Error::NewerFormat(_), English) => {
                texts("This translation needs a newer version of SteinsGatePatcher", "")
            }
            (Error::NewerFormat(_), French) => {
                texts("Cette traduction demande une version plus récente de SteinsGatePatcher", "")
            }
            (Error::BadTranslation { file, reason }, English) => texts(
                "This translation cannot be read",
                &format!("Download it again, or send this to its author: {}, {reason}", short_name(file)),
            ),
            (Error::BadTranslation { file, reason }, French) => texts(
                "Cette traduction est illisible",
                &format!("Téléchargez-la à nouveau, ou envoyez ceci à son auteur : {}, {reason}", short_name(file)),
            ),
            (Error::BadText { file, line }, English) => texts(
                "A file of texts cannot be read",
                &format!("Repair {} in a text editor, and the studio reads it again by itself.", place_of(file, *line)),
            ),
            (Error::BadText { file, line }, French) => texts(
                "Un fichier de textes est illisible",
                &format!(
                    "Réparez {} dans un éditeur de texte, et le studio le relit tout seul.",
                    place_of(file, *line)
                ),
            ),
            (Error::DiskFull { needed, available, .. }, English) => texts(
                "Not enough disk space",
                &format!(
                    "The translation needs {}. The game’s disk has {} left. Free some space, then try again.",
                    self.size(*needed),
                    self.size(*available)
                ),
            ),
            (Error::DiskFull { needed, available, .. }, French) => texts(
                "Le disque est trop plein",
                &format!(
                    "Il faut {} sur le disque du jeu, et il reste {}. Libérez de la place, puis réessayez.",
                    self.size(*needed),
                    self.size(*available)
                ),
            ),
            (Error::BackupMissing(_), English) => texts(
                "The copy of the original files is gone",
                "In Steam, verify the integrity of the game files to get them back.",
            ),
            (Error::BackupMissing(_), French) => texts(
                "La copie des fichiers d’origine a disparu",
                "Dans Steam, vérifiez l’intégrité des fichiers du jeu pour les retrouver.",
            ),
            (Error::FolderNotEmpty(path), English) => {
                texts("This folder is not empty", &format!("Choose an empty one instead of {}.", short(path)))
            }
            (Error::FolderNotEmpty(path), French) => {
                texts("Ce dossier n’est pas vide", &format!("Choisissez-en un vide à la place de {}.", short(path)))
            }
            (Error::Cancelled, English) => texts("Cancelled", ""),
            (Error::Cancelled, French) => texts("Annulé", ""),
        }
    }

    /// A file that the system refused.
    fn out_of_reach(self, path: &Path) -> String {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        match self {
            English => format!("{name} cannot be read or written"),
            French => format!("{name} est inaccessible"),
        }
    }

    /// What to do about it, and where it is. The words of the system are only for what is rare: they can be in
    /// another language.
    fn refusal(self, path: &Path, source: &io::Error) -> String {
        let folder = short(path.parent().unwrap_or(path));
        match (kind_of(source), self) {
            (ErrorKind::NotFound, English) => {
                format!("Put it back in {folder}, or choose it again where it is now.")
            }
            (ErrorKind::NotFound, French) => {
                format!("Remettez-le dans {folder}, ou choisissez-le à nouveau là où il est.")
            }
            (ErrorKind::PermissionDenied, English) => format!(
                "Close the programs that use it and check that you have access to it, then try again. It is in {folder}."
            ),
            (ErrorKind::PermissionDenied, French) => format!(
                "Fermez les programmes qui l’utilisent et vérifiez que vous y avez accès, puis réessayez. Il est dans {folder}."
            ),
            (ErrorKind::StorageFull, English) => {
                format!("The disk is full. Free some space, then try again. The file goes in {folder}.")
            }
            (ErrorKind::StorageFull, French) => {
                format!("Le disque est plein. Libérez de la place, puis réessayez. Le fichier va dans {folder}.")
            }
            (_, English) => format!("Try again. The system says: {source} ({folder})"),
            (_, French) => format!("Réessayez. Le système dit\u{a0}: {source} ({folder})"),
        }
    }

    /// Both of them, under a title that says something else.
    fn whole_refusal(self, path: &Path, source: &io::Error) -> String {
        in_one_text([self.out_of_reach(path), self.refusal(path, source)])
    }

    /// Why the translation could not go in a file for the players.
    pub fn export_failure(self, error: &Error) -> [String; 2] {
        let title = match self {
            English => "The export failed",
            French => "L’export a échoué",
        };
        let help = match error {
            Error::Io { path, source } => {
                let folder = short(path.parent().unwrap_or(path));
                match (kind_of(source), self) {
                    (ErrorKind::NotFound, English) => {
                        format!("The folder {folder} does not exist. Choose another one.")
                    }
                    (ErrorKind::NotFound, French) => {
                        format!("Le dossier {folder} n’existe pas. Choisissez-en un autre.")
                    }
                    (ErrorKind::AlreadyExists, English) => {
                        format!("Another file has this name: {}. Choose another name.", short(path))
                    }
                    (ErrorKind::AlreadyExists, French) => {
                        format!("Un autre fichier a ce nom\u{a0}: {}. Choisissez un autre nom.", short(path))
                    }
                    (ErrorKind::PermissionDenied, English) => {
                        format!("You do not have the right to write in {folder}. Choose another folder.")
                    }
                    (ErrorKind::PermissionDenied, French) => {
                        format!("Vous n’avez pas le droit d’écrire dans {folder}. Choisissez un autre dossier.")
                    }
                    _ => self.whole_refusal(path, source),
                }
            }
            _ => self.error(error),
        };
        [title.to_owned(), help]
    }

    /// The same in one text.
    pub fn export_error(self, error: &Error) -> String {
        in_one_text(self.export_failure(error))
    }

    /// What a command does first, with the path that it was given.
    pub fn reading(self, path: &Path) -> String {
        match self {
            English => format!("Reading {}", short(path)),
            French => format!("Lecture de {}", short(path)),
        }
    }

    pub fn problem(self, kind: &ProblemKind) -> String {
        match (kind, self) {
            (ProblemKind::NotUtf8, English) => "This file is not in UTF-8. Save it again as UTF-8.".into(),
            (ProblemKind::NotUtf8, French) => {
                "Ce fichier n’est pas en UTF-8. Enregistrez-le à nouveau en UTF-8.".into()
            }
            (ProblemKind::Syntax(mistake), _) => self.mistake(*mistake).into(),
            (ProblemKind::UnknownFile, English) => "The game has no file of this name.".into(),
            (ProblemKind::UnknownFile, French) => "Le jeu n’a aucun fichier de ce nom.".into(),
            (ProblemKind::SameTexts(other), English) => format!("{other} has the same texts. This file is left out."),
            (ProblemKind::SameTexts(other), French) => {
                format!("{other} a les mêmes textes. Ce fichier est laissé de côté.")
            }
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
            (ProblemKind::MissingWord(word), English) => {
                format!("The launcher writes something in the place of {word}: keep it in the text.")
            }
            (ProblemKind::MissingWord(word), French) => {
                format!("Le launcher remplace {word} par autre chose : gardez-le dans le texte.")
            }
            (ProblemKind::UnknownLauncher, English) => {
                "The patcher does not know this launcher. It stays as it is, in its own language.".into()
            }
            (ProblemKind::UnknownLauncher, French) => {
                "Le patcher ne connaît pas ce launcher. Il reste tel quel, dans sa langue.".into()
            }
            (ProblemKind::Links(0), English) => "The original has no {link}…{/link}: remove them.".into(),
            (ProblemKind::Links(count), English) => {
                format!("The original has {count} {{link}}…{{/link}}: write the same number.")
            }
            (ProblemKind::Links(0), French) => "L’original n’a pas de {link}…{/link} : retirez-les.".into(),
            (ProblemKind::Links(count), French) => {
                format!("L’original a {count} {{link}}…{{/link}} : écrivez-en autant.")
            }
            (ProblemKind::BoardTooLong { lines, room }, English) => {
                format!("This message takes {lines} lines and has room for {room}.")
            }
            (ProblemKind::BoardTooLong { lines, room }, French) => {
                format!("Ce message prend {lines} lignes, et il n’y a de place que pour {room}.")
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
                format!("Cette page est plus longue de {percent} % que la plus longue du jeu.")
            }
            (ProblemKind::MissingCharacter(c), English) => {
                format!("The font has no “{c}”. Put one that has it in a folder named “font”, next to patch.toml.")
            }
            (ProblemKind::MissingCharacter(c), French) => {
                format!(
                    "La police n’a pas de « {c} ». Mettez-en une qui l’a dans un dossier « font », à côté de patch.toml."
                )
            }
            (ProblemKind::NoFontForWords, English) => {
                "The words of a picture have one font, and none has all these letters. Put one that does in a folder named “font”, next to patch.toml.".into()
            }
            (ProblemKind::NoFontForWords, French) => {
                "Les mots d’une image ont une seule police, et aucune n’a toutes ces lettres. Mettez-en une qui les a toutes dans un dossier « font », à côté de patch.toml.".into()
            }
            (ProblemKind::BadPicture(_), English) => {
                "This PNG can’t be read. Export it again from your drawing program.".into()
            }
            (ProblemKind::BadPicture(_), French) => {
                "Ce PNG est illisible. Exportez-le à nouveau depuis votre logiciel de dessin.".into()
            }
            (ProblemKind::PictureSize(official, own), English) => {
                format!(
                    "This picture is {} × {}. Resize it to {} × {}, like the original.",
                    own.0, own.1, official.0, official.1
                )
            }
            (ProblemKind::PictureSize(official, own), French) => {
                format!(
                    "Cette image fait {} × {}. Redimensionnez-la en {} × {}, comme l’originale.",
                    own.0, own.1, official.0, official.1
                )
            }
            (ProblemKind::PictureChanged(name), English) => {
                format!(
                    "The game has another version of the picture {name}, and keeps it. Save it as a PNG, draw yours from it, then replace it."
                )
            }
            (ProblemKind::PictureChanged(name), French) => {
                format!(
                    "Le jeu a une autre version de l’image {name}, et la garde. Enregistrez-la en PNG, dessinez la vôtre à partir d’elle, puis remplacez-la."
                )
            }
            (ProblemKind::PictureOfAnotherVersion(name), English) => {
                format!(
                    "The picture {name} of this translation is for another version of the game. Yours keeps its own, with the translated words of pictures.po."
                )
            }
            (ProblemKind::PictureOfAnotherVersion(name), French) => {
                format!(
                    "L’image {name} de cette traduction est faite pour une autre version du jeu. La vôtre garde la sienne, avec les mots traduits de pictures.po."
                )
            }
            (ProblemKind::WordsTooLong(percent), English) => {
                format!("These words are {percent}% too long: the letters get very small.")
            }
            (ProblemKind::WordsTooLong(percent), French) => {
                format!("Ces mots sont trop longs de {percent} % : les lettres deviennent très petites.")
            }
            (ProblemKind::BadFont, English) => "This font cannot be read. Use a TTF or OTF file.".into(),
            (ProblemKind::BadFont, French) => "Cette police est illisible. Utilisez un fichier TTF ou OTF.".into(),
            (ProblemKind::Video(mistake), _) => self.video_mistake(mistake),
        }
    }

    fn video_mistake(self, mistake: &videos::Mistake) -> String {
        use videos::Mistake;
        match (mistake, self) {
            (Mistake::Unreadable, English) => {
                "This line of the file can’t be read. Look for a quote, a bracket or an = that is missing.".into()
            }
            (Mistake::Unreadable, French) => {
                "Cette ligne du fichier est illisible. Cherchez un guillemet, un crochet ou un = qui manque.".into()
            }
            (Mistake::TooLarge, English) => "This file is too large to be the lines of a video.".into(),
            (Mistake::TooLarge, French) => "Ce fichier est trop gros pour être les lignes d’une vidéo.".into(),
            (Mistake::Missing(key), English) => format!("“{key}” is missing."),
            (Mistake::Missing(key), French) => format!("Il manque « {key} »."),
            (Mistake::Unknown(key), English) => format!("“{key}” has no meaning here."),
            (Mistake::Unknown(key), French) => format!("« {key} » n’a pas de sens ici."),
            (Mistake::BadValue(key), English) => {
                format!("The value of “{key}” is of the wrong kind, too large or too small.")
            }
            (Mistake::BadValue(key), French) => {
                format!("La valeur de « {key} » n’est pas du bon type, ou elle est trop grande ou trop petite.")
            }
            (Mistake::BadColor(color), English) => format!("“{color}” is not a color. Write it like #ffd24a."),
            (Mistake::BadColor(color), French) => {
                format!("« {color} » n’est pas une couleur. Écrivez-la comme #ffd24a.")
            }
            (Mistake::UnknownShape(name), English) => {
                format!("The shape “{name}” does not exist. There are rect, oval, pen and polygon.")
            }
            (Mistake::UnknownShape(name), French) => {
                format!("La forme « {name} » n’existe pas. Il y a rect, oval, pen et polygon.")
            }
            (Mistake::UnknownVersion(name), English) => {
                format!("The game has no version “{name}”. There are {}.", Edition::ALL.map(Edition::name).join(", "))
            }
            (Mistake::UnknownVersion(name), French) => {
                format!("Le jeu n’a pas de version « {name} ». Il y a {}.", Edition::ALL.map(Edition::name).join(", "))
            }
            (Mistake::Backwards, English) => "The end is not after the start.".into(),
            (Mistake::Backwards, French) => "La fin n’est pas après le début.".into(),
            (Mistake::TwoPaths, English) => {
                "The line follows a point and a surface. Remove [line.track] or [line.surface].".into()
            }
            (Mistake::TwoPaths, French) => {
                "La ligne suit un point et une surface. Retirez [line.track] ou [line.surface].".into()
            }
            (Mistake::Disorder(key), English) => format!("The times of “{key}” must go up, each one once."),
            (Mistake::Disorder(key), French) => {
                format!("Les temps de « {key} » doivent aller en montant, chacun une seule fois.")
            }
            (Mistake::KeyOutside, English) => "This key is at a time when the line does not show.".into(),
            (Mistake::KeyOutside, French) => "Ce réglage est à un moment où la ligne ne se voit pas.".into(),
            (Mistake::BadSurface, English) => {
                "The corners of the surface cross, or turn over, at one of its times.".into()
            }
            (Mistake::BadSurface, French) => {
                "Les coins de la surface se croisent, ou se retournent, à l’un de ses temps.".into()
            }
            (Mistake::TwoTags(tag), English) => format!("The tag {{{tag}}} is there twice. Keep one."),
            (Mistake::TwoTags(tag), French) => format!("La balise {{{tag}}} est là deux fois. Gardez-en une."),
            (Mistake::Empty, English) => "The line shows nothing: it has no text and no drawing.".into(),
            (Mistake::Empty, French) => "La ligne ne montre rien : elle n’a ni texte ni dessin.".into(),
            (Mistake::AfterTheEnd, English) => "The line goes on after the end of the video.".into(),
            (Mistake::AfterTheEnd, French) => "La ligne dépasse la fin de la vidéo.".into(),
            (Mistake::OffScreen, English) => "A part of the text is out of the screen.".into(),
            (Mistake::OffScreen, French) => "Une partie du texte sort de l’écran.".into(),
            (Mistake::NotShown, English) => {
                "The game cannot show text above this video. Its lines only appear when they are burned into the videos."
                    .into()
            }
            (Mistake::NotShown, French) => {
                "Le jeu ne peut pas afficher de texte sur cette vidéo. Ses lignes n’apparaissent que si elles sont incrustées dans les vidéos."
                    .into()
            }
            (Mistake::NoVideo, English) => {
                "The game has no file for this video, or a damaged one: its lines stay in the translation only. In Steam, verify the integrity of the game files."
                    .into()
            }
            (Mistake::NoVideo, French) => {
                "Le fichier de cette vidéo manque dans le jeu ou est abîmé : ses lignes restent dans la traduction. Dans Steam, vérifiez l’intégrité des fichiers du jeu."
                    .into()
            }
            (Mistake::TooMuch, English) => {
                "The game does not have the time to load this line: too much changes on the screen around it. It only appears when the lines are burned into the videos."
                    .into()
            }
            (Mistake::TooMuch, French) => {
                "Le jeu n’a pas le temps de charger cette ligne : trop de choses changent à l’écran autour d’elle. Elle n’apparaît que si les lignes sont incrustées dans les vidéos."
                    .into()
            }
        }
    }

    fn mistake(self, mistake: Mistake) -> &'static str {
        match (mistake, self) {
            (Mistake::Keyword, English) => {
                "The file is ignored: this line starts with something other than msgid, msgstr, msgctxt or #."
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

/// The screens where the words of the pictures are, in French.
const SCREENS: [(&str, [&str; 2]); 14] = [
    ("Title screen", ["Title screen", "Écran titre"]),
    ("Save screen", ["Save", "Sauvegarder"]),
    ("Load screen", ["Load", "Charger"]),
    ("Quick load screen", ["Quick load", "Charger (rapide)"]),
    ("Menu and key guide", ["In-game menu", "Menu en jeu"]),
    ("Chapter list", ["Ending list", "Liste des fins"]),
    ("Picture gallery", ["Picture gallery", "Galerie d’images"]),
    ("Movie gallery", ["Movie gallery", "Galerie de vidéos"]),
    ("Music player", ["Music player", "Musiques"]),
    ("Glossary", ["Glossary", "Glossaire"]),
    ("Backlog", ["Backlog", "Historique"]),
    ("Phone", ["Phone", "Téléphone"]),
    ("Help, keyboard and mouse", ["Help: keyboard", "Aide\u{a0}: clavier"]),
    ("Help, controller", ["Help: controller", "Aide\u{a0}: manette"]),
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

/// The code of a language that someone wrote in its own words.
pub fn code_of(name: &str) -> Option<&'static str> {
    let wanted = name.trim().to_lowercase();
    COMMON.into_iter().find(|(_, known)| known.to_lowercase() == wanted).map(|(code, _)| code)
}

/// A path, with `~` for the folder of the player.
pub fn short(path: &Path) -> String {
    let home = std::env::home_dir().filter(|home| home.parent().is_some());
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) if !cfg!(windows) => Path::new("~").join(rest).display().to_string(),
        _ => path.display().to_string(),
    }
}

/// The same for a file that the engine names.
fn short_name(file: &str) -> String {
    short(Path::new(file))
}

fn is_a_picture(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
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
    place_of(&problem.file, problem.line)
}

/// Line 0 stands for all of the file.
fn place_of(file: &str, line: usize) -> String {
    if line == 0 { file.to_owned() } else { format!("{file}:{line}") }
}

/// The title of an error and what to do, one after the other.
fn in_one_text([title, help]: [String; 2]) -> String {
    if help.is_empty() { title + "." } else { format!("{title}. {help}") }
}

fn kind_of(error: &io::Error) -> ErrorKind {
    if is_held(error) { ErrorKind::PermissionDenied } else { error.kind() }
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
        let names = ["98 title", "98 text 2", "category", "page 9 line 62", "Options", "Title screen"];
        let french = names.map(|name| French.context(Section::Tips, name));
        assert_eq!(
            french,
            ["Terme 98", "Définition 98, page 2", "Catégorie", "Page 9, ligne 62", "Options", "Écran titre"]
        );
        let english = names.map(|name| English.context(Section::Tips, name));
        assert_eq!(
            english,
            ["Term 98", "Definition 98, page 2", "Category", "Page 9, line 62", "Options", "Title screen"]
        );
        let mail = |name| French.kind(Section::Phone, name);
        assert_eq!([mail("4 text"), mail("subject"), mail("page 9 line 62")], [Some("Message"), Some("Objet"), None]);
    }

    #[test]
    fn the_words_of_a_picture_are_counted() {
        assert_eq!([English.words(1, 0), English.words(2, 1)], ["0 of 1 translated", "1 of 2 translated"]);
        assert_eq!([French.words(1, 1), French.words(3, 2)], ["1 texte, 1 traduit", "3 textes, 2 traduits"]);
        assert_eq!([French.words_done(48, 1), French.words_done(3, 2)], ["1/48 traduit", "2/3 traduits"]);
    }

    #[test]
    fn what_would_be_lost_is_told() {
        assert_eq!(English.would_be_lost(1, 0, [false, false]), "If you quit now, 1 text is lost.");
        assert_eq!(English.would_be_lost(0, 0, [false, true]), "If you quit now, your last notes are lost.");
        assert_eq!(
            English.would_be_lost(1234, 0, [true, true]),
            "If you quit now, 1,234 texts, your changes in the details and your last notes are lost."
        );
        assert_eq!(French.would_be_lost(1, 0, [false, false]), "Si vous quittez maintenant, 1 texte est perdu.");
        assert_eq!(
            French.would_be_lost(0, 1, [false, false]),
            "Si vous quittez maintenant, vos changements dans 1 vidéo sont perdus."
        );
        assert_eq!(
            French.would_be_lost(0, 0, [false, true]),
            "Si vous quittez maintenant, vos dernières notes sont perdues."
        );
        assert_eq!(
            French.would_be_lost(1, 0, [true, false]),
            "Si vous quittez maintenant, 1 texte et vos changements dans la fiche sont perdus."
        );
    }

    #[test]
    fn thousands_are_apart() {
        assert_eq!([0, 412, 33_170].map(|number| English.number(number)), ["0", "412", "33,170"]);
        assert_eq!(French.number(1_234_567), "1\u{A0}234\u{A0}567");
    }

    #[test]
    fn a_language_is_known_by_its_own_name() {
        assert_eq!([code_of(" français "), code_of("Português (Brasil)")], [Some("fr"), Some("pt-BR")]);
        assert_eq!([code_of("fr"), code_of("Esperanto")], [None, None]);
    }

    #[test]
    fn french_lines_never_start_with_a_sign() {
        let can_break =
            |text: &String| [" :", " ?", " !", " ;", " %", "« ", " »"].iter().any(|space| text.contains(space));
        let io = |kind: ErrorKind| Error::Io { path: "a/b".into(), source: kind.into() };
        let kinds = [ErrorKind::NotFound, ErrorKind::PermissionDenied, ErrorKind::StorageFull, ErrorKind::TimedOut];
        let mut errors: Vec<_> = kinds.into_iter().map(io).collect();
        errors.extend([
            Error::NotAGame("a".into()),
            Error::GameRunning,
            Error::BadGameFile { file: "a".into(), reason: "b".into() },
            Error::WrongGameVersion { matching: 1, total: 2 },
            Error::WrongEdition { wanted: Edition::Japanese, found: Edition::English },
            Error::NotATranslation("a".into()),
            Error::NewerFormat("a".into()),
            Error::BadTranslation { file: "a".into(), reason: "b".into() },
            Error::BadText { file: "a".into(), line: 1 },
            Error::DiskFull { path: "a".into(), needed: 1, available: 0 },
            Error::BackupMissing("a".into()),
            Error::FolderNotEmpty("a".into()),
        ]);
        let said = errors.iter().flat_map(|error| {
            [French.error(error), French.error_in_the_studio(error), French.export_failure(error).concat()]
        });
        let failures = [
            Failure::Offline,
            Failure::Damaged,
            Failure::Folder("a/b".into(), ErrorKind::PermissionDenied.into()),
            Failure::Broken,
        ];
        let said = said.chain(failures.iter().map(|failure| French.update_failure(failure).concat()));
        let others = [
            French.forgotten(1, &["a".into()]).concat(),
            French.and_others(1),
            French.and_others(2),
            French.export_failure(&io(ErrorKind::AlreadyExists)).concat(),
            French.nothing_found_in("a"),
            French.no_picture_in("a"),
            French.note(Section::Tips, "a"),
            French.texts_of("a"),
            French.better_in(Edition::Japanese),
            French.other_language_help(Edition::Japanese, Edition::English),
            French.starts_from(Edition::English),
            French.starts_from(Edition::SimplifiedChinese),
        ];
        let mistakes = {
            use videos::Mistake;
            let name = || "a".to_owned();
            [
                Mistake::Unreadable,
                Mistake::TooLarge,
                Mistake::Missing("a"),
                Mistake::Unknown(name()),
                Mistake::BadValue("a"),
                Mistake::BadColor(name()),
                Mistake::UnknownShape(name()),
                Mistake::UnknownVersion(name()),
                Mistake::Backwards,
                Mistake::TwoPaths,
                Mistake::Disorder("a"),
                Mistake::KeyOutside,
                Mistake::BadSurface,
                Mistake::TwoTags(name()),
                Mistake::Empty,
                Mistake::AfterTheEnd,
                Mistake::OffScreen,
                Mistake::NotShown,
                Mistake::NoVideo,
                Mistake::TooMuch,
            ]
        };
        let mistakes = mistakes.map(|mistake| French.problem(&ProblemKind::Video(mistake)));
        let said = said.chain(others).chain(mistakes);
        let texts = TEXTS.iter().map(|[_, french]| (*french).to_owned()).chain(said);
        assert_eq!(texts.filter(can_break).collect::<Vec<_>>(), [""; 0]);
    }

    #[test]
    fn a_shortcut_stays_on_one_line() {
        let can_break = |text: &&str| {
            ["Ctrl +", "+ F", "+ Enter", "+ Entrée", "Shift +", "Maj +"].iter().any(|keys| text.contains(keys))
        };
        assert_eq!(TEXTS.iter().flatten().copied().filter(can_break).collect::<Vec<_>>(), [""; 0]);
    }

    #[test]
    fn errors_say_what_to_do() {
        let broken = Error::BadText { file: "story/SG00_01.po".into(), line: 12 };
        assert!(English.error(&broken).contains("Repair story/SG00_01.po:12 in a text editor"));
        // The player downloads the translation again. Its author repairs it.
        let unreadable = Error::BadTranslation { file: "patch.toml".into(), reason: "line 2: expected a value".into() };
        assert!(English.error(&unreadable).contains("Download it again"));
        let help = English.error_in_the_studio(&unreadable);
        assert!(help.ends_with("reads it again by itself: patch.toml, line 2: expected a value"), "{help}");
        // Another program uses the file.
        let held = Error::Io { path: "script.mpk".into(), source: io::Error::from_raw_os_error(32) };
        assert_eq!(English.error(&held).contains("Close the programs"), cfg!(windows));
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(English.size(204_800_000), "205\u{A0}MB");
        assert_eq!(French.size(1_500_000_000), "1,5\u{A0}Go");
    }
}
