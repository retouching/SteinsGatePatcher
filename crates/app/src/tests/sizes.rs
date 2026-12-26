//! Whatever the size of the window, its words are whole and nothing covers them.

use eframe::egui::epaint::RectShape;
use eframe::egui::{CornerRadius, MissingGlyphPolicy};

use super::studio::{open_on_a_sign, sign};
use super::*;
use crate::language::TEXTS;

/// Whether a box stands over the page for a while: a menu, or the message of the studio.
fn is_in_front(front: &RectShape) -> bool {
    front.corner_radius == CornerRadius::same(11) && [theme::CASE_TOP, theme::BAD_BACK].contains(&front.fill)
}

/// What is painted, from back to front, with the place where it shows. What a dialog, a menu or a message hides is not
/// there: they leave.
fn painted<'a>(window: &'a Harness<'_, App>) -> Vec<(Rect, &'a Shape)> {
    fn add<'a>(shape: &'a Shape, clip: Rect, all: &mut Vec<(Rect, &'a Shape)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| add(shape, clip, all)),
            Shape::Rect(shade) if shade.fill == theme::SHADE => all.clear(),
            shape => {
                if let Shape::Rect(front) = shape
                    && is_in_front(front)
                {
                    all.retain(|(_, shape)| !shape.visual_bounding_rect().intersects(front.rect));
                }
                all.push((clip, shape));
            }
        }
    }
    let mut all = Vec::new();
    for clipped in &window.output().shapes {
        add(&clipped.shape, clipped.clip_rect, &mut all);
    }
    all
}

/// The words that nobody can read whole: cut short, cut by an edge, or behind something else.
pub fn faults(window: &Harness<'_, App>) -> Vec<String> {
    let shapes = painted(window);
    let mut faults = Vec::new();
    for (number, (clip, shape)) in shapes.iter().enumerate() {
        let Shape::Text(text) = shape else { continue };
        let (words, ink) = (text.galley.text(), text.visual_bounding_rect());
        let seen = ink.intersect(*clip);
        if !seen.is_positive() {
            continue;
        }
        // Names and paths may be: they are whole in their tooltip.
        if text.galley.elided && TEXTS.iter().flatten().any(|ours| *ours == words) {
            faults.push(format!("“{words}” is cut short"));
        }
        if ink.left() < clip.left() - 0.5 || ink.right() > clip.right() + 0.5 {
            faults.push(format!("“{words}” is cut by an edge"));
        }
        for (clip, other) in &shapes[number + 1..] {
            let (area, name) = match other {
                Shape::Rect(other) if other.fill.is_opaque() => (other.rect, "a box"),
                // An empty field has an empty text over what it expects.
                Shape::Text(other) if !other.galley.text().is_empty() => {
                    (other.visual_bounding_rect(), other.galley.text())
                }
                _ => continue,
            };
            if seen.intersect(area).intersect(*clip).shrink(0.5).is_positive() {
                faults.push(format!("“{words}” at {seen:?} is behind “{name}” at {area:?}"));
            }
        }
    }
    faults
}

/// Looks at a page from the smallest window to a large screen, in low windows and in high ones.
#[track_caller]
fn assert_readable(window: &mut Harness<'_, App>, name: &str) {
    let (usual, spoken) = (window.ctx.content_rect().size(), window.state().language);
    // The steps are odd, to fall on both sides of the widths where a page changes.
    for number in 0..22 {
        let size = vec2(640.0 + 61.0 * number as f32, [420.0, 560.0, 720.0, 1080.0][number % 4]);
        for language in Language::ALL {
            window.state_mut().language = language;
            window.set_size(size);
            window.run_steps(3);
            let faults = faults(window);
            assert!(faults.is_empty(), "{name} in {language:?} at {size:?}: {faults:#?}");
        }
    }
    window.state_mut().language = spoken;
    window.set_size(usual);
    window.run_steps(3);
}

#[test]
fn every_page_can_be_read_at_every_size() {
    let bench = Bench::new();
    for picture in pictures() {
        assert_readable(&mut open_as(&bench, &picture), picture.name);
    }
}

#[test]
fn the_studio_can_be_read_at_every_size() {
    let folder = Folder::temporary();
    let game = testing::game_with_a_phone(&folder);
    let bench = Bench { folder, game };
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    visit_the_studio(&mut window, assert_readable);
}

#[test]
fn a_replaced_picture_can_be_read_at_every_size() {
    let bench = Bench::new();
    let (mut window, _) = open_on_a_sign(&bench, &sign(200));
    assert_readable(&mut window, "a replaced picture");
}

/// It scrolls in its frame, even where little of it is left over what is wrong with the translation.
#[test]
fn a_long_text_stays_in_its_frame() {
    const TEXT: &str = "Never seen stands. ";
    let folder = Folder::temporary();
    let game = testing::game_that_says(&folder, &TEXT.repeat(20));
    let bench = Bench { folder, game };
    let mut window = open_the_studio(&bench, SCENE, USUAL);
    // The computer may have no font for these letters. The game has none.
    window.ctx.set_missing_glyph_policy(MissingGlyphPolicy::Tofu);
    write(&mut window, "Я здесь.");
    assert!(studio(&window).project.line(studio(&window).current).problem.is_some());
    for height in (420..720).step_by(20) {
        window.set_size(vec2(640.0, height as f32));
        window.run_steps(3);
        let shapes = painted(&window);
        let is_it = |shape: &Shape| matches!(shape, Shape::Text(text) if text.galley.text().starts_with(TEXT));
        let (clip, text) = shapes.iter().find(|(_, shape)| is_it(shape)).unwrap();
        let room = text.visual_bounding_rect().intersect(*clip);
        let is_its_frame = |shape: &Shape| matches!(shape, Shape::Rect(frame) if frame.fill == theme::WELL && frame.rect.contains_rect(room));
        assert!(shapes.iter().any(|(_, shape)| is_its_frame(shape)), "{height} high: it shows in {room:?}");
    }
}
