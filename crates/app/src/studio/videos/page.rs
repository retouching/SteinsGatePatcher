//! The video that is open.

use eframe::egui::{Color32, Label, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use eframe::epaint::RectShape;

use crate::studio::view::{BEZEL, View};
use crate::theme;
use crate::widgets::{self, within};

impl View<'_> {
    pub(in crate::studio) fn video_page(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let reel = self.studio.videos.current();
        let room = area.shrink(BEZEL).size();
        let width = room.x.min(room.y * 16.0 / 9.0).max(16.0);
        let inner = Rect::from_center_size(area.center(), vec2(width, width * 9.0 / 16.0));
        ui.painter().rect_filled(inner.expand(BEZEL), 13, theme::WALL_TOP);
        ui.painter().rect_stroke(inner.expand(BEZEL), 13, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
        if let Some(texture) = &reel.thumbnail {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            ui.painter().add(RectShape::filled(inner, 7, Color32::WHITE).with_texture(texture.id(), uv));
        }
        if let Some(error) = &reel.trouble {
            let words = widgets::lines_of(ui, theme::body(t.error_in_the_studio(error)), inner.width() - 24.0, 4);
            within(ui, Rect::from_center_size(inner.center(), words.size()), |ui| ui.add(Label::new(words)));
        }
    }
}
