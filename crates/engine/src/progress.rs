//! Progress of a long operation, shared between the worker and the window.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result};

#[derive(Debug, Default)]
pub struct Progress {
    state: Mutex<State>,
    cancelled: AtomicBool,
}

#[derive(Debug, Default, Clone, Copy)]
struct State {
    /// Part of the whole operation covered by the current stage.
    from: f32,
    to: f32,
    done: u64,
    total: u64,
}

impl Progress {
    /// Starts a stage that covers `from..to` of the operation and counts `total` steps.
    pub fn stage(&self, from: f32, to: f32, total: u64) {
        *self.lock() = State { from, to, done: 0, total };
    }

    /// Counts `steps` more steps. Fails once the operation is cancelled.
    pub fn advance(&self, steps: u64) -> Result<()> {
        self.lock().done += steps;
        self.check()
    }

    pub fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Relaxed) { Err(Error::Cancelled) } else { Ok(()) }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// From 0 to 1.
    pub fn fraction(&self) -> f32 {
        let State { from, to, done, total } = *self.lock();
        let part = if total == 0 { 0.0 } else { (done as f32 / total as f32).min(1.0) };
        from + (to - from) * part
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
