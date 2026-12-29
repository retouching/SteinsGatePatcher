//! Threads that work for the page of the videos, away from the window.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use eframe::egui::Context;

/// A thread that does what it was asked last. It stops with its owner.
pub struct Worker<W, A> {
    shared: Arc<Shared<W>>,
    answers: Receiver<A>,
}

struct Shared<W> {
    state: Mutex<State<W>>,
    changed: Condvar,
}

struct State<W> {
    /// Only the last one matters.
    wanted: Option<W>,
    is_working: bool,
    is_over: bool,
}

/// What some work can use while it lasts.
pub struct Desk<'w, W, A> {
    shared: &'w Shared<W>,
    tell: &'w dyn Fn(A),
}

impl<W, A> Desk<'_, W, A> {
    /// Gives an answer, and wakes the window up.
    pub fn tell(&self, answer: A) {
        (self.tell)(answer);
    }

    /// Whether something else was asked since, or nobody waits any more.
    pub fn is_stale(&self) -> bool {
        let state = self.shared.lock();
        state.is_over || state.wanted.is_some()
    }
}

impl<W: Send + 'static, A: Send + 'static> Worker<W, A> {
    pub fn start(ctx: &Context, mut work: impl FnMut(W, &Desk<'_, W, A>) + Send + 'static) -> Self {
        let state = State { wanted: None, is_working: false, is_over: false };
        let shared = Arc::new(Shared { state: Mutex::new(state), changed: Condvar::new() });
        let (sender, answers) = channel();
        let (ctx, for_the_thread) = (ctx.clone(), shared.clone());
        std::thread::spawn(move || {
            let shared = for_the_thread;
            let tell = |answer| {
                if sender.send(answer).is_ok() {
                    ctx.request_repaint();
                }
            };
            while let Some(wanted) = shared.next() {
                work(wanted, &Desk { shared: &shared, tell: &tell });
            }
        });
        Self { shared, answers }
    }

    /// Asks for something. It takes the place of what was asked before.
    pub fn ask(&self, wanted: W) {
        self.shared.lock().wanted = Some(wanted);
        self.shared.changed.notify_one();
    }

    /// What came since the last call.
    pub fn answers(&self) -> impl Iterator<Item = A> {
        self.answers.try_iter()
    }

    /// Whether there is something left to do.
    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        let state = self.shared.lock();
        state.wanted.is_some() || state.is_working
    }
}

impl<W, A> Drop for Worker<W, A> {
    fn drop(&mut self) {
        self.shared.lock().is_over = true;
        self.shared.changed.notify_one();
    }
}

impl<W> Shared<W> {
    fn lock(&self) -> MutexGuard<'_, State<W>> {
        // It is always in a good state, even if a thread crashed.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self) -> Option<W> {
        let mut state = self.lock();
        state.is_working = false;
        loop {
            if state.is_over {
                return None;
            }
            if let Some(wanted) = state.wanted.take() {
                state.is_working = true;
                return Some(wanted);
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }
}
