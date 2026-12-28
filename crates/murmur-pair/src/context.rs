//! Binds a pairing attempt to one session, two machines and one connection.

use murmur_core::MachineId;

/// Both sides must build an identical context or pairing fails. This stops a
/// handshake being relayed to another machine or connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// All zero if the joiner was not told which session this is. The keys and
    /// the channel still bind the attempt to these two machines.
    pub session: [u8; 16],
    pub joiner: MachineId,
    pub responder: MachineId,
    /// Keying material exported from the TLS connection.
    pub channel: [u8; 32],
}

impl Context {
    /// Every field has a fixed length, so the encoding is unambiguous.
    pub(crate) fn encode(&self) -> Vec<u8> {
        [
            b"murmur-pair-v1".as_slice(),
            &self.session,
            &self.joiner.0,
            &self.responder.0,
            &self.channel,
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
            session: [1; 16],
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
