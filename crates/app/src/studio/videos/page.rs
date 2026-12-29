//! The page of a video: its picture, and what goes under it.

use std::time::Duration;

use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, Label, Pos2, Rect, Stroke, StrokeKind, TextureId, Ui, pos2, vec2};
use eframe::epaint::RectShape;

use sgp_engine::videos::SCREEN;

use super::{Mode, Told, line};
use crate::button;
use crate::studio::view::{BEZEL, View};
use crate::theme;
use crate::widgets::{self, Icon, within};

/// Between two lines of the page.
pub(super) const GAP: f32 = 8.0;
/// Height of what is said about a video, under its picture.
const NOTE: f32 = 20.0;
/// Shape of a video, and of the screen where its lines are.
const SHAPE: f32 = 16.0 / 9.0;
/// All of a texture.
const WHOLE: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
/// Roundness of the picture, inside of the screen.
const INSIDE: u8 = 7;

impl View<'_> {
    pub(in crate::studio) fn video_page(&mut self, ui: &mut Ui, area: Rect) {
        self.studio.videos.open(ui.ctx());
        self.studio.videos.check_the_mode();
        self.studio.hear_the_search();
        let note = self.note();
        widgets::announce(ui, "about the video", note.unwrap_or_default(), false);
        let is_large = self.studio.is_large;
        let lines = if is_large { 0.0 } else { line::height(area.height()) + GAP };
        let under = button::HEIGHT + GAP + if note.is_some() { NOTE } else { 0.0 };
        let room = area.height() - lines - under;
        let sound = if is_large { 0.0 } else { self.height_of_the_sound(area.width(), room - GAP) };
        let (page, area) = (area, area.with_max_y(area.bottom() - lines));
        let (area, sound) = area.split_top_bottom_at_y((area.bottom() - sound).round());
        let area = if sound.height() > 0.0 { area.with_max_y(area.bottom() - GAP) } else { area };
        let screen = area.with_max_y((area.bottom() - under).round());
        self.film(ui, screen);
        self.news(ui, screen);
        if let Some(note) = note {
            let middle = screen.left_bottom() + vec2(8.0, (GAP + NOTE) / 2.0);
            Icon::Warning.paint(ui.painter(), middle, theme::SOFT);
            let start = middle + vec2(14.0, 0.0);
            widgets::line_of(ui, theme::small(note).color(theme::SOFT), start, screen.right() - start.x);
        }
        let bar = area.with_min_y(area.bottom() - button::HEIGHT);
        within(ui, bar, |ui| self.playback(ui, bar));
        self.studio.videos.timeline.is_there = sound.height() > 0.0;
        if sound.height() > 0.0 {
            within(ui, sound, |ui| self.sound(ui, sound));
        }
        if !is_large {
            self.menu_of_the_lines(ui);
            let lines = page.with_min_y(sound.bottom() + GAP);
            within(ui, lines, |ui| match self.studio.videos.mode {
                Some(Mode::Drawing(_)) => self.tools(ui, lines),
                Some(Mode::Following(_)) => self.following_page(ui, lines),
                None => self.line_page(ui, lines),
            });
        }
        self.messages(ui, screen.shrink(BEZEL + GAP));
    }

    /// Tells for a while what has just happened, over the top of the picture.
    fn news(&self, ui: &Ui, screen: Rect) {
        const WHILE: f64 = 2.6;
        let told = self.studio.videos.told;
        let left = told.map_or(0.0, |(_, at)| at + WHILE - ui.input(|input| input.time));
        let words = told.filter(|_| left > 0.0).map(|(told, _)| match told {
            Told::Removed(count) => self.t.removed_lines(count),
            Told::Place(place) => self.t.new_place(&self.t.coordinates(place)),
        });
        widgets::announce(ui, "news of the lines", words.as_deref().unwrap_or_default(), false);
        let Some(words) = words else { return };
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
        let words = widgets::lines_of(ui, theme::small(words).color(theme::TEXT), screen.width() - 60.0, 2);
        let size = words.size() + vec2(28.0, 16.0);
        let place = Rect::from_min_size(screen.center_top() + vec2(-size.x / 2.0, BEZEL + GAP), size);
        let edge = Stroke::new(1.0, theme::CASE_EDGE);
        ui.painter().rect(place, 11, theme::CASE_TOP, edge, StrokeKind::Inside);
        ui.painter().galley(place.min + vec2(14.0, 8.0), words, theme::TEXT);
    }

    /// What there is to know about the video, in a few words.
    fn note(&self) -> Option<&'static str> {
        let booth = self.studio.videos.booth.as_ref()?;
        let is_elsewhere = || booth.player.is_elsewhere().then(|| self.t.is_elsewhere());
        let is_damaged = || booth.is_damaged.then(|| self.t.damaged_images());
        let is_only_here =
            || (!self.studio.videos.current().movie.has_room_for_lines()).then(|| self.t.lines_stay_here());
        let videos = &self.studio.videos;
        let is_shifted = || (videos.has_texts && videos.shift != 0).then(|| self.t.shifted_texts(videos.shift > 0));
        let silence = booth.player.silence().map(|silence| self.t.silence(silence));
        silence.or_else(is_elsewhere).or_else(is_damaged).or_else(is_only_here).or_else(is_shifted)
    }

    /// The picture of the video with the lines over it, as large as it can be.
    fn film(&mut self, ui: &mut Ui, area: Rect) {
        let pixels = ui.pixels_per_point();
        let room = area.shrink(BEZEL).size();
        let width = room.x.min(room.y * SHAPE).max(16.0);
        let inner = Rect::from_center_size(area.center(), vec2(width, width / SHAPE)).round_to_pixels(pixels);
        // As wide as the page: what is around the picture stays still when it changes.
        ui.painter().rect_filled(area, theme::PANEL, theme::WALL_TOP);
        ui.painter().rect_stroke(area, theme::PANEL, Stroke::new(1.0, theme::CASE_EDGE), StrokeKind::Inside);
        let (ctx, studio) = (ui.ctx().clone(), &mut *self.studio);
        let videos = &mut studio.videos;
        let reel = &videos.reels[videos.current];
        let failure = videos.booth.as_ref().and_then(super::booth::Booth::failure);
        if let Some(error) = reel.trouble.as_ref().or(failure.as_deref()) {
            let words = self.t.error_in_the_studio(error);
            let words = widgets::lines_of(ui, theme::body(words), (room.x - 24.0).min(520.0), 6);
            within(ui, Rect::from_center_size(inner.center(), words.size()), |ui| ui.add(Label::new(words)));
            return;
        }
        let Some(booth) = &mut videos.booth else { return };
        // The thumbnail is there before the first picture is read.
        let picture = booth.picture(&ctx).or(reel.thumbnail.as_ref().map(eframe::egui::TextureHandle::id));
        let frame = videos.zoom.frame(inner);
        let part = videos.zoom.part();
        let paint = |texture: TextureId, place: Rect, seen: Rect| {
            let picture = RectShape::filled(place, INSIDE, Color32::WHITE).with_texture(texture, seen);
            ui.painter().with_clip_rect(inner).add(picture);
        };
        let [left, top, right, bottom] = part;
        let share = |x: f64, y: f64| pos2((x / SCREEN[0]) as f32, (y / SCREEN[1]) as f32);
        let seen = Rect::from_min_max(share(left, top), share(right, bottom));
        picture.into_iter().for_each(|texture| paint(texture, inner, seen));
        // The first image has none before it.
        let image = i64::from(booth.image()) + videos.shift;
        if let Some(image) = u32::try_from(image).ok().filter(|_| videos.has_texts) {
            let at = booth.time_of(image);
            let side = |length: f32| (length * pixels).round().max(1.0) as usize;
            let room = (side(inner.width()), side(inner.height()));
            booth.overlay.draw(&studio.project, &reel.video, reel.revision, (image, at), (part, room));
            // They can be those of another part, which is ready first.
            if let Some((texture, [left, top, right, bottom])) = booth.overlay.picture(&ctx) {
                let place = [[left, top], [right, bottom]].map(|corner| frame.on_the_window(corner));
                paint(texture, Rect::from_min_max(place[0], place[1]), WHOLE);
            }
        }
        if booth.player.is_playing() {
            ctx.request_repaint();
        }
        within(ui, inner, |ui| self.over_the_picture(ui, frame));
    }
}
