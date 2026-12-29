//! Another program writes in the files of the videos while someone works on them.

use super::*;

#[test]
fn a_shape_that_is_held_never_goes_to_another_line() {
    let bench = Bench::with_videos();
    let shape = "draw = [\n  { shape = \"rect\", at = [400, 300], size = [400, 200], color = \"#ff0000\" },\n]\n";
    let two = format!("[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"Two\"\n{}", shape.replace("400, 200", "100, 50"));
    let one = format!("[[line]]\nfrom = 0.2\nto = 0.6\ntext = \"One\"\n{shape}\n");
    let mut window = open_the_lines(&bench, &(one + &two));
    click(&mut window, "0:00.20, One");
    click(&mut window, "Draw");
    click(&mut window, "Choose");
    let place = on_the_picture(&window, 700.0, 450.0);
    mouse(&mut window, place, true);
    bench.folder.write(PROLOGUE, &two);
    wait(&mut window);
    let before = all_lines(&window);
    assert_eq!(before.len(), 1);
    mouse(&mut window, place + vec2(40.0, 0.0), false);
    assert_eq!(all_lines(&window), before);
}

#[test]
fn a_surface_that_is_held_never_goes_to_another_line() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    follow::show_a_surface(&mut window);
    wait(&mut window);
    let place = on_the_picture(&window, 1200.0, 500.0);
    mouse(&mut window, place, true);
    let other = "[[line]]\nfrom = 0.1\nto = 1.3\ntext = \"Other\"\n";
    bench.folder.write(IMV, other);
    wait(&mut window);
    let before = all_lines(&window);
    assert_eq!((before.len(), before[0].text.as_str()), (1, "Other"));
    mouse(&mut window, place + vec2(40.0, 0.0), false);
    assert_eq!(all_lines(&window), before);
}

#[test]
fn the_tools_leave_when_the_file_cannot_be_read() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Draw");
    bench.folder.write(PROLOGUE, "line = 3\n");
    wait(&mut window);
    assert!(!has_tools(&window));
}

#[test]
fn the_tools_stay_when_the_line_is_written_again() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Draw");
    bench.folder.write(PROLOGUE, LINES.replace("One", "Uno"));
    wait(&mut window);
    assert_eq!(studio(&window).videos.current().current_line().unwrap().text, "Uno");
    assert!(has_tools(&window));
}

#[test]
fn the_tools_leave_with_their_line() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Draw");
    bench.folder.write(PROLOGUE, "[[line]]\nfrom = 1\nto = 1.4\ntext = \"Two\"\n");
    wait(&mut window);
    assert_eq!(lines(&window), ["0:01.00, Two"]);
    assert!(!has_tools(&window));
}

#[test]
fn an_agent_in_another_video_does_not_stop_a_gesture() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    let place = on_the_picture(&window, 960.0, 980.0);
    mouse(&mut window, place, true);
    window.hover_at(place - vec2(50.0, 50.0));
    window.run_steps(2);
    let half = all_lines(&window)[0].text.clone();
    assert_ne!(half, "One");
    bench.folder.write(IMV, "[[line]]\nfrom = 0.1\nto = 0.4\ntext = \"From the agent\"\n");
    wait(&mut window);
    window.hover_at(place - vec2(150.0, 100.0));
    window.run_steps(2);
    let whole = all_lines(&window)[0].text.clone();
    mouse(&mut window, place - vec2(150.0, 100.0), false);
    assert_ne!(whole, half);
}

#[test]
fn an_agent_that_adds_a_line_does_not_stop_the_tools() {
    let bench = Bench::with_videos();
    let mut window = open_the_lines(&bench, LINES);
    click(&mut window, "Draw");
    bench.folder.write(PROLOGUE, format!("[[line]]\nfrom = 0\nto = 0.1\ntext = \"New\"\n\n{LINES}"));
    wait(&mut window);
    assert_eq!(studio(&window).videos.current().current_line().unwrap().text, "One");
    assert!(has_tools(&window));
}

#[test]
fn an_agent_that_adds_a_line_does_not_stop_a_search() {
    let bench = Bench::with_videos();
    let mut window = follow::open_the_squares(&bench);
    follow::show_a_surface(&mut window);
    wait(&mut window);
    let text = String::from_utf8(bench.folder.read(IMV)).unwrap();
    window.get_by_role_and_label(Role::Button, "Track").click();
    window.step();
    bench.folder.write(IMV, format!("[[line]]\nfrom = 0\nto = 0.1\ntext = \"New\"\n\n{text}"));
    // The studio reads the file before it hears the answer.
    let_it_look(&window);
    window.run_steps(20);
    wait_until(&mut window, |window| window.query_by_label("Stop").is_none());
    let lines = all_lines(&window);
    assert_eq!(lines.len(), 2);
    assert!(lines[1].surface.as_ref().unwrap().path.len() > 1);
}
