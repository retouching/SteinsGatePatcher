//! Takes a color from the picture of the video.

use eframe::egui::{CursorIcon, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo};
use sgp_engine::videos::{Color, Look};

use super::bar::at;
use super::frame::Frame;
use super::reel::About;
use super::style::set_background;
use crate::button::Button;
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Icon};

/// What a color is taken for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Picking {
    Shape,
    Letters,
    Background,
}

impl View<'_> {
    /// The button that takes a color for what is drawn. A second click leaves it.
    pub(super) fn dropper(&mut self, ui: &mut Ui, area: Rect) {
        let button = Button::icon(Icon::Dropper, self.t.take_a_color()).help(self.t.take_a_color_help());
        if at(ui, area, "take a color", |ui| ui.add(button)).clicked() {
            let is_picking = self.studio.videos.picking.is_some();
            self.take_a_color((!is_picking).then_some(Picking::Shape));
        }
    }

    /// The same for the words, after their colors. The panel leaves the video to the mouse.
    pub(super) fn small_dropper(&mut self, ui: &mut Ui, area: Rect, what: Picking) {
        const SIDE: f32 = 28.0;
        let name = self.t.take_the_color_of(what == Picking::Background);
        let area = Rect::from_center_size(area.center(), Vec2::splat(SIDE));
        let button = ui.interact(area, ui.scope_id().with(("dropper", what)), Sense::click());
        button.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, false, name));
        let color = if theme::touch(ui, &button).is_some() { theme::TEXT } else { theme::SOFT };
        Icon::Dropper.paint(ui.painter(), area.center(), color);
        theme::focus_ring(ui, &button, 5);
        if is_one_click(&button) {
            self.take_a_color(Some(what));
            ui.close();
        }
        widgets::say_more(button, Some(name), Some(self.t.take_a_color_help()));
    }

    fn take_a_color(&mut self, what: Option<Picking>) {
        let videos = &mut self.studio.videos;
        videos.picking = what;
        if let Some(booth) = &mut videos.booth {
            booth.player.pause();
        }
    }

    /// The color that is under the mouse, larger, until someone clicks on it.
    pub(super) fn pick(&mut self, ui: &Ui, response: &Response, frame: Frame, what: Picking) {
        let Some(mouse) = response.hover_pos() else {
            return frame.tell(ui, self.t.click_a_color());
        };
        let Some(booth) = &mut self.studio.videos.booth else { return };
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        let Some(color) = booth.color_at(frame.on_the_screen(mouse)) else { return };
        if let Some(video) = booth.texture() {
            frame.enlarge(ui, video, mouse);
        }
        frame.tell(ui, &color.to_string());
        if response.contains_pointer() && ui.input(|input| input.pointer.primary_pressed()) {
            response.request_focus();
            self.studio.videos.picking = None;
            self.color(what, color);
        }
    }

    fn color(&mut self, what: Picking, color: Color) {
        match what {
            Picking::Shape => self.studio.ink(color),
            Picking::Letters => {
                let part = self.studio.videos.current().current_line().map(|line| self.chosen_words(line));
                self.set_look(part.unwrap_or_default(), Look::Color(color));
            }
            Picking::Background => {
                self.studio.change_lines(About::Alone, |reel| reel.each(|line| set_background(line, Some(color))));
            }
        }
    }
}
