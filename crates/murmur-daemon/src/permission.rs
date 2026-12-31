//! Whether a Claude may ask for permission in murmur. It uses the same dialogs
//! as questions; only who may ask and how long it waits is different.

use murmur_engine::EngineError;

use crate::{DaemonError, hub::Hub, start};

/// Only for a Claude that murmur started: nobody may be at its terminal, or it has none.
/// For all others Claude Code asks there, as always, so their hook gets the error on
/// which it says nothing.
pub(crate) fn may_ask(hub: &Hub, claude_session: &str) -> Result<(), DaemonError> {
    match start::is_started(hub, claude_session) {
        true => may_allow(hub),
        false => Err(EngineError::NotEnabled.into()),
    }
}

/// The Human may have removed the PIN since the start. Then nothing shows that
/// it is they who allow something, and not another program.
pub(crate) fn may_allow(hub: &Hub) -> Result<(), DaemonError> {
    hub.with(|active| start::require_pin(&active.engine))
}
