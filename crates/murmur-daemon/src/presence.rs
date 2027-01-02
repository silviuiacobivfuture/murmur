//! Follows the Claude processes themselves. One that is killed, or whose terminal
//! is closed, may not say that it ends, and one that is there may have no hook
//! that waits, for example after the daemon was restarted.

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
    time::Duration,
};

use murmur_client::instances::{Note, is_running, notes};
use murmur_proto::{AgentStatus, TurnEnd};
use tokio::{task::block_in_place, time::sleep};

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    start,
    tasks::turns,
};

/// On macOS it takes a program to ask, and not only a look.
const LOOK: Duration = Duration::from_secs(if cfg!(target_os = "macos") { 4 } else { 2 });
/// A Claude says that it ends a moment before it does, and a session that it
/// left with `/clear` is noted until the next one begins.
const LEAVING_MILLIS: u64 = 5_000;
/// Looks in vain before an agent is closed. In between, a Claude that was opened
/// again right away has written its note.
const LOOKS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Claude {
    There,
    Gone,
    /// Nothing changes then.
    Unknown,
}

/// What earlier looks found, by Claude session.
#[derive(Default)]
struct Seen {
    /// The process it was in last, and when that began.
    processes: HashMap<String, (u32, String)>,
    missed: HashMap<String, u32>,
}

pub(crate) async fn run(house: Arc<House>) {
    let mut seen = Seen::default();
    loop {
        block_in_place(|| look(&house, &mut seen));
        sleep(LOOK).await;
    }
}

/// Whether a Claude process is in this session right now.
pub(crate) fn is_there(hub: &Hub, claude_session: &str) -> bool {
    block_in_place(|| noted(&notes(&hub.socket), claude_session).0 == Some(Claude::There))
}

fn look(house: &House, seen: &mut Seen) {
    let notes = notes(&house.socket);
    let mut sessions: BTreeSet<String> = seen.processes.keys().cloned().collect();
    sessions.extend(notes.iter().map(|(_, note)| note.claude_session.clone()));
    for session in sessions {
        let room = house.room_with(&session);
        // Nothing can change on a machine that was removed.
        let Some(room) = room.filter(|room| !room.hub.is_removed()) else {
            seen.processes.remove(&session);
            seen.missed.remove(&session);
            continue;
        };
        let followed = match seen.find(&notes, &session) {
            Claude::Gone => {
                let missed = seen.missed.entry(session.clone()).or_default();
                *missed = missed.saturating_add(1);
                gone(&room.hub, &session, *missed)
            }
            found => {
                seen.missed.remove(&session);
                match found {
                    Claude::There => there(&room.hub, &session),
                    _ => Ok(()),
                }
            }
        };
        if let Err(error) = followed {
            room.hub.problem(&error);
        }
    }
}

impl Seen {
    fn find(&mut self, notes: &[(u32, Note)], session: &str) -> Claude {
        let found = match noted(notes, session) {
            (Some(Claude::There), Some(process)) => {
                self.processes.insert(session.to_owned(), process);
                return Claude::There;
            }
            (Some(Claude::Unknown), _) => return Claude::Unknown,
            (found, _) => found,
        };
        let Some((pid, began)) = self.processes.get(session) else {
            return found.unwrap_or(Claude::Unknown);
        };
        match is_running(*pid, began) {
            Some(false) => Claude::Gone,
            // It went on to another session.
            Some(true) if notes.iter().any(|(noted, _)| noted == pid) => Claude::Gone,
            _ => Claude::Unknown,
        }
    }
}

/// What the notes say about a session. It can be open in several processes, and
/// one of them is enough.
fn noted(notes: &[(u32, Note)], session: &str) -> (Option<Claude>, Option<(u32, String)>) {
    let mut found = None;
    for (pid, note) in notes
        .iter()
        .filter(|(_, note)| note.claude_session == session)
    {
        let began = note.started.as_deref();
        match began.and_then(|began| Some((began, is_running(*pid, began)?))) {
            Some((began, true)) => return (Some(Claude::There), Some((*pid, began.to_owned()))),
            Some((_, false)) => found = found.or(Some(Claude::Gone)),
            // Noted by an older murmur, or in a container.
            None => found = Some(Claude::Unknown),
        }
    }
    (found, None)
}

fn there(hub: &Hub, session: &str) -> Result<(), DaemonError> {
    let is_closed = hub.with(|active| {
        let (status, since) = active.engine.agent_state(session)?;
        let is_leaving = now().abs_diff(since) < LEAVING_MILLIS;
        Ok::<_, DaemonError>(status == AgentStatus::Offline && !is_leaving)
    })?;
    // `start` looks after those that murmur started.
    if is_closed && !start::is_in_background(hub, session) {
        hub.update(|engine| engine.turn(session, false, false, None, None, now()))?;
    }
    Ok(())
}

fn gone(hub: &Hub, session: &str, missed: u32) -> Result<(), DaemonError> {
    let is_closed = hub.with(|active| {
        let (status, _) = active.engine.agent_state(session)?;
        Ok::<_, DaemonError>(status == AgentStatus::Offline)
    })?;
    if is_closed || missed < LOOKS || (missed > LOOKS && start::is_in_background(hub, session)) {
        return Ok(());
    }
    if start::hook_ended(hub, session) {
        return Ok(());
    }
    // A hook that outlived its Claude would take messages that nobody reads.
    lock(&hub.waits).remove(session);
    hub.update(|engine| turns::claude_ended(engine, session, TurnEnd::Gone))
}
