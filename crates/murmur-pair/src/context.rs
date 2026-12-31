//! Binds a pairing attempt to one room, two machines and one connection.

use murmur_core::MachineId;

/// What both sides of an exchange agree on, or it fails.
pub trait Bind {
    #[doc(hidden)]
    fn encode(&self) -> Vec<u8>;
}

/// Both sides must build an identical context or pairing fails. This stops a
/// handshake being relayed to another machine or connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// All zero if the joiner was not told which room this is. The keys and
    /// the channel still bind the attempt to these two machines.
    pub room: [u8; 16],
    pub joiner: MachineId,
    pub responder: MachineId,
    /// Keying material exported from the TLS connection.
    pub channel: [u8; 32],
}

impl Bind for Context {
    /// Every field has a fixed length, so the encoding is unambiguous.
    fn encode(&self) -> Vec<u8> {
        [
            b"murmur-pair-v1".as_slice(),
            &self.room,
            &self.joiner.0,
            &self.responder.0,
            &self.channel,
        ]
        .concat()
    }
}

/// Binds a proof that the Human is behind something to that, and to the same as
/// `Context`. The machine that is asked keeps the verifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asking {
    pub room: [u8; 16],
    pub asker: MachineId,
    pub asked: MachineId,
    pub channel: [u8; 32],
    /// BLAKE3 of the request, with which secret it is about.
    pub request: [u8; 32],
}

impl Bind for Asking {
    /// As that of `Context`, with another beginning, so that neither passes for the
    /// other.
    fn encode(&self) -> Vec<u8> {
        [
            b"murmur-prove-v1".as_slice(),
            &self.room,
            &self.asker.0,
            &self.asked.0,
            &self.channel,
            &self.request,
        ]
        .concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both sides build it, and the other one can be an older murmur. What an old
    /// verifier still accepts is tested in murmur-daemon.
    #[test]
    fn the_context_never_changes() {
        let context = Context {
            room: [1; 16],
            joiner: MachineId([2; 32]),
            responder: MachineId([3; 32]),
            channel: [4; 32],
        };
        let bytes = [
            b"murmur-pair-v1".as_slice(),
            &[1; 16],
            &[2; 32],
            &[3; 32],
            &[4; 32],
        ];
        assert_eq!(context.encode(), bytes.concat());
    }
}
