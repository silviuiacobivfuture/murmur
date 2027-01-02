//! What the Human does with messages that they wrote, and with files on their way.

use std::sync::Arc;

use murmur_engine::{Draft, EngineError};
use murmur_proto::{Activity, EntryId, MessageAsk, Reply, Request, Sender, TransferAsk};

use crate::{
    DaemonError, files,
    house::House,
    hub::{Hub, lock, now},
    router,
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

/// Writes a message for an agent or for the Human, who was checked before.
pub(crate) fn send(house: &House, hub: &Hub, request: Request) -> Result<Reply, DaemonError> {
    let Request::Send {
        from,
        to,
        text,
        files,
        reply_to,
        why,
        next,
        together,
    } = request
    else {
        return Err(EngineError::Internal.into());
    };
    let attachments = files::import(&*hub.blobs()?, &files)?;
    let count = attachments.len();
    let words = (from == Sender::User).then(|| text.clone());
    let draft = Draft {
        text,
        attachments,
        reply_to,
        why: router::why_of(&from, why),
        next,
        together,
        ..Draft::default()
    };
    let messages = hub.update(|engine| engine.send(from, &to, draft, now()))?;
    hub.tell(Activity::HistoryChanged);
    if let Some(words) = words {
        router::went(house, hub, (&words, count), &messages);
    }
    Ok(Reply::Sent { messages })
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
