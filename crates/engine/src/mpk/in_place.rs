//! Changes an archive where it is, when a copy of it would take more than a gigabyte.
//!
//! The new content goes after the end of the official file, where the game does not look. The table at the start of the
//! file then changes to lead there. What it was comes last:
//!
//! ```text
//! [new table][content of the official file][new content][start of the official file][what tells it]
//! ```
//!
//! The end is on the disk before the start changes, and stays until the start is official again. Whatever the moment
//! the operation stops, the official file can come back.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Archive, Changes, ENTRY, Entry, HEADER, align, entries_of, file_name, put, read_head, u64_at};
use crate::captions::fingerprint;
use crate::error::{At, Error, Result};
use crate::install::{PATIENCE, patiently};
use crate::progress::Progress;
use crate::snapshot::{Stamp, modified};

const MARK: [u8; 16] = *b"SteinsGatePatch\n";
/// A SHA-256 in letters.
const HASH: usize = 64;
/// Length of what tells the start of the official file: its length, the size and the date of the file, the SHA-256 of
/// the new table, that of all this with the official table, and the mark.
const TOLD: usize = 3 * 8 + 2 * HASH + MARK.len();

/// What the end of an archive says of the official file.
#[derive(Debug)]
struct Origin {
    size: u64,
    modified: u64,
    /// The official table, as stored.
    head: Vec<u8>,
    /// Where the start of the official file is now: this table, and sometimes the pictures that come after it.
    start: Range<u64>,
    /// SHA-256 of the table that took its place.
    table: String,
}

impl Origin {
    /// Nothing if the file is the official one.
    fn read(mut file: &File, path: &Path) -> Result<Option<Self>> {
        let length = file.metadata().at(path)?.len();
        let Some(end) = length.checked_sub(TOLD as u64) else { return Ok(None) };
        let mut told = [0; TOLD];
        file.seek(SeekFrom::Start(end)).and_then(|_| file.read_exact(&mut told)).at(path)?;
        if !told.ends_with(&MARK) {
            return Ok(None);
        }
        let damaged = || Error::game_file(&file_name(path), "the official table is damaged");
        let at = end.checked_sub(u64_at(&told, 0)).ok_or_else(damaged)?;
        file.seek(SeekFrom::Start(at)).at(path)?;
        let head = read_head(file, end - at, path).map_err(|_| damaged())?;
        let (told, sum) = told[..TOLD - MARK.len()].split_at(TOLD - MARK.len() - HASH);
        if fingerprint(head.chain(told)).at(path)?.as_bytes() != sum {
            return Err(damaged());
        }
        let table = String::from_utf8_lossy(&told[24..]).into_owned();
        Ok(Some(Self { size: u64_at(told, 8), modified: u64_at(told, 16), head, start: at..end, table }))
    }

    /// What comes after the start of the official file.
    fn told(&self) -> Vec<u8> {
        let numbers = [self.start.end - self.start.start, self.size, self.modified];
        let mut told: Vec<_> = numbers.into_iter().flat_map(u64::to_le_bytes).chain(self.table.bytes()).collect();
        let sum = fingerprint(self.head.chain(&told[..])).expect("a list can be read");
        told.extend(sum.bytes().chain(MARK));
        told
    }

    /// Reads the start of the official file.
    fn read_start(&self, mut file: &File) -> std::io::Result<Vec<u8>> {
        let mut start = vec![0; (self.start.end - self.start.start) as usize];
        file.seek(SeekFrom::Start(self.start.start))?;
        file.read_exact(&mut start)?;
        Ok(start)
    }

    fn put_back(&self, mut file: &File, path: &Path) -> Result<()> {
        let start = self.read_start(file).at(path)?;
        file.seek(SeekFrom::Start(0)).and_then(|_| file.write_all(&start)).at(path)?;
        // The end goes once nothing needs it any more.
        file.sync_all().at(path)?;
        cut(file, self.size, self.modified).at(path)
    }
}

fn cut(file: &File, size: u64, modified: u64) -> std::io::Result<()> {
    file.set_len(size)?;
    file.set_modified(UNIX_EPOCH + Duration::from_millis(modified))?;
    file.sync_all()
}

fn open_to_write(path: &Path) -> Result<File> {
    patiently(PATIENCE, || OpenOptions::new().read(true).write(true).open(path)).at(path)
}

fn origin_of(path: &Path) -> Result<Option<Origin>> {
    match File::open(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        file => Origin::read(&file.at(path)?, path),
    }
}

/// Whether the patcher changed this archive where it is.
pub fn is_changed(path: &Path) -> Result<bool> {
    Ok(origin_of(path)?.is_some())
}

/// Size and date of the official file.
pub fn official_stamp(path: &Path) -> Result<Stamp> {
    Ok(origin_of(path)?.map_or_else(|| crate::snapshot::stamp(path), |origin| Some((origin.size, origin.modified))))
}

/// SHA-256 of the table of an archive. Nothing if it cannot be read, as when its writing stopped halfway.
pub fn table_of(path: &Path) -> Result<Option<String>> {
    match Archive::open(path) {
        Err(Error::BadGameFile { .. }) => Ok(None),
        archive => Ok(Some(fingerprint(&archive?.head[..]).at(path)?)),
    }
}

/// Makes the official file of what the patcher changed.
pub fn put_back(path: &Path) -> Result<()> {
    match origin_of(path)? {
        Some(origin) => origin.put_back(&open_to_write(path)?, path),
        None => Ok(()),
    }
}

/// The same, unless the new table is there as it was written.
pub fn put_back_a_half(path: &Path) -> Result<()> {
    match origin_of(path)? {
        Some(origin) if table_of(path)?.as_ref() != Some(&origin.table) => put_back(path),
        _ => Ok(()),
    }
}

/// Cuts an end that nothing leads to: Steam can put the official table back, and leave what comes after the file.
pub fn cut_a_useless_end(path: &Path) -> Result<()> {
    match origin_of(path)? {
        Some(origin) if table_of(path)? == Some(fingerprint(&origin.head[..]).at(path)?) => put_back(path),
        _ => Ok(()),
    }
}

/// An archive before something is added to its end.
#[derive(Debug, Serialize, Deserialize)]
pub struct Before {
    size: u64,
    modified: u64,
    table: Option<String>,
}

impl Before {
    pub fn of(path: &Path) -> Result<Self> {
        let metadata = std::fs::metadata(path).at(path)?;
        Ok(Self { size: metadata.len(), modified: modified(&metadata), table: table_of(path)? })
    }

    /// Takes away what was added since, unless Steam replaced the file.
    pub fn bring_back(&self, path: &Path) -> Result<()> {
        if !path.is_file() || table_of(path)? != self.table {
            return Ok(());
        }
        let file = open_to_write(path)?;
        let size = file.metadata().at(path)?.len();
        cut(&file, self.size.min(size), self.modified).at(path)
    }
}

/// Where the new content can go: where the content of a former translation is not, then at the end.
struct Room {
    free: Range<u64>,
    end: u64,
    is_at_the_end: bool,
}

impl Room {
    fn place(&mut self, size: usize) -> u64 {
        let size = align(size as u64);
        if self.free.start + size <= self.free.end {
            self.free.start += size;
            return self.free.start - size;
        }
        self.is_at_the_end = true;
        self.end += size;
        self.end - size
    }

    /// The same for what ends the file.
    fn place_the_last(&mut self, size: usize) -> u64 {
        if self.is_at_the_end {
            self.free = 0..0;
        }
        self.place(size)
    }
}

/// New content at the end of an archive, that nothing leads to yet.
#[derive(Debug)]
pub struct Addition {
    path: PathBuf,
    file: File,
    table: Vec<u8>,
    size: u64,
}

impl Addition {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// SHA-256 of the new table.
    pub fn table(&self) -> String {
        fingerprint(&self.table[..]).expect("a list can be read")
    }

    /// The archive leads to its new content from now on.
    pub fn commit(mut self) -> Result<()> {
        let mut write = || {
            self.file.seek(SeekFrom::Start(0))?;
            self.file.write_all(&self.table)?;
            self.file.sync_all()?;
            // What a former translation had after that.
            self.file.set_len(self.size)?;
            self.file.sync_all()
        };
        write().at(&self.path)
    }
}

impl Archive {
    /// The official archive, whether the patcher changed it where it is or not.
    pub fn open_official(path: &Path) -> Result<Self> {
        let file = File::open(path).at(path)?;
        let Some(origin) = Origin::read(&file, path)? else { return Self::open(path) };
        let mut entries = entries_of(&origin.head, origin.size, path)?;
        let is_covered = |entry: &&mut Entry| entry.offset < origin.start.end - origin.start.start;
        entries.iter_mut().filter(is_covered).for_each(|entry| entry.offset += origin.start.start);
        Ok(Self { path: path.to_owned(), file, head: origin.head, entries })
    }

    /// Writes the new content of some entries at the end of the file. This archive is the official one, and
    /// `put_back_a_half` was called before it was opened. Counts the bytes of the new content in `progress`.
    pub fn append(&mut self, changes: Changes, progress: &Progress) -> Result<Addition> {
        let path = self.path.clone();
        let mut file = open_to_write(&path)?;
        let length = file.metadata().at(&path)?.len();
        let origin = Origin::read(&file, &path)?;
        let (size, date) = match &origin {
            Some(origin) => (origin.size, origin.modified),
            None => (length, modified(&file.metadata().at(&path)?)),
        };
        let mut table = self.head_with(&changes);

        // A longer table takes the place of the first entries, or the former one did. They go with the start of the
        // official file.
        let places: Vec<_> = (0..self.entries.len()).map(|index| place_of(&table, index)).collect();
        let start = origin.as_ref().map(|origin| origin.read_start(&file)).transpose().at(&path)?;
        let mut start = start.unwrap_or_default();
        let mut kept = table.len().max(start.len()) as u64;
        while let Some(end) = places.iter().filter(|place| place.start < kept).map(|place| place.end).max()
            && end > kept
        {
            kept = end;
        }
        let missing = kept.min(size).saturating_sub(start.len() as u64);
        file.seek(SeekFrom::Start(start.len() as u64)).at(&path)?;
        (&file).take(missing).read_to_end(&mut start).at(&path)?;

        // What the game shows now stays whole until the new table takes its place.
        let first = align(size.max(kept));
        let used = match &origin {
            Some(origin) => {
                let shown = Self::open(&path)?;
                shown
                    .entries
                    .iter()
                    .map(|entry| entry.offset)
                    .filter(|&at| at >= size)
                    .fold(origin.start.start, u64::min)
            }
            None => first,
        };
        let mut room = Room { free: first..used, end: align(length.max(first)), is_at_the_end: false };
        for (index, change) in changes {
            let official = if index < self.entries.len() { self.read(index)? } else { Vec::new() };
            let data = change(official)?;
            let offset = room.place(data.len());
            file.seek(SeekFrom::Start(offset)).and_then(|_| file.write_all(&data)).at(&path)?;
            put(&mut table, index, offset, data.len() as u64);
            progress.advance(data.len() as u64)?;
        }
        let at = room.place_the_last(start.len() + TOLD);
        for (index, place) in places.iter().enumerate().filter(|(_, place)| place.start < kept) {
            // Unless its new content is somewhere else.
            if place_of(&table, index) == *place {
                put(&mut table, index, at + place.start, place.end - place.start);
            }
        }
        let new_table = fingerprint(&table[..]).expect("a list can be read");
        let end = at + start.len() as u64;
        let origin = Origin { size, modified: date, head: self.head.clone(), start: at..end, table: new_table };
        start.extend(origin.told());
        file.seek(SeekFrom::Start(at)).and_then(|_| file.write_all(&start)).at(&path)?;
        file.sync_all().at(&path)?;
        Ok(Addition { path, file, table, size: at + start.len() as u64 })
    }
}

/// Where an entry is, as a table says.
fn place_of(table: &[u8], index: usize) -> Range<u64> {
    let raw = &table[HEADER + index * ENTRY..];
    let start = u64_at(raw, 0x08);
    start..start + u64_at(raw, 0x10)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::mpk::Change;
    use crate::testing::{Folder, archive};

    /// What changes in an archive: the number of each entry, with its new content.
    type News = Vec<(usize, Vec<u8>)>;

    struct Bench {
        folder: Folder,
        path: PathBuf,
        official: Vec<u8>,
        contents: Vec<Vec<u8>>,
    }

    impl Bench {
        fn new() -> Self {
            let folder = Folder::temporary();
            let contents = vec![vec![1; 100], vec![2; 5000], vec![3; 2048], vec![4; 10]];
            let names = ["A.PNG", "B.PNG", "C.PNG", "D.PNG"];
            let files: Vec<_> = names.into_iter().zip(contents.iter().map(|content| &content[..])).collect();
            let official = archive(&files);
            let path = folder.path.join("bg.mpk");
            fs::write(&path, &official).unwrap();
            let long_ago = UNIX_EPOCH + Duration::from_millis(1_234_567_891_234);
            File::options().write(true).open(&path).unwrap().set_modified(long_ago).unwrap();
            Self { folder, path, official, contents }
        }

        fn append(&self, news: &News) -> Addition {
            put_back_a_half(&self.path).unwrap();
            let change = |data: &Vec<u8>| -> Change<'static> {
                let data = data.clone();
                Box::new(move |_| Ok(data))
            };
            let changes = news.iter().map(|(entry, data)| (*entry, change(data))).collect();
            Archive::open_official(&self.path).unwrap().append(changes, &Progress::default()).unwrap()
        }

        fn install(&self, news: &News) {
            self.append(news).commit().unwrap();
            self.shows(news);
        }

        /// Checks what the game reads, and what the patcher reads of the official file.
        fn shows(&self, news: &News) {
            assert!(contents(Archive::open(&self.path).unwrap()) == self.with(news));
            assert!(contents(Archive::open_official(&self.path).unwrap()) == self.contents);
        }

        fn with(&self, news: &News) -> Vec<Vec<u8>> {
            let mut contents = self.contents.clone();
            for (entry, data) in news {
                contents.resize((entry + 1).max(contents.len()), Vec::new());
                contents[*entry] = data.clone();
            }
            contents
        }

        fn is_official(&self) -> bool {
            let date = modified(&fs::metadata(&self.path).unwrap());
            fs::read(&self.path).unwrap() == self.official
                && date == 1_234_567_891_234
                && !is_changed(&self.path).unwrap()
        }
    }

    fn contents(mut archive: Archive) -> Vec<Vec<u8>> {
        (0..archive.entries().len()).map(|entry| archive.read(entry).unwrap()).collect()
    }

    /// Some entries of the archive, and others after them.
    fn news(replaced: &[usize], added: usize, size: usize) -> News {
        let entries = replaced.iter().copied().chain(4..4 + added);
        entries.map(|entry| (entry, vec![entry as u8 | 0x40; size + entry])).collect()
    }

    #[test]
    fn changes_an_archive_and_puts_it_back() {
        // The table has room for seven entries before the first content. It goes over one or two pictures with more.
        for (replaced, added) in [(&[1][..], 0), (&[0, 2], 3), (&[], 3), (&[], 4), (&[0], 9), (&[1], 9), (&[3], 30)] {
            let bench = Bench::new();
            let stamp = official_stamp(&bench.path).unwrap();
            bench.install(&news(replaced, added, 3000));
            // The longest table stops before the third entry.
            let rest = 0x2800..bench.official.len();
            assert!(fs::read(&bench.path).unwrap()[rest.clone()] == bench.official[rest]);
            assert_eq!(official_stamp(&bench.path).unwrap(), stamp);
            put_back(&bench.path).unwrap();
            assert!(bench.is_official());
            put_back(&bench.path).unwrap();
            assert!(bench.is_official());
        }
    }

    /// Someone who translates installs again and again.
    #[test]
    fn does_not_grow_with_each_installation() {
        let bench = Bench::new();
        let mut seed = 7_u32;
        let mut random = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((seed >> 16) % most) as usize
        };
        for _ in 0..100 {
            let replaced: Vec<_> = (0..4).filter(|_| random(3) == 0).collect();
            bench.install(&news(&replaced, random(12), random(4000)));
            let size = fs::metadata(&bench.path).unwrap().len();
            // Three times what the largest one takes.
            assert!(size < bench.official.len() as u64 + 3 * (16 * 0x1800 + 0x4000), "{size}");
        }
        put_back(&bench.path).unwrap();
        assert!(bench.is_official());
    }

    #[test]
    fn stopping_anywhere_loses_nothing() {
        let first = news(&[1], 2, 3000);
        for next in [news(&[0], 1, 500), news(&[2], 9, 3000)] {
            for installed in [None, Some(&first)] {
                let bench = Bench::new();
                installed.inspect(|news| bench.install(news));
                let none = News::new();
                let shown = installed.unwrap_or(&none);
                let before = Before::of(&bench.path).unwrap();
                let (start, date) = (fs::read(&bench.path).unwrap(), before.modified);
                let addition = bench.append(&next);
                let written = fs::read(&bench.path).unwrap();
                // The game still has what it had.
                assert!(contents(Archive::open(&bench.path).unwrap()) == bench.with(shown));
                let table = addition.table.clone();

                // While the end is written.
                for length in (start.len()..=written.len()).step_by(900).chain([written.len()]) {
                    fs::write(&bench.path, &written[..length]).unwrap();
                    before.bring_back(&bench.path).unwrap();
                    bench.shows(shown);
                    let metadata = fs::metadata(&bench.path).unwrap();
                    assert_eq!((metadata.len(), modified(&metadata)), (start.len() as u64, date));
                }

                // While the table is written, then before what follows is cut.
                for length in (0..table.len()).step_by(90).chain([table.len()]) {
                    let torn = [&table[..length], &written[length..]].concat();
                    fs::write(&bench.path, &torn).unwrap();
                    assert!(is_changed(&bench.path).unwrap());
                    assert!(contents(Archive::open_official(&bench.path).unwrap()) == bench.contents);
                    put_back(&bench.path).unwrap();
                    assert!(fs::read(&bench.path).unwrap() == bench.official);
                    fs::write(&bench.path, &torn).unwrap();
                    bench.install(&next);

                    // While the official one comes back.
                    let installed = fs::read(&bench.path).unwrap();
                    fs::write(&bench.path, [&bench.official[..length], &installed[length..]].concat()).unwrap();
                    put_back(&bench.path).unwrap();
                    assert!(fs::read(&bench.path).unwrap() == bench.official);
                }
            }
        }
    }

    #[test]
    fn leaves_the_file_that_steam_put_there() {
        let bench = Bench::new();
        let before = Before::of(&bench.path).unwrap();
        drop(bench.append(&news(&[1], 2, 3000)));
        let update = archive(&[("A.PNG", &[7; 90_000]), ("B.PNG", b"new")]);
        fs::write(&bench.path, &update).unwrap();
        before.bring_back(&bench.path).unwrap();
        assert!(fs::read(&bench.path).unwrap() == update);
        fs::remove_file(&bench.path).unwrap();
        before.bring_back(&bench.path).unwrap();
        put_back(&bench.path).unwrap();
        assert!(!bench.path.exists() && !is_changed(&bench.path).unwrap());
    }

    #[test]
    fn a_damaged_end_is_told() {
        let bench = Bench::new();
        bench.install(&news(&[], 1, 10));
        let mut bytes = fs::read(&bench.path).unwrap();
        // A byte of the official table: a longer one took its place.
        let at = bytes.len() - TOLD - 0x200;
        bytes[at] ^= 1;
        bench.folder.write("bg.mpk", &bytes);
        assert!(matches!(put_back(&bench.path), Err(Error::BadGameFile { .. })));
        assert!(matches!(Archive::open_official(&bench.path), Err(Error::BadGameFile { .. })));
        assert!(fs::read(&bench.path).unwrap() == bytes);
    }
}
