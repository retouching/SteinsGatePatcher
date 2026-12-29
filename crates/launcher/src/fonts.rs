//! The fonts of the window. Two families: one for the titles and the menus, and one like a typewriter.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use eframe::egui;
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};
use sgp_engine::Edition;

use crate::texts::Texts;

const TITLE: &str = "launcher-title";
const TEXT: &str = "launcher-text";
/// The font that the translation gives.
const OWN: &str = "launcher-own";

pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(TITLE.into()))
}

pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(TEXT.into()))
}

/// The two old fonts have the letters of Western Europe.
fn is_western(letter: char) -> bool {
    letter <= 'ÿ' || "Œœ–—‘’‚“”„•…‹›€™".contains(letter)
}

/// The first letter of Japanese and Chinese, which have their own fonts.
const ASIAN: char = '\u{2E80}';

/// Whether the old fonts can write these texts.
pub fn is_all_western(texts: &Texts) -> bool {
    !texts.letters().chars().any(|letter| letter < ASIAN && !is_western(letter))
}

/// Adds the fonts of the window. When the old ones miss a letter, the others write everything: a word never has two
/// fonts.
pub fn add(fonts: &mut FontDefinitions, texts: &Texts, own: Option<Vec<u8>>) {
    let asian: Option<[&'static [u8]; 2]> = match texts.edition {
        Edition::English => None,
        Edition::Japanese => Some([
            include_bytes!("../assets/fonts/japanese-title.otf"),
            include_bytes!("../assets/fonts/japanese-text.otf"),
        ]),
        Edition::SimplifiedChinese => Some([
            include_bytes!("../assets/fonts/simplified-chinese-title.otf"),
            include_bytes!("../assets/fonts/simplified-chinese-text.otf"),
        ]),
        Edition::TraditionalChinese => Some([
            include_bytes!("../assets/fonts/traditional-chinese-title.otf"),
            include_bytes!("../assets/fonts/traditional-chinese-text.otf"),
        ]),
    };
    let sets: [[&'static [u8]; 2]; 2] = [
        [include_bytes!("../assets/fonts/IMFellDWPica-Regular.ttf"), include_bytes!("../assets/fonts/other-title.ttf")],
        [include_bytes!("../assets/fonts/CourierPrime-Bold.ttf"), include_bytes!("../assets/fonts/other-text.ttf")],
    ];
    let is_western = is_all_western(texts);
    fonts.font_data.remove(OWN);
    if let Some(own) = own {
        fonts.font_data.insert(OWN.into(), Arc::new(FontData::from_owned(own)));
    }
    for (number, (family, [old, other])) in [TITLE, TEXT].into_iter().zip(sets).enumerate() {
        let [old_name, other_name, asian_name] = ["old", "other", "asian"].map(|name| format!("{family}-{name}"));
        fonts.font_data.insert(old_name.clone(), Arc::new(FontData::from_static(old)));
        fonts.font_data.insert(other_name.clone(), Arc::new(FontData::from_static(other)));
        let own = fonts.font_data.contains_key(OWN).then(|| OWN.to_owned());
        let mut order: Vec<String> = if is_western {
            [Some(old_name), own, Some(other_name)].into_iter().flatten().collect()
        } else {
            [own, Some(other_name), Some(old_name)].into_iter().flatten().collect()
        };
        if let Some(asian) = asian {
            fonts.font_data.insert(asian_name.clone(), Arc::new(FontData::from_static(asian[number])));
            order.push(asian_name);
        }
        // It has the most letters.
        if family == TEXT {
            order.push(format!("{TITLE}-other"));
        }
        fonts.families.insert(FontFamily::Name(family.into()), order);
    }
}

/// The fonts of a window that has nothing else to write.
pub fn only(texts: &Texts, own: Option<Vec<u8>>) -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    add(&mut fonts, texts, own);
    for (family, name) in [(FontFamily::Proportional, TITLE), (FontFamily::Monospace, TEXT)] {
        let order = fonts.families[&FontFamily::Name(name.into())].clone();
        fonts.families.insert(family, order);
    }
    fonts
}

/// Tries the font of a translation apart from the window: egui panics on a damaged file.
pub fn is_readable(texts: &Texts, font: &[u8]) -> bool {
    let draw = || {
        let mut fonts = FontDefinitions::empty();
        fonts.font_data.insert(OWN.into(), Arc::new(FontData::from_owned(font.to_vec())));
        fonts.families.insert(FontFamily::Proportional, vec![OWN.into()]);
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut width = 0.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = FontId::proportional(20.0);
            width = ui.painter().layout_no_wrap(texts.letters(), font, Color32::WHITE).size().x;
        });
        output.textures_delta.clear();
        width > 0.0
    };
    catch_unwind(AssertUnwindSafe(draw)).unwrap_or(false)
}
