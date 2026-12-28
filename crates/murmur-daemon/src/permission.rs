//! Whether a Claude may ask for permission in murmur. It uses the same dialogs
//! as questions; only who may ask and how long it waits is different.

use murmur_engine::EngineError;

use crate::{DaemonError, hub::Hub, start};

/// Only an orchestrator that murmur started has nobody at its terminal. For all
/// others Claude Code asks there, as always.
pub(crate) fn may_ask(hub: &Hub, claude_session: &str) -> Result<(), DaemonError> {
    if start::is_started(hub, claude_session) {
        return Ok(());
    }
    Err(EngineError::Unfinished.into())
}
