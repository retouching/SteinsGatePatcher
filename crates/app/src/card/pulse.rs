//! The sound server of Linux: PulseAudio, or PipeWire which speaks the same language. It goes through a socket, so the
//! program needs no library to start.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::ffi::CString;
use std::net::Shutdown;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use futures::executor::block_on;
use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
use pulseaudio::protocol::{ChannelMap, PlaybackStreamParams, PulseError, SampleFormat, SampleSpec};
use pulseaudio::{Client, ClientError, PlaybackSource};

use super::{Output, Silence};
use crate::player::Plug;

/// The sound that waits in the server. Less would break up on a busy computer, more would answer late to a jump.
const WAITING: Duration = Duration::from_millis(80);
/// The least that the server asks for at once.
const REQUEST: Duration = Duration::from_millis(20);
/// Time that the server has to answer at the start.
const PATIENCE: Duration = Duration::from_secs(2);
/// Time between two questions about what is heard.
const PACE: Duration = Duration::from_millis(100);
/// The same before the first answer.
const FIRST_PACE: Duration = Duration::from_millis(5);
/// Questions about what is heard for one about the chosen output.
const TURNS: usize = 10;
/// Answers that are compared.
const ANSWERS: usize = 8;
const CHANNELS: usize = 2;
/// Bytes of a sample of all the channels.
const FRAME: usize = 4 * CHANNELS;

/// The connection to the server. Dropping it closes the connection, which stops the sound.
pub struct Card {
    socket: UnixStream,
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Card {
    fn drop(&mut self) {
        self.stop = None;
        // Whoever waits for an answer of the server then gets an error.
        let _ = self.socket.shutdown(Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Where the server can be, the best place first, as the library of PulseAudio looks for it.
pub fn sockets() -> Vec<PathBuf> {
    let folder = |name| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let mut places = env::var("PULSE_SERVER").map_or_else(|_| Vec::new(), |servers| listed(&servers));
    places.extend(folder("PULSE_RUNTIME_PATH").map(|folder| folder.join("native")));
    places.extend(folder("XDG_RUNTIME_DIR").map(|folder| folder.join("pulse/native")));
    // A program started without the variables of the session.
    let user = fs::metadata("/proc/self").map(|own| own.uid());
    places.extend(user.map(|user| PathBuf::from(format!("/run/user/{user}/pulse/native"))));
    // A server for all the users.
    places.push("/run/pulse/native".into());
    places
}

/// The sockets of this computer in `PULSE_SERVER`: `{computer}unix:/path /other/path tcp:somewhere`.
fn listed(servers: &str) -> Vec<PathBuf> {
    let place = |server: &str| {
        let server = server.split_once('}').map_or(server, |(_, server)| server);
        let path = server.strip_prefix("unix:").unwrap_or(server);
        path.starts_with('/').then(|| PathBuf::from(path))
    };
    servers.split_whitespace().filter_map(place).collect()
}

/// Speaks to the first server that answers. Closing the socket ends all the questions.
fn connect(places: &[PathBuf]) -> Result<(UnixStream, Client), Silence> {
    let socket = places.iter().find_map(|place| UnixStream::connect(place).ok()).ok_or(Silence::NoServer)?;
    let prepare = || {
        // For the first exchange: a server that hangs must not hang the player.
        socket.set_read_timeout(Some(PATIENCE))?;
        socket.set_write_timeout(Some(PATIENCE))?;
        socket.try_clone()
    };
    let ours = prepare().map_err(|_| Silence::NoAnswer)?;
    let cookie = pulseaudio::cookie_path_from_env().and_then(|path| fs::read(path).ok());
    let client = Client::new_unix(c"SteinsGatePatcher", ours, cookie).map_err(|error| reason(&error))?;
    Ok((socket, client))
}

pub fn outputs(places: &[PathBuf]) -> Result<Vec<Output>, Silence> {
    let (socket, client) = connect(places)?;
    let (ready, answer) = channel();
    let worker = thread::spawn(move || {
        let ask = async { Ok((client.server_info().await?, client.list_sinks().await?)) };
        let _ = ready.send(block_on(ask).map_err(|error| reason(&error)));
    });
    let answer = answer.recv_timeout(PATIENCE);
    let _ = socket.shutdown(Shutdown::Both);
    let _ = worker.join();
    let (server, sinks) = answer.map_err(|_| Silence::NoAnswer)??;
    let outputs = sinks.into_iter().map(|sink| {
        let id = sink.name.to_string_lossy().into_owned();
        let name = sink.description.map(|name| name.to_string_lossy().into_owned()).filter(|name| !name.is_empty());
        let is_usual = server.default_sink_name.as_ref() == Some(&sink.name);
        Output { name: name.unwrap_or_else(|| id.clone()), id, is_usual }
    });
    let outputs: Vec<_> = outputs.collect();
    if outputs.is_empty() { Err(Silence::NoOutput) } else { Ok(outputs) }
}

/// Plays on an output of the first server that answers. The server itself moves the sound when its usual output changes.
pub fn open(output: Option<&str>, plug: &Plug, places: &[PathBuf]) -> Result<Card, Silence> {
    let output = output.map(CString::new).transpose().map_err(|_| Silence::NoOutput)?;
    let (socket, client) = connect(places)?;
    let ((stop, stopped), (ready, answer)) = (channel(), channel());
    let plug = plug.clone();
    let worker = thread::spawn(move || follow(&client, output.as_ref(), &plug, &ready, &stopped));
    let card = Card { socket, stop: Some(stop), worker: Some(worker) };
    answer.recv_timeout(PATIENCE).unwrap_or(Err(Silence::NoAnswer))?;
    Ok(card)
}

/// Starts the sound, then keeps asking what is heard, until the card is dropped or lost.
fn follow(
    client: &Client,
    output: Option<&CString>,
    plug: &Plug,
    ready: &Sender<Result<(), Silence>>,
    stopped: &Receiver<()>,
) {
    let clock = Arc::new(Mutex::new(Clock::new(plug.rate)));
    let source = Source { plug: plug.clone(), clock: clock.clone(), given: 0, levels: Vec::new() };
    let start = async {
        // PipeWire takes any name, and plays on the usual output when it does not know it.
        if let Some(output) = output {
            client.lookup_sink_by_name(output.clone()).await?;
        }
        client.create_playback_stream(params(plug.rate, output.cloned()), source).await
    };
    let stream = match block_on(start) {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(reason(&error)));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    for turn in 1.. {
        let look = async {
            let heard = stream.timing_info().await?;
            // The server moves the sound to another output when this one goes away.
            if let Some(output) = output.filter(|_| turn % TURNS == 0) {
                client.lookup_sink_by_name(output.clone()).await?;
            }
            Ok::<_, ClientError>(heard)
        };
        let Ok(heard) = block_on(look) else {
            if stopped.try_recv() == Err(TryRecvError::Empty) {
                plug.fail();
            }
            return;
        };
        let mut clock = clock.lock().unwrap_or_else(PoisonError::into_inner);
        if heard.playing {
            let frame = heard.read_offset / FRAME as i64;
            clock.learn(frame, Instant::now() + Duration::from_micros(heard.sink_usec));
        }
        let pace = if clock.when(0).is_some() { PACE } else { FIRST_PACE };
        drop(clock);
        if stopped.recv_timeout(pace) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

fn params(rate: u32, output: Option<CString>) -> PlaybackStreamParams {
    let size = |time: Duration| (time.as_millis() as u32 * rate / 1000) * FRAME as u32;
    PlaybackStreamParams {
        sample_spec: SampleSpec { format: SampleFormat::Float32Le, channels: CHANNELS as u8, sample_rate: rate },
        channel_map: ChannelMap::stereo(),
        sink_name: output,
        buffer_attr: BufferAttr {
            target_length: size(WAITING),
            minimum_request_length: size(REQUEST),
            ..BufferAttr::default()
        },
        flags: StreamFlags { adjust_latency: true, ..StreamFlags::default() },
        ..PlaybackStreamParams::default()
    }
}

fn reason(error: &ClientError) -> Silence {
    match error {
        ClientError::ServerError(PulseError::NoEntity) => Silence::NoOutput,
        ClientError::Disconnected | ClientError::Io(_) | ClientError::Protocol(_) => Silence::NoAnswer,
        _ => Silence::Refused,
    }
}

/// Tells when each frame that the server got is heard.
struct Clock {
    rate: f64,
    start: Instant,
    /// When the first frame would have been heard according to each of the last answers, in seconds since `start`.
    origins: VecDeque<f64>,
}

impl Clock {
    fn new(rate: u32) -> Self {
        Self { rate: f64::from(rate), start: Instant::now(), origins: VecDeque::new() }
    }

    /// The server says that a frame is heard at some moment.
    fn learn(&mut self, frame: i64, when: Instant) {
        if self.origins.len() == ANSWERS {
            self.origins.pop_front();
        }
        let when = when.saturating_duration_since(self.start).as_secs_f64();
        self.origins.push_back(when - frame as f64 / self.rate);
    }

    /// PipeWire counts block by block: its answer is up to one block old, and then too late. So the earliest one of the
    /// last answers is the right one.
    fn when(&self, frame: u64) -> Option<Instant> {
        let origin = self.origins.iter().copied().reduce(f64::min)?;
        let when = origin + frame as f64 / self.rate;
        Some(self.start + Duration::from_secs_f64(when.max(0.0)))
    }
}

/// Gives the sound to the server. It is in the thread of the connection.
struct Source {
    plug: Plug,
    clock: Arc<Mutex<Clock>>,
    /// Frames since the start.
    given: u64,
    levels: Vec<f32>,
}

impl PlaybackSource for Source {
    fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, out: &mut [u8]) -> Poll<usize> {
        let this = self.get_mut();
        let frames = out.len() / FRAME;
        if frames == 0 {
            // Nothing would mean the end of the sound.
            return Poll::Pending;
        }
        let out = &mut out[..frames * FRAME];
        let when = this.clock.lock().unwrap_or_else(PoisonError::into_inner).when(this.given);
        match when {
            Some(when) => {
                this.levels.resize(frames * CHANNELS, 0.0);
                let delay = when.saturating_duration_since(Instant::now());
                this.plug.fill(&mut this.levels, CHANNELS, this.plug.rate, delay);
                let bytes = this.levels.iter().flat_map(|level| level.to_le_bytes());
                out.iter_mut().zip(bytes).for_each(|(out, byte)| *out = byte);
            }
            // The clock is not known before something plays: it starts with a short silence.
            None => out.fill(0),
        }
        this.given += frames as u64;
        Poll::Ready(out.len())
    }
}
