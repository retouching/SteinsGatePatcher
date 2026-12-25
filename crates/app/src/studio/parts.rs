//! The parts of the studio: what the texts are, seen from the game.

use eframe::egui::{
    FontId, Id, Rect, RichText, Role, Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetText, pos2, vec2,
};
use sgp_engine::Section;

use super::Part;
use super::sets::thread;
use super::view::{View, is_low};
use crate::language::Language;
use crate::theme;
use crate::widgets::{self, Choices, Icon, Way};

/// Keys of a line, their height and the space between them.
const COLUMNS: usize = 3;
const KEY: f32 = 38.0;
const GAP: f32 = 4.0;
/// Between an icon and its name, and around both.
const NEXT: f32 = 7.0;
const SIDE: f32 = 9.0;
const ICON: f32 = 16.0;

impl View<'_> {
    /// Keys of a line. In a low window, they are all on the same one.
    fn columns_of_the_parts(&self, ui: &Ui) -> usize {
        let count = self.studio.parts().len();
        if is_low(ui) { count } else { count.min(COLUMNS) }
    }

    /// Height that the keys take.
    pub(super) fn height_of_the_parts(&self, ui: &Ui) -> f32 {
        let lines = self.studio.parts().len().div_ceil(self.columns_of_the_parts(ui)) as f32;
        lines * (KEY + GAP) - GAP
    }

    /// The parts, like the keys of a machine. Each one tells how far it is.
    pub(super) fn parts(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let parts = self.studio.parts();
        let names: Vec<_> = parts.iter().map(|&part| name_of(part, t)).collect();
        let columns = self.columns_of_the_parts(ui);
        let width = (area.width() - GAP * (columns - 1) as f32) / columns as f32;
        let id = Id::unique("parts");
        let label = |ui: &Ui, name: &str| {
            let text = RichText::new(name).font(FontId::new(13.0, theme::medium()));
            WidgetText::from(text).into_galley(ui, None, f32::INFINITY, TextStyle::Small)
        };
        // All of them have the same look: icons, words, or both.
        let widest = names.iter().map(|name| label(ui, name).size().x).fold(0.0, f32::max);
        let has_words = widest + SIDE <= width;
        let has_icons = !has_words || widest + ICON + NEXT + SIDE <= width;
        let current = parts.iter().position(|&part| part == self.studio.part);
        let (mut chosen, mut is_clicked) = (None, false);
        Choices::show(ui, (id, area), (Role::TabList, t.studio()), |ui, group| {
            chosen = group.moved(ui, current, parts.len(), Way::Grid(columns));
            for (number, (&part, &name)) in parts.iter().zip(&names).enumerate() {
                let (column, line) = ((number % columns) as f32, (number / columns) as f32);
                let start = area.min + vec2(column * (width + GAP), line * (KEY + GAP));
                let key = Rect::from_min_size(start, vec2(width, KEY));
                let response = ui.interact(key, id.with(number), Sense::CLICK);
                let is_current = current == Some(number);
                widgets::is_an_option(&response, Role::Tab, name, is_current);
                let progress = self.studio.progress_of_part(part);
                if let Some(progress) = progress {
                    let share = t.translated(progress.coverage.share());
                    ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(share));
                }
                let touched = theme::touched(ui, &response, theme::HOVERED);
                let (fill, edge) = match (is_current, touched) {
                    (true, _) => (theme::SELECTED, theme::EDGE),
                    (false, Some(fill)) => (fill, theme::LINE),
                    (false, None) => (theme::WALL_TOP, theme::LINE.gamma_multiply(0.6)),
                };
                ui.painter().rect(key, theme::RADIUS - 2, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
                let color = if is_current || touched.is_some() { theme::TEXT } else { theme::SOFT };
                let middle = key.top() + if progress.is_some() { 16.0 } else { KEY / 2.0 };
                let text = label(ui, name);
                let words = if has_words { text.size().x } else { 0.0 };
                let icon = if has_icons { ICON } else { 0.0 };
                let all = words + icon + if has_words && has_icons { NEXT } else { 0.0 };
                let left = (key.center().x - all / 2.0).round();
                if has_icons {
                    let light = if is_current { theme::GLOW } else { color };
                    icon_of(part).paint(ui, pos2(left + ICON / 2.0, middle), light);
                }
                if has_words {
                    let place = pos2(left + all - words, middle - text.size().y / 2.0);
                    ui.painter().galley_with_override_text_color(place, text, color);
                }
                if let Some(progress) = progress {
                    let below = key.bottom() - 8.0..=key.bottom() - 6.0;
                    thread(ui, Rect::from_x_y_ranges(key.x_range().shrink(SIDE), below), progress.coverage.share());
                }
                if is_current {
                    group.mark(ui, &response, theme::RADIUS - 2);
                }
                if response.clicked() {
                    (chosen, is_clicked) = (Some(number), true);
                }
                if !has_words {
                    widgets::show_name(response, name);
                }
            }
        });
        if let Some(number) = chosen {
            self.studio.open(parts[number]);
            if !is_clicked {
                // The arrows leave the keyboard on the keys.
                (self.studio.takes_focus, self.studio.is_list_waiting) = (false, false);
            }
        }
    }
}

fn name_of(part: Part, t: Language) -> &'static str {
    match part {
        Part::Texts(section) => t.section(section),
        Part::Pictures => t.pictures(),
    }
}

fn icon_of(part: Part) -> Icon {
    match part {
        Part::Texts(Section::Story) => Icon::Talk,
        Part::Texts(Section::Interface) => Icon::Menus,
        Part::Texts(Section::Phone) => Icon::Phone,
        Part::Texts(Section::Tips) => Icon::Book,
        Part::Texts(Section::Boards) => Icon::Boards,
        Part::Pictures => Icon::Picture,
    }
}
