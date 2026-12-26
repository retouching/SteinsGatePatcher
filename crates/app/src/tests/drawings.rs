//! The drawings that take the place of the pictures of the game: none is lost, whatever the disk does.

use sgp_engine::Image;

use super::studio::{open_on_a_sign, sign, state};
use super::*;

/// A file that is too small for the sign.
fn small(bench: &Bench) -> PathBuf {
    let small = bench.folder.path.join("small.png");
    std::fs::write(&small, Image { width: 40, height: 30, pixels: vec![200; 40 * 30 * 4] }.to_png()).unwrap();
    small
}

/// Another drawing for the sign.
fn other(bench: &Bench) -> PathBuf {
    let other = bench.folder.path.join("other.png");
    std::fs::write(&other, sign(90)).unwrap();
    other
}

/// The drawing could not come back: it is only in the window. No other file makes the window forget it.
#[test]
fn another_file_does_not_let_go_of_a_drawing() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    click(&mut window, "Restore the original");
    let in_the_way = own.with_extension("tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    click(&mut window, "Put yours back");
    // The first one has the wrong size, and the disk refuses the second one too.
    for file in [small(&bench), other(&bench)] {
        drop_on(&mut window, &file);
        assert!(!own.exists() && studio(&window).is_telling());
        assert!(is_kept_open(&mut window), "the drawing is lost after {file:?}");
        click(&mut window, "Back to the studio");
    }
    insist(|| std::fs::remove_dir(&in_the_way));
    click(&mut window, "Try again");
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
}

/// The first drawing could not come back over the second one, and someone asks for the original.
#[test]
fn the_original_does_not_let_go_of_a_drawing() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    drop_on(&mut window, &other(&bench));
    let in_the_way = own.with_extension("tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    click(&mut window, "Put the former one back");
    assert!(tells(&window, "It is only in this window now."));
    click(&mut window, "Restore the original");
    assert_eq!(std::fs::read(&own).unwrap(), sign(90), "nothing has moved");
    insist(|| std::fs::remove_dir(&in_the_way));
    click(&mut window, "Try again");
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
}

/// A drawing program leaves half of its file over a former one.
#[test]
fn the_former_drawing_is_at_hand_when_the_new_one_breaks() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    drop_on(&mut window, &other(&bench));
    let png = sign(90);
    std::fs::write(&own, &png[..png.len() / 2]).unwrap();
    wait(&mut window);
    wait_for_the_studio(&mut window);
    window.get_by_label("Door, Ignored");
    click(&mut window, "Put the former one back");
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
}

/// Two drawings are only in the window. One comes back on the way out, and the other one still cannot.
#[test]
fn says_which_drawing_keeps_the_studio_open() {
    let bench = Bench::new();
    let page = Image { width: 3072, height: 1788, pixels: vec![200; 3072 * 1788 * 4] }.to_png();
    bench.folder.write("Esperanto/images/system/DATA01.png", &page);
    let (mut window, sign_of) = open_on_a_sign(&bench, &sign(200));
    let page_of = sign_of.with_file_name("DATA01.png");
    for (name, own) in [("system/DATA01", &page_of), ("system/SIGN", &sign_of)] {
        state(&mut window).gallery.select_named(name);
        wait_for_the_studio(&mut window);
        click(&mut window, "Restore the original");
        std::fs::create_dir(own.with_extension("tmp")).unwrap();
        click(&mut window, "Put yours back");
        assert!(tells(&window, "It is only in this window now."), "{name}");
    }
    insist(|| std::fs::remove_dir(sign_of.with_extension("tmp")));
    click(&mut window, "Back to the translations");
    assert!(sign_of.exists() && !page_of.exists());
    assert!(window.state().is_in_studio && tells(&window, "It is only in this window now."));
}

/// The dialog of the system was open while someone went to another part.
#[test]
fn a_refused_file_is_told_next_to_its_picture() {
    let bench = Bench::new();
    let (mut window, own) = open_on_a_sign(&bench, &sign(200));
    state(&mut window).replacing = Some("system/SIGN".into());
    click(&mut window, "Dialogue");
    window.state_mut().chosen(Choice::Picture, small(&bench));
    window.run_steps(4);
    assert!(studio(&window).part == Part::Pictures && tells(&window, "Resize it to 320 × 160"));
    assert_eq!(std::fs::read(&own).unwrap(), sign(200));
}

/// The words of a picture that is replaced have no field: a click on the original enlarges it.
#[test]
fn the_original_of_a_replaced_picture_can_be_enlarged() {
    let bench = Bench::new();
    let (mut window, _) = open_on_a_sign(&bench, &sign(200));
    window.get_by_role_and_label(Role::RadioButton, "Original").click();
    window.run_steps(3);
    wait_for_the_studio(&mut window);
    assert!(studio(&window).spots().is_empty());
    let place = window.get_by_label("Enlarge the screen").rect().center();
    click_at(&mut window, place);
    assert!(studio(&window).is_large);
}

#[test]
fn a_word_that_is_accepted_leaves_the_keyboard_to_the_next_one() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let words = studio(&window).project.words_in("system/SIGN");
    let names = [0, 1].map(|at| studio(&window).project.original(words[at]).text.to_owned());
    state(&mut window).write(words[0], "Mot", true);
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    click(&mut window, "Door, 0 of 2 translated, 1 to review");
    window.get_by_role_and_label(Role::TextInput, &names[0]).focus();
    window.run_steps(3);
    let place = window.get_by_role_and_label(Role::Switch, &format!("To review, {}", names[0])).rect().center();
    click_at(&mut window, place);
    window.run_steps(3);
    window.get_by_label("Door, 1 of 2 translated");
    assert_eq!(focused(&window), names[1]);
}
