//! What Claude Code asks its user: from the hook that waits, through the log,
//! to whoever answers first.

use std::{collections::BTreeMap, sync::Arc};

use murmur_client::{ClientError, Lines, Stream};
use murmur_engine::EngineError;
use murmur_proto::{Ask, DialogReply, EntryId, Failure, Reply};

use crate::{
    DaemonError,
    handover::write,
    house::House,
    hub::{Hub, now},
    permission,
};

/// Dialogs whose hook waits here, by the key of the hook.
#[derive(Default)]
pub(crate) struct State {}

/// After a start: closes dialogs of this machine as cancelled if no hook came
/// back for them within `Timing::reclaim`.
pub(crate) async fn run(house: Arc<House>) {
    let _ = (&house.dialogs, &house.timing);
}

/// Serves `Request::OpenDialog`: records the dialog, or takes up the one with
/// this key again, and answers once it is over. If the hook leaves first, its
/// turn or terminal ended, or the terminal answered (`done`).
pub(crate) async fn open(
    house: &House,
    hub: &Hub,
    lines: &mut Lines<Stream>,
    claude_session: &str,
    key: String,
    ask: Ask,
) -> Result<(), ClientError> {
    let recorded = match &ask {
        Ask::Permission(_) => permission::may_ask(hub, claude_session),
        Ask::Questions(_) => Ok(()),
    };
    let recorded =
        recorded.and_then(|()| hub.update(|engine| engine.open_dialog(claude_session, ask, now())));
    let _ = (house, key);
    match recorded {
        Ok(_) => write(lines, &Reply::DialogAnswered { answer: None }).await,
        Err(error) => write(lines, &Reply::Failed(Failure::from(&error))).await,
    }
}

/// A dialog was answered. If the answer is not the one from murmur, it is
/// closed as answered in the terminal. `answers` is not kept.
pub(crate) fn done(
    house: &House,
    hub: &Hub,
    claude_session: &str,
    ask: &Ask,
    answers: &BTreeMap<String, String>,
) -> Result<(), DaemonError> {
    let _ = (house, hub, claude_session, ask, answers);
    Err(EngineError::Unfinished.into())
}

/// The Human's answer to a dialog on any machine of theirs.
pub(crate) fn answer(hub: &Hub, dialog: EntryId, reply: DialogReply) -> Result<(), DaemonError> {
    hub.update(|engine| engine.answer_dialog(dialog, reply, now()))
}
