//! The pictures of a video, drawn away from the window. A picture needs the one before, and the key pictures can be
//! minutes apart: a second thread reads the video once and keeps whole pictures on the way, to start from.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;

use sgp_engine::bink::{Film, Header, Still};
use sgp_engine::{Error, Result};

/// Least pictures between two that are kept.
const NEAREST: usize = 15;
/// Pictures that are ready before their time while the video plays.
const AHEAD: usize = 4;
/// A jump that was replaced by another one goes on when it has fewer pictures left than this. Otherwise nothing would
/// show while someone drags the bar.
const NEARLY_THERE: usize = 100;

/// A picture to show.
pub struct Shown {
    pub number: usize,
    /// RGBA, in the size of the header.
    pub pixels: Vec<u8>,
    /// Some data could not be read, here or in a picture before.
    pub is_damaged: bool,
}

/// Two threads, which stop with their owner.
pub struct Pictures {
    shared: Arc<Shared>,
}

/// The pictures that are kept on the way, for someone who draws others apart from those that play.
#[derive(Clone)]
pub struct Shelf {
    shared: Arc<Shared>,
}

struct Shared {
    header: Header,
    /// A picture is kept every so many ones.
    every: usize,
    kept: Vec<OnceLock<Still>>,
    explored: AtomicUsize,
    is_over: AtomicBool,
    board: Mutex<Board>,
    changed: Condvar,
    /// Wakes the window up.
    wake: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Board {
    wish: usize,
    ahead: usize,
    /// In their order. The first one can be the one that is wished.
    ready: VecDeque<Arc<Shown>>,
    /// The last one that was wished and drawn, even if something else is wished since.
    last: Option<Arc<Shown>>,
    failure: Option<Arc<Error>>,
}

impl Pictures {
    /// Keeps at most `room` bytes of pictures to start from.
    pub fn open(path: &Path, room: usize, wake: Box<dyn Fn() + Send + Sync>) -> Result<Self> {
        let (explorer, drawer) = (Film::open(path)?, Film::open(path)?.in_a_hurry());
        let header = explorer.header().clone();
        let size = explorer.still().size();
        let every = (header.count() * size).div_ceil(room.max(size)).max(NEAREST);
        let shared = Arc::new(Shared {
            kept: (0..header.count().div_ceil(every)).map(|_| OnceLock::new()).collect(),
            every,
            explored: AtomicUsize::new(0),
            is_over: AtomicBool::new(false),
            board: Mutex::default(),
            changed: Condvar::new(),
            wake,
            header,
        });
        let (one, other) = (shared.clone(), shared.clone());
        thread::spawn(move || one.explore(explorer));
        thread::spawn(move || other.draw(drawer));
        Ok(Self { shared })
    }

    pub fn header(&self) -> &Header {
        &self.shared.header
    }

    /// Asks for a picture, and for those that follow it if the video plays. Gives it if it is ready, or else the last
    /// one that could be drawn.
    pub fn wish(&self, number: usize, is_playing: bool) -> Option<Arc<Shown>> {
        let mut board = self.shared.board();
        let wish = (number, if is_playing { AHEAD } else { 1 });
        if (board.wish, board.ahead) != wish {
            (board.wish, board.ahead) = wish;
            self.shared.changed.notify_all();
        }
        if let Some(ready) = board.ready.iter().find(|shown| shown.number == number).cloned() {
            board.last = Some(ready);
        }
        board.last.clone()
    }

    pub fn shelf(&self) -> Shelf {
        Shelf { shared: self.shared.clone() }
    }

    /// How many pictures the first reading has seen.
    pub fn explored(&self) -> usize {
        self.shared.explored.load(Ordering::Relaxed)
    }

    /// Why there are no other pictures: the file cannot be read any more.
    pub fn failure(&self) -> Option<Arc<Error>> {
        self.shared.board().failure.clone()
    }
}

impl Shelf {
    /// Takes a film to a picture by the shortest way. It stops on the way when nobody needs this picture any more, and
    /// says whether it got there.
    pub fn reach(&self, film: &mut Film, number: usize, is_wanted: impl Fn() -> bool) -> Result<bool> {
        loop {
            // The first reading may have gone further meanwhile.
            let left = film.approach(number, self.shared.nearest(number));
            if left == 0 {
                return Ok(true);
            }
            if !is_wanted() {
                return Ok(false);
            }
            film.advance()?;
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.shared.is_over.store(true, Ordering::Relaxed);
        // Taken first, so that the thread is either before its check or already waiting.
        drop(self.shared.board());
        self.shared.changed.notify_all();
    }
}

impl Shared {
    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_over(&self) -> bool {
        self.is_over.load(Ordering::Relaxed)
    }

    fn keep(&self, still: &Still) {
        if let Some(number) = still.number().filter(|number| number.is_multiple_of(self.every)) {
            self.kept[number / self.every].get_or_init(|| still.clone());
        }
    }

    /// The last picture that was kept before another one, or this one.
    fn nearest(&self, number: usize) -> Option<&Still> {
        self.kept[..=number / self.every].iter().rev().find_map(OnceLock::get)
    }

    /// Reads the whole video once.
    fn explore(&self, mut film: Film) {
        for _ in 0..self.header.count() {
            // The other thread says why, when it gets there.
            if self.is_over() || film.advance().is_err() {
                return;
            }
            self.keep(film.still());
            self.explored.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Draws what is wished, then what follows it.
    fn draw(&self, mut film: Film) {
        let mut spare = Vec::new();
        while let Some((number, is_wished)) = self.next(&mut spare) {
            match self.reach(&mut film, number) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    self.board().failure = Some(error.into());
                    (self.wake)();
                    return;
                }
            }
            let mut pixels = spare.pop().unwrap_or_default();
            film.paint(&mut pixels);
            let shown = Arc::new(Shown { number, pixels, is_damaged: film.still().is_damaged() });
            let mut board = self.board();
            let place = board.ready.partition_point(|ready| ready.number < number);
            board.ready.insert(place, shown.clone());
            if is_wished {
                board.last = Some(shown);
                drop(board);
                (self.wake)();
            }
        }
    }

    /// Waits for something to draw: its number, and whether the window waits for it.
    fn next(&self, spare: &mut Vec<Vec<u8>>) -> Option<(usize, bool)> {
        let mut board = self.board();
        loop {
            if self.is_over() {
                return None;
            }
            let wished = board.wish..(board.wish + board.ahead + 1).min(self.header.count());
            for _ in 0..board.ready.len() {
                let Some(shown) = board.ready.pop_front() else { break };
                if wished.contains(&shown.number) {
                    board.ready.push_back(shown);
                } else if let Some(shown) = Arc::into_inner(shown) {
                    // The memory of a picture that nobody has any more is for the next one.
                    spare.truncate(1);
                    spare.push(shown.pixels);
                }
            }
            let missing = wished.clone().find(|&number| board.ready.iter().all(|shown| shown.number != number));
            // Nothing is ahead before the first wish.
            if let Some(number) = missing.filter(|_| board.ahead > 0) {
                return Some((number, number == board.wish));
            }
            board = self.changed.wait(board).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Draws all that a picture needs. It stops on the way when something else is wished, unless it is nearly there.
    fn reach(&self, film: &mut Film, number: usize) -> Result<bool> {
        loop {
            // The other thread may have gone further meanwhile.
            let left = film.approach(number, self.nearest(number));
            if left == 0 {
                return Ok(true);
            }
            film.advance()?;
            self.keep(film.still());
            if self.is_over() {
                return Ok(false);
            }
            if left > NEARLY_THERE {
                let board = self.board();
                if !(board.wish..=board.wish + board.ahead).contains(&number) {
                    return Ok(false);
                }
            }
        }
    }
}
