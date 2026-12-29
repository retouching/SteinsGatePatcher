//! The parts of the studio: what the texts are, seen from the game.

use std::sync::Arc;

use eframe::egui::{
    FontId, Galley, Id, Rect, RichText, Role, Sense, TextStyle, TextWrapMode, Ui, Vec2, WidgetText, pos2, vec2,
};
use sgp_engine::Section;

use super::Part;
use super::view::{View, is_low};
use crate::button::HEIGHT;
use crate::language::Language;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Icon, Way};

/// Parts of a line.
const COLUMNS: usize = 3;
/// Room before a part, width of its icon, and space between this one and its name.
const SIDE: f32 = 8.0;
const ICON: f32 = 16.0;
const NEXT: f32 = 7.0;
/// Sizes of the names, from the best one.
const SIZES: [f32; 2] = [15.0, 13.0];
/// The least room between two columns, and the usual one.
const GAPS: [f32; 2] = [12.0, 24.0];

impl View<'_> {
    /// Parts of a line. In a low window, they are all on the same one.
    fn columns_of_the_parts(&self, ui: &Ui) -> usize {
        let count = self.studio.parts().len();
        if is_low(ui) { count } else { count.min(COLUMNS) }
    }

    /// Height that the parts take.
    pub(super) fn height_of_the_parts(&self, ui: &Ui) -> f32 {
        self.studio.parts().len().div_ceil(self.columns_of_the_parts(ui)) as f32 * HEIGHT
    }

    /// The parts, on a few lines. The current one is lit from below.
    pub(super) fn parts(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let parts = self.studio.parts();
        let names: Vec<_> = parts.iter().map(|&part| name_of(part, t)).collect();
        let columns = self.columns_of_the_parts(ui);
        // Each column is as wide as its longest name.
        let widths = |(size, has_icons): (f32, bool)| -> Vec<f32> {
            let width = |name: &&str| written(ui, name, size).size().x + if has_icons { ICON + NEXT } else { 0.0 };
            let of = |column| names.iter().skip(column).step_by(columns).map(width).fold(0.0, f32::max);
            (0..columns).map(of).collect()
        };
        let gap = |widths: &[f32]| (area.width() - SIDE - widths.iter().sum::<f32>()) / (columns - 1).max(1) as f32;
        // All of them have the same look: an icon and a name, or one of them alone.
        let looks = SIZES.into_iter().flat_map(|size| [(size, true), (size, false)]);
        let look = looks.map(|look| (look, widths(look))).find(|(_, widths)| gap(widths) >= GAPS[0]);
        let (size, has_icons) = look.as_ref().map_or((None, true), |&((size, has_icons), _)| (Some(size), has_icons));
        // The icons alone share the line.
        let (widths, gap) = match look {
            Some((_, widths)) => (widths.clone(), gap(&widths).min(GAPS[1])),
            None => (vec![area.width() / columns as f32; columns], 0.0),
        };
        let start = area.left() + if size.is_some() { SIDE } else { 0.0 };
        let id = Id::unique("parts");
        let current = parts.iter().position(|&part| part == self.studio.part);
        let (mut chosen, mut is_clicked) = (None, false);
        Choices::show(ui, (id, area), (Role::TabList, t.studio()), |ui, group| {
            chosen = group.moved(ui, current, parts.len(), Way::Grid(columns));
            for (number, (&part, &name)) in parts.iter().zip(&names).enumerate() {
                let (column, line) = (number % columns, number / columns);
                let left = start + widths[..column].iter().sum::<f32>() + column as f32 * gap;
                let top = area.top() + line as f32 * HEIGHT;
                let cell = Rect::from_min_size(pos2(left, top), vec2(widths[column], HEIGHT));
                // The space between two of them belongs to both.
                let response =
                    ui.interact(cell.expand2(vec2(gap / 2.0, 0.0)).intersect(area), id.with(number), Sense::CLICK);
                let is_current = current == Some(number);
                widgets::is_an_option(&response, Role::Tab, name, is_current);
                let is_lit = theme::touch(ui, &response).is_some() || is_current;
                let color = if is_lit { theme::TEXT } else { theme::SOFT };
                let text = size.map(|size| written(ui, name, size));
                let words = text.as_ref().map_or(Vec2::ZERO, |text| text.size());
                let before = if has_icons { ICON + if size.is_some() { NEXT } else { 0.0 } } else { 0.0 };
                // The names start at the same place in each column. An icon alone is in the middle of its own.
                let left = if size.is_some() { cell.left() } else { cell.center().x - ICON / 2.0 };
                let whole = Rect::from_min_size(
                    pos2(left.round(), cell.center().y - words.y.max(ICON) / 2.0),
                    vec2(before + words.x, words.y.max(ICON)),
                );
                if has_icons {
                    let place = pos2(whole.left() + ICON / 2.0, whole.center().y);
                    icon_of(part).paint(ui.painter(), place, if is_current { theme::GLOW } else { color });
                }
                if let Some(text) = text {
                    let place = pos2(whole.left() + before, whole.center().y - words.y / 2.0);
                    ui.painter().galley_with_override_text_color(place, text, color);
                }
                if is_current {
                    widgets::light_under(ui.painter(), whole);
                    group.mark(ui, &response, theme::RADIUS);
                }
                if is_one_click(&response) {
                    (chosen, is_clicked) = (Some(number), true);
                }
                if is_current && size.is_none() {
                    group.explain(&response, name);
                }
                let share = self.studio.progress_of_part(part).map(|progress| t.translated(progress.coverage.share()));
                widgets::say_more(response, size.is_none().then_some(name), share.as_deref());
            }
        });
        if let Some(number) = chosen {
            self.studio.open(parts[number]);
            if !is_clicked {
                // The arrows leave the keyboard on the parts.
                (self.studio.takes_focus, self.studio.is_list_waiting) = (false, false);
            }
        }
    }
}

fn written(ui: &Ui, name: &str, size: f32) -> Arc<Galley> {
    let text = RichText::new(name).font(FontId::new(size, theme::medium()));
    WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Button)
}

fn name_of(part: Part, t: Language) -> &'static str {
    match part {
        Part::Texts(section) => t.section(section),
        Part::Pictures => t.pictures(),
        Part::Videos => t.videos(),
    }
}

fn icon_of(part: Part) -> Icon {
    match part {
        Part::Texts(Section::Story) => Icon::Talk,
        Part::Texts(Section::Interface) => Icon::Menus,
        Part::Texts(Section::Phone) => Icon::Phone,
        Part::Texts(Section::Tips) => Icon::Book,
        Part::Texts(Section::Boards) => Icon::Boards,
        Part::Texts(Section::Launcher) => Icon::Launcher,
        Part::Pictures => Icon::Picture,
        Part::Videos => Icon::Film,
    }
}
