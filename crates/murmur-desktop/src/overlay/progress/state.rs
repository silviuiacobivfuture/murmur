//! How far a file is, and why it stopped.

use murmur_proto::Transfer;

use crate::text::one_line;

const MAX_WHY: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    Moving,
    Done,
    Stopped,
    /// Why, and what to do.
    Failed {
        why: String,
        fix: String,
    },
}

pub(super) fn of(transfer: &Transfer) -> State {
    match transfer.failed {
        true if transfer.cancelled => State::Stopped,
        true => match &transfer.why {
            Some(failure) => State::Failed {
                why: one_line(&format!("{}: {}", failure.message, failure.why), MAX_WHY),
                fix: one_line(&failure.fix, MAX_WHY),
            },
            // An older daemon.
            None => State::Failed {
                why: "The connection ended before all of it was there".into(),
                fix: "run `murmur status` to see if that machine is online".into(),
            },
        },
        false if transfer.done >= transfer.total => State::Done,
        false => State::Moving,
    }
}
