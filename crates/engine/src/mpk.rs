//! MPK archives: every `USRDIR/*.mpk` file of the game.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::error::{At, Error, Result};
use crate::progress::Progress;

const HEADER: usize = 0x40;
const ENTRY: usize = 0x100;
const ALIGN: u64 = 0x800;
/// Bytes copied between two progress updates.
const CHUNK: u64 = 8 << 20;

/// Makes the new content of an entry from the official one, when its turn to be written comes.
pub type Change<'a> = Box<dyn FnOnce(Vec<u8>) -> Result<Vec<u8>> + 'a>;
/// Changes to an archive, by entry.
pub type Changes<'a> = BTreeMap<usize, Change<'a>>;

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    offset: u64,
    pub size: u64,
}

#[derive(Debug)]
pub struct Archive {
    path: PathBuf,
    file: File,
    /// Header and entry table, as stored.
    head: Vec<u8>,
    entries: Vec<Entry>,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).at(path)?;
        let length = file.metadata().at(path)?.len();
        let bad = |reason: &str| Error::game_file(&file_name(path), reason);

        let mut head = vec![0; HEADER];
        file.read_exact(&mut head).map_err(|_| bad("file too short"))?;
        if &head[..4] != b"MPK\0" || u16_at(&head, 6) != 2 {
            return Err(bad("not an MPK 2.0 archive"));
        }
        let count = u64_at(&head, 8);
        if count.saturating_mul(ENTRY as u64) > length {
            return Err(bad("entry table longer than the file"));
        }
        head.resize(HEADER + count as usize * ENTRY, 0);
        file.read_exact(&mut head[HEADER..]).map_err(|_| bad("entry table cut short"))?;

        let entries = head[HEADER..]
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .map(|raw| {
                let name = raw[0x20..].split(|&b| b == 0).next().unwrap_or_default();
                let entry = Entry {
                    name: str::from_utf8(name).map_err(|_| bad("entry name is not text"))?.to_owned(),
                    offset: u64_at(raw, 0x08),
                    size: u64_at(raw, 0x10),
                };
                if u32_at(raw, 0) != 0 || entry.size != u64_at(raw, 0x18) {
                    return Err(bad("compressed entries are not supported"));
                }
                if entry.offset.checked_add(entry.size).is_none_or(|end| end > length) {
                    return Err(bad("entry outside of the file"));
                }
                Ok(entry)
            })
            .collect::<Result<_>>()?;
        Ok(Self { path: path.to_owned(), file, head, entries })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Position of an entry, whatever the case of its name.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    pub fn read(&mut self, index: usize) -> Result<Vec<u8>> {
        self.read_start(index, u64::MAX)
    }

    /// Reads the first bytes of an entry.
    pub fn read_start(&mut self, index: usize, length: u64) -> Result<Vec<u8>> {
        let Entry { offset, size, .. } = self.entries[index];
        let mut data = vec![0; size.min(length) as usize];
        self.file.seek(SeekFrom::Start(offset)).at(&self.path)?;
        self.file.read_exact(&mut data).at(&self.path)?;
        Ok(data)
    }

    /// Reads an entry that the game cannot do without.
    pub fn read_named(&mut self, name: &str) -> Result<Vec<u8>> {
        let missing = || Error::game_file(&file_name(&self.path), format!("{name} is missing"));
        let index = self.find(name).ok_or_else(missing)?;
        self.read(index)
    }

    /// Writes a copy of the archive to `path`, with `changes` applied to some entries.
    /// Counts the size of the official entries in `progress`.
    pub fn write_with(&mut self, mut changes: Changes, path: &Path, progress: &Progress) -> Result<()> {
        let mut head = self.head.clone();
        let mut offset = align(head.len() as u64);
        let mut out = File::create(path).at(path)?;
        for index in 0..self.entries.len() {
            let mut size = self.entries[index].size;
            // Seeking past the end leaves zeros between the entries, as in the official files.
            out.seek(SeekFrom::Start(offset)).at(path)?;
            if let Some(change) = changes.remove(&index) {
                let data = change(self.read(index)?)?;
                out.write_all(&data).at(path)?;
                progress.advance(size)?;
                size = data.len() as u64;
            } else {
                self.copy_entry(index, &mut out, path, progress)?;
            }
            let raw = &mut head[HEADER + index * ENTRY..][..ENTRY];
            raw[0x08..0x10].copy_from_slice(&offset.to_le_bytes());
            raw[0x10..0x18].copy_from_slice(&size.to_le_bytes());
            raw[0x18..0x20].copy_from_slice(&size.to_le_bytes());
            offset = align(offset + size);
        }
        out.seek(SeekFrom::Start(0)).at(path)?;
        out.write_all(&head).at(path)?;
        out.sync_all().at(path)
    }

    fn copy_entry(&mut self, index: usize, out: &mut File, path: &Path, progress: &Progress) -> Result<()> {
        let Entry { offset, size, .. } = self.entries[index];
        self.file.seek(SeekFrom::Start(offset)).at(&self.path)?;
        let mut left = size;
        while left > 0 {
            let copied = io::copy(&mut (&mut self.file).take(left.min(CHUNK)), out).at(path)?;
            if copied == 0 {
                return Err(Error::game_file(&file_name(&self.path), "file cut short"));
            }
            left -= copied;
            progress.advance(copied)?;
        }
        Ok(())
    }
}

fn align(offset: u64) -> u64 {
    offset.next_multiple_of(ALIGN)
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

pub(crate) fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(data[at..at + 2].try_into().expect("two bytes"))
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testing::Folder;

    /// An archive made the way the game's are.
    pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut data = b"MPK\0\0\0\x02\0".to_vec();
        data.extend((files.len() as u64).to_le_bytes());
        data.resize(align((HEADER + files.len() * ENTRY) as u64) as usize, 0);
        for (index, (name, content)) in files.iter().enumerate() {
            let offset = align(data.len() as u64);
            data.resize(offset as usize, 0);
            data.extend_from_slice(content);
            let size = (content.len() as u64).to_le_bytes();
            let raw = &mut data[HEADER + index * ENTRY..][..ENTRY];
            raw[4..8].copy_from_slice(&(index as u32).to_le_bytes());
            raw[0x08..0x10].copy_from_slice(&offset.to_le_bytes());
            raw[0x10..0x18].copy_from_slice(&size);
            raw[0x18..0x20].copy_from_slice(&size);
            raw[0x20..0x20 + name.len()].copy_from_slice(name.as_bytes());
        }
        data
    }

    #[test]
    fn replaces_entries_and_keeps_the_others() {
        let folder = Folder::new();
        let long = vec![7; 5000];
        let official = archive(&[("A.SCX", b"first"), ("b.png", &long), ("C.DDS", b"last")]);
        folder.write("a.mpk", &official);
        let mut source = Archive::open(&folder.path.join("a.mpk")).unwrap();
        let copy = folder.path.join("b.mpk");
        let progress = Progress::default();
        progress.stage(0.0, 1.0, 5009);
        source.write_with(Changes::new(), &copy, &progress).unwrap();
        assert!(std::fs::read(&copy).unwrap() == official);
        assert!((progress.fraction() - 1.0).abs() < 1e-6);

        let double: Change = Box::new(|data| Ok([data.clone(), data].concat()));
        source.write_with(Changes::from([(source.find("B.PNG").unwrap(), double)]), &copy, &progress).unwrap();
        let mut changed = Archive::open(&copy).unwrap();
        assert!(changed.read_named("b.png").unwrap() == vec![7; 10_000]);
        assert_eq!(changed.read_named("C.DDS").unwrap(), b"last");
        assert!(
            std::fs::read(&copy).unwrap()
                == archive(&[("A.SCX", b"first"), ("b.png", &[7; 10_000]), ("C.DDS", b"last")])
        );

        progress.cancel();
        assert!(matches!(source.write_with(Changes::new(), &copy, &progress), Err(Error::Cancelled)));
    }

    #[test]
    fn refuses_damaged_archives() {
        let folder = Folder::new();
        let good = archive(&[("a", b"text")]);
        let opens = |data: &[u8]| {
            folder.write("x.mpk", data);
            Archive::open(&folder.path.join("x.mpk")).is_ok()
        };
        assert!(opens(&good));
        assert!(!opens(&good[..good.len() - 1]));
        assert!(!opens(&good[..0x50]));
        assert!(!opens(b"PK"));
        let mut endless = good.clone();
        endless[8..16].fill(0xFF);
        assert!(!opens(&endless));
    }
}
