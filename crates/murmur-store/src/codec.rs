//! How a log entry is laid out on disk, before it is encrypted.

use murmur_core::{Entry, MachineId, Timestamp};

pub(crate) fn encode(entry: &Entry, received: u64) -> Vec<u8> {
    [
        received.to_le_bytes().as_slice(),
        &entry.timestamp.millis.to_le_bytes(),
        &entry.timestamp.counter.to_le_bytes(),
        &[u8::from(entry.lasting)],
        &entry.hash,
        &entry.signature,
        &entry.body,
    ]
    .concat()
}

/// Returns the entry and when it was received.
pub(crate) fn decode(author: MachineId, sequence: u64, bytes: &[u8]) -> Option<(Entry, u64)> {
    let (received, rest) = bytes.split_first_chunk()?;
    let (millis, rest) = rest.split_first_chunk()?;
    let (counter, rest) = rest.split_first_chunk()?;
    let (lasting, rest) = rest.split_first()?;
    let (hash, rest) = rest.split_first_chunk()?;
    let (signature, body) = rest.split_first_chunk()?;
    let entry = Entry {
        author,
        sequence,
        timestamp: Timestamp {
            millis: u64::from_le_bytes(*millis),
            counter: u32::from_le_bytes(*counter),
        },
        lasting: *lasting != 0,
        hash: *hash,
        signature: *signature,
        body: body.to_vec(),
    };
    Some((entry, u64::from_le_bytes(*received)))
}
