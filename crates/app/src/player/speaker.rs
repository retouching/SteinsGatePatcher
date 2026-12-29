//! The thread that has the sound card. A card takes a while to open, and can be lost at any time.

use std::any::Any;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use sgp_engine::bink::{Loading, Sound};

use super::line::Line;
use crate::card::{Cards, Silence};

/// Time that a card has to ask for more samples before it counts as lost.
const PATIENCE: Duration = Duration::from_secs(2);
/// Time between two looks at what is missing: a card, or the chosen output.
const PACE: Duration = Duration::from_secs(1);
/// Time after a pause before the card is let go.
const REST: Duration = Duration::from_secs(3);

/// Gives orders to the thread, which stops with its owner.
pub struct Speaker(Sender<Order>);

enum Order {
    Play,
    Rest,
    /// The identifier of an output, or the usual one.
    Output(Option<String>),
    /// By the card with this number.
    Lost(usize),
    Stop,
}

/// What a card takes its samples from.
#[derive(Clone)]
pub struct Plug {
    line: Arc<Line>,
    /// Samples of a channel in a second of the video. Another rate works too.
    pub rate: u32,
    /// A card that was replaced gets nothing any more.
    card: usize,
    orders: Sender<Order>,
}

impl Plug {
    /// Fills `out`, whose first sample is heard after `delay`.
    pub fn fill(&self, out: &mut [f32], channels: usize, rate: u32, delay: Duration) {
        self.line.fill(self.card, out, channels, rate, delay);
    }

    /// The card is lost: another one has to be opened.
    pub fn fail(&self) {
        let _ = self.orders.send(Order::Lost(self.card));
    }
}

#[cfg(all(test, target_os = "linux"))]
impl Plug {
    /// Plays a sound from its start, for the tests of the cards. The other answer says whether the card failed.
    pub fn of(sound: &Arc<Sound>) -> (Self, impl Fn() -> bool + use<>) {
        let line = Arc::new(Line::new(true));
        let _ = line.sound.set(sound.clone());
        line.plug(1);
        line.play(Duration::ZERO, Duration::from_secs(3600));
        let (orders, failures) = channel();
        (Self { line, rate: sound.rate, card: 1, orders }, move || failures.try_recv().is_ok())
    }

    pub fn place(&self) -> Duration {
        self.line.now()
    }
}

struct Worker {
    line: Arc<Line>,
    cards: Arc<dyn Cards>,
    orders: Sender<Order>,
    rate: u32,
    /// The card and its number. Dropping it closes it.
    open: Option<(usize, Box<dyn Any>)>,
    /// Cards since the start.
    count: usize,
    /// When one was last looked for.
    tried: Option<Instant>,
    output: Option<String>,
    is_elsewhere: bool,
    is_playing: bool,
}

impl Speaker {
    /// Reads the sound of a video in the memory of the line, and plays it when it is told to.
    pub fn start(path: PathBuf, line: Arc<Line>, cards: Arc<dyn Cards>) -> Self {
        let (sender, orders) = channel();
        let own = sender.clone();
        thread::spawn(move || {
            // Its list alone can take a while on a slow disk.
            let Ok(Some(loading)) = Sound::open(&path) else {
                line.report(Some(Silence::Unreadable), false);
                return;
            };
            let rate = loading.sound().rate;
            let _ = line.sound.set(loading.sound().clone());
            let listener = Arc::downgrade(&line);
            thread::spawn(move || load(loading, &listener));
            let worker = Worker {
                line,
                cards,
                orders: own,
                rate,
                open: None,
                count: 0,
                tried: None,
                output: None,
                is_elsewhere: false,
                is_playing: false,
            };
            worker.obey(&orders);
        });
        Self(sender)
    }

    pub fn play(&self) {
        self.order(Order::Play);
    }

    pub fn rest(&self) {
        self.order(Order::Rest);
    }

    pub fn set_output(&self, output: Option<String>) {
        self.order(Order::Output(output));
    }

    fn order(&self, order: Order) {
        // The thread stops at once when the sound cannot be read: there is nothing to play.
        let _ = self.0.send(order);
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.order(Order::Stop);
    }
}

/// Reads the whole sound, as long as someone can listen to it.
fn load(mut loading: Loading, listener: &Weak<Line>) {
    while listener.strong_count() > 0 && loading.read_on() {}
}

impl Worker {
    fn obey(mut self, orders: &Receiver<Order>) {
        let mut due = Instant::now();
        loop {
            let order = if self.is_playing || self.open.is_some() {
                orders.recv_timeout(due.saturating_duration_since(Instant::now()))
            } else {
                orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match order {
                Ok(Order::Play) => {
                    if !self.is_playing {
                        (self.is_playing, due) = (true, Instant::now() + PACE);
                    }
                    self.open_again();
                }
                Ok(Order::Rest) => {
                    if self.is_playing {
                        (self.is_playing, due) = (false, Instant::now() + REST);
                    }
                }
                Ok(Order::Output(output)) => {
                    if self.output != output {
                        (self.output, self.tried) = (output, None);
                        self.close();
                        self.line.report(self.line.silence(), false);
                        self.open_again();
                    }
                }
                Ok(Order::Lost(card)) => {
                    if self.open.as_ref().is_some_and(|open| open.0 == card) {
                        self.close();
                        self.open_again();
                    }
                }
                Err(RecvTimeoutError::Timeout) if self.is_playing => {
                    self.look();
                    due = Instant::now() + PACE;
                }
                Err(RecvTimeoutError::Timeout) => self.close(),
                Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Looks for what is missing.
    fn look(&mut self) {
        if self.open.is_some() && self.line.is_quiet(PATIENCE) {
            self.close();
        }
        if self.open.is_none() {
            self.open();
        } else if self.is_elsewhere && self.plug(true).is_ok() {
            self.is_elsewhere = false;
            self.line.report(None, false);
        }
    }

    /// Opens a card without waiting for the next look, unless one was tried just before.
    fn open_again(&mut self) {
        if self.is_playing && self.open.is_none() && self.tried.is_none_or(|tried| tried.elapsed() > PACE) {
            self.open();
        }
    }

    /// Opens the chosen output, or else the usual one.
    fn open(&mut self) {
        self.tried = Some(Instant::now());
        let mut result = self.plug(true);
        self.is_elsewhere = self.output.is_some() && result.is_err();
        if self.is_elsewhere {
            result = self.plug(false);
        }
        self.line.report(result.err(), self.is_elsewhere);
    }

    /// Puts a card in the place of the one that is open: the chosen one, or the usual one. If it cannot be opened, the
    /// other one stays.
    fn plug(&mut self, is_chosen: bool) -> Result<(), Silence> {
        self.count += 1;
        let plug = Plug { line: self.line.clone(), rate: self.rate, card: self.count, orders: self.orders.clone() };
        let output = self.output.as_deref().filter(|_| is_chosen);
        let card = self.cards.open(output, &plug)?;
        self.line.plug(self.count);
        self.open = Some((self.count, card));
        Ok(())
    }

    fn close(&mut self) {
        if self.open.take().is_some() {
            self.line.unplug();
        }
    }
}
