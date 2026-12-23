//! Works out which log entries a reconnecting peer is missing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Timestamp;

/// A machine's Ed25519 public key. This is its only identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MachineId(pub [u8; 32]);

/// One record in a machine's append-only log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub author: MachineId,
    pub sequence: u64,
    pub timestamp: Timestamp,
    /// Whether it shapes the session for good, such as a change of members. The
    /// body of any other entry is deleted when it is old.
    pub lasting: bool,
    /// BLAKE3 hash of the body.
    pub hash: [u8; 32],
    /// The author's signature of everything but the body, so entries can be
    /// relayed by any member, even without their body.
    pub signature: [u8; 64],
    /// Empty once it was deleted. No event is encoded as nothing.
    pub body: Vec<u8>,
}

impl Entry {
    pub fn is_short(&self) -> bool {
        self.body.is_empty()
    }
}

/// Inclusive range of entries written by `author`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub author: MachineId,
    pub first: u64,
    pub last: u64,
}

/// Highest contiguous sequence number seen per author. Sequences start at 1.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionVector(BTreeMap<MachineId, u64>);

impl FromIterator<(MachineId, u64)> for VersionVector {
    fn from_iter<I: IntoIterator<Item = (MachineId, u64)>>(heads: I) -> Self {
        Self(heads.into_iter().collect())
    }
}

impl VersionVector {
    pub fn seen(&self, author: MachineId) -> u64 {
        self.0.get(&author).copied().unwrap_or(0)
    }

    /// Records an entry if it is the next one. Returns false for a duplicate
    /// or a gap, neither of which may be applied.
    pub fn advance(&mut self, author: MachineId, sequence: u64) -> bool {
        let is_next = self.seen(author).checked_add(1) == Some(sequence);
        if is_next {
            self.0.insert(author, sequence);
        }
        is_next
    }

    /// Adds everything `other` has seen.
    pub fn merge(&mut self, other: &Self) {
        for (&author, &last) in &other.0 {
            let seen = self.0.entry(author).or_insert(last);
            *seen = last.max(*seen);
        }
    }

    /// Entries we hold that `peer` lacks.
    pub fn missing_from<'a>(&'a self, peer: &'a Self) -> impl Iterator<Item = Range> + 'a {
        self.0.iter().filter_map(|(&author, &last)| {
            let seen = peer.seen(author);
            (last > seen).then(|| Range {
                author,
                first: seen + 1,
                last,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: MachineId = MachineId([1; 32]);
    const B: MachineId = MachineId([2; 32]);

    fn vector(entries: &[(MachineId, u64)]) -> VersionVector {
        let mut vector = VersionVector::default();
        for &(author, last) in entries {
            for sequence in 1..=last {
                assert!(vector.advance(author, sequence));
            }
        }
        vector
    }

    #[test]
    fn rejects_duplicates_and_gaps() {
        let mut seen = vector(&[(A, 2)]);
        assert!(!seen.advance(A, 2));
        assert!(!seen.advance(A, 4));
        assert!(seen.advance(A, 3));
    }

    #[test]
    fn exchange_converges_after_a_partition() {
        let mut left = vector(&[(A, 5), (B, 1)]);
        let mut right = vector(&[(A, 2), (B, 4)]);
        let to_right: Vec<_> = left.missing_from(&right).collect();
        let to_left: Vec<_> = right.missing_from(&left).collect();
        assert_eq!(
            to_right,
            [Range {
                author: A,
                first: 3,
                last: 5
            }]
        );
        for (target, ranges) in [(&mut right, to_right), (&mut left, to_left)] {
            for range in ranges {
                for sequence in range.first..=range.last {
                    assert!(target.advance(range.author, sequence));
                }
            }
        }
        assert_eq!(left, right);
        assert_eq!(left.missing_from(&right).count(), 0);
    }
}
