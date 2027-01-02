//! What is on its way, and who looks at it.

use std::net::IpAddr;

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Failure, PhoneId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Sending,
    Receiving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moving {
    Message,
    Clip,
    File,
}

/// Data on its way between this machine and another. It is complete when
/// `done` equals `total`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    /// Stays the same for all updates about one transfer.
    pub id: u64,
    pub direction: Direction,
    pub what: Moving,
    pub machine: Label,
    /// A file name, or empty.
    pub name: String,
    pub done: u64,
    pub total: u64,
    pub failed: bool,
    /// The file, if it is a picture that `Request::Preview` may show.
    #[serde(default)]
    pub picture: Option<[u8; 32]>,
    /// The Human stopped it here. `failed` is set too, for older programs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    /// Why it failed. Older programs do not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Box<Failure>>,
    /// The files that it belongs to, if there are several. They travel in their order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<Box<TransferSet>>,
}

/// Files that were copied, sent or pasted together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferSet {
    /// The same for all files of the set.
    pub id: u64,
    /// The place of this file in it, from 1.
    pub at: u32,
    pub of: u32,
    /// The bytes of the files before this one.
    pub before: u64,
    /// The bytes of all files.
    pub total: u64,
}

impl TransferSet {
    /// `None` for a file that is alone, or that is not among these.
    pub fn of(id: u64, sizes: &[u64], index: usize) -> Option<Box<Self>> {
        let (before, rest) = sizes.split_at_checked(index)?;
        let sum = |sizes: &[u64]| sizes.iter().fold(0u64, |sum, one| sum.saturating_add(*one));
        (sizes.len() > 1 && !rest.is_empty()).then(|| {
            Box::new(Self {
                id,
                at: index as u32 + 1,
                of: sizes.len() as u32,
                before: sum(before),
                total: sum(sizes),
            })
        })
    }
}

/// `Request::Transfers`: about a file, by the ID of its transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum TransferAsk {
    /// Stops it. murmur does not fetch this file by itself any more.
    Cancel { id: u64 },
    /// Fetches the rest of a file that stopped on its way to this machine.
    Again { id: u64 },
}

/// The last time a device reached the web page, signed in or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub address: IpAddr,
    /// Unix milliseconds.
    pub at: u64,
}

/// A phone or browser that is signed in on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: Label,
    /// Unix milliseconds.
    pub since: u64,
    /// The machine whose code or pass let it in, if it was another one.
    pub through: Option<Label>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<PhoneId>,
    /// When it last asked for something, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_knows_what_is_before_each_file() {
        let set = TransferSet::of(7, &[10, 20, 30], 1).unwrap();
        assert_eq!((set.at, set.of, set.before, set.total), (2, 3, 10, 60));
        assert_eq!(TransferSet::of(7, &[10], 0), None);
        assert_eq!(TransferSet::of(7, &[10, 20], 2), None);
        assert_eq!(
            TransferSet::of(7, &[u64::MAX, 20], 0).unwrap().total,
            u64::MAX
        );
    }
}
