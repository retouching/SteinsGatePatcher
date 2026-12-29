//! How loud the videos are, and where their sound goes.

use std::sync::Arc;

use eframe::egui::{Align, Context, Id, Layout, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};

use super::worker::Worker;
use crate::app::Action;
use crate::button::{self, Button};
use crate::card::{Cards, Output, Silence};
use crate::player::Player;
use crate::studio::view::View;
use crate::theme;
use crate::view::is_one_click;
use crate::widgets::{self, Choices, Icon, Way};

/// The parts of the volume, from nothing to all of it.
const STEPS: u32 = 20;
/// Size of the line that sets it.
const RAIL: f32 = 124.0;
/// Size of an output in the list.
const LINE: f32 = 34.0;
const LIST: f32 = 240.0;

/// An output of the computer: its identifier, and its name for the times when it is not there.
pub type Chosen = (String, String);

pub struct Hearing {
    pub cards: Arc<dyn Cards>,
    /// In percent.
    pub volume: u32,
    /// Nothing is the usual output of the computer.
    pub output: Option<Chosen>,
    /// The outputs are listed, and not the volume.
    is_listing: bool,
    outputs: Option<Result<Vec<Output>, Silence>>,
    looker: Option<Worker<(), Result<Vec<Output>, Silence>>>,
}

impl Hearing {
    pub fn new(cards: Arc<dyn Cards>, volume: u32, output: Option<Chosen>) -> Self {
        Self { cards, volume: volume.min(100), output, is_listing: false, outputs: None, looker: None }
    }

    /// Gives them to a video.
    pub fn set(&self, player: &Player) {
        let share = self.volume as f32 / 100.0;
        // The ear hears half of the sound when it has a quarter of its strength.
        player.set_volume(share * share);
        player.set_output(self.output.as_ref().map(|(id, _)| id.clone()));
    }

    /// Looks for the outputs: some can have come or left since the last time.
    fn look(&mut self, ctx: &Context) {
        let cards = self.cards.clone();
        let looker = self.looker.get_or_insert_with(|| Worker::start(ctx, move |(), desk| desk.tell(cards.outputs())));
        looker.ask(());
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.looker.as_ref().is_some_and(Worker::is_busy)
    }
}

impl View<'_> {
    pub(super) fn volume_button(&mut self, ui: &mut Ui, area: Rect) {
        let t = self.t;
        let icon = if self.studio.videos.hearing.volume == 0 { Icon::Mute } else { Icon::Volume };
        let button = super::bar::at(ui, area, "volume", |ui| ui.add(Button::icon(icon, t.volume())));
        let mut is_open = false;
        widgets::panel(&button, t.volume(), eframe::egui::RectAlign::TOP, |ui| {
            is_open = true;
            if self.studio.videos.hearing.is_listing { self.outputs(ui) } else { self.volume(ui) }
        });
        // It opens on the volume the next time.
        self.studio.videos.hearing.is_listing &= is_open;
    }

    fn volume(&mut self, ui: &mut Ui) {
        let t = self.t;
        let hearing = &mut self.studio.videos.hearing;
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.set_width(button::HEIGHT);
            let (_, rail) = ui.allocate_space(vec2(button::HEIGHT, RAIL));
            let value = (hearing.volume * STEPS + 50) / 100;
            let words = t.percent(f64::from(hearing.volume) / 100.0);
            let moved = widgets::slider(ui, rail, (Id::unique("volume"), t.volume()), (value, STEPS), &words);
            if let Some(value) = moved {
                hearing.volume = value * 100 / STEPS;
                self.actions.push(Action::Hear(hearing.volume));
            }
            let outputs = ui.add(Button::icon(Icon::Headphones, t.audio_output()));
            if outputs.clicked() {
                hearing.is_listing = true;
                hearing.look(ui.ctx());
                ui.ctx().request_discard("the list is wider");
            }
        });
        self.studio.videos.hear();
    }

    /// The usual output of the computer, then all of them.
    fn outputs(&mut self, ui: &mut Ui) {
        let t = self.t;
        let hearing = &mut self.studio.videos.hearing;
        if let Some(found) = hearing.looker.as_ref().and_then(|looker| looker.answers().last()) {
            hearing.outputs = Some(found);
        }
        let outputs = match &hearing.outputs {
            Some(Ok(outputs)) => &outputs[..],
            _ => &[],
        };
        let usual = outputs.iter().find(|output| output.is_usual).map_or("", |output| &output.name);
        let mut lines = vec![(None, t.usual_output().to_owned(), usual.to_owned())];
        let named =
            |output: &Output| (Some((output.id.clone(), output.name.clone())), output.name.clone(), String::new());
        lines.extend(outputs.iter().map(named));
        let is_known = |chosen: &Chosen| outputs.iter().any(|output| output.id == chosen.0);
        if let Some(chosen) = hearing.output.as_ref().filter(|chosen| !is_known(chosen)) {
            // Nobody knows yet whether it is there.
            let state = if hearing.outputs.is_some() { t.unplugged() } else { "" };
            lines.push((Some(chosen.clone()), chosen.1.clone(), state.to_owned()));
        }
        let is_same =
            |a: &Option<Chosen>, b: &Option<Chosen>| a.as_ref().map(|(id, _)| id) == b.as_ref().map(|(id, _)| id);
        let current = lines.iter().position(|(chosen, ..)| is_same(chosen, &hearing.output));
        let width = LIST.min(ui.available_width());
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(theme::small(t.audio_output()));
        ui.add_space(4.0);
        // What is wrong with the sound comes in the place of the outputs.
        if let Some(Err(silence)) = &hearing.outputs {
            ui.label(theme::small(t.silence(*silence)).color(theme::BAD));
        }
        let height = LINE * lines.len() as f32 + 9.0;
        let (_, area) = ui.allocate_space(vec2(width, height));
        let id = Id::unique("audio outputs");
        let (mut wanted, mut is_over) = (None, false);
        Choices::show(ui, (id, area), (Role::RadioGroup, t.audio_output()), |ui, group| {
            wanted = group.moved(ui, current, lines.len(), Way::Down);
            for (row, (_, name, about)) in lines.iter().enumerate() {
                let gap = if row > 0 { 9.0 } else { 0.0 };
                let place = area.left_top() + vec2(0.0, LINE * row as f32 + gap);
                let line = ui.interact(Rect::from_min_size(place, vec2(width, LINE)), id.with(row), Sense::CLICK);
                let said = if about.is_empty() { name.clone() } else { format!("{name}, {about}") };
                let is_current = current == Some(row);
                line.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, &said));
                widgets::line_back(ui, &line, false);
                if is_current {
                    widgets::lamp(ui.painter(), line.rect.left_center() + vec2(12.0, 0.0), true);
                    group.mark(ui, &line, theme::INSIDE);
                }
                let faint = theme::small(about);
                let room = (width - 36.0) * if about.is_empty() { 1.0 } else { 0.55 };
                let start = line.rect.left_center() + vec2(28.0, 0.0);
                let used = widgets::line_of(ui, theme::body(name).color(theme::TEXT), start, room);
                if !about.is_empty() {
                    let left = width - 36.0 - used - 12.0;
                    let about = widgets::width_of(ui, faint.clone()).min(left);
                    widgets::line_of(ui, faint, pos2(line.rect.right() - 8.0 - about, start.y), about + 1.0);
                }
                if is_one_click(&line) {
                    (wanted, is_over) = (Some(row), true);
                }
            }
            let line = area.top() + LINE + 4.0;
            ui.painter().hline(area.x_range(), line, Stroke::new(1.0, theme::EDGE));
        });
        if let Some(row) = wanted {
            hearing.output = lines.swap_remove(row).0;
            self.actions.push(Action::HearOn(hearing.output.clone()));
            self.studio.videos.hear();
        }
        if is_over {
            ui.close();
        }
    }
}
