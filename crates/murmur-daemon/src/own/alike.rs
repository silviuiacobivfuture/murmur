//! Two machines in a room show each other that both keep what checks the password. The
//! mark that they tell in the room is no proof: all machines there hear it.

use murmur_core::MachineId;
use murmur_net::Peer;

use super::password::shared;
use crate::{DaemonError, hub::Hub};

const WHAT: &str = "murmur 2026-12-31 machines with the same password v1";

/// What only somebody with the verifier can make or check.
pub(super) struct Alike {
    key: [u8; 32],
    /// Fresh for each connection, and known to its two ends only.
    channel: [u8; 32],
    room: [u8; 16],
}

impl Alike {
    /// `group` keeps the password, and `room` is where the two machines meet.
    pub(super) fn new(group: &Hub, room: &Hub, peer: &Peer) -> Result<Self, DaemonError> {
        let verifier = group.with(|active| shared(&active.engine))?;
        let verifier = verifier.ok_or(DaemonError::NoRoom)?;
        Ok(Self {
            key: blake3::derive_key(WHAT, &verifier),
            channel: peer.channel_binding()?,
            room: room.room_id().ok_or(DaemonError::NoRoom)?,
        })
    }

    /// By `machine`, so that nobody can send back what they got. `code` is the invitation
    /// that it gives, or empty.
    fn hash(&self, machine: MachineId, code: &str) -> blake3::Hash {
        let mut hasher = blake3::Hasher::new_keyed(&self.key);
        hasher.update(&self.channel);
        hasher.update(&self.room);
        hasher.update(&machine.0);
        hasher.update(code.as_bytes());
        hasher.finalize()
    }

    pub(super) fn proof(&self, own: MachineId, code: &str) -> [u8; 32] {
        *self.hash(own, code).as_bytes()
    }

    pub(super) fn is_right(&self, other: MachineId, code: &str, proof: [u8; 32]) -> bool {
        // Compares in constant time.
        self.hash(other, code) == proof
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proof_is_of_one_machine_password_connection_room_and_code() {
        let new = |key, channel, room| Alike {
            key: [key; 32],
            channel: [channel; 32],
            room: [room; 16],
        };
        let (one, other) = (MachineId([1; 32]), MachineId([2; 32]));
        let proof = new(1, 1, 1).proof(one, "code");
        assert!(new(1, 1, 1).is_right(one, "code", proof));
        assert!(!new(1, 1, 1).is_right(other, "code", proof));
        assert!(!new(1, 1, 1).is_right(one, "", proof));
        for changed in [new(2, 1, 1), new(1, 2, 1), new(1, 1, 2)] {
            assert!(!changed.is_right(one, "code", proof));
        }
    }
}
