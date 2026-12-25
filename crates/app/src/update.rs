//! The next version of the program: finds it on GitHub, and puts it in the place of the one that runs.
//!
//! The versions that are already out will always ask the same things of the next ones: a tag like `v1.2.3`, the names
//! of the files, and what the program answers to `--version`.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::Context;
use serde::Deserialize;
use sgp_engine::Progress;
use sha2::{Digest, Sha256};
use ureq::Agent;
use ureq::tls::TlsConfig;

use crate::app::compare;

pub const NAME: &str = "SteinsGatePatcher";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The page of the last version, for people.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
/// The same for a program.
const LATEST: &str = "https://api.github.com/repos/retouching/SteinsGatePatcher/releases/latest";
/// How the name of the file for this computer ends.
const SYSTEM: &str = if cfg!(windows) { "Win.x86_64.exe" } else { "Linux.x86_64" };
/// Share of the work that is the download. What comes after it is too short to be stopped.
const DOWNLOAD: f32 = 0.95;

/// What is known of the next version.
#[derive(Debug, Default)]
pub enum Update {
    /// Nobody has looked.
    #[default]
    Unknown,
    Looking(Receiver<Result<Option<Release>, Failure>>),
    /// There is none.
    Latest,
    Out(Release),
    Unreachable,
    /// It is where this one was, and starts the next time.
    InPlace {
        version: String,
        program: PathBuf,
    },
}

/// A version that comes after this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Nothing if it does not have the program for this computer.
    pub file: Option<Remote>,
}

/// A file to download, as GitHub describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    address: String,
    size: u64,
    fingerprint: String,
}

/// Why the next version did not take its place.
#[derive(Debug)]
pub enum Failure {
    Cancelled,
    /// GitHub did not answer, or not to the end.
    Offline,
    /// What came is not the file that GitHub described.
    Damaged,
    /// This file, next to the program, could not be written.
    Folder(PathBuf, io::Error),
    /// The next version does not start on this computer.
    Broken,
}

impl Failure {
    /// What another try can change. For the others, someone has to download the next version.
    pub fn can_be_tried_again(&self) -> bool {
        match self {
            Self::Folder(_, error) => error.kind() != io::ErrorKind::PermissionDenied,
            Self::Broken => false,
            Self::Cancelled | Self::Offline | Self::Damaged => true,
        }
    }
}

impl Release {
    /// Its page, for people.
    pub fn page(&self) -> String {
        format!("{}/releases/tag/v{}", env!("CARGO_PKG_REPOSITORY"), self.version)
    }
}

impl Update {
    /// Asks GitHub in a moment. The answer comes with `follow`.
    pub fn look(ctx: &Context, moment: Duration) -> Self {
        let (sender, answer) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(moment);
            let _ = sender.send(find(LATEST));
            ctx.request_repaint();
        });
        Self::Looking(answer)
    }

    /// Takes the answer once it is there.
    pub fn follow(&mut self) {
        let Self::Looking(answer) = self else { return };
        *self = match answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(Some(release))) => Self::Out(release),
            Ok(Ok(None)) => Self::Latest,
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => Self::Unreachable,
        };
    }

    /// The next version, once it is known.
    pub fn next(&self) -> Option<&str> {
        match self {
            Self::Out(Release { version, .. }) | Self::InPlace { version, .. } => Some(version),
            Self::Unknown | Self::Looking(_) | Self::Latest | Self::Unreachable => None,
        }
    }
}

/// Finds the last version, if it comes after this one.
pub fn find(address: &str) -> Result<Option<Release>, Failure> {
    #[derive(Deserialize)]
    struct Answer {
        tag_name: String,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        size: u64,
        digest: Option<String>,
    }

    let answer = match agent().get(address).header("Accept", "application/vnd.github+json").call() {
        // No version is out yet.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        answer => answer.and_then(|mut answer| answer.body_mut().read_to_vec()).map_err(|_| Failure::Offline)?,
    };
    let Answer { tag_name, assets } = serde_json::from_slice(&answer).map_err(|_| Failure::Offline)?;
    let version = tag_name.trim_start_matches('v');
    if !is_after(version, VERSION) {
        return Ok(None);
    }
    let name = format!("{NAME}.{version}.{SYSTEM}");
    let mut files = assets.into_iter().filter(|asset| asset.name == name && cfg!(target_arch = "x86_64"));
    let file = files.next().and_then(|asset| {
        let fingerprint = asset.digest?.strip_prefix("sha256:")?.to_owned();
        Some(Remote { address: asset.browser_download_url, size: asset.size, fingerprint })
    });
    Ok(Some(Release { version: version.to_owned(), file }))
}

/// Whether a version comes after another one, which can be a trial of it: `0.2.0` comes after `0.2.0-beta`.
fn is_after(theirs: &str, ours: &str) -> bool {
    let number = ours.split('-').next().unwrap_or(ours);
    match compare(theirs, number) {
        Some(Ordering::Greater) => true,
        Some(Ordering::Equal) => number != ours,
        Some(Ordering::Less) | None => false,
    }
}

/// Whether the work can be left where it is: nothing changed on the computer yet, and the network can be slow.
pub fn is_downloading(progress: &Progress) -> bool {
    progress.fraction() < DOWNLOAD
}

/// Puts the next version in the place of this one, which is the file `program`. Returns where it is.
pub fn install(release: &Release, program: &Path, progress: &Progress) -> Result<PathBuf, Failure> {
    /// A download that was given up can still wait for the network, and would write in the same file.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let file = release.file.as_ref().ok_or(Failure::Broken)?;
    let new = Draft(beside(program, "new"));
    download(file, &new.0, progress)?;
    let refused = |error| Failure::Folder(new.0.clone(), error);
    let rights = fs::metadata(program).map_err(refused)?.permissions();
    fs::set_permissions(&new.0, rights).map_err(refused)?;
    let answer = patiently(|| answer_of(&new.0, progress));
    progress.check().map_err(|_| Failure::Cancelled)?;
    if !answer.is_ok_and(|answer| answer.trim() == format!("{NAME} {}", release.version)) {
        return Err(Failure::Broken);
    }
    let place = place_of(program, &release.version);
    swap(&new.0, program, &place).map_err(|error| Failure::Folder(place.clone(), error))?;
    Ok(place)
}

fn download(file: &Remote, to: &Path, progress: &Progress) -> Result<(), Failure> {
    progress.stage(0.0, DOWNLOAD, file.size);
    let refused = |error| Failure::Folder(to.to_owned(), error);
    // Before the network: a folder where nothing can be written is known at once.
    let mut output = File::create(to).map_err(refused)?;
    let mut answer = agent().get(&file.address).call().map_err(|_| Failure::Offline)?;
    let mut input = answer.body_mut().as_reader();
    let (mut hasher, mut buffer, mut left) = (Sha256::new(), vec![0; 1 << 16], file.size);
    loop {
        let count = input.read(&mut buffer).map_err(|_| Failure::Offline)?;
        if count == 0 {
            break;
        }
        left = left.checked_sub(count as u64).ok_or(Failure::Damaged)?;
        hasher.update(&buffer[..count]);
        output.write_all(&buffer[..count]).map_err(refused)?;
        progress.advance(count as u64).map_err(|_| Failure::Cancelled)?;
    }
    output.sync_all().map_err(refused)?;
    let fingerprint: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if left == 0 && fingerprint == file.fingerprint { Ok(()) } else { Err(Failure::Damaged) }
}

/// What a program says of its version. Some computers refuse a program that others start: an old system, an antivirus.
fn answer_of(program: &Path, progress: &Progress) -> io::Result<String> {
    // An antivirus can look at a new program for a while before it starts.
    const PATIENCE: Duration = Duration::from_secs(60);
    let quiet = Stdio::null;
    let mut child =
        Command::new(program).arg("--version").stdin(quiet()).stdout(Stdio::piped()).stderr(quiet()).spawn()?;
    let start = Instant::now();
    while child.try_wait()?.is_none() && start.elapsed() < PATIENCE && progress.check().is_ok() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let mut answer = String::new();
    child.stdout.take().map_or(Ok(0), |mut output| output.read_to_string(&mut answer))?;
    child.wait()?;
    Ok(answer)
}

/// Where the next version goes: in the place of this one. The name of a file from GitHub gives its version, which
/// would soon be wrong: the version leaves it.
fn place_of(program: &Path, version: &str) -> PathBuf {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    if !name.starts_with(&format!("{NAME}.{VERSION}.")) {
        return program.to_owned();
    }
    let plain = program.with_file_name(format!("{NAME}{}", std::env::consts::EXE_SUFFIX));
    // Someone else's file, or an older version that was kept.
    if plain.exists() { program.with_file_name(name.replace(VERSION, version)) } else { plain }
}

/// Puts a new file in its place, and takes away the program that runs. Windows only lets this one change its name.
fn swap(new: &Path, program: &Path, place: &Path) -> io::Result<()> {
    // The one of the last update can still run: an agent translates with it.
    let old = beside(program, &format!("{VERSION}.old"));
    let retire = || if cfg!(windows) { fs::rename(program, &old) } else { fs::remove_file(program) };
    if place != program {
        patiently(|| fs::rename(new, place))?;
        // Two programs are better than none.
        let _ = retire();
    } else if cfg!(windows) {
        let _ = fs::remove_file(&old);
        patiently(retire)?;
        patiently(|| fs::rename(new, place)).inspect_err(|_| _ = fs::rename(&old, program))?;
    } else {
        fs::rename(new, place)?;
    }
    Ok(())
}

/// Tries again for a while: an antivirus holds the new files for an instant.
fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..20 {
        if let Ok(done) = attempt() {
            return Ok(done);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    attempt()
}

/// Removes in a moment what the last updates left: Windows keeps the file of a program that runs.
pub fn clean(program: &Path, moment: Duration) {
    let program = program.to_owned();
    std::thread::spawn(move || {
        std::thread::sleep(moment);
        let files = program.parent().and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten();
        for file in files.filter(|file| is_from_an_update(&file.file_name().to_string_lossy(), &program)) {
            let _ = fs::remove_file(file.path());
        }
    });
}

fn is_from_an_update(name: &str, program: &Path) -> bool {
    let word = name.strip_prefix(NAME).and_then(|rest| rest.strip_prefix('.')?.strip_suffix(&end_of(program)));
    word.is_some_and(|word| {
        word == "new" || word.ends_with(".old") && word.starts_with(|sign: char| sign.is_ascii_digit())
    })
}

/// Starts a program that does not leave with this one.
pub fn start(program: &Path) {
    let _ = Command::new(program).spawn();
}

/// A file of the update, next to the program. It ends like it: Windows does not start any kind of file.
fn beside(program: &Path, word: &str) -> PathBuf {
    program.with_file_name(format!("{NAME}.{word}{}", end_of(program)))
}

fn end_of(program: &Path) -> String {
    program.extension().map_or_default(|end| format!(".{}", end.to_string_lossy()))
}

/// A file that leaves with the work, unless it has taken its place.
struct Draft(PathBuf);

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn agent() -> Agent {
    let seconds = |count| Some(Duration::from_secs(count));
    let config = Agent::config_builder()
        .user_agent(format!("{NAME}/{VERSION}"))
        .https_only(!cfg!(test))
        .tls_config(tls())
        .timeout_resolve(seconds(20))
        .timeout_connect(seconds(20))
        .timeout_per_read(seconds(20));
    // The tests stay on this computer.
    let config = if cfg!(test) { config.proxy(None) } else { config };
    config.build().into()
}

/// Windows has all that is needed, with the certificates of the computer.
#[cfg(windows)]
fn tls() -> TlsConfig {
    use ureq::tls::{RootCerts, TlsProvider};
    TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build()
}

#[cfg(not(windows))]
#[expect(deprecated, reason = "the other provider is three times larger, and needs more tools to be built")]
fn tls() -> TlsConfig {
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    TlsConfig::builder().unversioned_rustls_crypto_provider(provider).build()
}

#[cfg(test)]
pub mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use serde_json::json;
    use sgp_engine::testing::Folder;

    use super::*;

    /// A next version that cannot be downloaded, for the eye.
    pub fn out(version: &str) -> Update {
        let file = Remote { address: String::new(), size: 0, fingerprint: String::new() };
        Update::Out(Release { version: version.to_owned(), file: Some(file) })
    }

    /// A GitHub on this computer, whose last version is `version`. Its program is a script that says `says`.
    pub fn github(version: &str, says: &str) -> String {
        let script = if cfg!(windows) { format!("@echo {says}\r\n") } else { format!("#!/bin/sh\necho '{says}'\n") };
        let fingerprint: String = Sha256::digest(&script).iter().map(|byte| format!("{byte:02x}")).collect();
        serve(version, script, &fingerprint)
    }

    /// The same with any file, described with any fingerprint. Returns the address to ask.
    fn serve(version: &str, file: String, fingerprint: &str) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let asset = json!({
            "name": format!("{NAME}.{version}.{SYSTEM}"),
            "browser_download_url": format!("{address}/program"),
            "size": file.len(),
            "digest": format!("sha256:{fingerprint}"),
        });
        let latest = json!({ "tag_name": format!("v{version}"), "assets": [asset], "body": "Fixed" }).to_string();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = BufReader::new(stream.unwrap());
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") && stream.read_line(&mut request).unwrap() > 0 {}
                let body = match request.split(' ').nth(1) {
                    Some("/latest") => &latest,
                    Some("/program") => &file,
                    _ => {
                        stream.get_mut().write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").unwrap();
                        continue;
                    }
                };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                stream.get_mut().write_all((head + body).as_bytes()).unwrap();
            }
        });
        format!("{address}/latest")
    }

    /// The program of a player: a script too, so that Windows takes the next one for what it is.
    pub fn program(folder: &Folder, name: &str) -> PathBuf {
        let end = if cfg!(windows) { "cmd" } else { "x86_64" };
        let name = format!("{name}.{end}");
        folder.write(&name, "this version");
        let program = folder.path.join(name);
        #[cfg(unix)]
        fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        program
    }

    fn files(folder: &Folder) -> Vec<String> {
        let files = fs::read_dir(&folder.path).unwrap().map(|file| file.unwrap().file_name());
        let mut files: Vec<_> = files.map(|name| name.to_string_lossy().into_owned()).collect();
        files.sort();
        files
    }

    #[test]
    fn versions_come_one_after_the_other() {
        let ordered = ["0.1.0-beta.2", "0.1.0", "0.1.1", "0.2.0", "0.10.0", "1.0.0"];
        for (number, ours) in ordered.iter().enumerate() {
            let after = ordered.iter().filter(|theirs| !theirs.contains('-') && is_after(theirs, ours));
            assert!(after.eq(ordered[number + 1..].iter()), "{ours}");
        }
        assert!(!is_after("nightly", VERSION) && !is_after("99.0.0/../..", VERSION));
    }

    #[test]
    fn finds_the_last_version() {
        let release = find(&github("99.1.0", "")).unwrap().unwrap();
        assert_eq!((release.version.as_str(), release.file.is_some()), ("99.1.0", true));
        assert_eq!(find(&github(VERSION, "")).unwrap(), None);
        // Nothing is out.
        assert_eq!(find(&github(VERSION, "").replace("latest", "nothing")).unwrap(), None);
        assert!(matches!(find("http://127.0.0.1:1/latest"), Err(Failure::Offline)));
    }

    #[test]
    fn takes_the_place_of_the_program() {
        let version = "99.1.0";
        let release = find(&github(version, &format!("{NAME} {version}"))).unwrap().unwrap();
        for name in ["patcher", &format!("{NAME}.{VERSION}.System")] {
            let folder = Folder::temporary();
            let program = program(&folder, name);
            // From an update that came before, and from the player.
            folder.write(&beside(&program, "0.0.9.old").file_name().unwrap().to_string_lossy(), "");
            folder.write("a file of the player", "");
            let place = install(&release, &program, &Progress::default()).unwrap();
            assert!(fs::read_to_string(&place).unwrap().contains(version));
            // The version left the name. Another name stays: shortcuts lead there.
            assert_eq!(place == program, name == "patcher");
            clean(&program, Duration::ZERO);
            for _ in 0..200 {
                if files(&folder).len() > 2 {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            let kept = files(&folder);
            assert!(kept.len() == 2 && kept.contains(&"a file of the player".to_owned()) && place.exists(), "{kept:?}");
        }
    }

    #[test]
    fn a_file_in_the_way_is_left_alone() {
        let folder = Folder::temporary();
        let other = format!("{NAME}{}", std::env::consts::EXE_SUFFIX);
        folder.write(&other, "another one");
        let program = folder.path.join(format!("{NAME}.{VERSION}.{SYSTEM}"));
        assert_eq!(place_of(&program, "99.1.0"), folder.path.join(format!("{NAME}.99.1.0.{SYSTEM}")));
    }

    #[test]
    fn a_wrong_file_changes_nothing() {
        let folder = Folder::temporary();
        let program = program(&folder, "patcher");
        let kept = files(&folder);
        let attempt = |address: &str, progress: &Progress| {
            let release = find(address).unwrap().unwrap();
            let failure = install(&release, &program, progress).unwrap_err();
            assert_eq!(
                (fs::read_to_string(&program).unwrap().as_str(), files(&folder)),
                ("this version", kept.clone())
            );
            failure
        };
        let progress = Progress::default();
        // Not the file that was described, then one that says it is something else.
        assert!(matches!(attempt(&serve("99.1.0", "@echo".into(), "00"), &progress), Failure::Damaged));
        assert!(matches!(attempt(&github("99.1.0", "another program"), &progress), Failure::Broken));
        progress.cancel();
        assert!(matches!(attempt(&github("99.1.0", ""), &progress), Failure::Cancelled));
    }
}
