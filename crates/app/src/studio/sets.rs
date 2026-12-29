//! What the texts are listed by: the files of the story, and the menus of the game.

use eframe::egui::{
    Align, Color32, FontId, Id, Pos2, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, TextStyle,
    TextWrapMode, Ui, UiBuilder, Vec2, WidgetInfo, WidgetText, pos2, vec2,
};

use super::view::{View, is_low};
use super::{Part, Progress, Set};
use crate::button::{self, Button};
use crate::language::{self, Language};
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Icon, caption, within};

/// Height of a line of the list of files, and the space between two of them.
const ENTRY: f32 = 34.0;
const ENTRY_GAP: f32 = 2.0;
/// Height of the way back with the space under it, of the title, and of the line that tells how far the texts are.
const BACK: f32 = button::HEIGHT + 4.0;
const TITLE: f32 = 26.0;
const SHARE: f32 = 14.0;

impl View<'_> {
    /// The name of a file or of a menu.
    pub(super) fn name_of(&self, set: Set) -> String {
        match set {
            Set::File(file) => self.t.file(&self.studio.project.documents()[file].name),
            Set::Menu(menu) => self.t.menu(self.studio.project.menus()[menu].kind),
        }
    }

    /// What the list of files or of menus is, all together.
    pub(super) fn title_of_the_list(&self) -> &'static str {
        match self.studio.part {
            Part::Texts(section) => self.t.all_of(section),
            Part::Pictures => self.t.pictures(),
            Part::Videos => self.t.videos(),
        }
    }

    pub(super) fn height_of_the_header(&self, ui: &Ui) -> f32 {
        let has_a_way_back = !self.studio.is_choosing && !self.studio.is_searching() && !is_low(ui);
        TITLE + SHARE + if has_a_way_back { BACK } else { 0.0 }
    }

    /// What is listed, and how far it is. A button goes back from the texts to the list that they come from.
    pub(super) fn header(&mut self, ui: &mut Ui, area: Rect) {
        let (t, set, is_choosing) = (self.t, self.studio.set, self.studio.is_choosing);
        let mut line = area;
        let back = if is_choosing {
            None
        } else if is_low(ui) {
            // The arrow alone, in front of the title and of what is under it.
            let place = Rect::from_min_size(line.min, Vec2::splat(button::HEIGHT));
            line.min.x = place.right() + 4.0;
            Some(within(ui, place, |ui| ui.add(Button::icon(Icon::Back, self.title_of_the_list()))))
        } else {
            let place = line.with_max_y(line.top() + button::HEIGHT);
            line.min.y += BACK;
            Some(within(ui, place, |ui| ui.add(Button::back(self.title_of_the_list()))))
        };
        if let Some(back) = &back
            && ui.data_mut(|data| data.remove_temp::<bool>(way_back())).is_some()
        {
            back.request_focus();
        }
        let line = line.shrink2(vec2(8.0, 0.0));
        let (title, detail) = match set {
            _ if is_choosing => (self.title_of_the_list().to_owned(), String::new()),
            Set::File(_) => {
                let folder = self.studio.chapter().and_then(|chapter| self.studio.chapters[chapter].folder.as_deref());
                match folder {
                    Some(folder) => (language::chapter(folder), self.name_of(set)),
                    None => (self.name_of(set), String::new()),
                }
            }
            Set::Menu(_) => (self.name_of(set), String::new()),
        };
        let shown = caption(ui, theme::strong(&title), line.left_top() + vec2(0.0, TITLE / 2.0), line.width());
        widgets::is_a_title(
            &shown,
            &[&title, &detail].into_iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(", "),
        );

        let progress = match is_choosing {
            true => self.studio.progress_of_part(self.studio.part).unwrap_or_default(),
            false => self.studio.progress_of(set),
        };
        let share = progress.coverage.share();
        let is_unreadable = matches!(set, Set::File(file) if !is_choosing && self.studio.is_unreadable(file));
        let (state, color) =
            if is_unreadable { (t.unreadable().to_owned(), theme::BAD) } else { (t.percent(share), theme::FAINT) };
        let middle = line.top() + TITLE + SHARE / 2.0;
        let place = Rect::from_x_y_ranges(line.x_range(), middle - 8.0..=middle + 8.0);
        // The title of a chapter takes the whole line above: the name of the file is here, before its share.
        let name = if detail.is_empty() { String::new() } else { format!("{detail} · ") };
        let width = within(ui, place, |ui| {
            let text = theme::small_figures(ui, &state, color);
            let width = ui.painter().layout_job(text.clone()).size().x;
            let shown = caption(ui, text, pos2(line.right() - width, middle), width + 1.0);
            if !is_unreadable {
                widgets::is_progress(&shown, &title, share as f32);
            }
            // The rail keeps its length when the share has one more digit.
            width.max(percent_width(ui)) + number(ui, &name, pos2(line.right() - width, middle), theme::FAINT)
        });
        let rail = Rect::from_x_y_ranges(line.left()..=line.right() - width - 10.0, middle - 3.0..=middle + 3.0);
        within(ui, rail, |ui| theme::gauge(ui, rail.size(), share as f32));
        if back.is_some_and(|back| back.clicked()) {
            self.studio.choose();
        }
    }

    /// The chapters, and the files of the one that is open.
    pub(super) fn files(&mut self, ui: &mut Ui) {
        let t = self.t;
        let (mut chosen, mut toggled) = (None, None);
        let is_waiting = !self.is_behind && std::mem::take(&mut self.studio.is_list_waiting);
        let is_away = std::mem::take(&mut self.studio.is_away);
        let has_opened = ui.data_mut(|data| data.remove_temp::<bool>(opened_chapter())).is_some();
        let area = widgets::whole_rows(ui.max_rect(), ENTRY + ENTRY_GAP);
        let tree = UiBuilder::new().max_rect(area).accessibility_role(Role::Tree);
        ui.scope_builder(tree.accessibility_label(self.title_of_the_list()), |ui| {
            ScrollArea::vertical().auto_shrink(false).id_salt("files").show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = ENTRY_GAP;
                let studio = &*self.studio;
                let mut one = |ui: &mut Ui, file: usize, is_inside: bool| {
                    let is_current = studio.set == Set::File(file);
                    let state = (!studio.is_unreadable(file)).then(|| studio.progress_of(Set::File(file)));
                    let name = t.file(&studio.project.documents()[file].name);
                    let entry = Entry { name, state, is_inside, is_current, is_open: None };
                    let entry = entry.show(ui, t, ("file", file));
                    if is_current && is_waiting {
                        entry.request_focus();
                    }
                    if is_current && (is_waiting || is_away) {
                        entry.scroll_to_me(Some(Align::Center));
                    }
                    if is_one_click(&entry) {
                        chosen = Some(Set::File(file));
                    }
                };
                for (number, chapter) in studio.chapters.iter().enumerate() {
                    let Some(folder) = &chapter.folder else {
                        one(ui, chapter.files[0], false);
                        continue;
                    };
                    let is_open = studio.open_chapter == Some(number);
                    let entry = Entry {
                        name: language::chapter(folder),
                        state: Some(studio.progress_of_chapter(chapter)),
                        is_inside: false,
                        is_current: false,
                        is_open: Some(is_open),
                    };
                    let entry = entry.show(ui, t, ("chapter", number));
                    if is_one_click(&entry) {
                        toggled = Some((!is_open).then_some(number));
                    }
                    if is_open && has_opened {
                        // With as many of its files as there is room for. The chapter that closed can have moved it away.
                        let files = chapter.files.len() as f32 * (ENTRY + ENTRY_GAP);
                        let height = (ENTRY + files).min(area.height() - 2.0 * ENTRY_GAP);
                        let whole = Rect::from_min_size(entry.rect.min, vec2(entry.rect.width(), height));
                        ui.scroll_to_rect(whole, None);
                    }
                    chapter.files.iter().filter(|_| is_open).for_each(|&file| one(ui, file, true));
                }
            });
        });
        if let Some(open) = toggled {
            self.studio.open_chapter = open;
            ui.data_mut(|data| data.insert_temp(opened_chapter(), true));
        }
        if let Some(set) = chosen {
            self.studio.open_set(set);
        }
    }
}

/// Where someone who has just closed the list of files or of menus asks for the keyboard on the button that opens it.
pub(super) fn way_back() -> Id {
    Id::unique("way back")
}

/// Where someone who has just opened a chapter asks for its files to come into view.
fn opened_chapter() -> Id {
    Id::unique("opened chapter")
}

/// Height of the line under a picture that tells how far it is.
pub(super) const THREAD: f32 = 3.0;

/// How far something is, in a line as thin as a thread. Its light has a heart, as that of the tubes.
pub(super) fn thread(ui: &Ui, left_top: Pos2, width: f32, share: f64) {
    let place = Rect::from_min_size(left_top, vec2(width, THREAD));
    ui.painter().rect_filled(place, 1, theme::CASE_EDGE);
    if share > 0.0 {
        let lit = place.with_max_x(place.left() + (width * share as f32).max(THREAD));
        ui.painter().rect_filled(lit, 1, theme::GLOW);
        ui.painter().rect_filled(lit.shrink(1.0), 0, theme::CORE);
    }
}

/// From the middle of a mark to its number, to the number of another mark, which is clearly not its own, and to a name.
const TO_ITS_NUMBER: f32 = 8.0;
const TO_ANOTHER: f32 = 18.0;
const TO_A_NAME: f32 = 12.0;

/// What is left to look at among some texts, against what is on the right. Returns the room it takes.
pub(super) fn marks(ui: &Ui, t: Language, progress: Progress, right_centre: Pos2) -> f32 {
    let mut right = right_centre.x;
    for (count, mark) in [(progress.to_review, ring as fn(&Ui, Pos2)), (progress.wrong, warning)] {
        if count > 0 {
            right -= number(ui, &t.number(count), pos2(right, right_centre.y), theme::SOFT) + TO_ITS_NUMBER;
            mark(ui, pos2(right, right_centre.y));
            right -= TO_ANOTHER;
        }
    }
    width_of_marks(ui, t, progress)
}

/// The room that they take, before they are drawn.
fn width_of_marks(ui: &Ui, t: Language, progress: Progress) -> f32 {
    let counts = [progress.to_review, progress.wrong].into_iter().filter(|&count| count > 0);
    let width = |count| widgets::width_of(ui, theme::small_figures(ui, &t.number(count), theme::SOFT));
    let width = counts.map(|count| TO_ANOTHER + width(count) + TO_ITS_NUMBER).sum::<f32>();
    if width > 0.0 { width - TO_ANOTHER + TO_A_NAME } else { 0.0 }
}

/// Something is wrong here.
pub(super) fn warning(ui: &Ui, centre: Pos2) {
    let mark = WidgetText::from(RichText::new("!").font(FontId::new(14.0, theme::display())).color(theme::BAD));
    let mark = mark.into_galley(ui, None, f32::INFINITY, TextStyle::Small);
    ui.painter().galley(centre - mark.size() / 2.0, mark, theme::BAD);
}

/// A translation that someone should look at again.
pub(super) fn ring(ui: &Ui, centre: Pos2) {
    ui.painter().circle_stroke(centre, 3.0, Stroke::new(1.6, theme::GLOW));
}

/// A number that ends at a place. Returns its width.
pub(super) fn number(ui: &Ui, text: &str, right_centre: Pos2, color: Color32) -> f32 {
    let text = ui.painter().layout_job(theme::small_figures(ui, text, color));
    let size = text.size();
    ui.painter().galley(right_centre - vec2(size.x, size.y / 2.0), text, color);
    size.x
}

/// Width of the longest percentage.
fn percent_width(ui: &Ui) -> f32 {
    ui.painter().layout_no_wrap("100 %".into(), FontId::proportional(13.0), theme::SOFT).size().x
}

/// A file or a chapter of the list.
struct Entry {
    name: String,
    /// Nothing for a file that cannot be read.
    state: Option<Progress>,
    /// The file is under the name of its chapter.
    is_inside: bool,
    is_current: bool,
    /// Whether the files of a chapter show.
    is_open: Option<bool>,
}

impl Entry {
    /// The name on the left. On the right, what is left to look at, then the translated part. The `key` tells it from
    /// the others wherever it is: the keyboard stays on it when a chapter opens above.
    fn show(self, ui: &mut Ui, t: Language, key: (&str, usize)) -> Response {
        const GAP: f32 = 12.0;
        let Self { name, state, is_inside, is_current, is_open } = self;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ENTRY), Sense::hover());
        let response = ui.interact(rect, Id::unique(key), Sense::click());
        let progress = state.unwrap_or_default();
        let share = state.map_or_else(|| t.unreadable().to_owned(), |_| t.percent(progress.coverage.share()));
        let words = format!("{name}, {share}{}", t.left(progress.to_review, progress.wrong));
        response.widget_info(|| WidgetInfo::labeled(Role::TreeItem, true, &words));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_level(if is_inside { 2 } else { 1 });
            match is_open {
                Some(is_open) => node.set_expanded(is_open),
                None => node.set_selected(is_current),
            }
        });
        widgets::line_back(ui, &response, is_current);
        let middle = rect.center().y;
        let left = rect.left() + if is_inside { 24.0 } else { 8.0 };
        let text = match (is_inside, is_current) {
            (true, false) => theme::body(&name),
            (true, true) => theme::body(&name).color(theme::TEXT),
            (false, _) => theme::strong(&name),
        };
        let text = WidgetText::from(text);
        let has_marks = progress.to_review + progress.wrong > 0;
        let mut right = rect.right() - 26.0;
        if state.is_some() {
            let room = percent_width(ui) + GAP;
            let wanted = widgets::width_of(ui, text.clone()) + width_of_marks(ui, t, progress);
            // In a narrow list, the name and what is left to look at tell more than the translated part.
            if !has_marks || left + wanted <= right - room {
                number(ui, &share, pos2(right, middle), theme::FAINT);
                right -= room;
            }
        } else {
            right -= number(ui, &share, pos2(right, middle), theme::BAD) + GAP;
        }
        right -= marks(ui, t, progress, pos2(right, middle));
        let text = text.into_galley(ui, Some(TextWrapMode::Truncate), (right - left).max(0.0), TextStyle::Body);
        let is_cut = text.elided;
        ui.painter().galley(pos2(left, middle - text.size().y / 2.0), text, theme::TEXT);
        if let Some(is_open) = is_open {
            let arrow = if is_open { Icon::Up } else { Icon::Down };
            arrow.paint(ui.painter(), rect.right_center() - vec2(13.0, 0.0), theme::FAINT);
        }
        theme::focus_ring_inside(ui, &response, theme::INSIDE);
        // The marks are signs: their words tell what they count.
        if is_cut || has_marks { widgets::show_name_of_a_line(response, &words) } else { response }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Shape;
    use egui_kittest::Harness;
    use sgp_engine::Coverage;

    use super::*;

    /// What is written on a line of a list.
    fn written(width: f32, name: &str, [to_review, wrong]: [usize; 2]) -> Vec<String> {
        let coverage = Coverage { translated: 1, total: 2 };
        let show = |ui: &mut Ui| {
            ui.set_width(width);
            let state = Some(Progress { coverage, to_review, wrong });
            let entry = Entry { name: name.into(), state, is_inside: true, is_current: false, is_open: None };
            entry.show(ui, Language::English, ("line", 0));
        };
        let window = Harness::builder().with_size(vec2(500.0, 100.0)).with_context_setup(theme::install);
        let mut window = window.build_ui(show);
        window.run_steps(2);
        let texts = window.output().shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.elided => Some("…".into()),
            Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        });
        texts.collect()
    }

    /// Where an agent has left hundreds of texts to review, their number and their file say more than the rest.
    #[test]
    fn a_narrow_list_keeps_its_names() {
        assert_eq!(written(400.0, "SG00_01", [540, 12]), ["50%", "540", "12", "!", "SG00_01"]);
        // The narrowest list, in the smallest window, has 224 points.
        assert_eq!(written(220.0, "SG00_01", [540, 12]), ["540", "12", "!", "SG00_01"]);
        assert_eq!(written(200.0, "SG00_01", [0, 0]), ["50%", "SG00_01"]);
        assert_eq!(written(200.0, "A chapter with a long name", [0, 0]), ["50%", "…"]);
    }
}
