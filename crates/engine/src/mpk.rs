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
            .chunks_exact(ENTRY)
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
        let Entry { offset, size, .. } = self.entries[index];
        let mut data = vec![0; size as usize];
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

    /// Writes a copy of the archive to `path`, with `changes` in place of some entries.
    /// Counts the bytes written in `progress`.
    pub fn write_with(&mut self, changes: &BTreeMap<usize, Vec<u8>>, path: &Path, progress: &Progress) -> Result<()> {
        let mut offset = align((HEADER + self.entries.len() * ENTRY) as u64);
        let mut head = self.head.clone();
        let mut offsets = Vec::with_capacity(self.entries.len());
        for (index, entry) in self.entries.iter().enumerate() {
            let size = changes.get(&index).map_or(entry.size, |data| data.len() as u64);
            let raw = &mut head[HEADER + index * ENTRY..][..ENTRY];
            raw[0x08..0x10].copy_from_slice(&offset.to_le_bytes());
            raw[0x10..0x18].copy_from_slice(&size.to_le_bytes());
            raw[0x18..0x20].copy_from_slice(&size.to_le_bytes());
            offsets.push(offset);
            offset = align(offset + size);
        }

        let mut out = File::create(path).at(path)?;
        out.write_all(&head).at(path)?;
        for (index, offset) in offsets.into_iter().enumerate() {
            // Seeking past the end leaves zeros between the entries, as in the official files.
            out.seek(SeekFrom::Start(offset)).at(path)?;
            if let Some(data) = changes.get(&index) {
                out.write_all(data).at(path)?;
                progress.advance(data.len() as u64)?;
            } else {
                self.copy_entry(index, &mut out, path, progress)?;
            }
        }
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

    /// Bytes `write_with` will count in its progress.
    pub fn size_with(&self, changes: &BTreeMap<usize, Vec<u8>>) -> u64 {
        let size = |(index, entry): (usize, &Entry)| changes.get(&index).map_or(entry.size, |data| data.len() as u64);
        self.entries.iter().enumerate().map(size).sum()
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
