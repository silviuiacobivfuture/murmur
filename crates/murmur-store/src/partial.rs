//! A file that is being imported or received.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use crate::{
    Blobs, CHUNK, StoreError,
    blobs::{ID_LEN, SEALED_CHUNK, place, random},
};

/// A file being written.
pub struct Partial<'a> {
    blobs: &'a Blobs,
    file: File,
    pub(crate) path: PathBuf,
    id: [u8; ID_LEN],
    chunks: u64,
    full: bool,
}

impl<'a> Partial<'a> {
    pub(crate) fn open(blobs: &'a Blobs, path: PathBuf) -> Result<Self, StoreError> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        let length = file.metadata()?.len();
        let mut id = [0; ID_LEN];
        let mut chunks = 0;
        if length < ID_LEN as u64 {
            id = random()?;
            file.set_len(0)?;
            file.write_all(&id)?;
        } else {
            file.read_exact(&mut id)?;
            // Anything after the last whole chunk was cut off mid-write.
            chunks = (length - ID_LEN as u64) / SEALED_CHUNK;
            let end = ID_LEN as u64 + chunks * SEALED_CHUNK;
            file.set_len(end)?;
            file.seek(SeekFrom::Start(end))?;
        }
        Ok(Self {
            blobs,
            file,
            path,
            id,
            chunks,
            full: false,
        })
    }

    /// The bytes of content in an unfinished file of this length.
    pub(crate) fn content(length: u64) -> u64 {
        length.saturating_sub(ID_LEN as u64) / SEALED_CHUNK * CHUNK as u64
    }

    /// Where to continue, in bytes of content.
    pub fn offset(&self) -> u64 {
        self.chunks * CHUNK as u64
    }

    /// Appends one chunk. Every chunk but the last must be `CHUNK` long.
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), StoreError> {
        if self.full || chunk.is_empty() || chunk.len() > CHUNK {
            return Err(StoreError::Damaged("a chunk has the wrong size".into()));
        }
        self.full = chunk.len() < CHUNK;
        let sealed = self
            .blobs
            .sealer
            .seal(&place(&self.id, self.chunks), chunk)?;
        self.file.write_all(&sealed)?;
        self.chunks += 1;
        Ok(())
    }

    pub(crate) fn commit(self, target: &Path) -> Result<(), StoreError> {
        self.file.sync_all()?;
        fs::rename(&self.path, target)?;
        Ok(())
    }

    /// Deletes what was received so far.
    pub fn discard(self) {
        // A leftover file only wastes space, and is reused or replaced later.
        let _ = fs::remove_file(&self.path);
    }
}
