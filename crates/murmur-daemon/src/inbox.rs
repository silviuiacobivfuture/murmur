//! What waits for the Human, in all sessions of this machine.

use murmur_engine::{Engine, EngineError};
use murmur_proto::{EntryId, Reply};

use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub},
    takeover,
};

/// How much waits in one session: everything in the inbox but answers that were
/// not read.
pub(crate) fn waiting(house: &House, hub: &Hub, active: &Active) -> usize {
    let engine = &active.engine;
    engine.approvals().len()
        + engine.questions().len()
        + engine.dialogs().len()
        + takeover::requests(house, hub, active).len()
}

/// Answers `Request::Inbox`: what blocks an agent first, then answers that were
/// not read, each oldest first, and at most `INBOX_ITEMS`.
pub(crate) fn list(house: &House) -> Result<Reply, DaemonError> {
    let _ = house;
    Err(EngineError::Unfinished.into())
}

/// The answers that the Human read on this machine, for its facts.
pub(crate) fn read(engine: &Engine) -> Vec<EntryId> {
    let _ = engine;
    Vec::new()
}

/// Remembers that the Human read these, and tells the other machines.
pub(crate) fn mark(hub: &Hub, answers: &[EntryId]) -> Result<(), DaemonError> {
    let _ = (hub, answers);
    Err(EngineError::Unfinished.into())
}
