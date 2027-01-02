//! A file that is being imported or received.
//!
//! Its chunks may come in any order, since several machines can each send a part. What has
//! not come yet is a hole in the file: 24 zeros where a chunk has its nonce, which is random.
//! So what is there is known again after a restart, without another file about it.

use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    ops::Range,
    path::{Path, PathBuf},
};

use crate::{
    Blobs, CHUNK, StoreError,
    blobs::{ID_LEN, SEALED_CHUNK, place, random},
    seal::NONCE_LEN,
};

/// A file being written.
pub struct Partial<'a> {
    blobs: &'a Blobs,
    file: File,
    pub(crate) path: PathBuf,
    id: [u8; ID_LEN],
    /// All before this one are there.
    chunks: u64,
    /// Those after it that are there already.
    beyond: BTreeSet<u64>,
    /// The only chunk that is shorter, if it came. Nothing follows it.
    last: Option<u64>,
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
        let mut beyond = BTreeSet::new();
        if length < ID_LEN as u64 {
            id = random()?;
            file.set_len(0)?;
            file.write_all(&id)?;
        } else {
            file.read_exact(&mut id)?;
            // Anything after the last whole chunk was cut off mid-write.
            let chunks = (length - ID_LEN as u64) / SEALED_CHUNK;
            file.set_len(start(chunks))?;
            for chunk in 0..chunks {
                let mut nonce = [0; NONCE_LEN];
                file.seek(SeekFrom::Start(start(chunk)))?;
                file.read_exact(&mut nonce)?;
                if nonce != [0; NONCE_LEN] {
                    beyond.insert(chunk);
                }
            }
        }
        let mut partial = Self {
            blobs,
            file,
            path,
            id,
            chunks: 0,
            beyond,
            last: None,
        };
        partial.join();
        Ok(partial)
    }

    /// The bytes of content in an unfinished file.
    pub(crate) fn content(file: &Metadata) -> u64 {
        written(file).saturating_sub(ID_LEN as u64) / SEALED_CHUNK * CHUNK as u64
    }

    /// Up to where everything is there, in bytes of content.
    pub fn offset(&self) -> u64 {
        self.chunks * CHUNK as u64
    }

    /// Which chunks are missing of so many, in order.
    pub fn missing(&self, chunks: u64) -> Vec<Range<u64>> {
        let mut missing = Vec::new();
        let mut from = self.chunks;
        for &there in self.beyond.range(..chunks) {
            if from < there {
                missing.push(from..there);
            }
            from = there + 1;
        }
        if from < chunks {
            missing.push(from..chunks);
        }
        missing
    }

    /// Appends one chunk. Every chunk but the last must be `CHUNK` long.
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), StoreError> {
        self.put(self.chunks, chunk)
    }

    /// Writes the chunk with this number, from 0.
    pub fn put(&mut self, number: u64, chunk: &[u8]) -> Result<(), StoreError> {
        let is_short = chunk.len() < CHUNK;
        let is_wrong = chunk.is_empty()
            || chunk.len() > CHUNK
            || self.last.is_some_and(|last| number > last)
            || is_short && self.beyond.last().is_some_and(|there| *there > number);
        if is_wrong {
            return Err(StoreError::Damaged("a chunk has the wrong size".into()));
        }
        let sealed = self.blobs.sealer.seal(&place(&self.id, number), chunk)?;
        self.file.seek(SeekFrom::Start(start(number)))?;
        self.file.write_all(&sealed)?;
        if is_short {
            self.last = Some(number);
        }
        if number >= self.chunks {
            self.beyond.insert(number);
            self.join();
        }
        Ok(())
    }

    fn join(&mut self) {
        while self.beyond.remove(&self.chunks) {
            self.chunks += 1;
        }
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

/// Where a chunk begins in the file.
fn start(chunk: u64) -> u64 {
    ID_LEN as u64 + chunk * SEALED_CHUNK
}

/// What a file takes on the disk, without its holes where the system tells that.
pub(crate) fn written(file: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        file.len().min(file.blocks().saturating_mul(512))
    }
    #[cfg(not(unix))]
    file.len()
}
