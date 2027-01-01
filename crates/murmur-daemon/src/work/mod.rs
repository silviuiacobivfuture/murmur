//! Shows what an agent did, here or on another machine of this Human. It is
//! read from Claude Code's transcript when somebody looks, and never kept.
//!
//! Nothing of a transcript may get into an error, an event or a log. A request
//! names an agent and never a file.

mod glance;
mod input;
mod lines;
mod local;
mod notes;
mod open;
mod parse;
pub(crate) mod remote;
mod said;
mod time;
pub(crate) mod title;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use murmur_core::{Address, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_net::Peer;
use murmur_proto::{
    At, BlockAsk, BlockText, PeerWork, PeerWorkReply, WORK_WAIT_MILLIS, WorkAnswer, WorkAsk,
    WorkPage, WorkRefusal, WorkState, decode, encode,
};
use tokio::{
    task::block_in_place,
    time::{Instant, sleep},
};

pub(crate) use self::glance::follow;
pub(crate) use self::remote::ask_machine;
use self::{local::Reading, open::Found};
use crate::{
    DaemonError, WorkError,
    guard::stored_pin,
    hub::{Hub, is_removed},
    machine,
    slots::{Slot, Slots},
    sounds, ssh,
};

/// Where the transcripts of the agents here are, by Claude session.
const PATHS: &str = "transcripts";
type Paths = BTreeMap<String, String>;

/// Machines that read at once: each of them, and all together.
const READERS_EACH: usize = 2;
const READERS: usize = 8;
/// Waiting for something new costs little, but each has a stream of its own,
/// and files need some of those too.
const WAITING_EACH: usize = 16;
const WAITING: usize = 64;
/// Reading takes a moment, so a place is soon free again.
const PLACE_PATIENCE: Duration = Duration::from_secs(5);
const PLACE_PAUSE: Duration = Duration::from_millis(20);
/// Between two looks for something new.
const LOOK: Duration = Duration::from_millis(300);

/// How many read at once. In `Fleet`, since other machines ask without a
/// `House`.
pub(crate) struct State {
    readers: Arc<Slots<MachineId>>,
    waiting: Arc<Slots<MachineId>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            readers: Slots::new(READERS_EACH, READERS),
            waiting: Slots::new(WAITING_EACH, WAITING),
        }
    }
}

impl State {
    /// A place for a machine that waits for something new.
    pub(crate) fn waiting(&self, machine: MachineId) -> Option<Slot<MachineId>> {
        self.waiting.take(machine)
    }

    async fn reader(&self, machine: MachineId) -> Result<Slot<MachineId>, WorkError> {
        let end = Instant::now() + PLACE_PATIENCE;
        loop {
            if let Some(slot) = self.readers.take(machine) {
                return Ok(slot);
            }
            if Instant::now() >= end {
                return Err(WorkError::Busy);
            }
            sleep(PLACE_PAUSE).await;
        }
    }
}

/// Remembers where the transcript of an instance is. The path must be of the
/// form that Claude Code uses, and belong to this instance. What is there is
/// checked whenever it is opened.
pub(crate) fn remember(hub: &Hub, claude_session: &str, path: &Path) -> Result<(), DaemonError> {
    let text = path
        .to_str()
        .filter(|_| open::is_plausible(path, claude_session))
        .ok_or(WorkError::Missing)?;
    hub.with(|active| {
        let engine = &active.engine;
        if !is_enabled(engine, claude_session) {
            return Err(EngineError::NotEnabled.into());
        }
        let mut paths = paths(engine)?;
        if paths.get(claude_session).is_some_and(|known| known == text) {
            return Ok(());
        }
        paths.retain(|session, _| is_enabled(engine, session));
        paths.insert(claude_session.to_owned(), text.to_owned());
        let bytes = encode(&paths).map_err(|_| EngineError::Internal)?;
        Ok::<_, DaemonError>(engine.set_setting(PATHS, &bytes)?)
    })
}

fn is_enabled(engine: &Engine, claude_session: &str) -> bool {
    !engine
        .agents_where(|session| session == claude_session)
        .is_empty()
}

/// Something unreadable is as good as nothing, since hooks tell it again.
fn paths(engine: &Engine) -> Result<Paths, EngineError> {
    let stored = engine.setting(PATHS)?;
    let paths = stored.and_then(|bytes| decode(&bytes).ok());
    Ok(paths.unwrap_or_default())
}

/// A page of what an agent did, from wherever it runs.
pub(crate) async fn page(hub: &Hub, ask: WorkAsk) -> Result<WorkPage, DaemonError> {
    let is_agent = ask.subagent.is_none();
    let agent = ask.agent.clone();
    match reply(hub, &agent, PeerWork::Work(ask)).await? {
        PeerWorkReply::Work(page) if is_agent && page.state == WorkState::Missing => {
            Err(WorkError::Missing.into())
        }
        PeerWorkReply::Work(page) => Ok(page),
        _ => Err(murmur_net::NetError::Incompatible.into()),
    }
}

/// More of one text.
pub(crate) async fn block(hub: &Hub, ask: BlockAsk) -> Result<BlockText, DaemonError> {
    let agent = ask.agent.clone();
    match reply(hub, &agent, PeerWork::Block(ask)).await? {
        PeerWorkReply::Block(text) => Ok(text),
        _ => Err(murmur_net::NetError::Incompatible.into()),
    }
}

async fn reply(hub: &Hub, agent: &Address, ask: PeerWork) -> Result<PeerWorkReply, DaemonError> {
    let machine = hub.with(|active| {
        let engine = &active.engine;
        let machine = engine.find_agent(agent)?;
        // It would refuse, and need not learn that somebody asked.
        match engine.is_same_human(machine) {
            true => Ok(machine),
            false => Err(EngineError::UnknownAgent(agent.clone())),
        }
    })?;
    if machine == hub.key.id() {
        read_here(hub, machine, &ask).await
    } else {
        remote::ask(hub, machine, agent, &ask).await
    }
}

/// Answers another machine, whose question is `PeerWork` as JSON. Only for
/// machines of this Human. What an agent did or has needs a room with a PIN.
pub(crate) async fn answer(hub: &Arc<Hub>, peer: &Peer, ask: &str) -> WorkAnswer {
    // Before anything else, so that nobody learns what a good question is.
    let may = may_ask(hub, peer.id);
    if may == Err(WorkRefusal::Unknown) {
        return WorkAnswer::Refused(WorkRefusal::Unknown);
    }
    let ask = serde_json::from_str::<PeerWork>(ask);
    if let Ok(PeerWork::Machine(topic)) = ask {
        return machine::answer(hub, peer, topic).await;
    }
    if let Ok(PeerWork::Sounds(ask)) = ask {
        let reply = sounds::answer(hub, peer.id, *ask).await;
        let reply = reply.map(|reply| PeerWorkReply::Sounds(Box::new(reply)));
        let json = reply.and_then(|reply| serde_json::to_string(&reply).ok());
        return json.map_or(WorkAnswer::Refused(WorkRefusal::Unknown), WorkAnswer::Given);
    }
    let reads = ask.as_ref().map_or(true, PeerWork::reads);
    let allowed = || match may_ask(hub, peer.id) {
        Err(WorkRefusal::PinNeeded) if !reads => Ok(()),
        allowed => allowed,
    };
    if let Err(refusal) = allowed() {
        return WorkAnswer::Refused(refusal);
    }
    let Ok(ask) = ask else {
        return WorkAnswer::Refused(WorkRefusal::Unknown);
    };
    if let PeerWork::Ssh(ask) = ask {
        let reply = PeerWorkReply::Ssh(ssh::answer(hub, peer, ask).await);
        let json = serde_json::to_string(&reply);
        return json.map_or(WorkAnswer::Refused(WorkRefusal::Unknown), WorkAnswer::Given);
    }
    let read = tokio::select! {
        read = read_here(hub, peer.id, &ask) => read,
        // Nobody is left to wait for it.
        _ = peer.connection.closed() => return WorkAnswer::Refused(WorkRefusal::Unknown),
    };
    // It may have been removed in this very moment.
    if let Err(refusal) = allowed() {
        return WorkAnswer::Refused(refusal);
    }
    match read {
        Ok(reply) => match serde_json::to_string(&reply) {
            Ok(json) => WorkAnswer::Given(json),
            Err(_) => WorkAnswer::Refused(WorkRefusal::Unknown),
        },
        Err(DaemonError::Work(WorkError::Busy)) => WorkAnswer::Refused(WorkRefusal::Busy),
        Err(DaemonError::Work(WorkError::PinNeeded)) => WorkAnswer::Refused(WorkRefusal::PinNeeded),
        // Why does not matter to the other machine.
        Err(_) => WorkAnswer::Refused(WorkRefusal::Unknown),
    }
}

/// Whether a machine may read here. Only one of this Human is told about the
/// PIN.
pub(crate) fn may_ask(hub: &Hub, machine: MachineId) -> Result<(), WorkRefusal> {
    let checked = hub.with(|active| {
        let engine = &active.engine;
        if machine == engine.id() {
            return Ok(Ok(()));
        }
        let is_own =
            engine.is_member(machine) && engine.is_same_human(machine) && !is_removed(engine);
        if !is_own {
            return Ok(Err(WorkRefusal::Unknown));
        }
        Ok::<_, DaemonError>(match stored_pin(engine)?.1.is_some() {
            true => Ok(()),
            false => Err(WorkRefusal::PinNeeded),
        })
    });
    // If the PIN cannot be read, nobody may.
    checked.unwrap_or(Err(WorkRefusal::Unknown))
}

/// Reads what an agent here did, for this machine or another one.
async fn read_here(
    hub: &Hub,
    machine: MachineId,
    ask: &PeerWork,
) -> Result<PeerWorkReply, DaemonError> {
    match ask {
        PeerWork::Work(ask) => {
            let page = read_page(hub, machine, ask).await?;
            Ok(PeerWorkReply::Work(page))
        }
        PeerWork::Block(ask) => {
            let _slot = hub.fleet.work.reader(machine).await?;
            let found = find(hub, machine, &ask.agent, ask.subagent.as_deref())?;
            let text = match found {
                Some(found) => block_in_place(|| local::block(found, ask)),
                None => BlockText {
                    state: WorkState::Missing,
                    ..BlockText::default()
                },
            };
            Ok(PeerWorkReply::Block(text))
        }
        PeerWork::StopHelp(id) => {
            hub.fleet.helps.stop(id);
            Ok(PeerWorkReply::Stopped)
        }
        // `answer` gives it to `machine`, and `reply` is only about agents.
        PeerWork::Machine(_) | PeerWork::Sounds(_) => Err(EngineError::Internal.into()),
        // `answer` has its own way for them.
        PeerWork::Ssh(_) => Err(EngineError::Internal.into()),
    }
}

/// With `At::After`, waits until there is something new. Everything is checked
/// again each time, since a machine can be removed and an agent disabled while
/// somebody waits.
async fn read_page(hub: &Hub, machine: MachineId, ask: &WorkAsk) -> Result<WorkPage, DaemonError> {
    let work = &hub.fleet.work;
    let wait = match ask.at {
        At::After(_) => ask.wait_ms.min(WORK_WAIT_MILLIS),
        _ => 0,
    };
    let end = Instant::now() + Duration::from_millis(wait.into());
    let _place = match wait {
        0 => None,
        _ => Some(work.waiting.take(machine).ok_or(WorkError::Busy)?),
    };
    let mut at = ask.at.clone();
    let mut skipped = 0_u32;
    let mut older = None;
    loop {
        let reading = {
            let _slot = work.reader(machine).await?;
            let found = find(hub, machine, &ask.agent, ask.subagent.as_deref())?;
            match found {
                Some(found) => block_in_place(|| local::page(found, &at)),
                None => Reading::of(WorkState::Missing),
            }
        };
        let Reading {
            mut page,
            is_paused,
        } = reading;
        skipped = skipped.saturating_add(page.skipped);
        page.skipped = skipped;
        // What was passed over on the way is before this page as well.
        older = older.or_else(|| page.older.clone());
        if matches!(at, At::After(_)) && page.state == WorkState::Ok {
            page.older.clone_from(&older);
        }
        let is_over = wait == 0
            || page.state != WorkState::Ok
            || !page.entries.is_empty()
            || Instant::now() >= end;
        if is_over {
            return Ok(page);
        }
        if let Some(newer) = &page.newer {
            at = At::After(newer.clone());
        }
        if !is_paused {
            sleep(LOOK.min(end - Instant::now())).await;
        }
    }
}

/// Opens the transcript of an agent here. `None` if there is none.
fn find(
    hub: &Hub,
    machine: MachineId,
    agent: &Address,
    subagent: Option<&str>,
) -> Result<Option<Found>, DaemonError> {
    match may_ask(hub, machine) {
        Ok(()) => {}
        Err(WorkRefusal::PinNeeded) => return Err(WorkError::PinNeeded.into()),
        Err(_) => return Err(EngineError::UnknownAgent(agent.clone()).into()),
    }
    let (session, path) = hub.with(|active| {
        let engine = &active.engine;
        let unknown = || EngineError::UnknownAgent(agent.clone());
        if engine.find_agent(agent)? != engine.id() {
            return Err(unknown());
        }
        let session = engine.session_named(&agent.agent).ok_or_else(unknown)?;
        let path = paths(engine)?.remove(&session);
        Ok((session, path))
    })?;
    let Some(path) = path.map(PathBuf::from) else {
        return Ok(None);
    };
    Ok(block_in_place(|| open::open(&path, &session, subagent)))
}
