//! One look for all the buttons, wherever they are.

use eframe::egui::{Color32, CornerRadius, Shape};

use super::*;
use crate::button::HEIGHT;

/// The boxes that the window draws in front, and whether each one is orange.
fn boxes(window: &Harness<'_, App>) -> Vec<(Rect, bool)> {
    let shapes = window.output().shapes.iter().filter_map(|clipped| match &clipped.shape {
        Shape::Rect(shape) => Some((shape.rect, shape.fill, shape.corner_radius)),
        _ => None,
    });
    // As a gray button is.
    let faded = |color: Color32| color.gamma_multiply(window.ctx.global_style().visuals.disabled_alpha());
    let mut boxes = Vec::new();
    for (rect, fill, corner) in shapes {
        if fill == theme::SHADE {
            // A dialog covers the page.
            boxes.clear();
        } else if corner == CornerRadius::same(theme::RADIUS) {
            let is_one_of =
                |states: [[Color32; 3]; 3]| states.iter().any(|&[box_, ..]| [box_, faded(box_)].contains(&fill));
            if is_one_of(theme::BUTTON) || is_one_of(theme::MAIN_BUTTON) {
                boxes.push((rect, is_one_of(theme::MAIN_BUTTON)));
            }
        }
    }
    boxes
}

/// All the buttons are boxes of the same height. One of them is orange at most, at the end of its line.
#[track_caller]
fn assert_one_look(window: &Harness<'_, App>, name: &str) {
    let t = window.state().language;
    let boxes = boxes(window);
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
        let has_a_box =
            boxes.iter().any(|(rect, _)| rect.expand(1.0).contains_rect(area) && area.expand(1.0).contains_rect(*rect));
        assert!(has_a_box || is_behind, "{name}: {label} has no box");
        assert!((area.height() - HEIGHT).abs() < 0.5, "{name}: {label} is {} high", area.height());
    }
    let main: Vec<_> = boxes.iter().filter(|(_, is_main)| *is_main).collect();
    assert!(main.len() < 2, "{name}: {} orange buttons", main.len());
    if let [(main, _)] = main[..] {
        let is_after = |rect: &Rect| rect.y_range().contains(main.center().y) && rect.left() > main.right();
        assert!(!boxes.iter().any(|(rect, _)| is_after(rect)), "{name}: the orange button does not end its line");
    }
}

#[test]
fn every_page_has_the_same_buttons() {
    let bench = Bench::new();
    for picture in pictures() {
        assert_one_look(&open_as(&bench, &picture), picture.name);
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
        for part in ["Menus", "Phone", "Glossary", "Boards", "Pictures"] {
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
            press(&mut window, &[Key::Escape]);
        }
        click(&mut window, "Enlarge the screen");
        look(&mut window, "the large screen");
    }
}
