//! Checks the signatures of many entries at once, which is most of the work when
//! a machine joins a session or was away for long.

use std::{
    num::NonZero,
    thread::{self, available_parallelism},
};

use murmur_core::Entry;
use murmur_net::verify_signature;
use murmur_proto::signing_bytes;

/// Fewer than this are checked sooner than a thread starts.
const PART: usize = 16;
const MAX_THREADS: usize = 8;

pub(crate) fn is_signed(session: &[u8; 16], entry: &Entry) -> bool {
    let signed = signing_bytes(session, entry);
    verify_signature(entry.author, &signed, &entry.signature)
}

/// Whether each entry is signed by its author. `None` for those that were not
/// checked, because they are few or `is_wanted` says no.
pub(crate) fn check(
    session: &[u8; 16],
    entries: &[Entry],
    is_wanted: impl Fn(&Entry) -> bool,
) -> Vec<Option<bool>> {
    let wanted: Vec<_> = entries.iter().map(|e| is_wanted(e).then_some(e)).collect();
    let count = wanted.iter().flatten().count();
    // Half of the computer stays free for what the Human does.
    let cores = available_parallelism().map_or(1, NonZero::get) / 2;
    let threads = (count / PART).min(cores).min(MAX_THREADS);
    if threads < 2 {
        return vec![None; entries.len()];
    }
    let look = |part: &[Option<&Entry>]| -> Vec<Option<bool>> {
        let looked = part.iter().map(|e| e.map(|e| is_signed(session, e)));
        looked.collect()
    };
    thread::scope(|scope| {
        let parts = wanted.chunks(entries.len().div_ceil(threads));
        let running: Vec<_> = parts
            .map(|part| {
                let started = thread::Builder::new().spawn_scoped(scope, move || look(part));
                (part.len(), started)
            })
            .collect();
        let results = running.into_iter().flat_map(|(length, started)| {
            let looked = started.ok().and_then(|thread| thread.join().ok());
            // Without a thread they are checked one by one later.
            looked.unwrap_or_else(|| vec![None; length])
        });
        results.collect()
    })
}

#[cfg(test)]
mod tests {
    use murmur_core::Timestamp;
    use murmur_net::MachineKey;

    use super::*;

    const SESSION: [u8; 16] = [7; 16];

    fn entries(count: u64) -> Vec<Entry> {
        let key = MachineKey::from_seed(&[1; 32]).unwrap();
        let signed = |sequence| {
            let mut entry = Entry {
                author: key.id(),
                sequence,
                timestamp: Timestamp::default(),
                lasting: false,
                hash: [0; 32],
                signature: [0; 64],
                body: Vec::new(),
            };
            entry.signature = key.sign(&signing_bytes(&SESSION, &entry)).unwrap();
            entry
        };
        (1..=count).map(signed).collect()
    }

    #[test]
    fn each_entry_gets_its_own_verdict() {
        let mut entries = entries(100);
        for index in [0, 37, 99] {
            entries[index].sequence += 1_000;
        }
        let verdicts = check(&SESSION, &entries, |entry| entry.sequence != 50);
        assert_eq!(verdicts.len(), entries.len());
        // A computer with few cores checks them one by one.
        if verdicts.iter().all(Option::is_none) {
            return;
        }
        for (index, verdict) in verdicts.iter().enumerate() {
            let expected = (index != 49).then_some(![0, 37, 99].contains(&index));
            assert_eq!(*verdict, expected, "{index}");
        }
    }

    #[test]
    fn a_few_entries_start_no_thread() {
        let entries = entries(2 * PART as u64 - 1);
        let verdicts = check(&SESSION, &entries, |_| true);
        assert!(verdicts.iter().all(Option::is_none));
    }
}
