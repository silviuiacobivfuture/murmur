//! What a backup consists of: one record after the other. The file around them is encrypted,
//! see `murmur_store::SealedFile`.
//!
//! The first record says what is in it. A reader skips records that it does not know, so a
//! later version can add some. The last one has the number of all before it.

use std::{
    fs::File,
    io::{BufReader, BufWriter, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use murmur_core::{Entry, Label, MachineId, Timestamp};
use murmur_engine::Former;
use murmur_pair::backup_key;
use murmur_proto::{BackupHas, Secret};
use murmur_store::{SealedFile, SealedReader, StoreError, Stored};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::{BackupError, DaemonError, versions};

pub(super) const MANIFEST: u8 = 1;
/// A file of this machine, by its name.
pub(super) const FILE: u8 = 2;
/// A room begins. Its settings, entries and files follow.
pub(super) const ROOM: u8 = 3;
pub(super) const SETTING: u8 = 4;
pub(super) const ENTRY: u8 = 5;
/// The hash and the size of a sent or received file. Its parts follow.
pub(super) const BLOB: u8 = 6;
pub(super) const PART: u8 = 7;
pub(super) const END: u8 = 9;

/// More than any entry or setting has. A changed length must not use up the memory.
const MAX_RECORD: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Manifest {
    pub(super) has: BackupHas,
    /// The ID of the group of the Human's machines.
    pub(super) group: Option<[u8; 16]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RoomHead {
    pub(super) id: [u8; 16],
    pub(super) name: Label,
    pub(super) is_group: bool,
    pub(super) former: Former,
}

pub(super) struct Record {
    pub(super) kind: u8,
    pub(super) bytes: Zeroizing<Vec<u8>>,
}

impl Record {
    pub(super) fn json<T: DeserializeOwned>(&self) -> Result<T, StoreError> {
        serde_json::from_slice(&self.bytes).map_err(|_| broken())
    }

    /// A name, and what belongs to it.
    pub(super) fn named(&self) -> Result<(&str, &[u8]), StoreError> {
        let (length, rest) = self.bytes.split_first_chunk::<2>().ok_or_else(broken)?;
        let length = usize::from(u16::from_le_bytes(*length));
        let (name, value) = rest.split_at_checked(length).ok_or_else(broken)?;
        Ok((std::str::from_utf8(name).map_err(|_| broken())?, value))
    }

    pub(super) fn entry(&self) -> Result<Stored, StoreError> {
        entry_of(&self.bytes).ok_or_else(broken)
    }

    pub(super) fn blob(&self) -> Result<([u8; 32], u64), StoreError> {
        let (hash, size) = self.bytes.split_first_chunk::<32>().ok_or_else(broken)?;
        let size = size.try_into().map_err(|_| broken())?;
        Ok((*hash, u64::from_le_bytes(size)))
    }
}

pub(super) fn broken() -> StoreError {
    StoreError::Damaged("a record of the backup is not complete".into())
}

fn entry_bytes(Stored { entry, received }: &Stored) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(160 + entry.body.len());
    bytes.extend(entry.author.0);
    bytes.extend(entry.sequence.to_le_bytes());
    bytes.extend(entry.timestamp.millis.to_le_bytes());
    bytes.extend(entry.timestamp.counter.to_le_bytes());
    bytes.extend(received.to_le_bytes());
    bytes.push(u8::from(entry.lasting));
    bytes.extend(entry.hash);
    bytes.extend(entry.signature);
    bytes.extend(&entry.body);
    bytes
}

fn entry_of(bytes: &[u8]) -> Option<Stored> {
    let (author, rest) = bytes.split_first_chunk::<32>()?;
    let (sequence, rest) = rest.split_first_chunk::<8>()?;
    let (millis, rest) = rest.split_first_chunk::<8>()?;
    let (counter, rest) = rest.split_first_chunk::<4>()?;
    let (received, rest) = rest.split_first_chunk::<8>()?;
    let (lasting, rest) = rest.split_first()?;
    let (hash, rest) = rest.split_first_chunk::<32>()?;
    let (signature, body) = rest.split_first_chunk::<64>()?;
    Some(Stored {
        entry: Entry {
            author: MachineId(*author),
            sequence: u64::from_le_bytes(*sequence),
            timestamp: Timestamp {
                millis: u64::from_le_bytes(*millis),
                counter: u32::from_le_bytes(*counter),
            },
            lasting: *lasting != 0,
            hash: *hash,
            signature: *signature,
            body: body.to_vec(),
        },
        received: u64::from_le_bytes(*received),
    })
}

pub(super) struct Writer {
    to: SealedFile<BufWriter<File>>,
    count: u64,
}

impl Writer {
    pub(super) fn begin(
        file: File,
        seed: &murmur_store::Seed,
        key: &[u8; 32],
    ) -> Result<Self, StoreError> {
        let to = SealedFile::begin(BufWriter::new(file), seed, key)?;
        Ok(Self { to, count: 0 })
    }

    pub(super) fn put(&mut self, kind: u8, parts: &[&[u8]]) -> Result<(), StoreError> {
        let length: usize = parts.iter().map(|part| part.len()).sum();
        self.to.write_all(&[kind])?;
        self.to.write_all(&(length as u64).to_le_bytes())?;
        for part in parts {
            self.to.write_all(part)?;
        }
        self.count += 1;
        Ok(())
    }

    pub(super) fn json(&mut self, kind: u8, value: &impl Serialize) -> Result<(), StoreError> {
        let json = serde_json::to_vec(value).map_err(|error| StoreError::Io(error.to_string()))?;
        self.put(kind, &[&json])
    }

    pub(super) fn named(&mut self, kind: u8, name: &str, value: &[u8]) -> Result<(), StoreError> {
        let length = u16::try_from(name.len()).map_err(|_| broken())?;
        self.put(kind, &[&length.to_le_bytes(), name.as_bytes(), value])
    }

    pub(super) fn entry(&mut self, stored: &Stored) -> Result<(), StoreError> {
        self.put(ENTRY, &[&entry_bytes(stored)])
    }

    /// The bytes are on the disk once this returns.
    pub(super) fn finish(mut self) -> Result<(), StoreError> {
        let count = self.count;
        self.put(END, &[&count.to_le_bytes()])?;
        let file = self.to.finish()?;
        let file = file
            .into_inner()
            .map_err(std::io::IntoInnerError::into_error)?;
        Ok(file.sync_all()?)
    }
}

/// A backup that is open. Nothing of it counts before `verify` has read all of it.
pub(super) struct Opened {
    from: SealedReader<BufReader<File>>,
    file: PathBuf,
    next: Option<Record>,
    count: u64,
    is_over: bool,
    pub(super) manifest: Manifest,
}

/// What an error of the store means for a backup.
pub(super) fn about(file: &Path, error: StoreError) -> DaemonError {
    let file = file.to_owned();
    match error {
        StoreError::WrongKey => BackupError::WrongPassword,
        StoreError::Damaged(_) => BackupError::Damaged(file),
        StoreError::Unreadable(_) => BackupError::NotABackup(file),
        StoreError::OtherFormat => BackupError::Newer("of a later version".into()),
        StoreError::DiskFull => BackupError::DiskFull(file),
        StoreError::Io(detail) => BackupError::Read(file, detail),
        other => return other.into(),
    }
    .into()
}

impl Opened {
    /// Slow by design, since it makes the key from the password.
    pub(super) fn open(path: &Path, secret: &Secret, own: &str) -> Result<Self, DaemonError> {
        let file = File::open(path)
            .map_err(|error| BackupError::Read(path.to_owned(), error.to_string()))?;
        let key = |seed: &_| backup_key(&secret.0, seed).map_err(DaemonError::from);
        let from = SealedReader::open(BufReader::new(file), key).map_err(|error| match error {
            DaemonError::Store(error) => about(path, error),
            other => other,
        })?;
        let mut from = from;
        let first = read(&mut from).map_err(|error| about(path, error))?;
        let manifest = match first {
            Some(first) if first.kind == MANIFEST => first.json::<Manifest>(),
            _ => Err(broken()),
        };
        let manifest = manifest.map_err(|error| about(path, error))?;
        // Its entries could be of a kind that this version does not know.
        if versions::compare(&manifest.has.version, own).is_gt() {
            return Err(BackupError::Newer(manifest.has.version).into());
        }
        Ok(Self {
            from,
            file: path.to_owned(),
            next: None,
            count: 1,
            is_over: false,
            manifest,
        })
    }

    pub(super) fn about(&self, error: StoreError) -> DaemonError {
        about(&self.file, error)
    }

    fn fill(&mut self) -> Result<(), StoreError> {
        if self.next.is_some() || self.is_over {
            return Ok(());
        }
        let Some(record) = read(&mut self.from)? else {
            return Err(broken());
        };
        if record.kind != END {
            self.count += 1;
            self.next = Some(record);
            return Ok(());
        }
        let is_whole = *record.bytes == self.count.to_le_bytes();
        if !is_whole || read(&mut self.from)?.is_some() {
            return Err(broken());
        }
        self.is_over = true;
        Ok(())
    }

    /// The next one, or `None` at the end.
    pub(super) fn take(&mut self) -> Result<Option<Record>, StoreError> {
        self.fill()?;
        Ok(self.next.take())
    }

    /// The next one, if it is one of these kinds.
    pub(super) fn take_if(&mut self, kinds: &[u8]) -> Result<Option<Record>, StoreError> {
        self.fill()?;
        match &self.next {
            Some(record) if kinds.contains(&record.kind) => Ok(self.next.take()),
            _ => Ok(None),
        }
    }

    /// Reads all of it. So a file that is damaged anywhere is refused before anything of it
    /// is used.
    pub(super) fn verify(mut self) -> Result<Manifest, DaemonError> {
        loop {
            let checked = self.take().and_then(|record| {
                match &record {
                    Some(record) if record.kind == ENTRY => _ = record.entry()?,
                    Some(record) if record.kind == ROOM => _ = record.json::<RoomHead>()?,
                    Some(record) if record.kind == BLOB => _ = record.blob()?,
                    Some(record) if [SETTING, FILE].contains(&record.kind) => _ = record.named()?,
                    _ => {}
                }
                Ok(record.is_some())
            });
            match checked {
                Ok(true) => {}
                Ok(false) => return Ok(self.manifest),
                Err(error) => return Err(self.about(error)),
            }
        }
    }
}

/// `None` at the end of the file.
fn read(from: &mut impl Read) -> Result<Option<Record>, StoreError> {
    let mut kind = [0];
    match from.read(&mut kind).map_err(StoreError::of_reading)? {
        0 => return Ok(None),
        _ => {}
    }
    let mut length = [0; 8];
    from.read_exact(&mut length)
        .map_err(StoreError::of_reading)?;
    let length = u64::from_le_bytes(length);
    if length > MAX_RECORD {
        return Err(broken());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    let read = from.take(length).read_to_end(&mut bytes);
    match read.map_err(StoreError::of_reading)? as u64 == length {
        true => Ok(Some(Record {
            kind: kind[0],
            bytes,
        })),
        false => Err(StoreError::of_reading(ErrorKind::UnexpectedEof.into())),
    }
}

/// The parts of one file, as a stream.
pub(super) struct Parts<'a> {
    pub(super) from: &'a mut Opened,
    pub(super) part: Zeroizing<Vec<u8>>,
    pub(super) at: usize,
}

impl Read for Parts<'_> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        while self.at == self.part.len() {
            let next = self.from.take_if(&[PART]).map_err(std::io::Error::other)?;
            match next {
                Some(next) => (self.part, self.at) = (next.bytes, 0),
                None => return Ok(0),
            }
        }
        let size = to.len().min(self.part.len() - self.at);
        to[..size].copy_from_slice(&self.part[self.at..self.at + size]);
        self.at += size;
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn an_entry_comes_back_as_it_was() {
        let stored = Stored {
            entry: Entry {
                author: MachineId([3; 32]),
                sequence: 7,
                timestamp: Timestamp {
                    millis: 1 << 40,
                    counter: 9,
                },
                lasting: true,
                hash: [4; 32],
                signature: [5; 64],
                body: b"body".to_vec(),
            },
            received: 1 << 41,
        };
        let bytes = entry_bytes(&stored);
        assert_eq!(entry_of(&bytes), Some(stored));
        let head = bytes.len() - 4;
        assert!((0..head).all(|cut| entry_of(&bytes[..cut]).is_none()));
    }

    #[test]
    fn a_length_that_is_too_large_uses_no_memory() {
        let mut bytes = vec![ENTRY];
        bytes.extend(u64::MAX.to_le_bytes());
        assert!(matches!(read(&mut &bytes[..]), Err(StoreError::Damaged(_))));
        // It says more than there is.
        let mut bytes = vec![ENTRY];
        bytes.extend(1_000_u64.to_le_bytes());
        bytes.extend([0; 10]);
        assert!(matches!(read(&mut &bytes[..]), Err(StoreError::Damaged(_))));
    }
}
