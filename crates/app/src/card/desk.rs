//! A false sound card, for the tests: nothing is heard on the computer.

use std::any::Any;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};

use super::{Cards, Output, Silence};
use crate::player::Plug;

const MS: Duration = Duration::from_millis(1);

/// The outputs of a false computer. The usual one is the first.
#[derive(Clone, Default)]
pub struct Desk(Arc<Mutex<State>>);

#[derive(Default)]
pub struct State {
    outputs: Vec<&'static str>,
    /// Each output that was opened.
    pub opened: Vec<&'static str>,
    playing: Vec<Playing>,
    /// When each block of sound is heard, and how loud it is.
    pub heard: Vec<(Instant, f32)>,
}

struct Playing {
    output: &'static str,
    is_usual: bool,
    /// The program let it go, or the output went away.
    is_over: Arc<AtomicBool>,
    plug: Plug,
}

/// What the player gets: dropping it stops the sound.
struct Handle(Arc<AtomicBool>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Desk {
    pub fn with(outputs: &[&'static str]) -> Self {
        let desk = Self::default();
        desk.state().outputs = outputs.to_vec();
        desk
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// Changes the outputs. As on Windows, a sound fails when its output goes away, or when it is on the usual output and
    /// this one is not the same any more.
    pub fn change(&self, outputs: &[&'static str]) {
        let mut state = self.state();
        state.outputs = outputs.to_vec();
        for playing in &state.playing {
            let is_right = if playing.is_usual {
                outputs.first() == Some(&playing.output)
            } else {
                outputs.contains(&playing.output)
            };
            if !is_right && !playing.is_over.swap(true, Ordering::Relaxed) {
                playing.plug.fail();
            }
        }
    }

    /// The outputs that something plays on.
    pub fn playing(&self) -> Vec<&'static str> {
        let mut state = self.state();
        state.playing.retain(|playing| !playing.is_over.load(Ordering::Relaxed));
        state.playing.iter().map(|playing| playing.output).collect()
    }
}

impl Cards for Desk {
    fn outputs(&self) -> Result<Vec<Output>, Silence> {
        let about =
            |(rank, name): (usize, &&str)| Output { id: (*name).into(), name: (*name).into(), is_usual: rank == 0 };
        Ok(self.state().outputs.iter().enumerate().map(about).collect())
    }

    fn open(&self, output: Option<&str>, plug: &Plug) -> Result<Box<dyn Any>, Silence> {
        const FRAMES: usize = 480;
        let mut state = self.state();
        let output = match output {
            Some(id) => state.outputs.iter().find(|&&known| known == id),
            None => state.outputs.first(),
        };
        let is_over = Arc::new(AtomicBool::new(false));
        let name = *output.ok_or(Silence::NoOutput)?;
        let is_usual = state.outputs.first() == Some(&name);
        state.opened.push(name);
        state.playing.push(Playing { output: name, is_usual, is_over: is_over.clone(), plug: plug.clone() });
        let (desk, plug, over) = (self.clone(), plug.clone(), is_over.clone());
        thread::spawn(move || {
            let mut next = Instant::now();
            while !over.load(Ordering::Relaxed) {
                // Each block of 10 ms is heard 30 ms later.
                let mut out = [0.0; 2 * FRAMES];
                let heard = (next + 30 * MS).max(Instant::now());
                plug.fill(&mut out, 2, 48_000, heard - Instant::now());
                let loudness = out.iter().fold(0.0f32, |loudest, level| loudest.max(level.abs()));
                desk.state().heard.push((heard, loudness));
                next += 10 * MS;
                sleep(next.saturating_duration_since(Instant::now()));
            }
        });
        Ok(Box::new(Handle(is_over)))
    }
}
