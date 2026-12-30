//! Writes a video that has the sound of another one, and most of its pictures.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::super::{Fault, Video, open};
use super::number;
use crate::error::{At, Result};

/// Where the header has the length of the file, less 8, then its largest packet.
const LENGTH: usize = 4;
const LARGEST: usize = 12;

/// A copy that is being written, one picture after the other.
pub(crate) struct Copy {
    from: PathBuf,
    to: PathBuf,
    source: Video,
    out: BufWriter<File>,
    /// All that comes before the first packet.
    head: Vec<u8>,
    /// Where the next packet goes.
    at: u32,
    largest: u32,
    next: usize,
    packet: Vec<u8>,
}

impl Copy {
    pub fn create(from: &Path, to: &Path) -> Result<Self> {
        let mut source = open(from)?;
        let head = source.head().map_err(|fault| fault.of(from))?;
        let mut out = BufWriter::with_capacity(1 << 18, File::create(to).at(to)?);
        out.write_all(&head).at(to)?;
        let (at, largest) = (head.len() as u32, number(&mut &head[LARGEST..]).map_err(|fault| fault.of(from))?);
        Ok(Self { from: from.into(), to: to.into(), source, out, head, at, largest, next: 0, packet: Vec::new() })
    }

    /// How many pictures are written.
    pub fn count(&self) -> usize {
        self.next
    }

    /// Writes the next picture, with its sound. It is the one of the other video when nothing takes its place. Gives how
    /// many bytes this takes.
    pub fn push(&mut self, picture: Option<&[u8]>) -> Result<u64> {
        let sound = self.source.packet(self.next, &mut self.packet).map_err(|fault| fault.of(&self.from))?;
        if let Some(picture) = picture {
            self.packet.truncate(sound);
            self.packet.extend_from_slice(picture);
        }
        self.out.write_all(&self.packet).at(&self.to)?;
        self.tell_where();
        let size = self.packet.len() as u32;
        self.at = self.at.checked_add(size).ok_or_else(|| Fault::Bad("too large with its lines").of(&self.from))?;
        self.largest = self.largest.max(size);
        self.next += 1;
        Ok(size.into())
    }

    /// Writes in the table where the next picture starts.
    fn tell_where(&mut self) {
        let header = &self.source.header;
        let (place, is_key) = (header.table() + 4 * self.next, header.index[self.next] & 1);
        self.head[place..place + 4].copy_from_slice(&(self.at | is_key).to_le_bytes());
    }

    /// Writes what the header says of the packets, once they are all there.
    pub fn finish(mut self) -> Result<()> {
        self.tell_where();
        self.head[LENGTH..LENGTH + 4].copy_from_slice(&(self.at - 8).to_le_bytes());
        self.head[LARGEST..LARGEST + 4].copy_from_slice(&self.largest.to_le_bytes());
        self.out.seek(SeekFrom::Start(0)).and_then(|_| self.out.write_all(&self.head)).at(&self.to)?;
        let file = self.out.into_inner().map_err(std::io::IntoInnerError::into_error).at(&self.to)?;
        file.sync_all().at(&self.to)
    }
}

impl Video {
    /// All that comes before the first packet. It tells a video from another one: it has the size of each picture.
    pub fn head(&mut self) -> Result<Vec<u8>, Fault> {
        let mut head = vec![0; self.header.place(0).0 as usize];
        self.from.seek(SeekFrom::Start(0))?;
        self.from.read_exact(&mut head)?;
        Ok(head)
    }
}
