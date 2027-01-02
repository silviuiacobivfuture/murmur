//! Encrypted files, named by the BLAKE3 hash of their contents.
//!
//! A file is a random 16-byte ID followed by separately sealed chunks, so any
//! chunk can be read alone and an interrupted download can continue.
//!
//! Files from other machines are kept in a folder of their own, because only
//! they may be evicted: another machine can still have them.

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use crate::{
    Space, StoreError,
    file_name::unused_path,
    partial::Partial,
    seal::Sealer,
    space::{Budget, Limits},
};

pub type Hash = [u8; 32];

/// Contents per chunk. The last chunk may be shorter.
pub const CHUNK: usize = 256 * 1024;
pub(crate) const ID_LEN: usize = 16;
pub(crate) const SEALED_CHUNK: u64 = (CHUNK + Sealer::OVERHEAD) as u64;

const RECEIVED: &str = "received";
/// Files being imported, until their hash is known.
pub(crate) const IMPORTING: &str = "new";
pub(crate) const DOWNLOADING: &str = "part";

type Measure = Box<dyn Fn() -> io::Result<Space> + Send + Sync>;

pub struct Blobs {
    pub(crate) folder: PathBuf,
    pub(crate) received: PathBuf,
    pub(crate) sealer: Sealer,
    pub(crate) budget: Budget,
    pub(crate) space: Measure,
}

impl Blobs {
    pub fn open(folder: &Path, key: &[u8; 32]) -> Result<Self, StoreError> {
        Self::with_limits(folder, key, Limits::default())
    }

    /// The caller must be the only user of `folder`: imports that an earlier
    /// run left unfinished are deleted.
    pub fn with_limits(folder: &Path, key: &[u8; 32], limits: Limits) -> Result<Self, StoreError> {
        let received = folder.join(RECEIVED);
        fs::create_dir_all(&received)?;
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.extension().is_some_and(|kind| kind == IMPORTING) {
                fs::remove_file(path)?;
            }
        }
        let place = received.clone();
        Ok(Self {
            folder: folder.to_owned(),
            received,
            sealer: Sealer::new(key),
            budget: Budget::new(limits),
            space: Box::new(move || Space::of(&place)),
        })
    }

    /// Replaces how free space is measured, for tests.
    pub fn measure_with(
        mut self,
        space: impl Fn() -> io::Result<Space> + Send + Sync + 'static,
    ) -> Self {
        self.space = Box::new(space);
        self
    }

    pub fn contains(&self, hash: &Hash) -> bool {
        self.own_path(hash).exists() || self.received_path(hash).exists()
    }

    /// Stores everything from `source` and returns its hash and size.
    pub fn import(&self, mut source: impl Read) -> Result<(Hash, u64), StoreError> {
        self.import_with(|writer| std::io::copy(&mut source, writer).map(|_| ()))
    }

    /// Stores what `fill` writes.
    pub(crate) fn import_with(
        &self,
        fill: impl FnOnce(&mut Writer<'_>) -> std::io::Result<()>,
    ) -> Result<(Hash, u64), StoreError> {
        let name = hex(&random::<16>()?);
        let path = self.folder.join(name).with_extension(IMPORTING);
        let mut writer = Writer {
            partial: Partial::open(self, path)?,
            hasher: blake3::Hasher::new(),
            size: 0,
            chunk: Vec::with_capacity(CHUNK),
            failure: None,
        };
        let filled = fill(&mut writer).and_then(|()| writer.pass_on());
        let Writer {
            partial,
            hasher,
            size,
            failure,
            ..
        } = writer;
        if let Err(error) = filled {
            partial.discard();
            return Err(failure.unwrap_or_else(|| StoreError::Unreadable(error.to_string())));
        }
        let hash = *hasher.finalize().as_bytes();
        partial.commit(&self.own_path(&hash))?;
        // The copy above is never evicted, so another one is of no use.
        let _ = fs::remove_file(self.received_path(&hash));
        Ok((hash, size))
    }

    pub fn read(&self, hash: &Hash) -> Result<Reader<'_>, StoreError> {
        let own = self.own_path(hash);
        if own.exists() {
            return Reader::open(self, &own);
        }
        Reader::open(self, &self.received_path(hash))
    }

    /// How much of a file of this size is here, for display.
    pub fn arrived(&self, hash: &Hash, size: u64) -> u64 {
        if self.contains(hash) {
            return size;
        }
        let part = fs::metadata(self.received_path(hash).with_extension(DOWNLOADING));
        part.map_or(0, |part| Partial::content(part.len()).min(size))
    }

    /// Starts or continues receiving a file.
    pub fn receive(&self, hash: &Hash) -> Result<Partial<'_>, StoreError> {
        Partial::open(self, self.received_path(hash).with_extension(DOWNLOADING))
    }

    /// Checks a received file and makes it available. A file that cannot be
    /// read back or has the wrong contents is deleted, since continuing it
    /// would only fail again.
    pub fn finish(&self, hash: &Hash, partial: Partial<'_>) -> Result<(), StoreError> {
        let checked = self.hash_of(&partial.path).and_then(|found| {
            if found == *hash {
                Ok(())
            } else {
                Err(StoreError::Damaged(
                    "a received file did not match its hash".into(),
                ))
            }
        });
        if let Err(error) = checked {
            partial.discard();
            return Err(error);
        }
        partial.commit(&self.received_path(hash))?;
        self.forget_eviction(hash);
        Ok(())
    }

    fn hash_of(&self, path: &Path) -> Result<Hash, StoreError> {
        let mut hasher = blake3::Hasher::new();
        let mut reader = Reader::open(self, path)?;
        while let Some(chunk) = reader.next_chunk()? {
            hasher.update(&chunk);
        }
        Ok(*hasher.finalize().as_bytes())
    }

    /// Writes a file into `folder` under a safe form of `name`, never replacing
    /// an existing file.
    pub fn export(&self, hash: &Hash, folder: &Path, name: &str) -> Result<PathBuf, StoreError> {
        let mut reader = self.read(hash)?;
        // It gets its name once it is complete, so that a power cut cannot leave
        // half a file that looks like a whole one.
        let unfinished = folder.join(format!(".murmur-{}.part", hex(&random::<8>()?)));
        let mut file = File::create_new(&unfinished)?;
        let mut write = || {
            while let Some(chunk) = reader.next_chunk()? {
                file.write_all(&chunk)?;
            }
            file.sync_all()?;
            let (path, _) = unused_path(folder, name)?;
            fs::rename(&unfinished, &path)?;
            Ok(path)
        };
        let written = write();
        if written.is_err() {
            let _ = fs::remove_file(&unfinished);
        }
        written
    }

    pub fn remove(&self, hash: &Hash) -> Result<(), StoreError> {
        for path in [self.own_path(hash), self.received_path(hash)] {
            match fs::remove_file(path) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn own_path(&self, hash: &Hash) -> PathBuf {
        self.folder.join(hex(hash))
    }

    pub(crate) fn received_path(&self, hash: &Hash) -> PathBuf {
        self.received.join(hex(hash))
    }
}

/// Turns whatever is written into chunks of a new file.
pub(crate) struct Writer<'a> {
    partial: Partial<'a>,
    hasher: blake3::Hasher,
    size: u64,
    chunk: Vec<u8>,
    /// What went wrong here, which an `io::Error` cannot carry.
    failure: Option<StoreError>,
}

impl Writer<'_> {
    fn pass_on(&mut self) -> std::io::Result<()> {
        if self.chunk.is_empty() {
            return Ok(());
        }
        self.hasher.update(&self.chunk);
        self.size += self.chunk.len() as u64;
        let pushed = self.partial.push(&self.chunk);
        self.chunk.clear();
        pushed.map_err(|error| {
            let shown = std::io::Error::other(error.to_string());
            self.failure = Some(error);
            shown
        })
    }
}

impl Write for Writer<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let taken = bytes.len().min(CHUNK - self.chunk.len());
        self.chunk.extend_from_slice(&bytes[..taken]);
        if self.chunk.len() == CHUNK {
            self.pass_on()?;
        }
        Ok(taken)
    }

    /// Only the last chunk may be shorter, so nothing is passed on early.
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub struct Reader<'a> {
    blobs: &'a Blobs,
    file: File,
    id: [u8; ID_LEN],
    chunk: u64,
}

impl<'a> Reader<'a> {
    fn open(blobs: &'a Blobs, path: &Path) -> Result<Self, StoreError> {
        let mut file = File::open(path)?;
        let mut id = [0; ID_LEN];
        file.read_exact(&mut id)?;
        Ok(Self {
            blobs,
            file,
            id,
            chunk: 0,
        })
    }

    /// Moves to a content offset, which must be a multiple of `CHUNK`.
    pub fn seek(&mut self, offset: u64) -> Result<(), StoreError> {
        if !offset.is_multiple_of(CHUNK as u64) {
            return Err(StoreError::Damaged("a file offset is not valid".into()));
        }
        self.chunk = offset / CHUNK as u64;
        let position = self
            .chunk
            .checked_mul(SEALED_CHUNK)
            .and_then(|start| start.checked_add(ID_LEN as u64))
            .ok_or_else(|| StoreError::Damaged("a file offset is not valid".into()))?;
        self.file.seek(SeekFrom::Start(position))?;
        Ok(())
    }

    pub fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StoreError> {
        let mut sealed = Vec::with_capacity(SEALED_CHUNK as usize);
        (&mut self.file)
            .take(SEALED_CHUNK)
            .read_to_end(&mut sealed)?;
        if sealed.is_empty() {
            return Ok(None);
        }
        let place = place(&self.id, self.chunk);
        self.chunk += 1;
        self.blobs.sealer.open(&place, &sealed).map(Some)
    }
}

pub(crate) fn place(id: &[u8; ID_LEN], chunk: u64) -> Vec<u8> {
    [b"blob".as_slice(), id, &chunk.to_le_bytes()].concat()
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], StoreError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| StoreError::Io(error.to_string()))?;
    Ok(bytes)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
