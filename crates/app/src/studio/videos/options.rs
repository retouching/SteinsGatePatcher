//! What shows of a video and of its sound, how fast it plays, and what the keyboard does there.

use eframe::egui::{Align, Id, Layout, Rect, RectAlign, ScrollArea, Stroke, Ui, vec2};

use super::bar::at;
use super::panel::Settings;
use crate::button::Button;
use crate::player::SPEEDS;
use crate::studio::view::View;
use crate::theme;
use crate::widgets::{self, Icon};

/// Around the line between two groups of settings.
const APART: f32 = 5.0;

impl View<'_> {
    pub(super) fn options_button(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let button = at(ui, area, "how it shows", |ui| ui.add(Button::icon(Icon::More, t.how_it_shows())));
        let mut is_open = false;
        widgets::panel(&button, t.how_it_shows(), RectAlign::TOP_END, |ui| {
            is_open = true;
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                if self.studio.videos.has_shortcuts { self.list_the_keys(ui) } else { self.how_it_shows(ui) }
            });
        });
        // It opens on the settings the next time.
        self.studio.videos.has_shortcuts &= is_open;
    }

    fn how_it_shows(&mut self, ui: &mut Ui) {
        /// The zoom goes from one end to the other in so many steps.
        const STEPS: u32 = 40;
        const ZOOM: f32 = 130.0;
        let t = self.t;
        let videos = &mut self.studio.videos;
        let speeds = SPEEDS.map(|speed| (speed, t.speed_of(speed)));
        let speeds = speeds.each_ref().map(|(speed, words)| (*speed, words.as_str()));
        let shifts = [(0, t.exact()), (1, t.too_early()), (-1, t.too_late())];
        let width = [widgets::width_of_a_choice(ui, &speeds), widgets::width_of_a_choice(ui, &shifts), ZOOM];
        let width = width.into_iter().fold(0.0, f32::max);
        let names = [t.as_in_the_game(), t.speed(), t.zoom_of_the_video(), t.zoom_of_the_sound()];
        let settings = Settings::new(ui, &names, width);
        let switch = |ui: &mut Ui, label, is_on: &mut bool| {
            let is_clicked = widgets::switch(ui, true, label, *is_on).clicked();
            *is_on ^= is_clicked;
            is_clicked
        };
        switch(ui, t.my_texts(), &mut videos.has_texts);
        // In a large screen or a small window, the sound does not show.
        let timeline = &mut videos.timeline;
        if timeline.is_there {
            // One of them stays.
            if switch(ui, t.wave(), &mut timeline.has_wave) {
                timeline.has_spectrum |= !timeline.has_wave;
            }
            if switch(ui, t.spectrum(), &mut timeline.has_spectrum) {
                timeline.has_wave |= !timeline.has_spectrum;
            }
            switch(ui, t.follow(), &mut timeline.follows);
        }
        line_between(ui);
        if let Some(shift) = settings.choice(ui, t.as_in_the_game(), videos.shift, &shifts) {
            videos.shift = shift;
        }
        if let Some(speed) = settings.choice(ui, t.speed(), videos.speed, &speeds) {
            videos.set_speed(speed);
        }
        let zoom = |ui: &mut Ui, name: &str, id: &str, share: f64| {
            let area = settings.line(ui, name, ZOOM);
            let value = (share * f64::from(STEPS)).round() as u32;
            let wanted = widgets::slider(ui, area, (Id::unique(id), name), (value, STEPS), &t.percent(share));
            wanted.map(|value| f64::from(value) / f64::from(STEPS))
        };
        if let Some(share) = zoom(ui, t.zoom_of_the_video(), "zoom of the video", videos.zoom.share()) {
            videos.zoom.set_share(share);
        }
        if videos.timeline.is_there
            && let (Some(facts), Some((_, now))) = (videos.current().facts, videos.here())
        {
            let share = videos.timeline.share(facts);
            if let Some(share) = zoom(ui, t.zoom_of_the_sound(), "zoom of the sound", share) {
                videos.timeline.set_share(share, facts, now.seconds());
            }
        }
        line_between(ui);
        if ui.add(Button::new(t.shortcuts())).clicked() {
            videos.has_shortcuts = true;
            ui.ctx().request_discard("the list is wider");
        }
    }

    /// What is pressed, then what it does.
    fn list_the_keys(&mut self, ui: &mut Ui) {
        const WIDTH: f32 = 470.0;
        const KEYS: f32 = 136.0;
        /// What a high list leaves of the window.
        const AROUND: f32 = 40.0;
        let t = self.t;
        ui.set_width(WIDTH.min(ui.available_width()));
        // The settings were not as high.
        ui.set_max_height(ui.ctx().content_rect().height() - AROUND);
        ui.horizontal(|ui| {
            let back = ui.add(Button::icon(Icon::Back, t.how_it_shows()));
            // The keyboard was on the button that has just left.
            if ui.memory(|memory| memory.focused().is_none()) {
                back.request_focus();
            }
            if back.clicked() {
                self.studio.videos.has_shortcuts = false;
                ui.ctx().request_discard("the settings are not as wide");
            }
            ui.label(theme::small(t.shortcuts()));
        });
        ui.add_space(4.0);
        ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            for [keys, does] in t.shortcuts_of_the_videos() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.scope(|ui| {
                        ui.set_width(KEYS);
                        ui.label(theme::small(keys).color(theme::TEXT));
                    });
                    ui.vertical(|ui| {
                        // Away from the scroll bar.
                        ui.set_width(ui.available_width() - 12.0);
                        ui.label(theme::small(does));
                    });
                });
            }
            widgets::scroll_by_keys(ui);
        });
    }
}

fn line_between(ui: &mut Ui) {
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), 2.0 * APART + 1.0));
    ui.painter().hline(area.x_range(), area.center().y, Stroke::new(1.0, theme::EDGE));
}
