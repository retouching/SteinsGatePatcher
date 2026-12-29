//! The connection with a sound server that is a thread of the tests. It speaks the language of PulseAudio.

use std::ffi::CStr;
use std::io::{Cursor, Read};
use std::os::unix::net::UnixListener;
use std::time::SystemTime;

use pulseaudio::protocol::{
    self, AuthReply, Command, CommandReply, CreatePlaybackStreamReply, LookupReply, PlaybackLatency, ProtocolError,
    Request, ServerInfo, SetClientNameReply, SinkInfo,
};
use sgp_engine::testing::{self, Folder};

use super::*;

const RATE: u32 = 48_000;

/// The server: its outputs, with their names for people, and what it plays.
#[derive(Default)]
struct Desk {
    outputs: Vec<(&'static CStr, &'static CStr)>,
    usual: Option<&'static CStr>,
    chosen: Option<CString>,
    levels: Vec<f32>,
    sockets: Vec<UnixStream>,
}

type Shared = Arc<Mutex<Desk>>;

fn server(folder: &Folder, desk: Desk) -> (Shared, Vec<PathBuf>) {
    let place = folder.path.join("native");
    let listener = UnixListener::bind(&place).unwrap();
    let desk = Arc::new(Mutex::new(desk));
    let shared = desk.clone();
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            let desk = shared.clone();
            desk.lock().unwrap().sockets.push(socket.try_clone().unwrap());
            thread::spawn(move || serve(socket, &desk));
        }
    });
    (desk, vec![place])
}

/// Answers a program, until one of the two closes the connection.
fn serve(mut socket: UnixStream, desk: &Shared) {
    let answers = Arc::new(Mutex::new(socket.try_clone().unwrap()));
    let mut start = Instant::now();
    while let Ok(head) = protocol::read_descriptor(&mut socket) {
        let mut data = vec![0; head.length as usize];
        if socket.read_exact(&mut data).is_err() {
            return;
        }
        let mut desk = desk.lock().unwrap();
        if head.channel != u32::MAX {
            desk.levels.extend(data.as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)));
            continue;
        }
        let (number, command) = Command::read_tag_prefixed(&mut Cursor::new(&data[..]), protocol::MAX_VERSION).unwrap();
        let is_stream = matches!(command, Command::CreatePlaybackStream(_));
        if is_stream {
            start = Instant::now();
        }
        if answer(&mut answers.lock().unwrap(), number, command, &mut desk, start).is_err() {
            return;
        }
        if is_stream {
            let answers = answers.clone();
            thread::spawn(move || {
                let mut asked = 0;
                while ask_for_more(&answers, played(start), &mut asked).is_ok() {}
            });
        }
    }
}

/// Bytes that were played since a moment.
fn played(start: Instant) -> usize {
    (start.elapsed().as_secs_f64() * f64::from(RATE)) as usize * FRAME
}

fn ask_for_more(out: &Mutex<UnixStream>, played: usize, asked: &mut usize) -> Result<(), ProtocolError> {
    thread::sleep(REQUEST);
    let more = Command::Request(Request { channel: 0, length: (played - *asked) as u32 });
    *asked = played;
    protocol::write_command_message(&mut *out.lock().unwrap(), u32::MAX, &more, protocol::MAX_VERSION)
}

fn answer(
    out: &mut UnixStream,
    number: u32,
    command: Command,
    desk: &mut Desk,
    start: Instant,
) -> Result<(), ProtocolError> {
    fn reply(out: &mut UnixStream, number: u32, reply: &impl CommandReply) -> Result<(), ProtocolError> {
        protocol::write_reply_message(out, number, reply, protocol::MAX_VERSION)
    }
    match command {
        Command::Auth(_) => reply(out, number, &AuthReply { version: protocol::MAX_VERSION, ..AuthReply::default() }),
        Command::SetClientName(_) => reply(out, number, &SetClientNameReply { client_id: 1 }),
        Command::GetServerInfo => {
            let about = SinkInfo::new_dummy(1);
            let default_sink_name = desk.usual.map(CStr::to_owned);
            let (sample_spec, channel_map) = (about.sample_spec, about.channel_map);
            reply(out, number, &ServerInfo { default_sink_name, sample_spec, channel_map, ..ServerInfo::default() })
        }
        Command::GetSinkInfoList => {
            let about = |(index, &(name, description)): (usize, &(&CStr, &CStr))| {
                let description = Some(description.to_owned());
                SinkInfo { name: name.to_owned(), description, ..SinkInfo::new_dummy(index as u32) }
            };
            reply(out, number, &desk.outputs.iter().enumerate().map(about).collect::<Vec<_>>())
        }
        Command::LookupSink(name) => match desk.outputs.iter().position(|output| output.0 == &*name) {
            Some(index) => reply(out, number, &LookupReply(index as u32)),
            None => protocol::write_error(out, number, &PulseError::NoEntity),
        },
        Command::CreatePlaybackStream(params) => {
            desk.chosen = params.sink_name;
            let own = CreatePlaybackStreamReply {
                sample_spec: params.sample_spec,
                channel_map: params.channel_map,
                buffer_attr: params.buffer_attr,
                requested_bytes: params.buffer_attr.target_length,
                sink_name: Some(c"output".into()),
                ..CreatePlaybackStreamReply::default()
            };
            reply(out, number, &own)
        }
        Command::GetPlaybackLatency(_) => {
            // What it got is heard 10 ms later.
            let given = 4 * desk.levels.len();
            let now = SystemTime::now();
            let latency = PlaybackLatency {
                sink_usec: 10_000,
                source_usec: 0,
                playing: true,
                local_time: now,
                remote_time: now,
                write_offset: given as i64,
                read_offset: played(start).min(given) as i64,
                underrun_for: 0,
                playing_for: 0,
            };
            reply(out, number, &latency)
        }
        _ => protocol::write_error(out, number, &PulseError::NotImplemented),
    }
}

fn wait(what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what} never happens");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A sound that always has the same level.
fn plug() -> (Plug, impl Fn() -> bool) {
    let sound = testing::sound(RATE, &[8192; 480_000]);
    Plug::of(&sound)
}

const OUTPUTS: [(&CStr, &CStr); 2] = [(c"alsa_output.pci", c"Speakers"), (c"alsa_output.hdmi", c"")];

#[test]
fn lists_the_outputs() {
    let folder = Folder::temporary();
    let (desk, places) =
        server(&folder, Desk { outputs: OUTPUTS.into(), usual: Some(OUTPUTS[1].0), ..Desk::default() });
    let output = |id: &str, name: &str, is_usual| Output { id: id.into(), name: name.into(), is_usual };
    // One that has no name for people shows the one that it has.
    let expected = [output("alsa_output.pci", "Speakers", false), output("alsa_output.hdmi", "alsa_output.hdmi", true)];
    assert_eq!(outputs(&places).unwrap(), expected);
    desk.lock().unwrap().outputs.clear();
    assert_eq!(outputs(&places), Err(Silence::NoOutput));
}

#[test]
fn plays_on_the_output_that_is_asked_for() {
    let folder = Folder::temporary();
    let (desk, places) = server(&folder, Desk { outputs: OUTPUTS.into(), ..Desk::default() });
    let (plug, has_failed) = plug();
    assert_eq!(open(Some("alsa_output.usb"), &plug, &places).err(), Some(Silence::NoOutput));
    let card = open(Some("alsa_output.hdmi"), &plug, &places).unwrap();
    assert_eq!(desk.lock().unwrap().chosen.as_deref(), Some(OUTPUTS[1].0));
    wait("the sound", || desk.lock().unwrap().levels.last() == Some(&0.25));
    // It is heard at the pace of the server.
    let (start, place) = (Instant::now(), plug.place());
    thread::sleep(Duration::from_millis(300));
    let done = plug.place() - place;
    assert!(done.abs_diff(start.elapsed()) < Duration::from_millis(60), "{done:?}");
    assert!(!has_failed());
    // The output goes away, and the server plays on another one without saying it.
    desk.lock().unwrap().outputs.pop();
    wait("the loss", has_failed);
    drop(card);
    let card = open(None, &plug, &places).unwrap();
    assert_eq!(desk.lock().unwrap().chosen, None);
    drop(card);
}

#[test]
fn a_server_that_stops_is_a_loss() {
    let folder = Folder::temporary();
    let (desk, places) = server(&folder, Desk { outputs: OUTPUTS.into(), ..Desk::default() });
    let (plug, has_failed) = plug();
    let _card = open(None, &plug, &places).unwrap();
    wait("the sound", || desk.lock().unwrap().levels.last() == Some(&0.25));
    for socket in &desk.lock().unwrap().sockets {
        socket.shutdown(Shutdown::Both).unwrap();
    }
    wait("the loss", has_failed);
}

#[test]
fn without_a_server_it_says_so() {
    let folder = Folder::temporary();
    let places = [folder.path.join("native")];
    assert_eq!(open(None, &plug().0, &places).err(), Some(Silence::NoServer));
    assert_eq!(outputs(&places), Err(Silence::NoServer));
    // A server that takes the call and never answers.
    let _server = UnixListener::bind(&places[0]).unwrap();
    let start = Instant::now();
    assert_eq!(open(None, &plug().0, &places).err(), Some(Silence::NoAnswer));
    assert!(start.elapsed() < 2 * PATIENCE);
}

#[test]
fn reads_the_list_of_servers() {
    let servers = "{0123}unix:/run/a/native tcp:10.0.0.1:4713 /run/b unix:/run/c somewhere";
    assert_eq!(listed(servers), ["/run/a/native", "/run/b", "/run/c"].map(PathBuf::from));
    assert!(listed("").is_empty());
}

#[test]
fn the_earliest_answer_is_the_right_one() {
    let mut clock = Clock::new(1000);
    assert_eq!(clock.when(0), None);
    let start = clock.start;
    // Frame 0 is heard after 50 ms, and the answers come 0 to 20 ms late.
    for (turn, late) in [12, 0, 20, 7].into_iter().enumerate() {
        let turn = 100 * turn as u64;
        clock.learn(turn as i64, start + Duration::from_millis(50 + turn + late));
    }
    let when = clock.when(500).unwrap().duration_since(start);
    assert!(when.abs_diff(Duration::from_millis(550)) < Duration::from_micros(10), "{when:?}");
    // Another output is slower: the old answers are forgotten.
    for turn in 0..ANSWERS as u64 {
        clock.learn(400 + 100 * turn as i64, start + Duration::from_millis(650 + 100 * turn));
    }
    let when = clock.when(500).unwrap().duration_since(start);
    assert!(when.abs_diff(Duration::from_millis(750)) < Duration::from_micros(10), "{when:?}");
}
