//! One look for all the buttons, wherever they are.

use eframe::egui::epaint::RectShape;
use eframe::egui::{Color32, CornerRadius};

use super::studio::{open_on_a_sign, sign};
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
    /// A menu or a panel is over it.
    is_covered: bool,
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
            } else if sizes::is_in_front(shape) {
                boxes.iter_mut().for_each(|case: &mut Case| case.is_covered |= case.rect.intersects(shape.rect));
            } else if shape.corner_radius == CornerRadius::same(widgets::DIALOG) {
                place = place.intersect(shape.rect);
            } else if shape.corner_radius == CornerRadius::same(theme::RADIUS) {
                let is_one_of = |states: [[Color32; 3]; 3]| {
                    states.iter().any(|&[box_, ..]| [box_, faded(box_)].contains(&shape.fill))
                };
                if is_one_of(theme::BUTTON) || is_one_of(theme::MAIN_BUTTON) {
                    let (rect, is_main) = (shape.rect, is_one_of(theme::MAIN_BUTTON));
                    boxes.push(Case { rect, seen: rect.intersect(clipped.clip_rect), is_main, is_covered: false });
                }
            }
        }
    }
    (place, boxes)
}

/// All the buttons are boxes of the same height. One of them is orange at most, at the end of its line. None of them
/// covers another one, nor is cut on a side.
#[track_caller]
fn assert_one_look(window: &Harness<'_, App>, name: &str) {
    let t = window.state().language;
    let (place, boxes) = boxes(window);
    // Those that a dialog covers have been looked at without it.
    let dialog = window.query_all_by_role(Role::Dialog).last();
    let buttons: Vec<_> = match &dialog {
        Some(dialog) => dialog.query_all_by_role(Role::Button).collect(),
        None => window.query_all_by_role(Role::Button).collect(),
    };
    assert!(!buttons.is_empty(), "{name}: there is no button");
    for button in buttons {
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
        assert!(boxes.iter().any(is_it), "{name}: {label} has no box");
        assert!((area.height() - HEIGHT).abs() < 0.5, "{name}: {label} is {} high", area.height());
    }
    let main: Vec<_> = boxes.iter().filter(|case| case.is_main).collect();
    assert!(main.len() < 2, "{name}: {} orange buttons", main.len());
    if let [main] = main[..] {
        let is_after =
            |other: &Case| other.rect.y_range().contains(main.rect.center().y) && other.rect.left() > main.rect.right();
        assert!(!boxes.iter().any(is_after), "{name}: the orange button does not end its line");
    }
    let boxes: Vec<_> = boxes.into_iter().filter(|case| !case.is_covered).collect();
    let cut = boxes.iter().find(|case| case.seen.width() < case.rect.width() - 0.5);
    assert!(cut.is_none(), "{name}: the button at {:?} has no room", cut.map(|case| case.rect));
    let seen: Vec<_> = boxes.iter().map(|case| case.seen).filter(Rect::is_positive).collect();
    for (number, one) in seen.iter().enumerate() {
        assert!(place.contains_rect(*one), "{name}: the button at {one:?} leaves {place:?}");
        let other = seen[..number].iter().find(|other| other.intersects(*one));
        assert!(other.is_none(), "{name}: the button at {one:?} covers the one at {other:?}");
    }
}

/// The same in both languages, and in windows of these sizes.
#[track_caller]
fn assert_one_look_at(window: &mut Harness<'_, App>, name: &str, sizes: &[Vec2]) {
    let (size, language) = (window.ctx.content_rect().size(), window.state().language);
    for (size, language) in sizes.iter().flat_map(|size| Language::ALL.map(|language| (*size, language))) {
        window.state_mut().language = language;
        window.set_size(size);
        window.run_steps(3);
        assert_one_look(window, &format!("{name} in {language:?} at {size:?}"));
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
        assert_one_look_at(&mut window, picture.name, &[picture.size, SMALLEST]);
        if window.state().dialog.is_some() {
            assert_one_look_at(&mut window, picture.name, &NARROW);
        }
    }
}

#[test]
fn the_studio_has_the_same_buttons() {
    for size in [vec2(1280.0, 800.0), USUAL, SMALLEST] {
        let bench = Bench::with_all();
        testing::put_squares_until(&bench.folder, 31);
        let mut window = open_the_studio(&bench, SCENE, size);
        visit_the_studio(&mut window, |window, name| {
            assert_one_look_at(window, name, &[size]);
            if window.state().dialog.is_some() {
                assert_one_look_at(window, name, &NARROW);
            }
        });
    }
}

/// It has one more of them than the others.
#[test]
fn a_replaced_picture_has_the_same_buttons() {
    let bench = Bench::new();
    let (mut window, _) = open_on_a_sign(&bench, &sign(200));
    window.get_by_label("Restore the original");
    assert_one_look_at(&mut window, "a replaced picture", &[USUAL, SMALLEST]);
}

/// What was copied shows on the button for a while.
#[test]
fn a_button_says_that_it_has_copied() {
    let bench = Bench::new();
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    choose_in_the_menu(&mut window, "Translate with an AI agent…");
    assert_eq!([shows(&window, "Copy"), shows(&window, "Copied")], [2, 0]);
    window.get_by_label("Copy, Commands for Claude Code").click();
    window.run_steps(3);
    assert_eq!([shows(&window, "Copy"), shows(&window, "Copied")], [1, 1]);
    assert!(tells(&window, "Copied"));
    window.run_steps(10);
    assert_eq!([shows(&window, "Copy"), shows(&window, "Copied")], [2, 0]);
}
