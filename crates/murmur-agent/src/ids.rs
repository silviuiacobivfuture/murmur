//! IDs as the CLI shows them, and positions in the history.

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{EntryId, MachineInfo};

use crate::AgentError;

/// The same short form as the CLI. Enough to tell a personal set of machines
/// apart; longer forms also work.
pub(crate) fn short(id: EntryId) -> String {
    format!("{}-{}", hex(&id.author.0[..3]), id.sequence)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Finds the machine a message ID starts with.
pub(crate) fn parse(typed: &str, machines: &[MachineInfo]) -> Result<EntryId, AgentError> {
    let unknown = || AgentError::MessageId(typed.into());
    let (author, sequence) = typed.trim().rsplit_once('-').ok_or_else(unknown)?;
    let sequence = sequence.parse().map_err(|_| unknown())?;
    let mut found = machines.iter().filter(|m| is_prefix(author, &m.id.0));
    match (found.next(), found.next()) {
        (Some(MachineInfo { id, .. }), None) => Ok(EntryId {
            author: MachineId(id.0),
            sequence,
        }),
        _ => Err(unknown()),
    }
}

pub(crate) fn is_prefix(typed: &str, bytes: &[u8]) -> bool {
    !typed.is_empty() && hex(bytes).starts_with(&typed.to_ascii_lowercase())
}

/// A complete hash, or `None` if it is anything else.
pub(crate) fn full_hash(typed: &str) -> Option<[u8; 32]> {
    if typed.len() != 64 || !typed.is_ascii() {
        return None;
    }
    let mut hash = [0; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(typed.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(hash)
}

pub(crate) fn position(at: Timestamp) -> String {
    format!("{}.{}", at.millis, at.counter)
}

/// The position that makes the history start with the entry at `at`.
pub(crate) fn position_after(at: Timestamp) -> String {
    position(Timestamp {
        counter: at.counter.saturating_add(1),
        ..at
    })
}

pub(crate) fn parse_position(typed: &str) -> Result<Timestamp, AgentError> {
    let parsed = typed.trim().split_once('.').and_then(|(millis, counter)| {
        Some(Timestamp {
            millis: millis.parse().ok()?,
            counter: counter.parse().ok()?,
        })
    });
    parsed.ok_or_else(|| AgentError::Cursor(typed.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(id: u8) -> MachineInfo {
        MachineInfo {
            id: MachineId([id; 32]),
            name: "desk".parse().unwrap(),
            is_this: false,
            online: true,
            round_trip_micros: None,
            queued: 0,
            agents: vec![],
            facts: None,
            human: None,
            is_foreign: false,
        }
    }

    #[test]
    fn message_ids_round_trip() {
        let id = EntryId {
            author: MachineId([0xa1; 32]),
            sequence: 42,
        };
        assert_eq!(short(id), "a1a1a1-42");
        let machines = [machine(0xa1), machine(0xb2)];
        for typed in ["a1a1a1-42", " A1-42 ", &format!("{}-42", hex(&[0xa1; 32]))] {
            assert_eq!(parse(typed, &machines), Ok(id), "{typed}");
        }
        for typed in ["", "42", "-42", "a1a1a1", "c3-42", "a1-x"] {
            assert!(parse(typed, &machines).is_err(), "{typed}");
        }
        assert!(parse("a1-42", &[machine(0xa1), machine(0xa1)]).is_err());
    }

    #[test]
    fn positions_and_hashes_round_trip() {
        let at = Timestamp {
            millis: 5,
            counter: 2,
        };
        assert_eq!(parse_position(&position(at)), Ok(at));
        assert!(parse_position("yesterday").is_err());
        assert_eq!(full_hash(&hex(&[7; 32])), Some([7; 32]));
        assert_eq!(full_hash(&"é".repeat(32)), None);
        assert_eq!(full_hash("07"), None);
    }
}
