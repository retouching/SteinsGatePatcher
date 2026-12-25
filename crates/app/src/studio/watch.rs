//! Looks at the files of the translation: an agent or another editor may be writing in them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use eframe::egui::Context;
use sgp_engine::{Location, Snapshot};

/// Time between two looks.
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 1500 });

/// A thread that wakes the window up when the files change, and lets it sleep otherwise. It stops with its owner.
pub struct Watch(Arc<Seen>);

#[derive(Default)]
struct Seen {
    has_changed: AtomicBool,
    /// How many times the thread has looked.
    looks: AtomicU64,
}

impl Watch {
    pub fn start(ctx: &Context, folder: PathBuf) -> Self {
        let seen = Arc::new(Seen::default());
        let (owner, ctx) = (Arc::downgrade(&seen), ctx.clone());
        std::thread::spawn(move || {
            let folder = Location::new(folder);
            // The first look always tells: the files may have changed since the studio read them.
            let mut known = None;
            while let Some(seen) = owner.upgrade() {
                let found = Some(Snapshot::of(&folder).ok());
                if found != known {
                    known = found;
                    seen.has_changed.store(true, Ordering::Release);
                    ctx.request_repaint();
                }
                seen.looks.fetch_add(1, Ordering::Release);
                drop(seen);
                std::thread::sleep(PAUSE);
            }
        });
        Self(seen)
    }

    /// Whether the files changed since the last time that this was asked.
    pub fn has_seen_a_change(&self) -> bool {
        self.0.has_changed.swap(false, Ordering::Acquire)
    }

    #[cfg(test)]
    pub fn looks(&self) -> u64 {
        self.0.looks.load(Ordering::Acquire)
    }
}
