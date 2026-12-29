//! What a line follows in its video. The squares of `imv005` go to the left by 15 pixels every three images.

use sgp_engine::videos::{Line, Row, Time, Track};

use super::*;

const NONE: Modifiers = Modifiers::NONE;
const RATE: f64 = 30_000.0 / 1001.0;
/// From the image 5 to the image 39.
const LINE: &str = "[[line]]\nfrom = 0.167\nto = 1.335\ntext = \"{pos 1200 600}WORDS\"\n";

/// The studio on the line of `imv005`, at the image 20.
pub(super) fn open_the_squares(bench: &Bench) -> Harness<'static, App> {
    testing::put_squares_in_a_video(&bench.folder);
    open_the_line(bench)
}

fn open_the_line(bench: &Bench) -> Harness<'static, App> {
    bench.folder.write(IMV, LINE);
    let mut window = open_the_videos(bench, "", USUAL);
    press_with(&mut window, Modifiers::COMMAND, Key::F);
    write(&mut window, "imv005");
    press(&mut window, &[Key::Enter]);
    window.get_by_role_and_label(Role::MultilineTextInput, "Text of the line");
    go_to(&mut window, 20);
    window
}

fn go_to(window: &mut Harness<'_, App>, image: u32) {
    booth(window).go_to(image);
    wait_for_the_studio(window);
}

fn line(window: &Harness<'_, App>) -> Line {
    studio(window).videos.current().current_line().unwrap().clone()
}

/// The corners of the surface at an image.
pub(super) fn corners(window: &Harness<'_, App>, image: u32) -> [[f64; 2]; 4] {
    line(window).surface.unwrap().at(Time::of_image(image, RATE)).0
}

/// Where the point is at an image.
pub(super) fn point(window: &Harness<'_, App>, image: u32) -> [f64; 2] {
    let [x, y, _] = Row::between(&line(window).track.unwrap().path, Time::of_image(image, RATE));
    [x, y]
}

/// Whether two places are the same, give or take what the mouse cannot do on this window.
#[track_caller]
pub(super) fn is_close(found: [f64; 2], wanted: [f64; 2], room: f64) {
    assert!((0..2).all(|axis| (found[axis] - wanted[axis]).abs() < room), "{found:?} is not {wanted:?}");
}

/// Opens the tools from the panel of the places.
fn start(window: &mut Harness<'_, App>, what: &str) {
    click(window, "Place");
    click(window, what);
    window.get_by_label("Tracking on the screen");
}

/// Waits for the end of a search.
pub(super) fn wait_for_the_search(window: &mut Harness<'_, App>) {
    wait_until(window, |window| window.query_by_label("Stop").is_none());
    wait_for_the_studio(window);
}

/// A surface over the squares at the image 20, whose corners are whole numbers.
pub(super) fn show_a_surface(window: &mut Harness<'_, App>) {
    start(window, "Track a surface");
    drag(window, (905.0, 296.0), (1494.0, 754.0), NONE);
    is_close(corners(window, 20)[0], [905.0, 296.0], 4.0);
    is_close(corners(window, 20)[2], [1494.0, 754.0], 4.0);
    click(window, "Corners");
    for (corner, place) in [
        ("Top left", [900, 300]),
        ("Top right", [1500, 300]),
        ("Bottom right", [1500, 750]),
        ("Bottom left", [900, 750]),
    ] {
        for (side, place) in ["X", "Y"].into_iter().zip(place) {
            write_in(window, &format!("{corner} corner, {side}"), &place.to_string());
        }
    }
    press(window, &[Key::Escape]);
    assert_eq!(corners(window, 20), [[900.0, 300.0], [1500.0, 300.0], [1500.0, 750.0], [900.0, 750.0]]);
}

#[test]
fn a_line_follows_a_surface() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    show_a_surface(&mut window);
    click(&mut window, "Track");
    wait_for_the_search(&mut window);
    assert_eq!(image(&mut window), 20, "nothing is lost");
    window.get_by_label("Image 20 · start");
    for (image, left) in [(5, 975.0), (20, 900.0), (39, 795.0)] {
        is_close(corners(&window, image)[0], [left, 300.0], 1.5);
    }
    // The words go with it.
    let place = |window: &Harness<'_, App>, image: u32| {
        let Studio { videos, project, .. } = studio(window);
        let show = videos.current().video.in_studio(project.info().edition, project.fonts());
        show.on_screen(0, Time::of_image(image, RATE), [1200.0, 600.0]).unwrap()
    };
    is_close(place(&window, 39), [1095.0, 600.0], 1.5);
    // The start and the path are two changes.
    let path = line(&window).surface;
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    is_close(corners(&window, 39)[0], [900.0, 300.0], 0.1);
    press_with(&mut window, Modifiers::COMMAND, Key::Y);
    assert_eq!(line(&window).surface, path);
    click(&mut window, "Done");
    window.get_by_label("Text on the screen");

    // It is still there for later, and leaves in one click.
    start(&mut window, "Tracked surface");
    click(&mut window, "Corners");
    click(&mut window, "Blurred like the video");
    assert!(!line(&window).surface.unwrap().blur);
    press(&mut window, &[Key::Escape]);
    click(&mut window, "Stop tracking");
    assert_eq!(line(&window).surface, None);
    assert!(window.query_by_label("Tracking on the screen").is_none());
}

#[test]
fn corners_are_corrected_on_other_images() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    show_a_surface(&mut window);
    click(&mut window, "Track");
    wait_for_the_search(&mut window);
    let found = [20, 25, 30, 35].map(|image| corners(&window, image));

    go_to(&mut window, 30);
    let [x, y] = found[2][1].map(|side| side as f32);
    drag(&mut window, (x, y), (x + 60.0, y - 40.0), NONE);
    let moved = corners(&window, 30);
    is_close(moved[1], [found[2][1][0] + 60.0, found[2][1][1] - 40.0], 4.0);
    assert_eq!(moved[0], found[2][0], "the others stay");
    // The arrows move the same corner by one pixel.
    press(&mut window, &[Key::ArrowRight]);
    press_with(&mut window, Modifiers::SHIFT, Key::ArrowDown);
    is_close(corners(&window, 30)[1], [moved[1][0] + 1.0, moved[1][1] + 10.0], 0.02);
    // What was added goes away little by little until the start.
    assert_eq!(corners(&window, 20), found[0]);
    let half = corners(&window, 25)[1][0] - found[1][1][0];
    assert!((half - (moved[1][0] + 1.0 - found[2][1][0]) / 2.0).abs() < 0.5, "{half}");
    window.get_by_label("Image 30 · corrected");

    // An image that is right can be kept from the next corrections.
    go_to(&mut window, 25);
    let kept = corners(&window, 25);
    click(&mut window, "Corners");
    click(&mut window, "Placed by hand at this image");
    press(&mut window, &[Key::Escape]);
    click(&mut window, "Next image placed by hand");
    assert_eq!(image(&mut window), 30);
    click(&mut window, "Remove");
    is_close(corners(&window, 30)[1], [found[2][1][0] + half, found[2][1][1] + kept[1][1] - found[1][1][1]], 0.1);
    assert_eq!(corners(&window, 25), kept);
    click(&mut window, "Previous image placed by hand");
    click(&mut window, "Previous image placed by hand");
    assert_eq!(image(&mut window), 20);

    // From another image, only what is on its side is searched again.
    go_to(&mut window, 30);
    let before = corners(&window, 25);
    click(&mut window, "Track again");
    wait_for_the_search(&mut window);
    assert_eq!(corners(&window, 25), before);
    let there = corners(&window, 30);
    is_close(corners(&window, 39)[0], [there[0][0] - 45.0, there[0][1]], 1.5);

    // The corners of the start move, and the words do not.
    go_to(&mut window, 20);
    let was = corners(&window, 35);
    let [x, y] = corners(&window, 20)[0].map(|side| side as f32);
    drag(&mut window, (x, y), (x - 80.0, y - 40.0), NONE);
    is_close(corners(&window, 35)[0], [was[0][0] - 80.0, was[0][1] - 40.0], 6.0);
    // Corners that would turn it inside out are refused.
    let was = corners(&window, 20);
    let [x, y] = was[0].map(|side| side as f32);
    drag(&mut window, (x, y), (1900.0, 1000.0), NONE);
    let now = corners(&window, 20);
    assert!(now[0][0] < now[1][0] && now[0][1] < now[3][1], "{now:?}");
}

#[test]
fn corners_on_two_images_are_enough() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    show_a_surface(&mut window);
    go_to(&mut window, 30);
    // All of it moves from its middle.
    drag(&mut window, (1200.0, 500.0), (1100.0, 540.0), NONE);
    is_close(corners(&window, 30)[0], [800.0, 340.0], 4.0);
    let [start, end] = [20, 30].map(|image| corners(&window, image)[2]);
    is_close(corners(&window, 25)[2], [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0], 1.0);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(corners(&window, 30), corners(&window, 20), "it was one change");
}

#[test]
fn a_line_follows_a_point() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    start(&mut window, "Track a point");
    window.get_by_label("Cancel");
    let place = on_the_picture(&window, 500.0, 500.0);
    click_at(&mut window, place);
    wait_for_the_search(&mut window);
    window.get_by_label("Image 20 · start");
    let track = line(&window).track.unwrap();
    let at = |track: &Track, image: u32| {
        let [x, y, _] = Row::between(&track.path, Time::of_image(image, RATE));
        [x, y]
    };
    is_close(at(&track, 20), [500.0, 500.0], 4.0);
    is_close(at(&track, 39), [395.0, 500.0], 5.0);
    assert!(!track.turn);
    click(&mut window, "Turn with the point");
    // A click on another image goes on from there, on its side only.
    go_to(&mut window, 30);
    let place = on_the_picture(&window, 800.0, 500.0);
    click_at(&mut window, place);
    wait_for_the_search(&mut window);
    let after = line(&window).track.unwrap();
    is_close(at(&after, 30), [800.0, 500.0], 4.0);
    assert_eq!(at(&after, 25), at(&track, 25));
    assert!(after.turn);
    click(&mut window, "Previous image placed by hand");
    assert_eq!(image(&mut window), 20);
    press(&mut window, &[Key::Enter]);
    window.get_by_role(Role::MultilineTextInput);
}

#[test]
fn a_line_stops_where_its_surface_is_lost() {
    let bench = Bench::with_videos();
    testing::put_squares_until(&bench.folder, 31);
    let mut window = open_the_line(&bench);
    show_a_surface(&mut window);
    click(&mut window, "Track");
    wait_for_the_search(&mut window);
    assert_eq!(image(&mut window), 31);
    window.get_by_label("Image 31 · lost");
    assert!(tells(&window, "Lost from the image 31: put the corners back to go on."));
    // Going on comes before being done.
    window.get_by_label("Track again");
    click(&mut window, "Use as start and end");
    assert_eq!([line(&window).from, line(&window).to].map(|at| at.first_image(RATE)), [5, 31]);
    assert!(window.query_by_label("Use as start and end").is_none());
    // It can be searched on one side.
    go_to(&mut window, 10);
    let before = line(&window).surface;
    click(&mut window, "More actions on the tracking");
    click(&mut window, "Track after this image only");
    wait_for_the_search(&mut window);
    assert_eq!(corners(&window, 7), before.unwrap().at(Time::of_image(7, RATE)).0);
}

#[test]
fn a_search_is_given_up() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    show_a_surface(&mut window);
    let before = line(&window);
    // Both come before the window can hear the answer.
    window.get_by_role_and_label(Role::Button, "Track").click();
    window.step();
    window.key_press(Key::Escape);
    window.run_steps(4);
    std::thread::sleep(Duration::from_millis(200));
    window.run_steps(4);
    assert_eq!(line(&window), before);
    window.get_by_label("Tracking on the screen");
    // What cannot be followed says why.
    press(&mut window, &[Key::Escape]);
    assert!(window.query_by_label("Tracking on the screen").is_none());
    click(&mut window, "Place");
    click(&mut window, "Stop tracking");
    press(&mut window, &[Key::Escape]);
    assert_eq!(line(&window).surface, None);
}

#[test]
fn nothing_can_be_followed_on_a_plain_image() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    start(&mut window, "Track a point");
    let place = on_the_picture(&window, 900.0, 500.0);
    click_at(&mut window, place);
    wait_for_the_search(&mut window);
    assert!(tells(&window, "Nothing can be tracked there: it all looks the same. Take a place with edges."));
    assert_eq!(line(&window).track, None);
    click(&mut window, "Cancel");
    assert_eq!(saved(&mut window, &bench), LINES);
}

/// What a line follows stays with it, whatever happens to the line.
#[test]
fn a_path_goes_with_its_line() {
    let bench = Bench::with_videos();
    let mut window = open_the_squares(&bench);
    show_a_surface(&mut window);
    click(&mut window, "Track");
    wait_for_the_search(&mut window);
    click(&mut window, "Done");
    let path = line(&window).surface;
    let lines =
        |window: &Harness<'_, App>| -> Vec<Line> { studio(window).videos.current().video.lines().cloned().collect() };
    press_with(&mut window, Modifiers::COMMAND, Key::D);
    assert_eq!(lines(&window).iter().map(|line| line.surface == path).collect::<Vec<_>>(), [true, true]);
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    press_with(&mut window, Modifiers::COMMAND, Key::K);
    let parts = lines(&window);
    assert_eq!(parts.len(), 2);
    for part in &parts {
        let surface = part.surface.as_ref().unwrap();
        for image in [part.from, part.to].map(|at| at.first_image(RATE)) {
            let at = Time::of_image(image.min(39), RATE);
            is_close(surface.at(at).0[0], path.as_ref().unwrap().at(at).0[0], 0.02);
        }
    }
    press_with(&mut window, Modifiers::COMMAND, Key::Z);
    write_in(&mut window, "Start", "0:00.50");
    assert_eq!(line(&window).surface, path);
    // The video does not move with the line.
    let [from, to] = [0.8, 0.9].map(|at| sound::moment(&window, (at, (45.0 / RATE) as f32), 18.0));
    drag_at(&mut window, from, to, NONE);
    assert!(line(&window).from.seconds() > 0.55, "{:?}", line(&window).from);
    assert_eq!(line(&window).surface, path);
}
