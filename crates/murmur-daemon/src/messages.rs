//! What the Human does with messages that they wrote, and with files on their way.

use std::sync::Arc;

use murmur_engine::EngineError;
use murmur_proto::{Activity, EntryId, MessageAsk, Reply, TransferAsk};

use crate::{
    DaemonError, files,
    hub::{Hub, lock, now},
};

pub(crate) fn handle(hub: &Hub, ask: MessageAsk) -> Result<Reply, DaemonError> {
    let reply = match ask {
        MessageAsk::TakeBack { messages } => {
            let messages = not_handed(hub, messages)?;
            hub.update(|engine| engine.take_back(&messages, now()))?;
            Reply::Done
        }
        MessageAsk::Again { messages, text } => {
            let messages = not_handed(hub, messages)?;
            let again = |engine: &mut murmur_engine::Engine| {
                engine.write_again(&messages, text.as_deref(), now())
            };
            Reply::Sent {
                messages: hub.update(again)?,
            }
        }
    };
    hub.tell(Activity::HistoryChanged);
    Ok(reply)
}

/// Those that an agent here does not get right now.
fn not_handed(hub: &Hub, mut messages: Vec<EntryId>) -> Result<Vec<EntryId>, DaemonError> {
    let handing = lock(&hub.handing);
    messages.retain(|id| !handing.contains(id));
    match messages.is_empty() {
        true => Err(EngineError::Arrived.into()),
        false => Ok(messages),
    }
}

pub(crate) fn transfers(hub: &Arc<Hub>, ask: &TransferAsk) -> Result<Reply, DaemonError> {
    match ask {
        TransferAsk::Cancel { id } => files::cancel(hub, *id),
        TransferAsk::Again { id } => files::again(hub, *id),
    }
}
