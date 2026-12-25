//! Draws the pictures of the studio away from the window.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use eframe::egui::{Color32, ColorImage, Context, Rect, pos2};
use sgp_engine::{Error, Game, Image, Place, Preview, Screen};

/// Thumbnails that wait to be drawn. The others were scrolled away.
const MOST_THUMBNAILS: usize = 24;
/// Without a request for this long, the pictures of the last drawings leave the memory.
const REST: Duration = Duration::from_secs(10);

/// A thread that draws. It stops with its owner.
pub struct Viewer {
    shared: Arc<Shared>,
    answers: Receiver<Drawn>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// The simulated screen, and the number of the request.
    Screen(u64),
    /// The thumbnail of a picture of the game.
    Picture(String),
    /// The thumbnail of a menu, and the version of its texts.
    Menu(usize, u64),
}

pub struct Drawn {
    pub subject: Subject,
    pub result: Result<Lit, Error>,
}

/// A picture, and the color of the light it gives.
pub struct Lit {
    pub image: ColorImage,
    pub light: Color32,
    /// A text alone, without the screen around it.
    pub is_page: bool,
    /// The texts that can be pointed at, and the part of the picture that each one takes: from 0 to 1.
    pub spots: Vec<(Place, Rect)>,
}

struct Request {
    subject: Subject,
    preview: Preview,
    /// Pixels it can take.
    room: (usize, usize),
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
}

#[derive(Default)]
struct Queue {
    /// Only the last one matters.
    screen: Option<Request>,
    thumbnails: Vec<Request>,
    /// What the thread is drawing.
    drawing: Option<Subject>,
    is_over: bool,
}

impl Viewer {
    pub fn start(ctx: &Context, game: &Game) -> Self {
        let shared = Arc::new(Shared::default());
        let (sender, answers) = channel();
        let (queue, mut screen, ctx) = (shared.clone(), Screen::new(game), ctx.clone());
        std::thread::spawn(move || {
            while let Some(Request { subject, preview, room }) = queue.next(|| screen.rest()) {
                let result = screen.draw(&preview, room).map(|image| Lit::new(&image, &preview));
                if sender.send(Drawn { subject, result }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { shared, answers }
    }

    /// Asks for a picture. It takes the place of the one that was asked for before, if it is not drawn yet.
    pub fn draw(&self, subject: Subject, preview: Preview, room: (usize, usize)) {
        let mut queue = self.shared.lock();
        let request = Request { subject, preview, room };
        if matches!(request.subject, Subject::Screen(_)) {
            queue.screen = Some(request);
        } else {
            if queue.thumbnails.len() == MOST_THUMBNAILS {
                queue.thumbnails.remove(0);
            }
            queue.thumbnails.push(request);
        }
        self.shared.changed.notify_one();
    }

    /// What was drawn since the last call, or nothing if the thread crashed.
    pub fn drawn(&self) -> Option<Vec<Drawn>> {
        let mut drawn = Vec::new();
        loop {
            match self.answers.try_recv() {
                Ok(picture) => drawn.push(picture),
                Err(TryRecvError::Empty) => return Some(drawn),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }

    /// Whether a thumbnail will come. Those that were scrolled away have to be asked for again.
    pub fn is_waiting_for(&self, subject: &Subject) -> bool {
        let queue = self.shared.lock();
        queue.thumbnails.iter().map(|request| &request.subject).chain(&queue.drawing).any(|known| known == subject)
    }

    /// Whether there is something left to draw.
    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        let queue = self.shared.lock();
        queue.screen.is_some() || !queue.thumbnails.is_empty() || queue.drawing.is_some()
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.shared.lock().is_over = true;
        self.shared.changed.notify_one();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        // The queue is always in a good state, even if a thread crashed.
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a request: the screen first, then the last thumbnail, which is in view. `rest` is called once if none
    /// comes for a while.
    fn next(&self, rest: impl FnOnce()) -> Option<Request> {
        let mut queue = self.lock();
        queue.drawing = None;
        let mut rest = Some(rest);
        loop {
            if queue.is_over {
                return None;
            }
            if let Some(request) = queue.screen.take().or_else(|| queue.thumbnails.pop()) {
                queue.drawing = Some(request.subject.clone());
                return Some(request);
            }
            let patience = if rest.is_some() { REST } else { Duration::MAX };
            let (waited, wait) = self.changed.wait_timeout(queue, patience).unwrap_or_else(PoisonError::into_inner);
            queue = waited;
            if wait.timed_out()
                && let Some(rest) = rest.take()
            {
                rest();
            }
        }
    }
}

impl Lit {
    fn new(image: &Image, preview: &Preview) -> Self {
        // A few pixels are enough to know the color of the light.
        let mut sum = [0u64; 3];
        let sample = image.pixels.as_chunks::<4>().0.iter().step_by(97);
        let count = sample.len().max(1) as u64;
        for &[r, g, b, _] in sample {
            for (sum, value) in sum.iter_mut().zip([r, g, b]) {
                *sum += u64::from(value);
            }
        }
        let [r, g, b] = sum.map(|sum| (sum / count) as u8);
        let (width, height) = preview.size().unwrap_or((1, 1));
        let at = |x: i32, y: i32| pos2(x as f32 / width as f32, y as f32 / height as f32);
        let spots = preview.spots().iter().map(|spot| {
            let [left, top, right, bottom] = spot.area;
            (spot.place, Rect::from_min_max(at(left, top), at(right, bottom)))
        });
        Self {
            image: ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels),
            light: Color32::from_rgb(r, g, b),
            is_page: preview.is_page(),
            spots: spots.collect(),
        }
    }
}
