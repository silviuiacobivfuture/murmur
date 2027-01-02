//! What Claude Code asks its user: from the hook that waits, through the log,
//! to whoever answers first.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};

use murmur_client::ClientError;
use murmur_core::answer_text;
use murmur_engine::{DialogError, Engine, EngineError};
use murmur_proto::{
    Activity, Ask, Closed, DialogReply, EntryId, Event, Failure, Reply, Request, decode, encode,
};
use serde::{Deserialize, Serialize};

use crate::{
    DaemonError,
    handover::Waiting,
    house::House,
    hub::{Hub, lock, now},
    limits,
    lines::Lines,
    permission,
};

/// The setting with the dialogs of this machine that may not be over.
const HELD: &str = "dialogs";
const MAX_KEY: usize = 64;

/// The newest connection of each hook that waits here, by the key of the hook.
#[derive(Default)]
pub(crate) struct State {
    hooks: Mutex<HashMap<String, u64>>,
}

/// Which hook and Claude a dialog belongs to. The log does not say it, and it has
/// to outlast a restart.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Held {
    key: String,
    claude_session: String,
    dialog: EntryId,
}

fn held(engine: &Engine) -> Result<Vec<Held>, DaemonError> {
    let stored = engine.setting(HELD)?;
    // What cannot be read belongs to hooks that are gone.
    Ok(stored
        .and_then(|bytes| decode(&bytes).ok())
        .unwrap_or_default())
}

fn hold(engine: &Engine, all: &[Held]) -> Result<(), DaemonError> {
    let bytes = encode(&all).map_err(|_| EngineError::Internal)?;
    Ok(engine.set_setting(HELD, &bytes)?)
}

/// Closes dialogs of this machine as cancelled if no hook waits for them. After
/// a start, hooks have `Timing::reclaim` to come back.
pub(crate) async fn run(house: Arc<House>) {
    loop {
        tokio::time::sleep(house.timing.reclaim).await;
        for room in house.rooms() {
            if let Err(error) = sweep(&house, &room.hub) {
                room.hub.problem(&error);
            }
        }
    }
}

fn sweep(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    if !hub.is_in_room() || hub.is_removed() {
        return Ok(());
    }
    // Under the engine's lock, since a hook is noted before its dialog.
    let look = |engine: &Engine| {
        let mut all = held(engine)?;
        let before = all.len();
        let hooks = lock(&house.dialogs.hooks);
        all.retain(|one| hooks.contains_key(&one.key));
        let mut left = engine.own_dialogs();
        left.retain(|(id, _)| !all.iter().any(|one| one.dialog == *id));
        let is_done = left.is_empty() && all.len() == before;
        Ok::<_, DaemonError>((!is_done).then_some((all, left)))
    };
    if hub.with(|active| look(&active.engine))?.is_none() {
        return Ok(());
    }
    hub.update(|engine| {
        if let Some((all, left)) = look(engine)? {
            for (dialog, _) in left {
                engine.close_dialog(dialog, Closed::Cancelled, now())?;
            }
            hold(engine, &all)?;
        }
        Ok::<_, DaemonError>(())
    })?;
    hub.tell(Activity::HistoryChanged);
    Ok(())
}

/// Serves `Request::OpenDialog`: records the dialog, or takes up the one with
/// this key again, and answers once it is over. If the hook leaves first, its
/// turn or terminal ended. That the terminal answered only `done` tells.
pub(crate) async fn open(
    house: &House,
    hub: &Hub,
    lines: &mut Lines,
    claude_session: &str,
    key: String,
    ask: Ask,
) -> Result<(), ClientError> {
    let mut changes = hub.changes.subscribe();
    let waiting = Waiting::begin(&house.dialogs.hooks, &key, hub.next_id());
    // Questions wait for as long as Claude does.
    let limit = matches!(ask, Ask::Permission(_)).then_some(house.timing.permission);
    let expires = async {
        match limit {
            Some(limit) => tokio::time::sleep(limit).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(expires);
    let mut is_expired = false;
    let dialog = match begin(hub, claude_session, &key, ask) {
        Ok(dialog) => dialog,
        Err(error) => return lines.write(&Reply::Failed(Failure::from(&error))).await,
    };
    loop {
        changes.borrow_and_update();
        // The same hook came back on another connection.
        if !waiting.is_newest() {
            return lines.write(&Reply::DialogAnswered { answer: None }).await;
        }
        match progress(hub, claude_session, dialog) {
            Ok(Some(answer)) => return lines.write(&Reply::DialogAnswered { answer }).await,
            Ok(None) => {}
            Err(error) => return lines.write(&Reply::Failed(Failure::from(&error))).await,
        }
        tokio::select! {
            _ = changes.changed() => {}
            () = &mut expires, if !is_expired => {
                is_expired = true;
                if let Err(error) = expire(hub, dialog) {
                    return lines.write(&Reply::Failed(Failure::from(&error))).await;
                }
            }
            // The hook ended, or the Claude it belongs to did.
            _ = lines.read::<Request>() => {
                if waiting.is_newest() && let Err(error) = close(hub, dialog, Closed::Cancelled) {
                    hub.problem(&error);
                }
                return Err(ClientError::Disconnected);
            }
        }
    }
}

fn begin(hub: &Hub, claude_session: &str, key: &str, ask: Ask) -> Result<EntryId, DaemonError> {
    if key.is_empty() || key.len() > MAX_KEY {
        return Err(DialogError::Invalid.into());
    }
    // Before anything changes, so that nobody notices those who may not ask.
    let known = hub.with(|active| {
        active.engine.address(claude_session)?;
        held(&active.engine)
    })?;
    let is_same = |one: &Held| one.key == key && one.claude_session == claude_session;
    if let Some(one) = known.into_iter().find(is_same) {
        // Whoever waited for it until now has to notice.
        hub.changes.send_modify(|count| *count += 1);
        return Ok(one.dialog);
    }
    if let Ask::Permission(_) = &ask {
        permission::may_ask(hub, claude_session)?;
    }
    let dialog = hub.update(|engine| {
        let dialog = engine.open_dialog(claude_session, ask, now())?;
        let mut all = held(engine)?;
        all.push(Held {
            key: key.to_owned(),
            claude_session: claude_session.to_owned(),
            dialog,
        });
        hold(engine, &all)?;
        Ok::<_, DaemonError>(dialog)
    })?;
    hub.tell(Activity::HistoryChanged);
    Ok(dialog)
}

/// What the hook is to be told, once the dialog is over.
fn progress(
    hub: &Hub,
    claude_session: &str,
    dialog: EntryId,
) -> Result<Option<Option<DialogReply>>, DaemonError> {
    loop {
        let (end, reply, is_enabled) = hub.with(|active| {
            let engine = &mut active.engine;
            let is_enabled = engine.address(claude_session).is_ok();
            let reply = engine.dialog_reply(dialog);
            Ok::<_, DaemonError>((engine.dialog_end(dialog), reply, is_enabled))
        })?;
        match (end, reply) {
            (Some(_), reply) => return Ok(Some(reply.map(|(_, reply)| reply))),
            // It was disabled, dismissed, or moved to another room.
            (None, _) if !is_enabled => close(hub, dialog, Closed::Cancelled)?,
            // Written down before Claude gets it, so that all agree on it.
            (None, Some((answer, _))) => close(hub, dialog, Closed::Murmur(answer))?,
            (None, None) => return Ok(None),
        }
    }
}

/// Nobody allowed it in time. An answer that arrived just now still counts.
fn expire(hub: &Hub, dialog: EntryId) -> Result<(), DaemonError> {
    hub.update(|engine| match engine.dialog_reply(dialog) {
        Some(_) => Ok(()),
        None => engine.close_dialog(dialog, Closed::Expired, now()),
    })?;
    hub.tell(Activity::HistoryChanged);
    Ok(())
}

fn close(hub: &Hub, dialog: EntryId, how: Closed) -> Result<(), DaemonError> {
    hub.update(|engine| engine.close_dialog(dialog, how, now()))?;
    hub.tell(Activity::HistoryChanged);
    Ok(())
}

/// A dialog was answered. If the answer is not the one from murmur, it is
/// closed as answered in the terminal. `answers` is not kept.
pub(crate) fn done(
    hub: &Hub,
    claude_session: &str,
    ask: &Ask,
    answers: &BTreeMap<String, String>,
) -> Result<(), DaemonError> {
    let found = hub.with(|active| {
        let engine = &active.engine;
        for one in held(engine)? {
            let end = engine.dialog_end(one.dialog);
            let is_it = one.claude_session == claude_session
                && matches!(end, None | Some(Closed::Murmur(_)))
                && matches!(
                    engine.entry(one.dialog)?.map(|item| item.event),
                    Some(Event::Dialog(dialog)) if dialog.ask == *ask
                );
            if is_it {
                let reply = engine.dialog_reply(one.dialog).filter(|_| end.is_some());
                let is_ours = reply.is_some_and(|(_, reply)| may_be(ask, &reply, answers));
                return Ok(Some((one, is_ours)));
            }
        }
        Ok::<_, DaemonError>(None)
    })?;
    let Some((one, is_ours)) = found else {
        return Ok(());
    };
    // The Human answered, here or on another screen.
    hub.with(|active| limits::word(&active.engine, claude_session))?;
    if !is_ours {
        close(hub, one.dialog, Closed::Terminal)?;
    }
    release(hub, |other| *other == one)
}

/// Whether Claude can have got this reply. If Claude Code tells it in a way that
/// is not known here, nothing speaks against it.
fn may_be(ask: &Ask, reply: &DialogReply, answers: &BTreeMap<String, String>) -> bool {
    let (Ask::Questions(all), DialogReply::Picks(picks)) = (ask, reply) else {
        return true;
    };
    all.iter().zip(picks).all(|(choice, pick)| {
        let options = pick.options.iter();
        let labels: Vec<_> = options
            .filter_map(|option| choice.options.get(usize::from(*option)))
            .map(|option| option.label.as_str())
            .collect();
        let expected = answer_text(&labels, &pick.other, choice.several);
        answers.get(&choice.text).is_none_or(|got| *got == expected)
    })
}

/// Forgets which hook some dialogs belong to.
fn release(hub: &Hub, is_over: impl Fn(&Held) -> bool) -> Result<(), DaemonError> {
    hub.with(|active| {
        let mut all = held(&active.engine)?;
        all.retain(|one| !is_over(one));
        hold(&active.engine, &all)
    })
}

/// Closes the dialogs of a Claude whose turn ended, or that has a new prompt.
/// Its hook may not notice, and `Request::DialogDone` can get lost.
pub(crate) fn end_with(hub: &Hub, request: &Request) {
    let claude_session = match request {
        Request::AgentOffline { claude_session } => claude_session,
        Request::Turn {
            claude_session,
            working,
            by_user,
            activity,
            answer,
            ..
        } => {
            // Without either, a hook only says that the agent is still there.
            let says_more =
                answer.is_some() || activity.as_ref().is_some_and(|text| !text.is_empty());
            let is_new = if *working { *by_user } else { says_more };
            if !is_new {
                return;
            }
            claude_session
        }
        _ => return,
    };
    let ended = hub.with(|active| {
        let mut all = held(&active.engine)?;
        all.retain(|one| one.claude_session == *claude_session);
        Ok::<_, DaemonError>(all)
    });
    // Without a room there is no dialog either.
    let Some(ended) = ended.ok().filter(|ended| !ended.is_empty()) else {
        return;
    };
    let closed = ended
        .iter()
        .try_for_each(|one| close(hub, one.dialog, Closed::Cancelled))
        .and_then(|()| release(hub, |one| ended.contains(one)));
    if let Err(error) = closed {
        hub.problem(&error);
    }
}

/// The Human's answer to a dialog on any machine of theirs.
pub(crate) fn answer(hub: &Hub, dialog: EntryId, reply: DialogReply) -> Result<(), DaemonError> {
    if reply == DialogReply::Allow(true) {
        permission::may_allow(hub)?;
    }
    hub.update(|engine| engine.answer_dialog(dialog, reply, now()))?;
    hub.tell(Activity::HistoryChanged);
    Ok(())
}
