use std::{fmt, io};

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    InUse,
    WrongKey,
    /// Written by a version of murmur that stores data differently.
    OtherFormat,
    Damaged(String),
    DiskFull,
    /// Messages still work, but nothing larger is accepted.
    LowSpace,
    /// Something that should be stored could not be read.
    Unreadable(String),
    Io(String),
}

impl From<redb::Error> for StoreError {
    fn from(error: redb::Error) -> Self {
        match error {
            redb::Error::DatabaseAlreadyOpen => Self::InUse,
            redb::Error::Corrupted(detail) => Self::Damaged(detail),
            redb::Error::Io(error) if error.kind() == io::ErrorKind::StorageFull => Self::DiskFull,
            other => Self::Io(other.to_string()),
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull => Self::DiskFull,
            _ => Self::Io(error.to_string()),
        }
    }
}

macro_rules! from_redb {
    ($($source:ty),+) => {
        $(impl From<$source> for StoreError {
            fn from(error: $source) -> Self {
                redb::Error::from(error).into()
            }
        })+
    };
}

from_redb!(
    redb::DatabaseError,
    redb::TransactionError,
    redb::TableError,
    redb::StorageError,
    redb::CommitError
);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InUse => "murmur's data is already open",
            Self::WrongKey => "murmur's data cannot be unlocked",
            Self::OtherFormat => "this version of murmur cannot read this machine's data",
            Self::Damaged(_) => "murmur's data is damaged",
            Self::DiskFull => "the disk is full",
            Self::LowSpace => "the disk is almost full",
            Self::Unreadable(_) => "the file or folder could not be read",
            Self::Io(_) => "murmur's data could not be read or written",
        })
    }
}

impl std::error::Error for StoreError {}

impl Diagnostic for StoreError {
    fn code(&self) -> &'static str {
        match self {
            Self::InUse => "store.in_use",
            Self::WrongKey => "store.wrong_key",
            Self::OtherFormat => "store.other_format",
            Self::Damaged(_) => "store.damaged",
            Self::DiskFull => "store.disk_full",
            Self::LowSpace => "store.low_space",
            Self::Unreadable(_) => "file.unreadable",
            Self::Io(_) => "store.io",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::InUse => "another murmur daemon is running".into(),
            Self::WrongKey => "the key on this machine does not match the data".into(),
            Self::OtherFormat => "another version of murmur wrote it in a different form".into(),
            Self::Damaged(detail) | Self::Unreadable(detail) | Self::Io(detail) => detail.clone(),
            Self::DiskFull => "there is no space left for new messages".into(),
            Self::LowSpace => "the last space is kept for messages, so clips and files wait".into(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::InUse => "run `murmur status` to use it, or `murmur service restart`",
            Self::WrongKey => "restore the original key file, or join the session again",
            Self::OtherFormat => "run `murmur update`",
            Self::Damaged(_) => "run `murmur doctor`; other machines still hold shared history",
            Self::DiskFull => "free some space; murmur then continues by itself",
            Self::LowSpace => "free some space, then try again",
            Self::Unreadable(_) => "check that you may read everything in it, then try again",
            Self::Io(_) => "check the permissions of murmur's data folder",
        }
        .into()
    }
}
