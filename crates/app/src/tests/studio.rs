//! The studio when something goes wrong: a folder that moves, a disk that refuses, someone else who writes.

use eframe::egui::{TextureHandle, Ui};
use sgp_engine::Image;

use super::page::double_click;
use super::*;
use crate::app::Action;
use crate::studio::Filter;
use crate::widgets;

/// Something that someone does, with its name.
type Gesture<'a> = (&'a str, &'a dyn Fn(&mut Harness<'_, App>));

/// A file of the translation that lacks its end.
const UNREADABLE: &str = "format = 1\nname = ";

pub fn state<'a>(window: &'a mut Harness<'_, App>) -> &'a mut Studio {
    window.state_mut().studio.as_mut().unwrap()
}

/// What a file of the translation has.
fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A picture that can take the place of the sign.
pub fn sign(light: u8) -> Vec<u8> {
    Image { width: 320, height: 160, pixels: vec![light; 320 * 160 * 4] }.to_png()
}

/// The pictures of the studio, and the file that takes the place of the sign.
pub fn open_on_a_sign(bench: &Bench, png: &[u8]) -> (Harness<'static, App>, PathBuf) {
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    bench.folder.write("Esperanto/images/system/SIGN.png", png);
    let mut window = open(bench.app(Language::English, vec![translation.path.clone()]), USUAL, true);
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    state(&mut window).gallery.select_named("system/SIGN");
    wait_for_the_studio(&mut window);
    (window, translation.path.join("images/system/SIGN.png"))
}

#[test]
fn a_folder_that_moves_is_not_made_again() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let folder = studio(&window).folder().to_owned();
    let elsewhere = folder.with_file_name("Esperanto-2");
    insist(|| std::fs::rename(&folder, &elsewhere));
    wait(&mut window);
    assert!(tells(&window, "Put it back in "));
    write(&mut window, "J’ouvre.");
    wait(&mut window);
    assert!(!studio(&window).is_saved());
    assert!(!folder.exists(), "the texts would be in two places");
    insist(|| std::fs::rename(&elsewhere, &folder));
    wait(&mut window);
    assert!(studio(&window).is_saved() && studio(&window).message.is_none());
    let scene = read(folder.join("text/story/SG00_01.po"));
    assert!(scene.contains("J’ouvre.") && scene.contains("Qui est là"));
}

#[test]
fn a_text_that_is_not_saved_is_told_until_it_is() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let scene = studio(&window).folder().join("text/story/SG00_01.po");
    let in_the_way = scene.with_extension("tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    write(&mut window, "J’ouvre.");
    wait(&mut window);
    assert!(tells(&window, "Your last changes are not saved"));
    let told = studio(&window).told;
    click(&mut window, "Try again");
    assert!(tells(&window, "Your last changes are not saved"));
    assert!(studio(&window).told > told, "the same words are said again");
    // What someone has read does not come back by itself, but the name of the translation still says it.
    click(&mut window, "Close");
    wait(&mut window);
    assert!(studio(&window).message.is_none());
    window.get_by_label_contains("translated · Not saved");
    insist(|| std::fs::remove_dir(&in_the_way));
    press_with(&mut window, Modifiers::COMMAND, Key::S);
    assert!(studio(&window).is_saved() && studio(&window).message.is_none());
    assert!(read(scene).contains("J’ouvre."));
}

/// Someone who goes to another window may close the computer there.
#[test]
fn the_texts_are_saved_when_the_window_is_left() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    write(&mut window, "J’ouvre.");
    assert!(!studio(&window).is_saved());
    window.input_mut().focused = false;
    window.step();
    assert!(studio(&window).is_saved());
    assert!(read(studio(&window).folder().join("text/story/SG00_01.po")).contains("J’ouvre."));
}

#[test]
fn a_drawing_is_never_lost() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    let folder = studio(&window).folder().to_owned();
    let details = read(folder.join("patch.toml"));
    // The studio leaves what it cannot read alone.
    std::fs::write(folder.join("patch.toml"), UNREADABLE).unwrap();
    click(&mut window, "Restore the original");
    assert!(own.is_file() || window.query_by_label("Put yours back").is_some());
    wait(&mut window);
    assert!(own.is_file() || window.query_by_label("Put yours back").is_some());
    std::fs::write(folder.join("patch.toml"), details).unwrap();
    wait(&mut window);
    if window.query_by_label("Put yours back").is_some() {
        click(&mut window, "Put yours back");
    }
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));

    // Whatever someone does next, it stays at hand.
    let other = bench.folder.path.join("other.png");
    let gestures: [Gesture<'_>; 6] = [
        ("a picture is saved", &|window| click(window, "Save as a PNG")),
        ("the translation is exported", &|window| {
            window.state_mut().chosen(Choice::Export, bench.folder.path.join("Esperanto-1.sgpatch"));
        }),
        ("another picture is refused", &|window| {
            std::fs::write(&other, "not a picture").unwrap();
            window.state_mut().studio.as_mut().unwrap().replacing = Some("system/SIGN".into());
            window.state_mut().chosen(Choice::Picture, other.clone());
        }),
        ("two files are dropped", &|window| {
            for _ in 0..2 {
                window.input_mut().dropped_files.push(Arc::new(Dropped(other.clone())));
            }
        }),
        ("the message is closed", &|window| click(window, "Close")),
        ("Escape is pressed", &|window| press(window, &[Key::Escape])),
    ];
    click(&mut window, "Restore the original");
    for (name, gesture) in gestures {
        gesture(&mut window);
        window.run_steps(4);
        assert!(window.query_by_label("Put yours back").is_some(), "after {name}");
    }
    click(&mut window, "Put yours back");
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));

    // Another picture takes its place, then a text cannot be saved: the drawing is still at hand.
    std::fs::write(&other, sign(90)).unwrap();
    drop_on(&mut window, &other);
    assert_eq!(std::fs::read(&own).unwrap(), sign(90));
    std::fs::create_dir(folder.join("text/story/SG00_01.tmp")).unwrap();
    state(&mut window).write(Place { file: 0, line: 1 }, "J’ouvre.", false);
    wait(&mut window);
    click(&mut window, "Put the former one back");
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
    assert!(tells(&window, "Your last changes are not saved"));
}

/// A drawing that cannot come back is nowhere else than in the window.
#[test]
fn the_window_does_not_close_over_a_drawing() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    click(&mut window, "Restore the original");
    let in_the_way = own.with_extension("tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    click(&mut window, "Put yours back");
    assert!(tells(&window, "Your picture could not be put back"));
    assert!(is_kept_open(&mut window));
    click(&mut window, "Back to the studio");
    assert!(window.state().dialog.is_none());
    assert!(tells(&window, "Your picture could not be put back"));
    // The same disk refuses a text too.
    let scene = studio(&window).folder().join("text/story/SG00_01.tmp");
    std::fs::create_dir(&scene).unwrap();
    state(&mut window).write(Place { file: 0, line: 1 }, "J’ouvre.", false);
    assert!(is_kept_open(&mut window));
    assert!(window.query_all_by_label_contains("1 text is lost.\nIf you quit now, your picture is lost.").count() > 0);
    click(&mut window, "Back to the studio");
    insist(|| std::fs::remove_dir(&scene));
    insist(|| std::fs::remove_dir(&in_the_way));
    assert!(!is_kept_open(&mut window));
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
}

/// Neither Escape nor a cross throws it away, and the studio does not leave without it.
#[test]
fn a_drawing_that_cannot_come_back_is_tried_again() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    let in_the_way = own.with_extension("tmp");
    click(&mut window, "Restore the original");
    std::fs::create_dir(&in_the_way).unwrap();
    click(&mut window, "Put yours back");
    assert!(tells(&window, "It is only in this window now."));
    press(&mut window, &[Key::Escape]);
    assert!(studio(&window).holds_a_picture() && window.query_by_label("Close").is_none());
    click(&mut window, "Back to the translations");
    assert!(window.state().is_in_studio && tells(&window, "It is only in this window now."));
    insist(|| std::fs::remove_dir(&in_the_way));
    click(&mut window, "Try again");
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
    assert!(!studio(&window).holds_a_picture() && !studio(&window).is_telling());
}

/// Its header is good, and its end is missing: an editor was writing it. The game would keep the original.
#[test]
fn a_damaged_picture_is_told_next_to_it() {
    const TOLD: &str = "This PNG can’t be read. Export it again from your drawing program.";
    let bench = Bench::new();
    let png = sign(200);
    let (mut window, own) = open_on_a_sign(&bench, &png[..png.len() / 2]);
    assert!(tells(&window, TOLD));
    window.get_by_label("Door, Ignored");
    assert!(!studio(&window).is_telling(), "the original is on the screen, without words over it");
    let word = studio(&window).project.words_in("system/SIGN")[0];
    let original = studio(&window).project.original(word).text.to_owned();
    window.get_by_role_and_label(Role::TextInput, &original);
    std::fs::write(&own, png).unwrap();
    wait(&mut window);
    wait_for_the_studio(&mut window);
    assert!(!tells(&window, TOLD));
    window.get_by_label("Door, Replaced");
    assert!(studio(&window).gallery.thumbnail("system/SIGN").is_some());
}

/// What it has to be is only true for this picture.
#[test]
fn a_refusal_leaves_with_its_picture() {
    let bench = Bench::new();
    let (mut window, _) = open_on_a_sign(&bench, &sign(200));
    let small = bench.folder.path.join("small.png");
    std::fs::write(&small, Image { width: 40, height: 30, pixels: vec![200; 40 * 30 * 4] }.to_png()).unwrap();
    let ways_out: [Gesture<'_>; 2] = [
        ("another picture", &|window| state(window).gallery.select_named("system/DATA01")),
        ("another part", &|window| click(window, "Dialogue")),
    ];
    for (name, leave) in ways_out {
        click(&mut window, "Pictures");
        state(&mut window).gallery.select_named("system/SIGN");
        wait_for_the_studio(&mut window);
        drop_on(&mut window, &small);
        assert!(tells(&window, "Resize it to 320 × 160"));
        leave(&mut window);
        window.run_steps(4);
        assert!(!studio(&window).is_telling(), "still told on {name}");
    }
    click(&mut window, "Pictures");
    for _ in 0..2 {
        window.input_mut().dropped_files.push(Arc::new(Dropped(small.clone())));
    }
    window.run_steps(4);
    assert!(tells(&window, "Drop one picture at a time."));
    click(&mut window, "Menus");
    assert!(!studio(&window).is_telling());
}

/// An agent can leave all its texts to review.
#[test]
fn says_why_nothing_can_be_installed() {
    const WHY: &str = "All that is translated is still to review. The game only gets accepted texts.";
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, &format!("#, fuzzy\n{SCENE}"), USUAL);
    let reason = |window: &Harness<'_, App>| {
        let install = window.get_by_label("Install").accesskit_node();
        install.is_disabled().then(|| install.description().unwrap_or_default())
    };
    assert_eq!(reason(&window).as_deref(), Some(WHY));
    click(&mut window, "Back to the translations");
    settle(&mut window);
    assert_eq!((reason(&window).as_deref(), shows(&window, WHY)), (Some(WHY), 1));
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    state(&mut window).select(Place { file: 0, line: 0 });
    window.run_steps(3);
    window.get_by_role_and_label(Role::Switch, "To review").click();
    window.run_steps(3);
    assert_eq!(reason(&window), None);
}

/// The words of a picture show on its thumbnail, and an agent that writes elsewhere does not make it blink.
#[test]
fn a_thumbnail_follows_its_words() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let folder = studio(&window).folder().to_owned();
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    let thumbnail = |window: &Harness<'_, App>| studio(window).gallery.thumbnail("system/SIGN").map(TextureHandle::id);
    let before = thumbnail(&window);
    assert!(before.is_some());
    let word = studio(&window).project.words_in("system/SIGN")[0];
    state(&mut window).write(word, "OUVERT", false);
    window.run_steps(2);
    wait_for_the_studio(&mut window);
    assert_ne!(thumbnail(&window), before);
    for turn in 0..3 {
        std::fs::write(folder.join("text/story/SG00_01.po"), SCENE.replace("là", &format!("là {turn}"))).unwrap();
        let_it_look(&window);
        for _ in 0..8 {
            window.step();
            assert!(thumbnail(&window).is_some());
        }
    }
}

/// The disk of the game is away for a while, or Steam repairs its files.
#[test]
fn what_the_game_could_not_give_comes_back() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let files = bench.game.root().join("USRDIR");
    let away = bench.game.root().join("away");
    insist(|| std::fs::rename(&files, &away));
    state(&mut window).select(Place { file: 0, line: 2 });
    window.run_steps(2);
    wait_for_the_studio(&mut window);
    assert!(studio(&window).is_telling());
    // The pictures cannot be listed either. The next look at them does it.
    click(&mut window, "Pictures");
    assert!(studio(&window).message.is_some() && studio(&window).gallery.rows.is_empty());
    insist(|| std::fs::rename(&away, &files));
    click(&mut window, "Close");
    click(&mut window, "Dialogue");
    wait(&mut window);
    wait_for_the_studio(&mut window);
    assert!(!studio(&window).is_telling());
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    assert!(!studio(&window).gallery.rows.is_empty());
    assert!(studio(&window).gallery.thumbnail("system/SIGN").is_some());
}

/// The studio stays open behind the list of translations. The game can move meanwhile.
#[test]
fn reads_the_game_where_it_is_now() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let folder = studio(&window).folder().to_owned();
    click(&mut window, "Back to the translations");
    settle(&mut window);
    let there = bench.folder.path.join("elsewhere");
    insist(|| std::fs::rename(bench.game.root(), &there));
    window.state_mut().chosen(Choice::Game, there);
    settle(&mut window);
    let ctx = window.ctx.clone();
    window.state_mut().act(&ctx, Action::Edit(Location::new(folder)));
    wait_for_the_studio(&mut window);
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    assert!(!studio(&window).is_telling());
    assert!(studio(&window).gallery.thumbnail("system/SIGN").is_some());
}

/// What the filter hides would not be in the list.
#[test]
fn a_file_opens_on_what_the_filter_keeps() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let studio = state(&mut window);
    let names = studio.project.file("names").unwrap();
    let name = Place { file: names, line: 1 };
    studio.write(name, "Mayuri", true);
    studio.set_filter(Filter::ToReview);
    studio.open_set(Set::File(names));
    assert_eq!((studio.current, studio.rows.as_slice()), (name, &[name][..]));
}

/// Nothing is left to read again in an empty text.
#[test]
fn an_emptied_text_is_not_to_review() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    write(&mut window, "J’ouvre.");
    window.get_by_role_and_label(Role::Switch, "To review").click();
    window.run_steps(3);
    assert_eq!(studio(&window).progress_of(Set::File(0)).to_review, 1);
    window.get_by_role_and_label(Role::MultilineTextInput, "Translation").focus();
    press_with(&mut window, Modifiers::COMMAND, Key::A);
    press(&mut window, &[Key::Backspace]);
    assert_eq!(studio(&window).progress_of(Set::File(0)).to_review, 0);
    assert!(window.get_by_role_and_label(Role::Switch, "To review").accesskit_node().is_disabled());
}

#[test]
fn notes_written_by_two_are_both_kept() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let path = studio(&window).folder().join("notes.md");
    choose_in_the_menu(&mut window, "Notes…");
    write(&mut window, "Okabe says vous to Moeka.");
    std::fs::write(&path, "- Mayuri says tu to everyone.\n").unwrap();
    wait(&mut window);
    let has_both = |notes: &str| notes.contains("Okabe says vous to Moeka.") && notes.contains("Mayuri says tu");
    assert!(has_both(&read(path.clone())));
    assert!(has_both(studio(&window).notes()), "what someone else wrote is in the window too");
    // The other one writes the whole file again, while someone goes on here.
    write(&mut window, " So does Suzuha.");
    std::fs::write(&path, "# Tu and vous\n").unwrap();
    wait(&mut window);
    let notes = read(path);
    assert!(notes.contains("So does Suzuha.") && notes.contains("# Tu and vous"));
}

/// Written in an old encoding, notes would lose their accents.
#[test]
fn notes_that_cannot_be_read_are_left_alone() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let path = studio(&window).folder().join("notes.md");
    let notes = b"Mayuri a tutoy\xe9 Okabe.\n";
    std::fs::write(&path, notes).unwrap();
    choose_in_the_menu(&mut window, "Notes…");
    assert!(window.state().dialog.is_none());
    assert!(studio(&window).is_telling());
    wait(&mut window);
    assert_eq!(std::fs::read(&path).unwrap(), notes);
}

/// A copy of the scenes that someone keeps next to them.
#[test]
fn a_copy_of_the_scenes_is_left_out() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE).path;
    bench.folder.write("Esperanto/text/story - Copy/SG00_01.po", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.clone()]), USUAL, true);
    settle(&mut window);
    click(&mut window, "1 problem");
    window.get_by_label_contains("has the same texts. This file is left out.");
    press(&mut window, &[Key::Escape]);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    write(&mut window, "J’ouvre.");
    wait(&mut window);
    assert!(read(translation.join("text/story/SG00_01.po")).contains("J’ouvre."));
    assert_eq!(read(translation.join("text/story - Copy/SG00_01.po")), SCENE);
}

/// What the line under the texts has no room for is in a menu.
#[test]
fn every_tag_can_be_inserted() {
    let tags = ["{tip}…{/tip}", "{glyph 10}", "{color 3}…{/color}"].map(str::to_owned);
    let show = |ui: &mut Ui, (room, inserted): &mut (f32, Vec<String>)| {
        let names = ["All tags", "Other tags"];
        ui.set_max_width(*room);
        ui.horizontal(|ui| inserted.extend(widgets::tags(ui, &tags, "Insert", names).cloned()));
    };
    let window = Harness::builder().with_size(vec2(300.0, 300.0)).with_context_setup(theme::install);
    let mut window = window.build_ui_state(show, (240.0, Vec::new()));
    window.get_by_label(&tags[0]).click();
    window.run_steps(4);
    assert!(window.query_by_label(&tags[2]).is_none());
    window.get_by_label("Other tags").click();
    window.run_steps(4);
    window.get_by_label(&tags[2]).click();
    window.run_steps(4);
    // Without room for one of them, the menu has them all.
    window.state_mut().0 = 80.0;
    window.run_steps(4);
    window.get_by_label("All tags").click();
    window.run_steps(4);
    window.get_by_label(&tags[1]).click();
    window.run_steps(4);
    assert_eq!(window.state().1, [&*tags[0], &tags[2], &tags[1]]);
}

/// In a picture, the keys go on to its next word.
#[test]
fn enter_goes_along_the_words_of_a_picture() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let words = studio(&window).project.words_in("system/SIGN");
    let names: Vec<_> = words.iter().map(|&word| studio(&window).project.original(word).text.to_owned()).collect();
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    click(&mut window, "Door, 0 of 2 translated");
    window.get_by_role_and_label(Role::TextInput, &names[0]).focus();
    window.run_steps(2);
    write(&mut window, "OUVERT");
    press(&mut window, &[Key::Enter]);
    assert_eq!(focused(&window), names[1]);
    write(&mut window, "FERMÉ");
    window.get_by_label("Door, 2 of 2 translated");
}

/// The next text can be in another filter, and there can be others before this one.
#[test]
fn a_filter_says_where_it_ends() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let place = |file: &str, line| Place { file: studio(&window).project.file(file).unwrap(), line };
    let [first, here, last] = [Place { file: 0, line: 2 }, place("tips", 0), place("phone/boards", 0)];
    state(&mut window).write(first, "« Moi. »", true);
    state(&mut window).write(last, "Bonjour.", true);
    state(&mut window).select(here);
    state(&mut window).set_filter(Filter::ToReview);
    window.run_steps(4);
    assert!(tells(&window, "Nothing to review here."));
    click(&mut window, "Go to the first one");
    assert_eq!(studio(&window).current, first);
    let next = |window: &Harness<'_, App>| {
        let button = window.get_by_label("Next").accesskit_node();
        if button.is_disabled() { button.description().unwrap() } else { String::new() }
    };
    assert_eq!(next(&window), "");
    click(&mut window, "Next");
    assert_eq!(studio(&window).current, last);
    assert_eq!(next(&window), "No text of this filter after this one.");
}

/// The words of a search hide the list where it started.
#[test]
fn a_search_goes_back_where_it_started() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    let look_for = |window: &mut Harness<'_, App>, words: &str| {
        press_with(window, Modifiers::COMMAND, Key::F);
        for letter in words.chars() {
            write(window, &letter.to_string());
        }
        assert!(!studio(window).is_choosing, "what was found is listed");
    };
    click(&mut window, "Phone");
    wait_for_the_studio(&mut window);
    assert!(studio(&window).is_choosing);
    look_for(&mut window, "tuttu");
    press(&mut window, &[Key::Escape]);
    assert!(studio(&window).is_choosing);
    // The list is still there after another part.
    look_for(&mut window, "tuttu");
    press_with(&mut window, Modifiers::COMMAND, Key::PageDown);
    press_with(&mut window, Modifiers::COMMAND, Key::PageUp);
    assert_eq!(studio(&window).part, Part::Texts(Section::Phone));
    assert!(studio(&window).is_choosing);
    // Other words take the place of those that are there.
    look_for(&mut window, "nothing");
    // Whoever opens a text that was found is there from now on.
    look_for(&mut window, "tuttu");
    press(&mut window, &[Key::Enter]);
    let found = studio(&window).current;
    assert_eq!(studio(&window).project.original(found).text, "Tutturu!");
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    press(&mut window, &[Key::Escape]);
    assert!(!studio(&window).is_choosing && studio(&window).current == found);
}

/// What asks for the keyboard behind a dialog waits until it is closed.
#[test]
fn a_dialog_keeps_the_keyboard() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    for (part, list) in [("Dialogue", "SG00_01, "), ("Phone", "Mails, ")] {
        click(&mut window, part);
        wait_for_the_studio(&mut window);
        if !studio(&window).is_choosing {
            click(&mut window, "All chapters");
        }
        assert!(focused(&window).starts_with(list), "{}", focused(&window));
        choose_in_the_menu(&mut window, "Notes…");
        let notes = focused(&window);
        state(&mut window).choose();
        window.run_steps(3);
        assert_eq!(focused(&window), notes);
        press(&mut window, &[Key::Escape]);
        assert!(focused(&window).starts_with(list), "{}", focused(&window));
    }
}

/// The files of a chapter go under it: what someone clicked or pressed stays in place.
#[test]
fn a_chapter_opens_or_closes_once() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE).path;
    // Real hands and a real clock: a picture of the window lasts 20 ms.
    let mut window = open_at(bench.app(Language::English, vec![translation]), USUAL, true, 0.02);
    settle(&mut window);
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    click(&mut window, "All chapters");
    let is_open = |window: &Harness<'_, App>| studio(window).open_chapter.is_some();
    assert!(is_open(&window), "the one of the text that is open");
    let place = window.get_by_label_contains("Prologue, ").rect().center();
    double_click(&mut window, place);
    assert!(!is_open(&window));
    window.get_by_label_contains("Prologue, ").focus();
    for opens in [true, false] {
        press(&mut window, &[Key::Enter]);
        assert_eq!(is_open(&window), opens);
        assert!(focused(&window).starts_with("Prologue, "), "{}", focused(&window));
    }
}

/// Someone types a detail that cannot be saved, then types it back as it was.
#[test]
fn not_saved_leaves_when_nothing_is_left_to_save() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    choose_in_the_menu(&mut window, "Details…");
    window.get_by_label("Authors").focus();
    window.run_steps(2);
    let in_the_way = studio(&window).folder().join("patch.tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    write(&mut window, "x");
    wait(&mut window);
    assert!(studio(&window).unsaved.is_some());
    press(&mut window, &[Key::Backspace]);
    insist(|| std::fs::remove_dir(&in_the_way));
    wait(&mut window);
    wait(&mut window);
    assert!(studio(&window).is_saved() && studio(&window).unsaved.is_none() && !studio(&window).is_telling());
}

/// An agent writes in the notes while someone does, and the file cannot be replaced for a while.
#[test]
fn notes_of_someone_else_come_once() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let path = studio(&window).folder().join("notes.md");
    std::fs::write(&path, "Okabe says vous to Moeka.\n").unwrap();
    choose_in_the_menu(&mut window, "Notes…");
    let in_the_way = path.with_extension("tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    write(&mut window, "Me too. ");
    std::fs::write(&path, "Okabe says vous to Moeka.\nMayuri says tu.\n").unwrap();
    for _ in 0..3 {
        wait(&mut window);
    }
    insist(|| std::fs::remove_dir(&in_the_way));
    wait(&mut window);
    wait(&mut window);
    let notes = read(path);
    assert_eq!(notes.matches("Mayuri says tu.").count(), 1, "{notes:?}");
}

/// A space comes first in the search, which finds nothing for it.
#[test]
fn a_search_gives_the_list_of_the_menus_back() {
    let (_folder, mut window) = open_the_studio_with_a_phone();
    click(&mut window, "Phone");
    wait_for_the_studio(&mut window);
    assert!(studio(&window).is_choosing);
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    for letter in [" ", "t", "u"] {
        write(&mut window, letter);
    }
    press(&mut window, &[Key::Escape]);
    assert!(studio(&window).is_choosing);
}
