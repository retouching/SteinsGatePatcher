//! What the window does without being asked, and when nobody uses it.

use super::*;
use crate::studio::Progress;

/// Time that the window can wait for before it draws itself again. It has no end when there is nothing to do.
fn patience(window: &Harness<'_, App>) -> Duration {
    window.output().viewport_output[&ViewportId::ROOT].repaint_delay
}

/// Someone comes back from another window.
fn come_back(window: &mut Harness<'_, App>) {
    window.event(Event::WindowFocused(true));
    window.step();
    settle(window);
}

/// Lets the threads of the studio finish. Each one wakes the window up when it has something to show.
fn let_it_finish(window: &mut Harness<'_, App>) {
    let_it_look(window);
    wait_for_the_studio(window);
}

#[test]
fn a_translation_is_checked_again_only_if_it_changed() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path.clone()]), USUAL, true);
    settle(&mut window);
    // No check would say this: it leaves with the next one.
    let known = |window: &Harness<'_, App>| {
        let report = window.state().report(&translation).unwrap().as_ref().unwrap();
        report.pictures == 1234
    };
    let mark = |window: &mut Harness<'_, App>| {
        let report = Report { pictures: 1234, ..Report::default() };
        window.state_mut().reports.insert(translation.clone(), Ok(report));
    };
    mark(&mut window);
    come_back(&mut window);
    assert!(known(&window));
    bench.folder.write("Esperanto/text/story/SG00_01.po", SCENE.replace("là", "là-bas"));
    come_back(&mut window);
    assert!(!known(&window));

    // Someone who doubts it can ask for another one.
    mark(&mut window);
    press(&mut window, &[Key::F5]);
    settle(&mut window);
    assert!(!known(&window));

    // The installation has read everything.
    click(&mut window, "Install");
    settle(&mut window);
    assert!(matches!(window.state().state(), State::Translated(_)) && !known(&window));
    mark(&mut window);
    come_back(&mut window);
    assert!(known(&window));

    // Steam updates the game.
    let mut pictures = bench.folder.read("STEINS;GATE/USRDIR/system.mpk");
    pictures.extend([0; 16]);
    bench.folder.write("STEINS;GATE/USRDIR/system.mpk", pictures);
    come_back(&mut window);
    assert!(!known(&window));
}

#[test]
fn nothing_is_drawn_when_nobody_does_anything() {
    let bench = Bench::new();
    let translation = testing::translation(&bench.folder, "Esperanto", SCENE);
    let mut window = open(bench.app(Language::English, vec![translation.path]), USUAL, true);
    settle(&mut window);
    window.run_steps(20);
    assert_eq!(patience(&window), Duration::MAX);

    // The text cursor blinks for a while, then stays there.
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    let_it_finish(&mut window);
    for keys in [[Key::Home], [Key::End]] {
        press(&mut window, &keys);
        window.run_steps(20);
        assert!(patience(&window) < Duration::from_secs(1));
        window.run_steps(30);
        assert_eq!(patience(&window), Duration::MAX);
    }
    write(&mut window, "J’ouvre.");
    window.run_steps(50);
    assert!(studio(&window).is_saved());
    let_it_finish(&mut window);
    assert_eq!(patience(&window), Duration::MAX);
}

#[test]
fn the_studio_rests_behind_the_translations() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    click(&mut window, "Pictures");
    wait_for_the_studio(&mut window);
    let has_a_thumbnail = |window: &Harness<'_, App>| studio(window).gallery.thumbnail("system/SIGN").is_some();
    assert!(has_a_thumbnail(&window));

    // Someone who comes back at once finds everything as it was.
    click(&mut window, "Back to the translations");
    // The time stands still while the program reads the list, which takes longer on a busy computer.
    window.input_mut().time = Some(window.ctx.input(|input| input.time));
    settle(&mut window);
    window.input_mut().time = None;
    window.run_steps(12);
    assert!(has_a_thumbnail(&window) && studio(&window).looks().is_some());
    assert!(patience(&window) < Duration::from_secs(10), "it has to wake up to rest");
    window.run_steps(40);
    assert!(!has_a_thumbnail(&window) && studio(&window).looks().is_none());
    assert_eq!(patience(&window), Duration::MAX);

    // What an agent wrote meanwhile shows with the rest.
    let scene = SCENE.replace("là", "là-bas");
    std::fs::write(studio(&window).folder().join("text/story/SG00_01.po"), scene).unwrap();
    click(&mut window, "Edit the texts");
    wait_for_the_studio(&mut window);
    wait(&mut window);
    assert!(has_a_thumbnail(&window));
    assert!(studio(&window).project.line(Place { file: 0, line: 0 }).translation.contains("là-bas"));
}

/// The numbers of the parts, of the files and of the menus follow each text.
#[test]
fn a_text_is_counted_without_the_others() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    let numbers = |window: &Harness<'_, App>| -> Vec<Progress> {
        let studio = studio(window);
        let files = (0..studio.project.documents().len()).map(Set::File);
        let sets = files.chain((0..studio.project.menus().len()).map(Set::Menu));
        let parts = studio.parts().into_iter().filter_map(|part| studio.progress_of_part(part));
        sets.map(|set| studio.progress_of(set)).chain(parts).collect()
    };
    let documents = studio(&window).project.documents();
    let texts: Vec<_> = (0..documents.len())
        .flat_map(|file| (0..documents[file].lines.len()).map(move |line| Place { file, line }))
        .collect();
    let written = [("Un mot", false), ("Un mot", true), ("", false), ("{wrong}", false), ("{wrong}", true)];
    for turn in 0..3 {
        for (number, &place) in texts.iter().enumerate() {
            let (text, is_draft) = written[(number + turn) % written.len()];
            window.state_mut().studio.as_mut().unwrap().write(place, text, is_draft);
        }
        let followed = numbers(&window);
        window.run_steps(8);
        // Everything is counted again when another program writes.
        bench.folder.write(&format!("Esperanto/images/system/{turn}.png"), "not a picture");
        wait(&mut window);
        assert_eq!(numbers(&window), followed);
    }
}
