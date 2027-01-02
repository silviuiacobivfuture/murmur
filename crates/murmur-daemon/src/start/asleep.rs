//! Claude Code puts a Claude without a terminal to sleep after about an hour in
//! which nothing happened, and its hook that waits for messages with it. This
//! wakes it when there is something for it.
//!
//! Waking one that runs would make a copy. So Claude Code is asked first, and
//! that takes a moment: it happens only if a message waits and no hook does.

use std::{path::Path, sync::Arc, time::Duration};

use murmur_proto::AgentStatus;
use tokio::time::Instant;

use super::{
    claude::Runner,
    known::{self, Place, Started},
};
use crate::{
    DaemonError, RoleError,
    drive::flags,
    house::House,
    hub::{Hub, lock, now},
    limits, router, tasks,
};

/// A hook begins to wait only a moment after the turn ended.
const GRACE: Duration = Duration::from_secs(2);
/// After this many attempts in vain, the Human has to look at it.
const ATTEMPTS: u32 = 3;
/// Without a hook and without a sign for this long, it may have died at work.
const SILENT_MILLIS: u64 = 10 * 60 * 1000;

/// What is known about one that has no hook.
#[derive(Default)]
pub(super) struct Care {
    /// When to ask Claude Code about it.
    due: Option<Instant>,
    attempts: u32,
    /// It is being asked now.
    busy: bool,
    /// The Human wants it back, also if nothing waits for it.
    wanted: bool,
    /// Its hook ended, which can mean anything.
    suspect: bool,
}

/// Its waiting hook ended. Returns whether murmur started it: then that does not
/// mean that it is gone.
pub(crate) fn hook_ended(hub: &Hub, claude_session: &str) -> bool {
    let is_started = super::is_in_background(hub, claude_session);
    if is_started {
        let mut all = lock(&hub.fleet.starts.care);
        all.entry(claude_session.to_owned()).or_default().suspect = true;
        hub.fleet.starts.look.notify_one();
    }
    is_started
}

/// The Human wants one back that ended.
pub(super) fn wake(hub: &Hub, claude_session: String) {
    if super::is_in_background(hub, &claude_session) {
        let care = Care {
            wanted: true,
            ..Care::default()
        };
        lock(&hub.fleet.starts.care).insert(claude_session, care);
        hub.fleet.starts.look.notify_one();
    }
}

/// Looks for some that need it, and returns when to look again at the latest.
pub(super) fn look(house: &Arc<House>, hub: &Arc<Hub>) -> Instant {
    let at = Instant::now();
    let mut next = at + house.timing.look;
    if !house.starter.as_ref().is_some_and(|one| one.background) {
        return next;
    }
    let mut is_open = false;
    let known = hub.with(|active| {
        is_open = router::may_start(&hub.fleet.starts, &active.engine)?;
        let mut found = Vec::new();
        for mut one in known::all(&active.engine, Place::Background) {
            let engine = &mut active.engine;
            let session = one.claude_session.clone();
            let names = engine.agents_where(|id| id == session);
            let Some(agent) = engine
                .agents()
                .into_iter()
                .find(|a| names.contains(&a.name))
            else {
                continue;
            };
            if one.ended && agent.status != AgentStatus::Offline {
                known::set_ended(engine, &session, false)?;
                one.ended = false;
            }
            let ready = engine.ready(&session, true)?;
            let has_word = ready.iter().any(limits::is_word);
            let has_message = !ready.is_empty();
            let has_message = has_message || tasks::has_news(hub, active, &session);
            // What the Human wrote wakes it, whatever its limits say.
            let has_message = has_message && (has_word || limits::may_wake(hub, active, &session));
            found.push((one, agent, has_message));
        }
        Ok::<_, DaemonError>(found)
    });
    let known = match known {
        Ok(known) => known,
        Err(error) => {
            hub.problem(&error);
            return next;
        }
    };
    for (one, agent, has_message) in known {
        let mut all = lock(&hub.fleet.starts.care);
        if lock(&hub.waits).contains_key(&one.claude_session) {
            all.remove(&one.claude_session);
            continue;
        }
        let care = all.entry(one.claude_session.clone()).or_default();
        // To wake one starts a Claude, so it needs the same yes.
        care.wanted &= is_open;
        let has_message = has_message && is_open;
        let is_silent = now().saturating_sub(agent.since) > SILENT_MILLIS;
        let is_needed = match agent.status {
            _ if care.wanted => true,
            _ if one.ended => false,
            // It gets its messages once it is done.
            AgentStatus::Working => is_silent || care.suspect,
            AgentStatus::Idle => has_message || care.suspect,
            // The daemon was restarted. If its hook lives, it comes back.
            AgentStatus::Offline => true,
        };
        if care.busy {
            continue;
        }
        if !is_needed {
            (care.due, care.attempts) = (None, 0);
            continue;
        }
        let pause = if care.wanted { Duration::ZERO } else { GRACE };
        let due = *care.due.get_or_insert(at + pause);
        if due > at {
            next = next.min(due);
            continue;
        }
        care.busy = true;
        let is_wanted = care.wanted || (has_message && agent.status != AgentStatus::Working);
        drop(all);
        let (house, hub) = (house.clone(), hub.clone());
        house.clone().spawn(async move {
            let session = one.claude_session.clone();
            let done = care_for(&house, &hub, &one, is_wanted).await;
            after(&house, &hub, &session, done);
        });
    }
    next
}

/// Notes when to look at it again.
fn after(house: &House, hub: &Hub, session: &str, done: Result<Found, DaemonError>) {
    let mut given_up = None;
    if let Some(care) = lock(&hub.fleet.starts.care).get_mut(session) {
        (care.busy, care.suspect) = (false, false);
        let pause = match done {
            Ok(Found::Running) => {
                care.wanted = false;
                house.timing.missing
            }
            Ok(Found::Asleep | Found::Gone) => {
                (care.wanted, care.attempts) = (false, 0);
                house.timing.look
            }
            // If its hook waits soon, all of this is forgotten.
            Ok(Found::Woken) | Err(_) => {
                care.attempts += 1;
                if care.attempts >= ATTEMPTS {
                    (care.wanted, care.attempts) = (false, 0);
                    given_up = Some(done.err().unwrap_or(RoleError::Silent.into()));
                }
                house.timing.start_silent
            }
        };
        care.due = Some(Instant::now() + pause);
    }
    if let Some(error) = given_up {
        hub.problem(&error);
        // Now the Human is asked what to do.
        let _ = hub.update(|engine| engine.agent_offline(session, now()));
        super::ended(hub, session);
    }
    hub.changed();
}

enum Found {
    Running,
    Asleep,
    Woken,
    Gone,
}

async fn care_for(
    house: &House,
    hub: &Hub,
    one: &Started,
    is_wanted: bool,
) -> Result<Found, DaemonError> {
    let starter = house.starter.as_ref().ok_or(RoleError::StartUnsupported)?;
    let runner = Runner::prepare(starter, &house.folder, &house.socket).await?;
    let session = &one.claude_session;
    let Some(listed) = runner.find(session).await? else {
        // Its options are gone as well, so it must not start without them.
        hub.update(|engine| engine.agent_offline(session, now()))?;
        hub.with(|active| known::forget(&active.engine, session))?;
        return Ok(Found::Gone);
    };
    let seen = |working: bool| {
        let see = |engine: &mut murmur_engine::Engine| {
            // It may have said that it ends while Claude Code was asked.
            let has_ended = |one: &Started| one.claude_session == *session && one.ended;
            match !is_wanted && known::all(engine, Place::Background).iter().any(has_ended) {
                true => Ok(()),
                false => engine.turn(session, working, false, None, None, now()),
            }
        };
        hub.update(see)
    };
    if listed.is_running() {
        seen(listed.is_busy())?;
        return Ok(Found::Running);
    }
    if is_wanted {
        let tune = hub.with(|active| Ok::<_, DaemonError>(flags(&active.engine, session)))?;
        runner
            .wake((session, &tune), Path::new(&one.folder), &one.marks)
            .await?;
        seen(false)?;
        return Ok(Found::Woken);
    }
    seen(false)?;
    Ok(Found::Asleep)
}
