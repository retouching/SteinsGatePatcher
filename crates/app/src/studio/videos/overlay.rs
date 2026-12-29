//! The lines of the translation, drawn over the video as large as it is in the window.

use std::sync::Arc;

use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use sgp_engine::Project;
use sgp_engine::videos::{Line, Show, Time, Video};

use super::worker::Worker;

/// What is on the screen changes only with this.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    /// The state of the lines.
    revision: u64,
    room: (usize, usize),
    /// The left, the top, the right and the bottom of what shows of the screen.
    part: [f64; 4],
    /// The lines that show, with the image of the video for those that are not the same on the next one.
    lines: Vec<(usize, Option<u32>)>,
}

struct Wanted {
    key: Key,
    show: Arc<Show>,
    at: Time,
}

pub struct Overlay {
    worker: Worker<Wanted, (Key, ColorImage)>,
    show: Option<(u64, Arc<Show>)>,
    asked: Option<Key>,
    /// Nothing while no line shows.
    drawn: Option<(TextureHandle, [f64; 4])>,
}

impl Overlay {
    pub fn new(ctx: &Context) -> Self {
        let worker = Worker::start(ctx, |wanted: Wanted, desk| {
            let image = wanted.show.draw_in(wanted.at, wanted.key.part, wanted.key.room);
            let size = [image.width, image.height];
            desk.tell((wanted.key, ColorImage::from_rgba_unmultiplied(size, &image.pixels)));
        });
        Self { worker, show: None, asked: None, drawn: None }
    }

    /// The lines, ready to be drawn. They are the same until `revision` changes.
    pub fn show(&mut self, project: &Project, video: &Video, revision: u64) -> Arc<Show> {
        match &self.show {
            Some((known, show)) if *known == revision => show.clone(),
            _ => {
                let show = Arc::new(video.in_studio(project.info().edition, project.fonts()));
                self.show = Some((revision, show.clone()));
                show
            }
        }
    }

    /// Asks for the lines of an image, on a part of the screen that has this room. What is there stays until they are
    /// ready.
    pub fn draw(
        &mut self,
        project: &Project,
        video: &Video,
        revision: u64,
        (image, at): (u32, Time),
        (part, room): ([f64; 4], (usize, usize)),
    ) {
        let edition = project.info().edition;
        let shown = video.lines().enumerate().filter(|(_, line)| line.shows_at(at) && line.is_for(edition));
        let lines = shown.map(|(number, line)| (number, is_moving(line, at).then_some(image))).collect();
        let key = Key { revision, room, part, lines };
        if self.asked.as_ref() == Some(&key) {
            return;
        }
        if key.lines.is_empty() {
            self.drawn = None;
        } else {
            let show = self.show(project, video, revision);
            self.worker.ask(Wanted { key: key.clone(), show, at });
        }
        self.asked = Some(key);
    }

    /// The last ones that are ready, and the part of the screen where they are.
    pub fn picture(&mut self, ctx: &Context) -> Option<(TextureId, [f64; 4])> {
        for (key, image) in self.worker.answers() {
            // One that comes late can be about lines that have left.
            if self.asked.as_ref().is_none_or(|asked| asked.lines.is_empty() || asked.room != key.room) {
                continue;
            }
            match &mut self.drawn {
                Some((texture, part)) => {
                    texture.set(image, TextureOptions::LINEAR);
                    *part = key.part;
                }
                None => {
                    let texture = ctx.load_texture("lines of the video", image, TextureOptions::LINEAR);
                    self.drawn = Some((texture, key.part));
                }
            }
        }
        self.drawn.as_ref().map(|(texture, part)| (texture.id(), *part))
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.worker.is_busy()
    }
}

/// Whether a line that shows looks different on the next image.
fn is_moving(line: &Line, at: Time) -> bool {
    let (since, left) = (at.seconds() - line.from.seconds(), line.to.seconds() - at.seconds());
    let [first, last] = line.turn();
    let is_fading = since < line.fade[0].seconds() || left <= line.fade[1].seconds();
    is_fading || first != last || line.track.is_some() || line.surface.is_some() || !line.keys.is_empty()
}
