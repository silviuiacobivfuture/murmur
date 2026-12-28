//! Shows what an agent did, here or on another machine of this Human. It is
//! read from Claude Code's transcript when somebody looks, and never kept.

mod lines;
mod local;
mod parse;
mod remote;

use std::path::Path;

use murmur_engine::EngineError;
use murmur_net::Peer;
use murmur_proto::{BlockAsk, BlockText, WorkAnswer, WorkAsk, WorkPage, WorkRefusal};

use crate::{DaemonError, hub::Hub};

/// How many read at once. In `Fleet`, since other machines ask without a
/// `House`.
#[derive(Default)]
pub(crate) struct State {}

/// Remembers where the transcript of an instance is. The path must be of the
/// form that Claude Code uses, and belong to this instance.
pub(crate) fn remember(hub: &Hub, claude_session: &str, path: &Path) -> Result<(), DaemonError> {
    let _ = (hub, claude_session, path);
    Err(EngineError::Unfinished.into())
}

/// A page of what an agent did, from wherever it runs.
pub(crate) async fn page(hub: &Hub, ask: WorkAsk) -> Result<WorkPage, DaemonError> {
    let _ = (&hub.fleet.work, ask);
    Err(EngineError::Unfinished.into())
}

/// More of one text.
pub(crate) async fn block(hub: &Hub, ask: BlockAsk) -> Result<BlockText, DaemonError> {
    let _ = (hub, ask);
    Err(EngineError::Unfinished.into())
}

/// Answers another machine, whose question is `PeerWork` as JSON. Only for
/// machines of this Human, and only if the session has a PIN.
pub(crate) async fn answer(hub: &Hub, peer: &Peer, ask: &str) -> WorkAnswer {
    let _ = (hub, peer, ask);
    WorkAnswer::Refused(WorkRefusal::Unknown)
}
