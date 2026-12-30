//! The videos of the game that get the lines of a translation in their pictures.
//!
//! They are gigabytes: they are told from the official ones by their headers, which have the size of each picture, and
//! one whose lines are already there stays as it is.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{NEW, ORIGINAL, PATIENCE, Workspace, Written, remove, rename};
use crate::bink;
use crate::captions::fingerprint;
use crate::error::{At, Error, Result};
use crate::game::Game;
use crate::patch::Patch;
use crate::progress::Progress;
use crate::report::{Problem, ProblemKind};
use crate::videos::{Burn, Film, Mistake, Video, write_films};

/// A video is called by its path from this folder of the game.
const FOLDER: &str = "USRDIR";
/// Where the videos are in it, in any case.
pub(crate) const MOVIES: &str = "movie";
const EXTENSION: &str = "bk2";

/// The videos to write, and those that stay.
#[derive(Default)]
pub(super) struct Films<'p> {
    films: Vec<Film<'p>>,
    names: Vec<String>,
    kept: Vec<Written>,
}

impl Films<'_> {
    /// What they take on the disk.
    pub fn room(&self) -> u64 {
        self.films.iter().map(Film::room).sum()
    }

    pub fn steps(&self) -> u64 {
        self.films.iter().map(Film::steps).sum()
    }
}

/// Finds the official files of the videos.
pub(crate) struct Originals<'g>(Workspace<'g>);

impl<'g> Originals<'g> {
    pub fn of(game: &'g Game) -> Self {
        Self(Workspace::open(game))
    }

    /// The name of a video from its path in the game, and its official file. Nothing if this one is lost.
    pub fn find(&self, path: &Path) -> Option<(String, PathBuf)> {
        let inside = path.strip_prefix(self.0.game.root().join(FOLDER)).ok()?;
        let parts: Option<Vec<_>> = inside.iter().map(|part| part.to_str()).collect();
        let name = parts?.join("/");
        let official = self.0.official(&name).ok()?;
        Some((name, official))
    }
}

/// Whether this is the name of a video, and not of an archive.
pub(super) fn is_a_video(name: &str) -> bool {
    name.contains('/')
}

/// What tells a video from another one. Nothing if it is not one.
pub(super) fn identity(path: &Path) -> Result<Option<String>> {
    let head = match bink::open(path) {
        Err(Error::BadGameFile { .. }) => return Ok(None),
        video => video?.head(),
    };
    head.and_then(|head| Ok(Some(fingerprint(&head[..])?))).map_err(|fault| fault.of(path))
}

impl Workspace<'_> {
    /// Where a video is in the game.
    pub(super) fn place_of_a_video(&self, name: &str) -> PathBuf {
        self.game.root().join(FOLDER).join(name)
    }

    /// Names of the videos in `original/`.
    pub(super) fn official_videos(&self) -> Vec<String> {
        let root = self.folder.join(ORIGINAL);
        let inside = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut names = Vec::new();
        for file in inside(&root).flat_map(|movies| inside(&movies)).flat_map(|quality| inside(&quality)) {
            let is_a_video = file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION));
            let parts = file.strip_prefix(&root).map_or_default(|name| name.iter().map(|part| part.to_str()).collect());
            let parts: Option<Vec<_>> = parts;
            names.extend(parts.filter(|_| is_a_video).map(|parts| parts.join("/")));
        }
        names
    }

    /// Whether the video in the game is not the official one, when nothing else than the official one tells it.
    pub(super) fn is_another_video(&self, name: &str) -> Result<bool> {
        let (path, backup) = (self.place(name), self.backup(name));
        Ok(backup.is_file() && path.is_file() && identity(&path)? != identity(&backup)?)
    }

    /// Looks at what there is to do for the lines that go in the videos.
    pub(super) fn plan_the_videos<'p>(&self, patch: &'p Patch, problems: &RefCell<Vec<Problem>>) -> Result<Films<'p>> {
        // Lines would go above those of another translation.
        for written in self.record.iter().flat_map(|record| &record.videos) {
            self.official(&written.name)?;
        }
        let mut all = Films::default();
        for (movie, show) in patch.videos() {
            for file in movie.files() {
                let written = self.written(&file.name).filter(|written| !written.seals.is_empty());
                let written = if self.is_ours(&file.name)? { written } else { None };
                let former = written.map(|written| (self.place(&file.name), written.seals.clone()));
                let to = self.folder.join(NEW).join(&file.name);
                match Film::plan(Burn { from: file.path.clone(), to, show, former }) {
                    Ok(film) if !film.has_lines() => {}
                    Ok(film) if film.is_former() => all.kept.extend(written.cloned()),
                    Ok(film) => {
                        all.films.push(film);
                        all.names.push(file.name.clone());
                    }
                    // The other videos can have their lines.
                    Err(Error::BadGameFile { .. }) => {
                        let kind = ProblemKind::Video(Mistake::NoVideo);
                        problems.borrow_mut().push(Problem { file: Video::path_of(movie.name), line: 0, kind });
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(all)
    }

    /// Writes the videos in `new/`.
    pub(super) fn write_the_videos(&self, all: Films, progress: &Progress) -> Result<Vec<Written>> {
        let Films { films, names, kept: mut written } = all;
        for name in &names {
            let folder = self.folder.join(NEW).join(name).with_file_name("");
            fs::create_dir_all(&folder).at(&folder)?;
        }
        write_films(&films, progress)?;
        for (film, name) in films.iter().zip(&names) {
            written.push(Written { seals: film.seals(), ..self.describe(name)? });
        }
        Ok(written)
    }

    /// Keeps the official version of a video. Without a second name for the same file, the game misses it until the new
    /// one comes: a copy would take gigabytes.
    pub(super) fn back_up_a_video(&self, name: &str) -> Result<()> {
        let (current, backup) = (self.place(name), self.backup(name));
        let folder = backup.with_file_name("");
        fs::create_dir_all(&folder).at(&folder)?;
        remove(&backup)?;
        if fs::hard_link(&current, &backup).is_ok() { Ok(()) } else { rename(&current, &backup, PATIENCE) }
    }

    /// Whether the game has this video under another name. The case of the names is not the same in each language of the
    /// game, and Steam only puts away the files that it knows.
    pub(super) fn has_another_name(&self, name: &str) -> bool {
        let path = self.place(name);
        let is_it = |file: &Path| {
            file != path
                && file.file_name().zip(path.file_name()).is_some_and(|(one, other)| one.eq_ignore_ascii_case(other))
        };
        let files = fs::read_dir(path.with_file_name("")).into_iter().flatten().flatten();
        !path.is_file() && files.map(|file| file.path()).any(|file| is_it(&file))
    }

    /// Removes the folders of the official videos that are empty.
    pub(super) fn leave_the_videos(&self) {
        let inside = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        for movies in inside(&self.folder.join(ORIGINAL)).filter(|path| path.is_dir()) {
            inside(&movies).chain([movies]).for_each(|folder| _ = remove_if_empty(&folder));
        }
    }
}

fn remove_if_empty(folder: &Path) -> io::Result<()> {
    if folder.is_dir() { fs::remove_dir(folder) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::super::{FOLDER as OURS, Installed, RECORD, State, install, restore, state};
    use super::*;
    use crate::bink::Film as Reader;
    use crate::movies::{Movie, Quality};
    use crate::report::Report;
    use crate::testing::{self, Folder};
    use crate::translation::{Info, Location};
    use crate::videos::Way;

    /// A white square in the middle, during the first second.
    const LINE: &str = "[[line]]\nfrom = 0\nto = 1\n[[line.draw]]\nshape = \"rect\"\nat = [800, 400]\n\
        size = [320, 280]\ncolor = \"#fff\"\n";
    const VIDEOS: [&str; 4] =
        ["1280x720/imv005.bk2", "1280x720/prologue01.bk2", "1920x1080/imv005.bk2", "1920x1080/prologue01.bk2"];
    /// Those of `prologue01`.
    const WRITTEN: [usize; 2] = [1, 3];

    struct Bench {
        folder: Folder,
        game: Game,
        translation: Location,
        official: Vec<Vec<u8>>,
        archives: Vec<Vec<u8>>,
    }

    impl Bench {
        fn new() -> Self {
            let folder = Folder::temporary();
            let game = testing::game_with_videos(&folder);
            let translation = testing::translation(&folder, "fr", "");
            folder.write("STEINS;GATE/USRDIR/se.mpk", testing::archive(&[("SE0.OGG", b"a sound")]));
            folder.write("fr/videos/prologue01.toml", LINE);
            let mut bench = Self { folder, game, translation, official: Vec::new(), archives: Vec::new() };
            (bench.official, bench.archives) = (bench.videos(), bench.archives());
            bench
        }

        fn videos(&self) -> Vec<Vec<u8>> {
            VIDEOS.map(|name| self.folder.read(&format!("STEINS;GATE/USRDIR/movie/{name}"))).to_vec()
        }

        fn write(&self, video: usize, data: &[u8]) {
            let path = format!("STEINS;GATE/USRDIR/movie/{}", VIDEOS[video]);
            // Steam writes another file.
            fs::remove_file(self.folder.path.join(&path)).unwrap();
            self.folder.write(&path, data);
        }

        fn archives(&self) -> Vec<Vec<u8>> {
            ["script", "bg", "se", "system"].map(|name| fs::read(self.game.archive(name)).unwrap()).to_vec()
        }

        fn install(&self, way: Way) -> Result<Report> {
            install(&self.game, &self.translation, &Info::default(), None, way, &Progress::default())
        }

        fn installed(&self) -> Installed {
            match state(&self.game).unwrap() {
                State::Translated(installed) => installed,
                state => panic!("{state:?}"),
            }
        }

        /// Which videos are not the official ones.
        fn changed(&self) -> Vec<usize> {
            let videos = self.videos().into_iter().zip(&self.official).enumerate();
            videos.filter(|(_, (video, official))| video != *official).map(|(number, _)| number).collect()
        }

        fn ours(&self) -> PathBuf {
            self.game.root().join(OURS)
        }

        fn is_clean(&self) -> bool {
            state(&self.game).unwrap() == State::Original
                && self.changed().is_empty()
                && self.archives() == self.archives
                && !self.ours().exists()
        }

        /// The light in the middle of a picture of `prologue01`, in the game and for the studio.
        fn lights(&self, picture: usize) -> [u8; 2] {
            let movies = Movie::all(&self.game);
            let movie = movies.iter().find(|movie| movie.name == "prologue01").unwrap();
            let own = self.game.root().join("USRDIR/movie").join(VIDEOS[3]);
            [Reader::open(&own), movie.film(Quality::High)].map(|film| {
                let image = film.unwrap().image(picture).unwrap();
                image.row(image.height / 2)[image.width / 2][1]
            })
        }
    }

    #[test]
    fn the_lines_get_in_the_videos_and_out() {
        let bench = Bench::new();
        let report = bench.install(Way::Burned).unwrap();
        assert_eq!((report.lines, report.problems), (1, vec![]));
        assert_eq!(bench.installed().way, Some(Way::Burned));
        // Both qualities have the line, and nothing else changes.
        assert_eq!(bench.changed(), WRITTEN);
        assert!(bench.archives() == bench.archives && !bench.ours().join(NEW).exists());
        let [[own, official], [after, same]] = [10, 40].map(|picture| bench.lights(picture));
        assert!(own > 250 && official < 100 && after.abs_diff(same) <= 2, "{own} {official} {after} {same}");

        // Nothing to do: the files are the same ones.
        let date = |number: usize| {
            let path = bench.game.root().join("USRDIR/movie").join(VIDEOS[number]);
            fs::metadata(path).unwrap().modified().unwrap()
        };
        let (videos, dates) = (bench.videos(), WRITTEN.map(date));
        bench.install(Way::Burned).unwrap();
        assert!(bench.videos() == videos && WRITTEN.map(date) == dates);
        assert_eq!(bench.installed().way, Some(Way::Burned));

        // Another line, from the official video.
        bench.folder.write("fr/videos/prologue01.toml", LINE.replace("to = 1", "to = 0.5"));
        bench.install(Way::Burned).unwrap();
        let [[own, _], [after, same]] = [10, 20].map(|picture| bench.lights(picture));
        assert!(own > 250 && after.abs_diff(same) <= 2, "{own} {after} {same}");

        // The line went away, and another video has one.
        fs::rename(
            bench.folder.path.join("fr/videos/prologue01.toml"),
            bench.folder.path.join("fr/videos/imv005.toml"),
        )
        .unwrap();
        bench.install(Way::Burned).unwrap();
        assert_eq!(bench.changed(), [0, 2]);
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
    }

    #[test]
    fn the_way_can_change() {
        let bench = Bench::new();
        bench.install(Way::Burned).unwrap();
        bench.install(Way::Shown).unwrap();
        assert_eq!(bench.installed().way, Some(Way::Shown));
        assert!(bench.changed().is_empty() && bench.archives() != bench.archives);
        assert!(!bench.ours().join("original/movie").exists());
        bench.install(Way::Burned).unwrap();
        assert_eq!(bench.installed().way, Some(Way::Burned));
        assert_eq!(bench.changed(), WRITTEN);
        assert!(bench.archives() == bench.archives);
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());
        // A line that ends before it starts is not one.
        bench.folder.write("fr/videos/prologue01.toml", LINE.replace("to = 1", "to = 0"));
        bench.install(Way::Burned).unwrap();
        assert!(bench.changed().is_empty());
    }

    #[test]
    fn follows_what_steam_does_to_the_videos() {
        let bench = Bench::new();
        bench.install(Way::Burned).unwrap();
        // A verification that stopped halfway.
        bench.write(1, &bench.official[1]);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install(Way::Burned).unwrap();
        assert_eq!((bench.installed().way, bench.changed()), (Some(Way::Burned), WRITTEN.to_vec()));
        // A complete one.
        WRITTEN.into_iter().for_each(|number| bench.write(number, &bench.official[number]));
        assert!(bench.is_clean());

        // Another version of the video, which becomes the official one.
        bench.install(Way::Burned).unwrap();
        bench.write(3, &bench.official[2]);
        restore(&bench.game).unwrap();
        assert_eq!(state(&bench.game).unwrap(), State::Original);
        assert!(bench.videos()[3] == bench.official[2] && bench.videos()[1] == bench.official[1]);
        assert!(!bench.ours().exists());
    }

    /// The names of the files are not the same in each language of the game, and Steam puts away those that it knows.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_video_with_another_name_is_not_there_twice() {
        let bench = Bench::new();
        bench.install(Way::Burned).unwrap();
        let folder = bench.game.root().join("USRDIR/movie/1920x1080");
        fs::remove_file(folder.join("prologue01.bk2")).unwrap();
        fs::write(folder.join("PROLOGUE01.bk2"), &bench.official[3]).unwrap();
        restore(&bench.game).unwrap();
        assert!(!folder.join("prologue01.bk2").exists() && !bench.ours().exists());
        assert!(fs::read(folder.join("PROLOGUE01.bk2")).unwrap() == bench.official[3]);
        assert!(bench.folder.read("STEINS;GATE/USRDIR/movie/1280x720/prologue01.bk2") == bench.official[1]);
    }

    #[test]
    fn an_interruption_loses_no_video() {
        let bench = Bench::new();
        let (game, backup) = (bench.game.root().join("USRDIR/movie"), bench.ours().join("original/movie"));
        // Stopped once the official ones are kept: one has two names, and the other one left the game.
        fs::create_dir_all(backup.join("1280x720")).unwrap();
        fs::create_dir_all(backup.join("1920x1080")).unwrap();
        fs::hard_link(game.join(VIDEOS[1]), backup.join(VIDEOS[1])).unwrap();
        fs::rename(game.join(VIDEOS[3]), backup.join(VIDEOS[3])).unwrap();
        bench.folder.write(&format!("STEINS;GATE/SteinsGatePatcher/new/movie/{}", VIDEOS[1]), "half");
        assert!(bench.is_clean());

        // Stopped between two videos, with a record that has both.
        bench.install(Way::Burned).unwrap();
        bench.write(3, &bench.official[3]);
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        restore(&bench.game).unwrap();
        assert!(bench.is_clean());

        // The record is lost: the official videos still tell which ones are ours.
        bench.install(Way::Burned).unwrap();
        fs::write(bench.ours().join(RECORD), "damaged").unwrap();
        assert!(bench.is_clean());
    }

    /// It only knows the archives.
    #[test]
    fn an_older_patcher_leaves_the_videos() {
        let bench = Bench::new();
        let scene = "msgctxt \"0\"\nmsgid \"“Who is it?”\"\nmsgstr \"“Qui est là ?”\"\n";
        bench.folder.write("fr/text/story/SG00_01.po", scene);
        let forget = || {
            let record = bench.ours().join(RECORD);
            let text = fs::read_to_string(&record).unwrap();
            fs::write(&record, text.split("[[videos]]").next().unwrap()).unwrap();
        };
        // It installed something else over ours.
        bench.install(Way::Burned).unwrap();
        forget();
        assert!(matches!(state(&bench.game).unwrap(), State::Incomplete(Some(_))));
        bench.install(Way::Burned).unwrap();
        assert_eq!((bench.installed().way, bench.changed()), (Some(Way::Burned), WRITTEN.to_vec()));

        // It put the archives back, and lost the record.
        for (name, archive) in ["script", "bg", "se", "system"].into_iter().zip(&bench.archives) {
            fs::write(bench.game.archive(name), archive).unwrap();
            remove(&bench.ours().join(ORIGINAL).join(format!("{name}.mpk"))).unwrap();
        }
        fs::remove_file(bench.ours().join(RECORD)).unwrap();
        assert_eq!(bench.changed(), WRITTEN);
        assert!(bench.is_clean());
    }

    #[test]
    fn a_lost_video_stops_the_installation() {
        let bench = Bench::new();
        bench.install(Way::Burned).unwrap();
        let videos = bench.videos();
        fs::remove_file(bench.ours().join("original/movie").join(VIDEOS[3])).unwrap();
        // The lines would go above those that are there.
        bench.folder.write("fr/videos/prologue01.toml", LINE.replace("to = 1", "to = 2"));
        assert!(matches!(bench.install(Way::Burned), Err(Error::BackupMissing(_))));
        assert!(bench.videos() == videos);
        assert!(matches!(restore(&bench.game), Err(Error::BackupMissing(_))));
        assert_eq!(bench.changed(), [3]);
    }

    #[test]
    fn a_damaged_video_leaves_the_others_their_lines() {
        let bench = Bench::new();
        bench.write(3, b"KB2j, and then nothing");
        bench.folder.write("fr/videos/imv005.toml", LINE);
        let report = bench.install(Way::Burned).unwrap();
        let problem =
            Problem { file: "videos/prologue01.toml".into(), line: 0, kind: ProblemKind::Video(Mistake::NoVideo) };
        assert_eq!(report.problems, [problem]);
        assert_eq!(bench.videos()[3], b"KB2j, and then nothing");
        assert_eq!(bench.changed(), [0, 1, 2, 3]);
        assert!(matches!(state(&bench.game).unwrap(), State::Translated(_)));
    }
}
