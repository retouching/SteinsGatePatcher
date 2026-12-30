//! Installs a translation and puts the official files back.
//!
//! Everything the patcher keeps is in a folder of its own, next to the files of the game:
//!
//! - `original/`: the official files, for as long as a translation takes their place;
//! - `new/`: the files being written;
//! - `installed.toml`: what is installed, and how to recognise the files written by the patcher;
//! - what the launcher of the patcher reads and writes, when it takes the place of the one of the game.
//!
//! An archive is called by its name, and a video by its path: `movie/1280x720/op.bk2`.
//!
//! A file of the game is only ever replaced by renaming a complete file over it. `bg.mpk` is too large for that: what
//! changes goes at its end, with what the official file needs to come back. Whatever the moment the operation stops,
//! each file is either official or known as ours.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::captions::fingerprint;
use crate::error::{At, Error, Result, is_held};
use crate::game::Game;
use crate::launcher::{self, LAUNCHER};
use crate::mpk::Archive;
use crate::mpk::in_place::{self, Addition, Before};
use crate::patch::{BACKGROUNDS, PICTURES, Patch, SCRIPTS, SOUNDS};
use crate::progress::Progress;
use crate::report::Report;
use crate::snapshot::{Stamp, modified, stamp};
use crate::translation::{Info, Location};
use crate::videos::Way;
use serde::{Deserialize, Serialize};

pub(crate) mod videos;

use videos::{identity, is_a_video};

pub(crate) const FOLDER: &str = "SteinsGatePatcher";
const ORIGINAL: &str = "original";
const NEW: &str = "new";
const RECORD: &str = "installed.toml";
/// What `bg.mpk` was before its end is written. It is in `new/`.
const BEFORE: &str = "bg.toml";
/// This archive takes more than a gigabyte: it changes where it is.
const IN_PLACE: &str = BACKGROUNDS;
/// Part of the progress spent before writing.
const PREPARED: f32 = 0.2;
/// Room left on the disk after an installation.
const MARGIN: u64 = 64 << 20;

/// What the folder of the game holds.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Original,
    Translated(Installed),
    /// An installation stopped halfway, or Steam replaced a part of the files.
    Incomplete(Option<Installed>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub translation: Info,
    /// Translated part of the texts, from 0 to 1.
    pub share: f64,
    /// The folder or the file that it comes from.
    pub source: Option<PathBuf>,
    /// What tells it from another state of the same translation, as in its `Report`.
    pub content: Option<String>,
    /// SHA-256 of the launcher, ours or official. Nothing if the patcher leaves the one of the game alone.
    pub launcher: Option<String>,
    /// How its lines got in the videos. Nothing if it has none.
    pub way: Option<Way>,
}

/// Content of `installed.toml`. The first patchers did not write all of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    share: f64,
    source: Option<PathBuf>,
    content: Option<String>,
    translation: Info,
    archives: Vec<Written>,
    /// SHA-256 of the new table of `bg.mpk`. An older patcher does not know it, and leaves this archive as it is: the
    /// official scripts show nothing of what is at its end.
    backgrounds: Option<String>,
    /// How the lines got in the videos, when there are some.
    way: Option<Way>,
    /// Apart from the archives, for the patchers that only know them.
    launcher: Option<Written>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    videos: Vec<Written>,
}

/// A file written by the patcher.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Written {
    name: String,
    /// Size and date of the last version: enough to recognise it without reading it.
    size: u64,
    modified: u64,
    /// SHA-256 of every version written since the official one. For a video, it is the one of its header.
    hashes: Vec<String>,
    /// What tells the lines of each passage of a video from others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seals: Vec<String>,
    /// It is in `new/`, and not in the game yet.
    #[serde(skip)]
    is_new: bool,
}

/// Checks a translation without changing anything.
pub fn check(game: &Game, translation: &Location, progress: &Progress) -> Result<Report> {
    progress.stage(0.0, 1.0, Patch::STEPS);
    Ok(Patch::prepare(game, translation, None, progress)?.report)
}

/// The same, and reads the pictures to their end. It takes longer.
pub fn check_whole(game: &Game, translation: &Location, progress: &Progress) -> Result<Report> {
    progress.stage(0.0, 1.0, Patch::STEPS);
    let mut patch = Patch::prepare(game, translation, None, progress)?;
    patch.look_for_damaged_pictures()?;
    Ok(patch.report)
}

/// Path of the official version of an archive, or of the launcher.
pub(crate) fn official(game: &Game, name: &str) -> Result<PathBuf> {
    Workspace::open(game).official(name)
}

/// The official version of an archive.
pub(crate) fn open_official(game: &Game, name: &str) -> Result<Archive> {
    Archive::open_official(&official(game, name)?)
}

/// Sizes and dates of all the official files that a translation can change.
pub(crate) fn official_stamps(game: &Game) -> Result<Vec<Stamp>> {
    let workspace = Workspace::open(game);
    let stamp_of = |name| {
        let path = workspace.official(name)?;
        if name == IN_PLACE { in_place::official_stamp(&path) } else { Ok(stamp(&path)) }
    };
    [SCRIPTS, SOUNDS, LAUNCHER].into_iter().chain(PICTURES).map(stamp_of).collect()
}

/// Looks at what is installed, and removes what an interrupted operation left.
pub fn state(game: &Game) -> Result<State> {
    let workspace = Workspace::open(game);
    let _ = workspace.bring_back();
    let _ = in_place::cut_a_useless_end(&workspace.place(IN_PLACE));
    let names = workspace.names()?;
    let mut ours = BTreeSet::new();
    for name in &names {
        if workspace.is_ours(name)? {
            ours.insert(name.as_str());
        }
    }
    // What an older patcher does not take away: the launcher and the videos without a translated archive, and the end of
    // `bg.mpk`.
    let record = workspace.record.as_ref();
    let has_archives = record.is_none_or(|record| !record.archives.is_empty() || record.backgrounds.is_some());
    let is_known = record.is_some_and(|record| record.backgrounds.is_some());
    let is_left =
        |name: &str| ((name == LAUNCHER || is_a_video(name)) && has_archives) || (name == IN_PLACE && !is_known);
    if ours.iter().all(|&name| is_left(name)) {
        // Steam put its own files back, or nothing was installed. The state is right even if the
        // leftovers cannot be removed.
        let _ = workspace.put_all_back();
        return Ok(State::Original);
    }
    let _ = workspace.clean();
    let Some(record) = &workspace.record else { return Ok(State::Incomplete(None)) };
    let Record { share, source, content, translation, way, .. } = record.clone();
    let launcher = match &record.launcher {
        Some(written) => written.hashes.last().cloned(),
        None => launcher::hash_of_the_official(game)?.filter(|hash| launcher::is_official(hash)),
    };
    let installed = Installed { translation, share, source, content, launcher, way };
    let complete = ours.len() == names.len() && names.len() == record.names().count() && workspace.is_whole()?;
    Ok(if complete { State::Translated(installed) } else { State::Incomplete(Some(installed)) })
}

/// Installs a translation, in place of the one already there. The launcher takes the place of the one of the game, and
/// `way` is how the lines get in the videos.
pub fn install(
    game: &Game,
    translation: &Location,
    info: &Info,
    launcher: Option<&[u8]>,
    way: Way,
    progress: &Progress,
) -> Result<Report> {
    if game.is_running() {
        return Err(Error::GameRunning);
    }
    let workspace = Workspace::open(game);
    progress.stage(0.0, PREPARED, Patch::STEPS);
    let patch = Patch::prepare(game, translation, Some(way), progress)?;
    let launcher = launcher.filter(|_| patch.has_a_known_launcher);
    let written = workspace.write(&patch, launcher, progress);
    if written.is_err() {
        // Half-written files are of no use. The error to report is the first one.
        let _ = workspace.clean();
    }
    let New { archives, launcher, videos, addition, report } = written?;
    // A TOML file only has text, and the name of a folder can be something else.
    let source = translation.path.to_str().map(PathBuf::from);
    let (share, content) = (report.coverage().share(), Some(report.content.clone()));
    let backgrounds = addition.as_ref().map(Addition::table);
    let (translation, way) = (info.clone(), (report.lines > 0).then_some(way));
    let record = Record { share, source, content, translation, archives, backgrounds, way, launcher, videos };
    workspace.replace(&record, addition, &patch)?;
    Ok(report)
}

/// Puts the official files back.
pub fn restore(game: &Game) -> Result<()> {
    if game.is_running() {
        return Err(Error::GameRunning);
    }
    Workspace::open(game).put_all_back()
}

/// The folder where the patcher keeps its files.
struct Workspace<'a> {
    game: &'a Game,
    folder: PathBuf,
    record: Option<Record>,
}

/// What is ready to go in the game.
struct New {
    archives: Vec<Written>,
    launcher: Option<Written>,
    videos: Vec<Written>,
    addition: Option<Addition>,
    report: Report,
}

impl Record {
    /// The files that the patcher wrote whole.
    fn files(&self) -> impl Iterator<Item = &Written> {
        self.archives.iter().chain(&self.launcher).chain(&self.videos)
    }

    fn names(&self) -> impl Iterator<Item = &str> {
        self.files().map(|file| &*file.name).chain(self.backgrounds.iter().map(|_| IN_PLACE))
    }
}

/// The file of an archive, of the launcher or of a video, from `original/` or `new/`.
fn file_of(name: &str) -> String {
    if name == LAUNCHER || is_a_video(name) { name.to_owned() } else { format!("{name}.mpk") }
}

impl<'a> Workspace<'a> {
    fn open(game: &'a Game) -> Self {
        let folder = game.root().join(FOLDER);
        // Without a readable record, the backups alone tell what is official.
        let record = fs::read_to_string(folder.join(RECORD)).ok().and_then(|text| toml::from_str(&text).ok());
        Self { game, folder, record }
    }

    /// Where a file is in the game.
    fn place(&self, name: &str) -> PathBuf {
        match name {
            LAUNCHER => self.game.root().join(name),
            _ if is_a_video(name) => self.place_of_a_video(name),
            _ => self.game.archive(name),
        }
    }

    fn backup(&self, name: &str) -> PathBuf {
        self.folder.join(ORIGINAL).join(file_of(name))
    }

    /// Names of the files in `original/`.
    fn backups(&self) -> Vec<String> {
        let files = fs::read_dir(self.folder.join(ORIGINAL)).into_iter().flatten().flatten();
        let name = |file: &str| Some(if file == LAUNCHER { file } else { file.strip_suffix(".mpk")? }.to_owned());
        files.filter_map(|file| name(file.file_name().to_str()?)).chain(self.official_videos()).collect()
    }

    /// Names of the files that a translation replaced, or was about to.
    fn names(&self) -> Result<BTreeSet<String>> {
        let recorded = self.record.iter().flat_map(Record::names).map(str::to_owned);
        Ok(recorded.chain(self.changed()?).collect())
    }

    /// The same, from what is in the folders.
    fn changed(&self) -> Result<Vec<String>> {
        let mut names = self.backups();
        if in_place::is_changed(&self.place(IN_PLACE))? {
            names.push(IN_PLACE.to_owned());
        }
        Ok(names)
    }

    fn written(&self, name: &str) -> Option<&Written> {
        self.record.as_ref()?.files().find(|file| file.name == name)
    }

    /// Whether the file in the game was written by the patcher. Steam may have replaced it since.
    fn is_ours(&self, name: &str) -> Result<bool> {
        let path = self.place(name);
        if name == IN_PLACE && in_place::is_changed(&path)? {
            return Ok(true);
        }
        let Some(written) = self.written(name) else {
            if is_a_video(name) {
                return self.is_another_video(name);
            }
            // An older patcher forgets the launcher, and Steam can have put its own back since.
            let is_official = || Ok::<_, Error>(name == LAUNCHER && launcher::is_official(&hash(&path)?));
            return Ok(self.backup(name).is_file() && path.is_file() && !is_official()?);
        };
        let metadata = match fs::metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            metadata => metadata.at(&path)?,
        };
        if (metadata.len(), modified(&metadata)) == (written.size, written.modified) {
            return Ok(true);
        }
        let hash = if is_a_video(name) { identity(&path)? } else { Some(hash(&path)?) };
        Ok(hash.is_some_and(|hash| written.hashes.contains(&hash)))
    }

    /// The official version of a file: in the game, or in the backup when a translation took its place. An antivirus
    /// can take the launcher away: the backup is then the only one.
    fn official(&self, name: &str) -> Result<PathBuf> {
        let (current, backup) = (self.place(name), self.backup(name));
        // This one has what the official version needs to come back.
        if name == IN_PLACE && in_place::is_changed(&current)? {
            return Ok(current);
        }
        if !self.is_ours(name)? && (current.is_file() || !backup.is_file()) {
            return Ok(current);
        }
        if backup.is_file() { Ok(backup) } else { Err(Error::BackupMissing(backup)) }
    }

    /// Whether the table of `bg.mpk` is the one of the translation, when this one changes it.
    fn is_whole(&self) -> Result<bool> {
        match self.record.as_ref().and_then(|record| record.backgrounds.as_ref()) {
            Some(table) => Ok(in_place::table_of(&self.place(IN_PLACE))?.as_ref() == Some(table)),
            None => Ok(true),
        }
    }

    /// Writes the new files in `new/`, and what changes in `bg.mpk` at its end.
    fn write(&self, patch: &Patch, launcher: Option<&[u8]>, progress: &Progress) -> Result<New> {
        self.bring_back()?;
        let folder = self.folder.join(NEW);
        fs::create_dir_all(&folder).at(&folder)?;
        let problems = RefCell::new(Vec::new());
        let (mut archives, mut large) = (Vec::new(), None);
        for name in patch.archives() {
            if name == IN_PLACE {
                let archive = self.open_to_change()?;
                let changes = patch.changes(&archive, name, &problems);
                large = Some((archive, changes));
            } else {
                archives.push((name, Archive::open(&self.official(name)?)?));
            }
        }
        let sizes = archives.iter().flat_map(|(_, archive)| archive.entries()).map(|entry| entry.size);
        let changed = large.iter().flat_map(|(archive, changes)| {
            changes.keys().filter_map(|&entry| archive.entries().get(entry)).map(|entry| entry.size)
        });
        let total = sizes.chain(changed).sum::<u64>() + patch.added_size();
        let films = self.plan_the_videos(patch, &problems)?;
        self.check_space(total + films.room() + launcher.map_or(0, |launcher| launcher.len() as u64))?;

        progress.stage(PREPARED, 1.0, total + films.steps());
        let mut written = Vec::new();
        for (name, archive) in &mut archives {
            let changes = patch.changes(archive, name, &problems);
            archive.write_with(changes, &folder.join(file_of(name)), progress)?;
            written.push(self.describe(name)?);
        }
        let launcher = launcher.map(|launcher| {
            write_whole(launcher, &folder.join(LAUNCHER))?;
            self.describe(LAUNCHER)
        });
        let launcher = launcher.transpose()?;
        let videos = self.write_the_videos(films, progress)?;
        let addition = large.map(|(mut archive, changes)| {
            let before = toml::to_string(&Before::of(archive.path())?).expect("plain values");
            write_whole(before.as_bytes(), &folder.join(BEFORE))?;
            archive.append(changes, progress)
        });
        let addition = addition.transpose()?;
        let mut report = patch.report.clone();
        report.pictures -= problems.borrow().iter().filter(|problem| problem.kind.is_a_bad_picture()).count();
        report.problems.append(&mut problems.take());
        Ok(New { archives: written, launcher, videos, addition, report })
    }

    /// The official `bg.mpk`, ready to have something at its end.
    fn open_to_change(&self) -> Result<Archive> {
        let path = self.official(IN_PLACE)?;
        in_place::put_back_a_half(&path)?;
        self.separate(&path)?;
        Archive::open_official(&path)
    }

    /// Makes a file of its own from one that has another name somewhere, as in a copy of the game made of hard links:
    /// the change would be in both.
    #[cfg(unix)]
    fn separate(&self, path: &Path) -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        let metadata = fs::metadata(path).at(path)?;
        if metadata.nlink() == 1 {
            return Ok(());
        }
        self.check_space(metadata.len())?;
        let copy = self.folder.join(NEW).join(file_of(IN_PLACE));
        fs::copy(path, &copy).at(&copy)?;
        let file = File::options().write(true).open(&copy).at(&copy)?;
        file.set_modified(metadata.modified().at(path)?).and_then(|()| file.sync_all()).at(&copy)?;
        rename(&copy, path, PATIENCE)
    }

    #[cfg(not(unix))]
    fn separate(&self, _: &Path) -> Result<()> {
        Ok(())
    }

    /// What will tell a file of `new/` from the official one once it is in the game.
    fn describe(&self, name: &str) -> Result<Written> {
        let (path, official) = (self.folder.join(NEW).join(file_of(name)), self.official(name)?);
        let permissions = fs::metadata(&official).at(&official)?.permissions();
        fs::set_permissions(&path, permissions).at(&path)?;
        let metadata = fs::metadata(&path).at(&path)?;
        let mut hashes = self.written(name).map_or_default(|written| written.hashes.clone());
        hashes.extend(if is_a_video(name) { identity(&path)? } else { Some(hash(&path)?) });
        hashes.dedup();
        let (name, size, modified) = (name.to_owned(), metadata.len(), modified(&metadata));
        Ok(Written { name, size, modified, hashes, seals: Vec::new(), is_new: true })
    }

    /// Puts the new files in the game.
    fn replace(&self, record: &Record, addition: Option<Addition>, patch: &Patch) -> Result<()> {
        let folder = self.folder.join(ORIGINAL);
        fs::create_dir_all(&folder).at(&folder)?;
        for file in record.files() {
            if self.official(&file.name)? == self.place(&file.name) {
                if is_a_video(&file.name) { self.back_up_a_video(&file.name)? } else { self.back_up(&file.name)? }
            }
        }
        // Numbers, text and lists always have a TOML form.
        write_whole(toml::to_string(record).expect("plain values").as_bytes(), &self.folder.join(RECORD))?;

        if record.launcher.is_some() {
            patch.write_for_the_launcher(self.game.root(), &record.translation)?;
        } else {
            launcher::clean(self.game.root())?;
        }
        for file in record.files().filter(|file| file.is_new) {
            rename(&self.folder.join(NEW).join(file_of(&file.name)), &self.place(&file.name), PATIENCE)?;
        }
        if let Some(addition) = addition {
            let (path, place) = (addition.path().to_owned(), self.place(IN_PLACE));
            // The record knows what is at the end from now on.
            remove(&self.folder.join(NEW).join(BEFORE))?;
            addition.commit()?;
            if path != place {
                // An older patcher made a copy.
                rename(&path, &place, PATIENCE)?;
                remove(&path)?;
            }
        }
        // Files that only the previous translation changed.
        for name in self.changed()? {
            if record.names().all(|known| known != name) {
                self.put_back(&name)?;
            }
        }
        self.clean()
    }

    /// Keeps the official version of a file. A second name for the same file costs nothing.
    fn back_up(&self, name: &str) -> Result<()> {
        let (current, backup) = (self.place(name), self.backup(name));
        remove(&backup)?;
        if fs::hard_link(&current, &backup).is_ok() {
            return Ok(());
        }
        // Some file systems do not have hard links.
        self.check_space(fs::metadata(&current).at(&current)?.len())?;
        write_whole(File::open(&current).at(&current)?, &backup)
    }

    fn put_all_back(&self) -> Result<()> {
        // One missing file must not keep the others from coming back.
        let mut result = Ok(());
        for name in self.names()? {
            result = result.and(self.put_back(&name));
        }
        result?;
        remove(&self.folder.join(RECORD))?;
        launcher::clean(self.game.root())?;
        self.clean()
    }

    /// Puts back the official version of a file, unless Steam already did.
    fn put_back(&self, name: &str) -> Result<()> {
        let (current, official) = (self.place(name), self.official(name)?);
        if official != current && !(is_a_video(name) && self.has_another_name(name)) {
            rename(&official, &current, PATIENCE)?;
        }
        remove(&self.backup(name))?;
        if name == IN_PLACE { in_place::put_back(&current) } else { Ok(()) }
    }

    /// Takes away what an installation that stopped halfway wrote at the end of `bg.mpk`.
    fn bring_back(&self) -> Result<()> {
        let path = self.folder.join(NEW).join(BEFORE);
        let Ok(before) = fs::read_to_string(&path) else { return Ok(()) };
        if let Ok(before) = toml::from_str::<Before>(&before) {
            before.bring_back(&self.official(IN_PLACE)?)?;
        }
        remove(&path)
    }

    /// Removes the files being written, and the folders that end up empty.
    fn clean(&self) -> Result<()> {
        self.bring_back()?;
        let new = self.folder.join(NEW);
        match fs::remove_dir_all(&new) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error).at(&new),
            _ => {}
        }
        let original = self.folder.join(ORIGINAL);
        for folder in [&self.folder, &original] {
            for file in fs::read_dir(folder).into_iter().flatten().flatten() {
                if file.path().extension().is_some_and(|extension| extension == DRAFT) {
                    remove(&file.path())?;
                }
            }
        }
        self.leave_the_videos();
        // Not empty: there is something left to keep.
        let _ = fs::remove_dir(original);
        let _ = fs::remove_dir(&self.folder);
        Ok(())
    }

    fn check_space(&self, needed: u64) -> Result<()> {
        let needed = needed + MARGIN;
        let path = self.game.root();
        let available = fs4::available_space(path).at(path)?;
        if available < needed {
            return Err(Error::DiskFull { path: path.to_owned(), needed, available });
        }
        Ok(())
    }
}

/// Extension of a file until all of it is on the disk.
const DRAFT: &str = "tmp";
/// How many more times a file is tried, 50 ms apart, when another program holds it.
pub(crate) const PATIENCE: u32 = 40;

/// Writes a file that only takes its name once all of it is on the disk.
pub(crate) fn write_whole(content: impl Read, path: &Path) -> Result<()> {
    write(content, path, PATIENCE)
}

/// The same for the studio, whose window waits meanwhile. It tries again by itself later.
pub(crate) fn write_soon(content: impl Read, path: &Path) -> Result<()> {
    write(content, path, 4)
}

fn write(mut content: impl Read, path: &Path, tries: u32) -> Result<()> {
    let draft = path.with_extension(DRAFT);
    let mut file = File::create(&draft).at(path)?;
    let written = io::copy(&mut content, &mut file).and_then(|_| file.sync_all()).at(path);
    drop(file);
    let result = written.and_then(|()| rename(&draft, path, tries));
    if result.is_err() {
        // What was written of it would keep a full disk full.
        let _ = fs::remove_file(&draft);
    }
    result
}

/// On Windows, a file cannot be replaced while someone reads it: an antivirus, or a window of the studio.
fn rename(from: &Path, to: &Path, tries: u32) -> Result<()> {
    patiently(tries, || fs::rename(from, to)).at(to)
}

/// Tries again for a while what Windows refuses because another program has the file.
pub(crate) fn patiently<T>(tries: u32, act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let mut tries = if cfg!(windows) { tries } else { 0 };
    loop {
        match act() {
            Err(error) if is_held(&error) && tries > 0 => {
                tries -= 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

pub(crate) fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error).at(path),
        _ => Ok(()),
    }
}

fn hash(path: &Path) -> Result<String> {
    File::open(path).and_then(fingerprint).at(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LauncherWords;
    use crate::image::Image;
    use crate::report::{Problem, ProblemKind};
    use crate::testing::{self, Folder, OFFICIAL_LAUNCHER, strings};

    const SCENE: &str = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";
    const SCRIPTS: &str = "STEINS;GATE/USRDIR/script.mpk";
    const PICTURES: &str = "STEINS;GATE/USRDIR/system.mpk";
    const PROGRAM: &str = "STEINS;GATE/Launcher.exe";
    const OURS: Option<&[u8]> = Some(b"the launcher of the patcher");

    struct Bench {
        folder: Folder,
        game: Game,
        translation: Location,
        official: [Vec<u8>; 2],
    }

    impl Bench {
        fn new() -> Self {
            let folder = Folder::temporary();
            let game = testing::game(&folder);
            let translation = testing::translation(&folder, "fr", SCENE);
            let official = [folder.read(SCRIPTS), folder.read(PICTURES)];
            Self { folder, game, translation, official }
        }

        fn install(&self, translation: &Location) -> Result<Report> {
            self.install_with(translation, None)
        }

        fn install_with(&self, translation: &Location, launcher: Option<&[u8]>) -> Result<Report> {
            let info = Info { name: translation.name(), authors: vec!["Okabe".into()], ..Info::default() };
            install(&self.game, translation, &info, launcher, Way::Burned, &Progress::default())
        }

        fn launcher(&self) -> Vec<u8> {
            self.folder.read(PROGRAM)
        }

        /// What an older patcher knows of the record.
        fn forget_the_launcher(&self) {
            let record = self.game.root().join(FOLDER).join(RECORD);
            let text = fs::read_to_string(&record).unwrap();
            fs::write(&record, text.split("[launcher]").next().unwrap()).unwrap();
        }

        fn current(&self) -> [Vec<u8>; 2] {
            [self.folder.read(SCRIPTS), self.folder.read(PICTURES)]
        }

        fn is_translated(&self, name: &str) -> bool {
            matches!(state(&self.game).unwrap(), State::Translated(installed) if installed.translation.name == name)
        }

        fn is_clean(&self) -> bool {
            self.current() == self.official
                && state(&self.game).unwrap() == State::Original
                && !self.game.root().join(FOLDER).exists()
        }
    }

    #[test]
    fn a_file_that_cannot_be_written_leaves_nothing() {
        let folder = Folder::temporary();
        folder.write("text/names.po", "names");
        // Something else has taken its name.
        let path = folder.path.join("text");
        assert!(write_soon(&b"new"[..], &path).is_err());
        assert!(!folder.path.join("text.tmp").exists());
        assert_eq!(folder.read("text/names.po"), b"names");
    }

    #[test]
    fn installs_and_restores() {
        let bench = Bench::new();
        assert!(bench.is_clean());
        let report = bench.install(&bench.translation).unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(bench.is_translated("fr"));
        assert!(!bench.game.root().join(FOLDER).join(NEW).exists());
        let [scripts, pictures] = bench.current();
        assert!(scripts != bench.official[0] && pictures != bench.official[1]);

        let scene = Archive::open(&bench.game.archive("script")).unwrap().read_named("SG00_01.SCX").unwrap();
        let official =
            Archive::open(&bench.game.root().join(FOLDER).join("original/script.mpk")).unwrap().read(0).unwrap();
        assert!(strings(&scene)[0] != strings(&official)[0]);
        assert!(strings(&scene)[2] == strings(&official)[2]);

        // Installing again starts from the official files, not from the translated ones.
        bench.install(&bench.translation).unwrap();
        assert!(bench.current() == [scripts, pictures]);
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
    }

    /// Authors change their texts without changing the number of the version.
    #[test]
    fn remembers_what_was_installed() {
        const TEXTS: &str = "fr/text/story/SG00_01.po";
        let bench = Bench::new();
        let content = |translation: &Location| check(&bench.game, translation, &Progress::default()).unwrap().content;
        let report = bench.install(&bench.translation).unwrap();
        let State::Translated(installed) = state(&bench.game).unwrap() else { panic!("not installed") };
        assert_eq!(installed.source.as_ref(), Some(&bench.translation.path));
        assert_eq!(installed.content.as_ref(), Some(&report.content));
        let file = testing::share(&bench.game, &bench.translation);
        assert_eq!(content(&testing::file_at(&file)), report.content);

        // Only what goes in the game counts.
        let draft =
            SCENE.replace("0", "1").replace("“Who is it?”", "I open the door.").replace("“Qui est là ?”", "J’ouvre.");
        bench.folder.write(TEXTS, format!("# A remark.\n{SCENE}\n#, fuzzy\n{draft}"));
        assert_eq!(content(&bench.translation), report.content);
        bench.folder.write(TEXTS, SCENE.replace("là ?", "là-bas ?"));
        assert_ne!(content(&bench.translation), report.content);
        bench.folder.write(TEXTS, SCENE);
        assert_eq!(content(&bench.translation), report.content);
        bench.folder.write("fr/images/system/SIGN.png", Image::filled(320, 160, [9; 4]).to_png());
        assert_ne!(content(&bench.translation), report.content);

        // The record of the first patchers.
        let record = bench.game.root().join(FOLDER).join(RECORD);
        let text = fs::read_to_string(&record).unwrap();
        let old: Vec<_> =
            text.lines().filter(|line| !line.starts_with("source =") && !line.starts_with("content =")).collect();
        fs::write(&record, old.join("\n")).unwrap();
        let State::Translated(installed) = state(&bench.game).unwrap() else { panic!("not installed") };
        assert_eq!((installed.source, installed.content), (None, None));
    }

    /// The record is text, and the name of a folder can be something else.
    #[cfg(unix)]
    #[test]
    fn installs_from_a_folder_whose_name_is_no_text() {
        use std::os::unix::ffi::OsStrExt;
        let bench = Bench::new();
        let folder = bench.folder.path.join(std::ffi::OsStr::from_bytes(b"fran\xE7ais"));
        fs::rename(&bench.translation.path, &folder).unwrap();
        let report = bench.install(&Location::new(folder)).unwrap();
        let State::Translated(installed) = state(&bench.game).unwrap() else { panic!("not installed") };
        assert_eq!((installed.source, installed.content), (None, Some(report.content)));
    }

    /// The game keeps its texts until someone accepts their translation. It does not have the last one.
    #[test]
    fn counts_what_is_to_review() {
        let bench = Bench::new();
        let scene = format!("#, fuzzy\n{SCENE}\n#, fuzzy\nmsgctxt \"7\"\nmsgid \"Who?\"\nmsgstr \"Qui ?\"\n");
        let translation = testing::translation(&bench.folder, "drafts", &scene);
        let report = check(&bench.game, &translation, &Progress::default()).unwrap();
        assert_eq!((report.coverage().translated, report.to_review), (0, 1));
    }

    /// The header of a PNG is good, and its end is missing: an editor was writing it.
    #[test]
    fn a_damaged_picture_is_told_and_left_out() {
        const WORDS: &str = "msgctxt \"Door\"\nmsgid \"OPEN\"\nmsgstr \"OUVERT\"\n";
        let bench = Bench::new();
        let half = |width: usize, height: usize| {
            let png = Image { width, height, pixels: vec![200; width * height * 4] }.to_png();
            png[..png.len() / 2].to_vec()
        };
        // This one has no words: only a check that reads it to its end can tell.
        bench.folder.write("fr/images/system/TITLE.png", half(4, 2));
        let known =
            |report: Report| (report.problems.iter().map(|problem| problem.file.clone()).collect(), report.pictures);
        let checked = |check: fn(&Game, &Location, &Progress) -> Result<Report>| -> (Vec<String>, usize) {
            known(check(&bench.game, &bench.translation, &Progress::default()).unwrap())
        };
        let title = "images/system/TITLE.png".to_owned();
        assert_eq!(checked(check), (vec![], 1));
        assert_eq!(checked(check_whole), (vec![title.clone()], 0));

        // The words of this one go on the official picture instead.
        bench.folder.write("fr/text/pictures.po", WORDS);
        bench.install(&bench.translation).unwrap();
        let with_the_words = bench.current()[1].clone();
        bench.folder.write("fr/images/system/SIGN.png", half(320, 160));
        let sign = "images/system/SIGN.png".to_owned();
        assert_eq!(checked(check), (vec![sign.clone()], 1));
        assert_eq!(checked(check_whole), (vec![sign.clone(), title.clone()], 0));
        assert_eq!(known(bench.install(&bench.translation).unwrap()), (vec![sign, title], 0));
        assert!(with_the_words != bench.official[1] && with_the_words == bench.current()[1]);
    }

    /// The page of the letters is a picture of the translation: Steam cannot repair it.
    #[test]
    fn a_damaged_sheet_is_a_file_of_the_translation() {
        let bench = Bench::new();
        bench.folder.write("fr/images/system/FONT.png", "half of a page");
        let project = crate::Project::open(&bench.game, bench.translation.path.as_path(), &Progress::default());
        assert!(!matches!(project, Err(Error::BadGameFile { .. })), "{:?}", project.err());
    }

    /// The words of a picture that is replaced are not in the game.
    #[test]
    fn the_words_of_a_replaced_picture_have_no_problem() {
        let bench = Bench::new();
        let words = "OUVERT ".repeat(6);
        bench
            .folder
            .write("fr/text/pictures.po", format!("msgctxt \"Door\"\nmsgid \"OPEN\"\nmsgstr \"{}\"\n", words.trim()));
        let problems = || check(&bench.game, &bench.translation, &Progress::default()).unwrap().problems.len();
        assert_eq!(problems(), 1);
        let png = Image { width: 320, height: 160, pixels: vec![200; 320 * 160 * 4] }.to_png();
        bench.folder.write("fr/images/system/SIGN.png", png);
        assert_eq!(problems(), 0);
    }

    #[test]
    fn another_translation_leaves_nothing_of_the_first() {
        let bench = Bench::new();
        bench.install(&bench.translation).unwrap();
        // This one needs no new letter: the font goes back to the official one.
        let plain = testing::translation(&bench.folder, "en", &SCENE.replace("là ?", "la?"));
        bench.install(&plain).unwrap();
        assert!(bench.is_translated("en"));
        assert!(bench.current()[1] == bench.official[1]);
        assert!(!bench.game.root().join(FOLDER).join("original/system.mpk").exists());
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
    }

    #[test]
    fn a_cancelled_installation_changes_nothing() {
        let bench = Bench::new();
        let progress = Progress::default();
        progress.cancel();
        let result = install(&bench.game, &bench.translation, &Info::default(), None, Way::Burned, &progress);
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(bench.is_clean());
    }

    #[test]
    fn follows_what_steam_does() {
        let bench = Bench::new();
        bench.install(&bench.translation).unwrap();
        // A verification that stopped halfway.
        bench.folder.write(PICTURES, &bench.official[1]);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());

        // A complete verification.
        bench.install(&bench.translation).unwrap();
        bench.folder.write(SCRIPTS, &bench.official[0]);
        bench.folder.write(PICTURES, &bench.official[1]);
        assert!(bench.is_clean());

        // An update of the game: its new files are the official ones from now on.
        bench.install(&bench.translation).unwrap();
        let mut update = bench.official[0].clone();
        update.extend([0; 16]);
        bench.folder.write(SCRIPTS, &update);
        bench.install(&bench.translation).unwrap();
        assert!(bench.is_translated("fr"));
        restore(&bench.game).unwrap();
        assert!(bench.current() == [update, bench.official[1].clone()]);
    }

    #[test]
    fn survives_an_interruption() {
        let bench = Bench::new();
        // Stopped once the backups are made.
        let original = bench.game.root().join(FOLDER).join(ORIGINAL);
        fs::create_dir_all(&original).unwrap();
        fs::hard_link(bench.game.archive("script"), original.join("script.mpk")).unwrap();
        bench.folder.write("STEINS;GATE/SteinsGatePatcher/new/script.mpk", "half");
        bench.folder.write("STEINS;GATE/SteinsGatePatcher/installed.tmp", "half");
        bench.folder.write("STEINS;GATE/SteinsGatePatcher/original/system.tmp", "half");
        assert_eq!(state(&bench.game).unwrap(), State::Incomplete(None));
        bench.install(&bench.translation).unwrap();
        assert!(bench.is_translated("fr"));

        // Stopped between two archives, with a record that already lists the new versions.
        let translated = bench.current();
        restore(&bench.game).unwrap();
        bench.install(&bench.translation).unwrap();
        fs::remove_file(bench.game.archive("script")).unwrap();
        bench.folder.write(SCRIPTS, &bench.official[0]);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install(&bench.translation).unwrap();
        assert!(bench.current() == translated);

        // The record is lost: the backups tell the official files.
        fs::write(bench.game.root().join(FOLDER).join(RECORD), "damaged").unwrap();
        assert_eq!(state(&bench.game).unwrap(), State::Incomplete(None));
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
    }

    #[test]
    fn says_when_the_backup_is_gone() {
        let bench = Bench::new();
        bench.install(&bench.translation).unwrap();
        let translated = bench.current();
        fs::remove_file(bench.game.root().join(FOLDER).join("original/script.mpk")).unwrap();
        assert!(matches!(bench.install(&bench.translation), Err(Error::BackupMissing(_))));
        assert!(bench.current() == translated);
        assert!(matches!(restore(&bench.game), Err(Error::BackupMissing(_))));
        // The other archive is official again.
        assert!(bench.current() == [translated[0].clone(), bench.official[1].clone()]);
    }

    fn with_a_launcher() -> Bench {
        let bench = Bench::new();
        bench.folder.write(PROGRAM, OFFICIAL_LAUNCHER);
        bench
    }

    fn installed(bench: &Bench) -> Installed {
        match state(&bench.game).unwrap() {
            State::Translated(installed) => installed,
            state => panic!("{state:?}"),
        }
    }

    #[test]
    fn the_launcher_takes_the_place_of_the_one_of_the_game() {
        let bench = with_a_launcher();
        bench.folder.write("fr/text/launcher.po", "msgctxt \"play\"\nmsgid \"Play\"\nmsgstr \"Jouer\"\n");
        let report = bench.install_with(&bench.translation, OURS).unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(bench.is_translated("fr"));
        assert_eq!(bench.launcher(), OURS.unwrap());
        assert_eq!(installed(&bench).launcher, Some(fingerprint(OURS.unwrap()).unwrap()));
        let words = LauncherWords::read(bench.game.root()).unwrap();
        assert_eq!((&*words.name, &*words.authors), ("fr", &["Okabe".to_owned()][..]));
        assert_eq!(words.text("play"), Some("Jouer"));
        assert_eq!(words.text("quit"), None);

        // A newer one takes its place, and the official one stays in the backup.
        bench.install_with(&bench.translation, Some(b"a newer one")).unwrap();
        assert_eq!(bench.launcher(), b"a newer one");
        bench.folder.write("STEINS;GATE/SteinsGatePatcher/launcher.log", "It started the game.");
        restore(&bench.game).unwrap();
        assert_eq!(bench.launcher(), OFFICIAL_LAUNCHER);
        assert!(bench.is_clean());

        // A patcher that was built without it puts the official one back.
        bench.install_with(&bench.translation, OURS).unwrap();
        bench.install(&bench.translation).unwrap();
        assert_eq!(bench.launcher(), OFFICIAL_LAUNCHER);
        assert_eq!(installed(&bench).launcher, Some(fingerprint(OFFICIAL_LAUNCHER).unwrap()));
        assert_eq!(LauncherWords::read(bench.game.root()).unwrap(), LauncherWords::default());
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
    }

    /// Its texts can be all that a translation has.
    #[test]
    fn a_translation_of_the_launcher_alone_is_one() {
        let bench = with_a_launcher();
        let translation = testing::translation(&bench.folder, "small", "");
        bench.folder.write("small/text/launcher.po", "msgctxt \"play\"\nmsgid \"Play\"\nmsgstr \"Jouer\"\n");
        bench.install_with(&translation, OURS).unwrap();
        assert!(bench.is_translated("small") && bench.current() == bench.official);
        bench.folder.write(PROGRAM, OFFICIAL_LAUNCHER);
        assert!(bench.is_clean());
    }

    #[test]
    fn a_launcher_that_nobody_knows_stays() {
        let bench = Bench::new();
        // Nothing to say about a game that has none.
        assert!(bench.install_with(&bench.translation, OURS).unwrap().problems.is_empty());
        assert!(!bench.game.root().join(LAUNCHER).exists());
        assert_eq!(installed(&bench).launcher, None);

        bench.folder.write(PROGRAM, "something else");
        let report = bench.install_with(&bench.translation, OURS).unwrap();
        let problem = Problem { file: LAUNCHER.into(), line: 0, kind: ProblemKind::UnknownLauncher };
        assert_eq!(report.problems, [problem]);
        assert_eq!(bench.launcher(), b"something else");
        assert_eq!(installed(&bench).launcher, None);
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.launcher() == b"something else");
    }

    #[test]
    fn follows_what_happens_to_the_launcher() {
        let bench = with_a_launcher();
        bench.install_with(&bench.translation, OURS).unwrap();
        // Steam put its own back.
        bench.folder.write(PROGRAM, OFFICIAL_LAUNCHER);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install_with(&bench.translation, OURS).unwrap();
        assert!(bench.is_translated("fr") && bench.launcher() == OURS.unwrap());

        // An antivirus took ours away: the official one is not lost, whatever comes next.
        fs::remove_file(bench.folder.path.join(PROGRAM)).unwrap();
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install_with(&bench.translation, OURS).unwrap();
        assert!(bench.is_translated("fr") && bench.launcher() == OURS.unwrap());
        fs::remove_file(bench.folder.path.join(PROGRAM)).unwrap();
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.launcher() == OFFICIAL_LAUNCHER);

        // Steam put the archives back, and not the launcher.
        bench.install_with(&bench.translation, OURS).unwrap();
        bench.folder.write(SCRIPTS, &bench.official[0]);
        bench.folder.write(PICTURES, &bench.official[1]);
        assert!(bench.is_clean() && bench.launcher() == OFFICIAL_LAUNCHER);
    }

    /// It only knows the archives.
    #[test]
    fn an_older_patcher_leaves_the_launcher() {
        let bench = with_a_launcher();
        // It installed something else over ours.
        bench.install_with(&bench.translation, OURS).unwrap();
        bench.forget_the_launcher();
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install_with(&bench.translation, OURS).unwrap();
        assert!(bench.is_translated("fr"));

        // It put the archives back, and lost the record.
        bench.folder.write(SCRIPTS, &bench.official[0]);
        bench.folder.write(PICTURES, &bench.official[1]);
        let folder = bench.game.root().join(FOLDER);
        for name in [RECORD, "original/script.mpk", "original/system.mpk"] {
            fs::remove_file(folder.join(name)).unwrap();
        }
        assert!(bench.is_clean() && bench.launcher() == OFFICIAL_LAUNCHER);
    }

    const LARGE: &str = "STEINS;GATE/USRDIR/bg.mpk";
    const COPY: &str = "STEINS;GATE/SteinsGatePatcher/original/bg.mpk";

    /// A translation that also changes a background.
    fn with_a_background() -> (Bench, Vec<u8>) {
        let bench = Bench::new();
        bench.draw(1);
        let official = bench.folder.read(LARGE);
        (bench, official)
    }

    impl Bench {
        fn draw(&self, color: u8) {
            self.folder.write("fr/images/bg/BG00.png", Image::filled(1920, 1080, [color; 4]).to_png());
        }

        /// The color of the background that the game shows.
        fn color(&self) -> u8 {
            let picture = Archive::open(&self.game.archive("bg")).unwrap().read(0).unwrap();
            crate::format::decode(&picture).unwrap().pixels[0]
        }

        /// Makes the copy of an older patcher, from what is in the game.
        fn copy_with(&self, color: u8) {
            let picture = Image::filled(1920, 1080, [color; 4]).to_png();
            let changes = crate::mpk::Changes::from([(0, Box::new(|_| Ok(picture)) as crate::mpk::Change)]);
            let copy = self.folder.path.join("copy.mpk");
            let mut archive = Archive::open(&self.game.archive("bg")).unwrap();
            archive.write_with(changes, &copy, &Progress::default()).unwrap();
            fs::create_dir_all(self.folder.path.join(COPY).parent().unwrap()).unwrap();
            fs::rename(self.folder.path.join(LARGE), self.folder.path.join(COPY)).unwrap();
            fs::rename(copy, self.folder.path.join(LARGE)).unwrap();
        }

        /// What an older patcher does of the record: it knows this copy, and not our table.
        fn know_the_copy(&self) {
            let record = self.game.root().join(FOLDER).join(RECORD);
            let text = fs::read_to_string(&record).unwrap();
            let text: Vec<_> = text.lines().filter(|line| !line.starts_with("backgrounds =")).collect();
            let copy = self.game.archive("bg");
            let metadata = fs::metadata(&copy).unwrap();
            let (size, date, hash) = (metadata.len(), modified(&metadata), hash(&copy).unwrap());
            let copy =
                format!("[[archives]]\nname = \"bg\"\nsize = {size}\nmodified = {date}\nhashes = [\"{hash}\"]\n");
            fs::write(&record, format!("{}\n{copy}", text.join("\n"))).unwrap();
        }
    }

    #[test]
    fn the_backgrounds_change_where_they_are() {
        let (bench, official) = with_a_background();
        let stamps = official_stamps(&bench.game).unwrap();
        for color in [1, 2, 3, 3, 4] {
            bench.draw(color);
            let report = bench.install(&bench.translation).unwrap();
            assert!(report.problems.is_empty(), "{:?}", report.problems);
            assert!(bench.is_translated("fr"));
            assert_eq!(bench.color(), color);
            assert!(!bench.folder.path.join(COPY).exists());
            assert!(official_stamps(&bench.game).unwrap() == stamps, "a check says the same thing");
            assert!(open_official(&bench.game, "bg").unwrap().read(0).unwrap() == official[0x800..]);
        }
        // Another translation leaves them alone.
        let other = testing::translation(&bench.folder, "en", SCENE);
        bench.install(&other).unwrap();
        assert!(bench.is_translated("en") && bench.folder.read(LARGE) == official);
        bench.install(&bench.translation).unwrap();
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
    }

    #[test]
    fn an_interruption_leaves_the_backgrounds_as_they_were() {
        let (bench, official) = with_a_background();
        let stop_while_writing = || {
            let path = bench.game.archive("bg");
            let before = toml::to_string(&Before::of(&path).unwrap()).unwrap();
            bench.folder.write("STEINS;GATE/SteinsGatePatcher/new/bg.toml", before);
            let mut bytes = fs::read(&path).unwrap();
            bytes.extend([5; 9000]);
            fs::write(&path, bytes).unwrap();
        };
        stop_while_writing();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
        // The next installation comes before anyone looks.
        stop_while_writing();
        bench.install(&bench.translation).unwrap();
        assert!(bench.is_translated("fr") && bench.color() == 1);
        stop_while_writing();
        assert!(bench.is_translated("fr") && bench.color() == 1);
        stop_while_writing();
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
    }

    #[test]
    fn follows_what_steam_does_to_the_backgrounds() {
        let (bench, official) = with_a_background();
        // It put this one back, and not the others.
        bench.install(&bench.translation).unwrap();
        bench.folder.write(LARGE, &official);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install(&bench.translation).unwrap();
        assert!(bench.is_translated("fr") && bench.color() == 1);

        // All of them, without what is after the end of this one.
        let mut bytes = bench.folder.read(LARGE);
        bytes[..official.len()].copy_from_slice(&official);
        bench.folder.write(LARGE, bytes);
        bench.folder.write(SCRIPTS, &bench.official[0]);
        bench.folder.write(PICTURES, &bench.official[1]);
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);

        // The others, and not this one.
        bench.install(&bench.translation).unwrap();
        bench.folder.write(SCRIPTS, &bench.official[0]);
        bench.folder.write(PICTURES, &bench.official[1]);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
    }

    /// The first patchers wrote a copy of the archive, and kept the official one.
    #[test]
    fn takes_the_place_of_the_copy_of_an_older_patcher() {
        let (bench, official) = with_a_background();
        let old = |color| {
            bench.install(&testing::translation(&bench.folder, "en", SCENE)).unwrap();
            bench.copy_with(color);
            bench.know_the_copy();
            assert!(bench.is_translated("en") && bench.color() == color);
        };
        old(8);
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
        old(8);
        let copy = bench.folder.read(LARGE);
        bench.install(&bench.translation).unwrap();
        assert!(bench.is_translated("fr") && bench.color() == 1);
        assert!(!bench.folder.path.join(COPY).exists());

        // Stopped before the official file, which has the new content, took the place of the copy.
        fs::rename(bench.folder.path.join(LARGE), bench.folder.path.join(COPY)).unwrap();
        bench.folder.write(LARGE, copy);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
    }

    /// It does not know what is at the end of the archive.
    #[test]
    fn an_older_patcher_leaves_the_backgrounds() {
        let (bench, official) = with_a_background();
        // It restored the game.
        bench.install(&bench.translation).unwrap();
        bench.folder.write(SCRIPTS, &bench.official[0]);
        bench.folder.write(PICTURES, &bench.official[1]);
        fs::remove_dir_all(bench.game.root().join(FOLDER)).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);

        // It took our file for the official one.
        bench.install(&bench.translation).unwrap();
        bench.copy_with(8);
        bench.know_the_copy();
        assert!(bench.is_translated("fr") && bench.color() == 8);
        bench.install(&bench.translation).unwrap();
        assert!(bench.is_translated("fr") && bench.color() == 1);
        bench.copy_with(8);
        bench.know_the_copy();
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official);
    }

    /// A copy of the game can be made of second names for the same files.
    #[cfg(unix)]
    #[test]
    fn another_name_of_the_backgrounds_keeps_them() {
        let (bench, official) = with_a_background();
        let date = || modified(&fs::metadata(bench.game.archive("bg")).unwrap());
        let before = date();
        fs::hard_link(bench.game.archive("bg"), bench.folder.path.join("copy.mpk")).unwrap();
        bench.install(&bench.translation).unwrap();
        assert!(bench.color() == 1 && bench.folder.read("copy.mpk") == official);
        restore(&bench.game).unwrap();
        assert!(bench.is_clean() && bench.folder.read(LARGE) == official && date() == before);
    }

    /// The launcher has the letters of Europe. The others come from the translation.
    #[test]
    fn a_translation_brings_the_letters_that_the_launcher_lacks() {
        let font = include_bytes!("../../launcher/assets/fonts/other-text.ttf");
        let bench = with_a_launcher();
        let own = bench.game.root().join(FOLDER).join("launcher-font");
        let play = |text: &str| format!("msgctxt \"play\"\nmsgid \"Play\"\nmsgstr \"{text}\"\n");
        bench.folder.write("fr/font/a.ttf", font);
        for (text, needs_it) in [("Играть", false), ("เล่น", true), ("Chơi", false)] {
            bench.folder.write("fr/text/launcher.po", play(text));
            bench.install_with(&bench.translation, OURS).unwrap();
            assert_eq!(own.exists(), needs_it, "{text}");
        }
    }
}
