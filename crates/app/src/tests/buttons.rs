//! One look for all the buttons, wherever they are.

use eframe::egui::epaint::RectShape;
use eframe::egui::{Color32, CornerRadius, Shape};

use super::*;
use crate::button::HEIGHT;
use crate::widgets;

/// What is left of the window for someone who makes everything larger.
const NARROW: [Vec2; 2] = [vec2(490.0, 360.0), vec2(380.0, 280.0)];

/// The box of a button.
pub struct Case {
    rect: Rect,
    /// What shows of it.
    seen: Rect,
    pub is_main: bool,
}

/// The boxes of the page, or of the dialog that covers it, and the place where they have to be.
pub fn boxes(window: &Harness<'_, App>) -> (Rect, Vec<Case>) {
    fn rects(shape: &Shape) -> Vec<&RectShape> {
        match shape {
            Shape::Rect(shape) => vec![shape],
            Shape::Vec(shapes) => shapes.iter().flat_map(rects).collect(),
            _ => vec![],
        }
    }
    // As a gray button is.
    let faded = |color: Color32| color.gamma_multiply(window.ctx.global_style().visuals.disabled_alpha());
    let (mut place, mut boxes) = (window.ctx.content_rect(), Vec::new());
    for clipped in &window.output().shapes {
        for shape in rects(&clipped.shape) {
            if shape.fill == theme::SHADE {
                boxes.clear();
            } else if shape.corner_radius == CornerRadius::same(widgets::DIALOG) {
                place = place.intersect(shape.rect);
            } else if shape.corner_radius == CornerRadius::same(theme::RADIUS) {
                let is_one_of = |states: [[Color32; 3]; 3]| {
                    states.iter().any(|&[box_, ..]| [box_, faded(box_)].contains(&shape.fill))
                };
                if is_one_of(theme::BUTTON) || is_one_of(theme::MAIN_BUTTON) {
                    let (rect, is_main) = (shape.rect, is_one_of(theme::MAIN_BUTTON));
                    boxes.push(Case { rect, seen: rect.intersect(clipped.clip_rect), is_main });
                }
            }
        }
    }
    (place, boxes)
}

/// All the buttons are boxes of the same height. One of them is orange at most, at the end of its line. None of them
/// covers another one.
#[track_caller]
fn assert_one_look(window: &Harness<'_, App>, name: &str) {
    let t = window.state().language;
    let (place, boxes) = boxes(window);
    let is_behind = window.state().dialog.is_some();
    for button in window.query_all_by_role(Role::Button) {
        let node = button.accesskit_node();
        let label = node.label().unwrap_or_default();
        let is_a_line =
            node.is_selected().is_some() || node.data().is_expanded().is_some() && node.data().has_popup().is_none();
        let is_in_a_field = [t.clear(), t.common_languages()].contains(&&*label);
        let is_the_screen = [t.enlarge(), t.reduce()].contains(&&*label) && button.rect().height() > 60.0;
        if is_a_line || is_in_a_field || is_the_screen {
            continue;
        }
        let area = button.rect();
        let is_it =
            |case: &Case| case.rect.expand(1.0).contains_rect(area) && area.expand(1.0).contains_rect(case.rect);
        assert!(boxes.iter().any(is_it) || is_behind, "{name}: {label} has no box");
        assert!((area.height() - HEIGHT).abs() < 0.5, "{name}: {label} is {} high", area.height());
    }
    let main: Vec<_> = boxes.iter().filter(|case| case.is_main).collect();
    assert!(main.len() < 2, "{name}: {} orange buttons", main.len());
    if let [main] = main[..] {
        let is_after =
            |other: &Case| other.rect.y_range().contains(main.rect.center().y) && other.rect.left() > main.rect.right();
        assert!(!boxes.iter().any(is_after), "{name}: the orange button does not end its line");
    }
    let seen: Vec<_> = boxes.iter().map(|case| case.seen).filter(Rect::is_positive).collect();
    for (number, one) in seen.iter().enumerate() {
        assert!(place.contains_rect(*one), "{name}: the button at {one:?} leaves {place:?}");
        let other = seen[..number].iter().find(|other| other.intersects(*one));
        assert!(other.is_none(), "{name}: the button at {one:?} covers the one at {other:?}");
    }
}

/// The same for a dialog, however little room it has.
#[track_caller]
fn assert_one_look_in_narrow_windows(window: &mut Harness<'_, App>, name: &str) {
    let (size, language) = (window.ctx.content_rect().size(), window.state().language);
    for (narrow, language) in NARROW.into_iter().flat_map(|size| Language::ALL.map(|language| (size, language))) {
        window.state_mut().language = language;
        window.set_size(narrow);
        window.run_steps(3);
        assert_one_look(window, &format!("{name} in {language:?} at {narrow:?}"));
    }
    window.state_mut().language = language;
    window.set_size(size);
    window.run_steps(3);
}

#[test]
fn every_page_has_the_same_buttons() {
    let bench = Bench::new();
    for picture in pictures() {
        let mut window = open_as(&bench, &picture);
        assert_one_look(&window, picture.name);
        if window.state().dialog.is_some() {
            assert_one_look_in_narrow_windows(&mut window, picture.name);
        }
    }
}

#[test]
fn the_studio_has_the_same_buttons() {
    for size in [vec2(1280.0, 800.0), USUAL, SMALLEST] {
        let folder = Folder::temporary();
        let game = testing::game_with_a_phone(&folder);
        let bench = Bench { folder, game };
        let mut window = open_the_studio(&bench, SCENE, size);
        let look = |window: &mut Harness<'_, App>, name: &str| {
            wait_for_the_studio(window);
            window.run_steps(2);
            assert_one_look(window, &format!("{name} at {size:?}"));
        };
        look(&mut window, "a dialogue");
        write(&mut window, "J’ouvre.");
        look(&mut window, "a translated text");
        for part in ["Menus", "Phone", "Glossary", "Forums", "Pictures"] {
            click(&mut window, part);
            look(&mut window, part);
            window.get_by_role(Role::ListBox).focus();
            press(&mut window, &[Key::ArrowDown, Key::Enter]);
            look(&mut window, &format!("the texts of {part}"));
        }
        click(&mut window, "Dialogue");
        look(&mut window, "the last text");
        press_with(&mut window, Modifiers::COMMAND, Key::F);
        write(&mut window, "El Psy Kongroo");
        look(&mut window, "a search that finds nothing");
        press(&mut window, &[Key::Escape]);
        for dialog in ["Details…", "Notes…", "Translate with an AI agent…"] {
            choose_in_the_menu(&mut window, dialog);
            look(&mut window, dialog);
            assert_one_look_in_narrow_windows(&mut window, dialog);
            press(&mut window, &[Key::Escape]);
        }
        choose_in_the_menu(&mut window, "Details…");
        window.run_steps(2);
        write(&mut window, " 2");
        press(&mut window, &[Key::Escape]);
        look(&mut window, "the changes of the details");
        assert!(tells(&window, "Save"), "the form asks what to do with what was written");
        assert_one_look_in_narrow_windows(&mut window, "the changes of the details");
        press(&mut window, &[Key::Escape]);
        click(&mut window, "Cancel");
        click(&mut window, "Enlarge the screen");
        look(&mut window, "the large screen");
    }
}
