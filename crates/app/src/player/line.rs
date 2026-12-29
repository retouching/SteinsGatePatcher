//! What the player and the sound card share: the sound to give, and the clock of the video.
//!
//! The card is the clock while it plays, so the pictures follow what is heard. The clock of the computer takes over as soon
//! as the card is lost, and a card that comes later joins the video where it is: it never stops for its sound.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use sgp_engine::bink::Sound;

use super::voice::Voice;
use crate::card::Silence;

/// How long the sound takes to come and to go, in seconds: without it, it clicks.
const FADE: f32 = 0.005;
/// Above this distance between the clock and the sound card, in seconds, the clock jumps. Under it, it slides.
const JUMP: f64 = 0.05;
/// How long the video waits for the sound card at its start.
const START: Duration = Duration::from_secs(1);
/// How long it waits for a card that played, and asks for nothing more.
const HOLE: Duration = Duration::from_millis(300);

pub struct Line {
    /// Not known yet at first: its thread opens it.
    pub sound: OnceLock<Arc<Sound>>,
    has_sound: bool,
    state: Mutex<State>,
}

struct State {
    is_playing: bool,
    clock: Clock,
    /// The last answer of the clock, in seconds: it never goes back.
    told: f64,
    speed: f64,
    /// Where the sound stops, in seconds.
    end: f64,
    /// Where the sound is read. Nothing until a card asks for it.
    voice: Option<Voice>,
    gain: f32,
    /// What was heard before a jump or a pause, and how loud it still is.
    former: Option<(Voice, f32)>,
    volume: f32,
    /// The volume of the last sample: it slides to the one that is wanted.
    loudness: f32,
    /// The number of the card that has the sound. The others get nothing.
    card: usize,
    /// When it last asked for something, or was plugged in.
    asked: Instant,
    silence: Option<Silence>,
    is_elsewhere: bool,
}

/// Who says where the video is. The places are in seconds.
#[derive(Clone, Copy, Debug)]
enum Clock {
    /// Nobody yet: the first samples are on their way.
    Waits(Instant),
    /// The card: this place is heard at this moment.
    Heard(Instant, f64),
    /// The computer.
    Alone(Instant, f64),
}

/// Seconds from a moment to another one, which can come before.
fn seconds(from: Instant, to: Instant) -> f64 {
    match to.checked_duration_since(from) {
        Some(after) => after.as_secs_f64(),
        None => -from.duration_since(to).as_secs_f64(),
    }
}

impl State {
    /// Looks at the clock, and gives it to the computer when the card does not answer.
    fn look(&mut self, now: Instant, rate: f64) {
        if !self.is_playing {
            return;
        }
        match self.clock {
            Clock::Waits(since) if now.saturating_duration_since(since) > START => self.go_alone(now),
            Clock::Waits(_) => {}
            Clock::Heard(when, place) => {
                // The last sample that is known is often still to come. Between two requests of the card, the time of the
                // computer goes on, up to the last sample that was given.
                let place = place + seconds(when, now) * self.speed;
                let given = self.voice.as_ref().map_or(0.0, |voice| voice.place / rate);
                self.told = self.told.max(place.min(given));
                let hole = HOLE.as_secs_f64();
                if place > given + hole * self.speed && seconds(self.asked, now) > hole {
                    self.go_alone(now);
                }
            }
            Clock::Alone(since, place) => self.told = self.told.max(place + seconds(since, now) * self.speed),
        }
    }

    fn go_alone(&mut self, now: Instant) {
        self.clock = Clock::Alone(now, self.told);
        self.voice = None;
    }
}

impl Line {
    /// Without a sound, the clock is always the one of the computer.
    pub fn new(has_sound: bool) -> Self {
        let now = Instant::now();
        let state = State {
            is_playing: false,
            clock: Clock::Waits(now),
            told: 0.0,
            speed: 1.0,
            end: f64::INFINITY,
            voice: None,
            gain: 0.0,
            former: None,
            volume: 1.0,
            loudness: 1.0,
            card: 0,
            asked: now,
            silence: None,
            is_elsewhere: false,
        };
        Self { sound: OnceLock::new(), has_sound, state: state.into() }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same, once the clock was looked at.
    fn state_now(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        state.look(Instant::now(), self.sound.get().map_or(1.0, |sound| f64::from(sound.rate)));
        state
    }

    /// Plays from a place to another one. The clock goes on after it.
    pub fn play(&self, from: Duration, end: Duration) {
        let mut state = self.state();
        state.end = end.as_secs_f64();
        self.start(&mut state, from.as_secs_f64());
    }

    fn start(&self, state: &mut State, from: f64) {
        Self::leave(state);
        let now = Instant::now();
        // Nobody waits for a card that could not be opened. It joins the video if it comes back.
        let is_alone = !self.has_sound || state.silence.is_some();
        state.clock = if is_alone { Clock::Alone(now, from) } else { Clock::Waits(now) };
        (state.told, state.is_playing) = (from, true);
    }

    /// What is heard goes away softly.
    fn leave(state: &mut State) {
        if let Some(voice) = state.voice.take() {
            state.former = Some((voice, state.gain));
        }
    }

    pub fn pause(&self) {
        let mut state = self.state();
        Self::leave(&mut state);
        state.is_playing = false;
    }

    pub fn set_volume(&self, volume: f32) {
        self.state().volume = volume;
    }

    pub fn set_speed(&self, speed: f64) {
        let mut state = self.state_now();
        if state.speed != speed {
            state.speed = speed;
            if state.is_playing {
                let place = state.told;
                self.start(&mut state, place);
            }
        }
    }

    /// The place that is heard now.
    pub fn now(&self) -> Duration {
        Duration::from_secs_f64(self.state_now().told)
    }

    /// Gives the sound to a card, whose number is above those before it.
    pub fn plug(&self, card: usize) {
        let mut state = self.state_now();
        if matches!(state.clock, Clock::Heard(..)) && state.is_playing {
            state.go_alone(Instant::now());
        }
        (state.card, state.asked, state.former) = (card, Instant::now(), None);
    }

    /// The card is lost, or let go.
    pub fn unplug(&self) {
        self.plug(0);
    }

    /// The card asked for nothing for so long.
    pub fn is_quiet(&self, patience: Duration) -> bool {
        self.state().asked.elapsed() > patience
    }

    /// Why nothing is heard, and whether something else than the chosen output is heard.
    pub fn report(&self, silence: Option<Silence>, is_elsewhere: bool) {
        let mut state = self.state_now();
        (state.silence, state.is_elsewhere) = (silence, is_elsewhere);
        if silence.is_some() && matches!(state.clock, Clock::Waits(_)) && state.is_playing {
            state.go_alone(Instant::now());
        }
    }

    pub fn silence(&self) -> Option<Silence> {
        self.state().silence
    }

    pub fn is_elsewhere(&self) -> bool {
        self.state().is_elsewhere
    }

    /// Gives its samples to a card, which plays the first one after `delay`.
    pub fn fill(&self, card: usize, out: &mut [f32], channels: usize, rate: u32, delay: Duration) {
        out.fill(0.0);
        let Some(sound) = self.sound.get() else { return };
        let mut state = self.state();
        if state.card != card {
            return;
        }
        let now = Instant::now();
        let when = now + delay;
        let own = f64::from(sound.rate);
        state.look(now, own);
        state.asked = now;
        let State { is_playing, clock, told, speed, end, voice, gain, former, volume, loudness, .. } = &mut *state;
        if *is_playing && voice.is_none() {
            let place = match *clock {
                Clock::Alone(since, place) => place + seconds(since, when) * *speed,
                _ => *told,
            };
            // On a sample: between two of them, the high sounds get weaker.
            (*voice, *gain) = (Some(Voice::new((place * own).round())), 0.0);
        }
        let start = voice.as_ref().map_or(0.0, |voice| voice.place);
        let step = own / f64::from(rate);
        let fade = 1.0 / (FADE * rate as f32);
        for out in out.chunks_mut(channels.max(1)) {
            let mut mixed = [0.0; 2];
            if let Some(voice) = voice {
                let left = (*end - voice.place / own) as f32 / FADE;
                // Its thread may not have read this place yet.
                if let Some(level) = voice.next(sound, step, *speed) {
                    *gain = (*gain + fade).min(1.0);
                    mixed = level.map(|level| level * *gain * left.clamp(0.0, 1.0));
                }
            }
            if let Some((voice, gain)) = former {
                let level = voice.next(sound, step, *speed).unwrap_or_default();
                mixed = [mixed[0] + level[0] * *gain, mixed[1] + level[1] * *gain];
                *gain -= fade;
                if *gain <= 0.0 {
                    *former = None;
                }
            }
            *loudness += (*volume - *loudness).clamp(-fade, fade);
            let mixed = mixed.map(|level| (level * *loudness).clamp(-1.0, 1.0));
            match out {
                [one] => *one = f32::midpoint(mixed[0], mixed[1]),
                [left, right, ..] => (*left, *right) = (mixed[0], mixed[1]),
                [] => {}
            }
        }
        if voice.as_ref().is_none_or(|voice| voice.place <= start) {
            // Nothing was given: next time, the video will be further.
            if matches!(clock, Clock::Alone(..)) {
                *voice = None;
            }
            return;
        }
        let start = start / own;
        let place = match *clock {
            Clock::Heard(before, place) => {
                // What the clock says of this moment. The card is right in the end, but its answers shake.
                let guess = place + seconds(before, when) * *speed;
                if (guess - start).abs() < JUMP { guess + (start - guess) * 0.1 } else { start }
            }
            _ => start,
        };
        *clock = Clock::Heard(when, place);
    }
}

#[cfg(test)]
mod tests {
    use std::thread::sleep;

    use sgp_engine::testing;

    use super::*;

    const MS: Duration = Duration::from_millis(1);
    /// The end of what these tests play.
    const LATE: Duration = Duration::from_secs(60);

    /// A sound whose samples tell their place, one for each millisecond, with a card that has the number 1.
    fn ramp(length: i16) -> Line {
        let line = Line::new(true);
        let _ = line.sound.set(testing::sound(1000, &(0..length).collect::<Vec<_>>()));
        line.plug(1);
        line
    }

    /// The places of the samples that a card gets.
    fn given(line: &Line, count: usize, delay: Duration) -> Vec<f32> {
        let mut out = vec![9.0; count];
        line.fill(1, &mut out, 1, 1000, delay);
        out.iter().map(|level| level * 32768.0).collect()
    }

    #[test]
    fn gives_the_samples_of_its_place() {
        let line = ramp(2500);
        let mut out = [9.0; 40];
        line.fill(1, &mut out, 2, 1000, Duration::ZERO);
        assert_eq!(out, [0.0; 40], "silent until it plays");
        line.play(990 * MS, LATE);
        line.fill(1, &mut out, 2, 1000, Duration::ZERO);
        // It has come after 5 samples.
        for (i, two) in out.chunks(2).enumerate().skip(5) {
            assert!((two[0] * 32768.0 - (990 + i) as f32).abs() < 0.01 && two[0] == two[1], "{i} {two:?}");
        }
        // A card with more channels and twice more samples.
        let mut out = [9.0; 400];
        line.fill(1, &mut out, 4, 2000, Duration::ZERO);
        assert!((out[396] * 32768.0 - 1059.5).abs() < 0.01 && out[396] == out[397] && out[398..] == [0.0; 2]);
    }

    #[test]
    fn the_clock_waits_for_the_card_and_never_goes_back() {
        let line = ramp(2500);
        line.play(500 * MS, LATE);
        assert_eq!(line.now(), 500 * MS);
        // The first sample is only heard in 40 ms.
        given(&line, 100, 40 * MS);
        assert_eq!(line.now(), 500 * MS);
        sleep(60 * MS);
        let before = line.now();
        assert!(before > 505 * MS && before <= 600 * MS, "{before:?}");
        given(&line, 100, 80 * MS);
        assert!(line.now() >= before);
    }

    #[test]
    fn the_clock_tells_what_is_heard_and_not_what_was_given() {
        let line = ramp(2500);
        line.play(Duration::ZERO, LATE);
        let start = Instant::now();
        for turn in 0..10 {
            sleep((start + 20 * turn * MS).saturating_duration_since(Instant::now()));
            // Each block of 20 ms is heard 60 ms after its turn.
            let heard = start + (20 * turn + 60) * MS;
            given(&line, 20, heard.saturating_duration_since(Instant::now()));
            let truth = Instant::now().saturating_duration_since(start + 60 * MS);
            assert!(line.now().abs_diff(truth) < 20 * MS, "{:?} {truth:?}", line.now());
        }
    }

    #[test]
    fn a_pause_fades_and_keeps_its_place() {
        let line = ramp(2500);
        line.play(900 * MS, LATE);
        let last = given(&line, 20, Duration::ZERO)[19];
        line.pause();
        let place = line.now();
        let out = given(&line, 20, Duration::ZERO);
        assert!(out[0] > 0.7 * last && out[1] < out[0] && out[10] == 0.0, "{out:?}");
        assert_eq!(line.now(), place);
    }

    #[test]
    fn the_sound_stops_at_the_end_and_the_clock_goes_on() {
        let line = ramp(2500);
        line.play(1000 * MS, 1050 * MS);
        let out = given(&line, 100, Duration::ZERO);
        assert!((out[40] - 1040.0).abs() < 0.1 && out[48] < 600.0 && out[50..] == [0.0; 50], "{out:?}");
        sleep(70 * MS);
        assert!(line.now() > 1050 * MS);
    }

    #[test]
    fn the_volume_slides() {
        let line = ramp(2500);
        line.play(1000 * MS, LATE);
        given(&line, 20, Duration::ZERO);
        line.set_volume(0.0);
        let out = given(&line, 20, Duration::ZERO);
        assert!(out[0] > 700.0 && out[1] < out[0] && out[6..] == [0.0; 14], "{out:?}");
    }

    #[test]
    fn the_computer_takes_the_clock_when_the_card_is_lost() {
        let line = ramp(5000);
        line.play(1000 * MS, LATE);
        given(&line, 100, Duration::ZERO);
        sleep(30 * MS);
        let lost = Instant::now();
        let before = line.now();
        line.unplug();
        sleep(200 * MS);
        let after = line.now();
        assert!((after - before).abs_diff(lost.elapsed()) < 20 * MS, "{before:?} {after:?}");
        // The former card gets nothing, and the next one joins the video where it is heard.
        assert_eq!(given(&line, 10, Duration::ZERO), [0.0; 10]);
        line.plug(1);
        let expected = line.now() + 50 * MS;
        let out = given(&line, 100, 50 * MS);
        assert!((out[50] - 50.0 - expected.as_millis() as f32).abs() < 20.0, "{} {expected:?}", out[50]);
        assert!(out[0] < out[10] / 2.0, "it comes softly");
        assert!(line.now().abs_diff(expected - 50 * MS) < 20 * MS);
    }

    #[test]
    fn a_card_that_asks_for_nothing_more_does_not_stop_the_video() {
        let line = ramp(5000);
        line.play(1000 * MS, LATE);
        given(&line, 50, Duration::ZERO);
        // Its last sample is the last thing that is heard.
        sleep(150 * MS);
        assert_eq!(line.now(), 1050 * MS);
        while line.now() == 1050 * MS {
            assert!(!line.is_quiet(Duration::from_secs(5)));
            sleep(10 * MS);
        }
        let place = line.now();
        sleep(100 * MS);
        assert!(line.now() >= place + 100 * MS);
    }

    #[test]
    fn without_a_card_the_video_starts_all_the_same() {
        let line = ramp(5000);
        line.play(Duration::ZERO, LATE);
        line.report(Some(Silence::NoOutput), false);
        sleep(50 * MS);
        assert!(line.now() >= 50 * MS);
        // It does not wait again after a jump.
        line.play(1000 * MS, LATE);
        sleep(50 * MS);
        assert!(line.now() >= 1050 * MS);
        let line = Line::new(false);
        line.play(100 * MS, LATE);
        sleep(50 * MS);
        assert!(line.now() >= 150 * MS);
    }

    #[test]
    fn another_speed_goes_on_from_the_same_place() {
        let line = Line::new(false);
        line.set_speed(0.5);
        line.play(1000 * MS, LATE);
        let start = Instant::now();
        sleep(200 * MS);
        let half = line.now() - 1000 * MS;
        assert!((2 * half).abs_diff(start.elapsed()) < 40 * MS, "{half:?}");
        line.set_speed(1.5);
        let (place, start) = (line.now(), Instant::now());
        assert!(place >= 1000 * MS + half);
        sleep(200 * MS);
        let more = line.now() - place;
        assert!(more.abs_diff(start.elapsed() * 3 / 2) < 40 * MS, "{more:?}");
    }
}
