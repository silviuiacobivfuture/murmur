//! What screens, the terminal and other machines ask about starting agents.
//!
//! The machine where the Human is checks their PIN, and the one that has to do it
//! checks everything else itself: that the Human allowed starts there, the folder,
//! and that the asking machine is theirs. For the yes itself it checks the PIN again,
//! since nothing it knows says yet that starts are wanted there.

use std::sync::Arc;

use murmur_core::{Address, Label, MachineId, NameCheck, Named};
use murmur_engine::EngineError;
use murmur_net::Peer;
use murmur_proto::{
    AgentStatus, Author, Change, Failure, NewAgent, PeerAsk, Reply, Sender, StartAsk, StartReply,
};
use tokio::time::{Duration, timeout};

use super::{
    begin::{self, address, begin, check},
    claude::Runner,
    consent::{Proof, human_decides},
    known::{self, Place},
    open::Listed,
    options::check_model,
    places,
    state::{Wanted, What},
};
use crate::{
    DaemonError, RoleError, StartError,
    clients::By,
    fleet,
    host::{hear, say},
    house::{House, Room},
    hub::{Hub, is_removed, lock, now},
    versions,
};

/// The other machine may have to ask Claude Code for its login.
const PATIENCE: Duration = Duration::from_secs(60);

/// By a client of this machine.
pub(crate) async fn handle(
    house: &House,
    hub: &Hub,
    ask: StartAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    let starts = &hub.fleet.starts;
    let Some(name) = ask.machine().cloned() else {
        return Ok(Reply::Start(match ask {
            StartAsk::Opened {
                id,
                locked,
                failure,
            } => {
                starts.desk.opened(&id, locked, failure);
                StartReply::Done
            }
            StartAsk::Take { id } => StartReply::Run(starts.take(&id)?),
            StartAsk::Ran { id, failure } => {
                begin::ran(house, &id, failure);
                StartReply::Done
            }
            // `clients` keeps that connection itself.
            _ => return Err(EngineError::Internal.into()),
        }));
    };
    let machine = hub.with(|active| {
        let engine = &active.engine;
        let mut all = engine.machines().into_iter();
        let found = all.find(|(_, known)| *known == name).map(|(id, _)| id);
        let id = found.ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
        if !matches!(ask, StartAsk::Wish { .. }) && !engine.is_same_human(id) {
            return Err(StartError::NotYours(name.clone()).into());
        }
        Ok::<_, DaemonError>(id)
    })?;
    match ask {
        StartAsk::Wish { .. } => {}
        StartAsk::Allow { .. } => human_decides(house, hub, Proof::Later).await?,
        _ => human_decides(house, hub, Proof::Client(by)).await?,
    }
    if machine != hub.key.id() {
        return elsewhere(hub, (machine, &name), &ask).await;
    }
    let house = hub.fleet.house().ok_or(EngineError::Internal)?;
    here(&house, hub.key.id(), ask, machine)
        .await
        .map(Reply::Start)
}

async fn elsewhere(
    hub: &Hub,
    (machine, name): (MachineId, &Label),
    ask: &StartAsk,
) -> Result<Reply, DaemonError> {
    versions::require_same(hub, machine)?;
    let away = || DaemonError::from(StartError::Away(name.clone()));
    let peer = lock(&hub.links).get(&machine).map(|link| link.peer.clone());
    let peer = peer.ok_or_else(away)?;
    let ask = serde_json::to_string(ask).map_err(|_| EngineError::Internal)?;
    let exchange = async {
        let opened = peer.connection.open_bi().await;
        let (mut send, mut receive) = opened.map_err(murmur_net::NetError::from)?;
        say(&mut send, &PeerAsk::Start(ask)).await?;
        let _ = send.finish();
        hear::<String>(&mut receive).await
    };
    let answer = timeout(PATIENCE, exchange).await.map_err(|_| away())?;
    let answer = answer.map_err(|_| away())?;
    let answer: Result<StartReply, Failure> =
        serde_json::from_str(&answer).map_err(|_| murmur_net::NetError::Incompatible)?;
    Ok(answer.map_or_else(Reply::Failed, Reply::Start))
}

/// Answers another machine. `ask` is a `StartAsk` as JSON, and the answer is a
/// `Result<StartReply, Failure>` as JSON.
pub(crate) async fn answer(hub: &Hub, peer: &Peer, ask: &str) -> String {
    let answer = async {
        let ask: StartAsk =
            serde_json::from_str(ask).map_err(|_| murmur_net::NetError::Incompatible)?;
        hub.with(|active| {
            let engine = &active.engine;
            if !engine.is_member(peer.id) || is_removed(engine) {
                return Err(DaemonError::Removed);
            }
            // Whoever asks from outside learns nothing else.
            match engine.is_same_human(peer.id) || matches!(ask, StartAsk::Wish { .. }) {
                true => Ok(()),
                false => Err(StartError::NotYours(hub_name(engine)?).into()),
            }
        })?;
        versions::require_same(hub, peer.id)?;
        let house = hub.fleet.house().ok_or(EngineError::Internal)?;
        here(&house, hub.key.id(), ask, peer.id).await
    };
    let answer = answer.await.map_err(|error| Failure::from(&error));
    serde_json::to_string(&answer).unwrap_or_default()
}

fn hub_name(engine: &murmur_engine::Engine) -> Result<Label, EngineError> {
    engine.last_name(engine.id()).ok_or(EngineError::Internal)
}

/// Does it on this machine, in the room where it has the key `machine`.
async fn here(
    house: &Arc<House>,
    machine: MachineId,
    ask: StartAsk,
    asker: MachineId,
) -> Result<StartReply, DaemonError> {
    let mut rooms = house.rooms().into_iter();
    let room = rooms.find(|room| room.hub.key.id() == machine);
    let room = room.ok_or(DaemonError::NoRoom)?;
    let hub = &room.hub;
    if !matches!(ask, StartAsk::Wish { .. }) {
        human_decides(house, hub, Proof::OwnMachine).await?;
    }
    Ok(match ask {
        StartAsk::Look { .. } => StartReply::Place(Box::new(places::look(house, hub).await?)),
        StartAsk::Browse { folder, .. } => {
            let list = || places::browse(house, hub, folder.as_deref());
            StartReply::Folders(tokio::task::block_in_place(list)?)
        }
        StartAsk::Allow {
            allowed,
            folders,
            pin,
            ..
        } => {
            human_decides(house, hub, Proof::Given(pin)).await?;
            super::allow(house, hub, allowed)?;
            if let Some(folders) = folders.filter(|_| allowed) {
                places::choose(house, &folders)?;
                super::note_folders(house, hub);
            }
            StartReply::Done
        }
        StartAsk::New { agent, .. } => new(house, &room, agent)?,
        StartAsk::Again { agent, window } => again(house, &room, &agent, window)?,
        StartAsk::Show { agent } => show(house, &room, &agent)?,
        StartAsk::Stop { agent } => stop(house, hub, &agent).await?,
        StartAsk::Wish {
            from, name, why, ..
        } => {
            let by = asker_name(hub, asker, &from)?;
            let id = hub.fleet.starts.wish((machine, asker), name, by, &why)?;
            hub.changed();
            StartReply::Begun { id }
        }
        StartAsk::Answer { id, agent, .. } => {
            let answered = match agent {
                None => StartReply::Done,
                Some(agent) => new(house, &room, agent)?,
            };
            hub.fleet.starts.end_wish(machine, &id)?;
            hub.changed();
            answered
        }
        StartAsk::Desktop { .. }
        | StartAsk::Opened { .. }
        | StartAsk::Take { .. }
        | StartAsk::Ran { .. } => return Err(murmur_net::NetError::Incompatible.into()),
    })
}

/// Who wishes for an agent, by what this machine knows and not by what they say.
fn asker_name(hub: &Hub, asker: MachineId, from: &Sender) -> Result<String, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let machine = engine.last_name(asker).ok_or(EngineError::Internal)?;
        let who = match from {
            Sender::Agent(agent) => format!("{agent}@{machine}"),
            Sender::User => format!("somebody on {machine}"),
        };
        let human = engine.human_name(engine.human_of(asker));
        Ok::<_, DaemonError>(match human.filter(|_| !engine.is_same_human(asker)) {
            Some(human) => format!("{human} ({who})"),
            None => who,
        })
    })
}

fn new(house: &Arc<House>, room: &Room, agent: NewAgent) -> Result<StartReply, DaemonError> {
    let hub = &room.hub;
    if let Some(model) = &agent.model {
        check_model(model)?;
    }
    let what = match agent.lead {
        true => What::Lead {
            replaces: hub.with(|active| {
                let chosen = active.engine.last_lead().map(|lead| lead.chosen);
                Ok::<_, DaemonError>(chosen)
            })?,
            model: agent.model.clone(),
        },
        false => What::New(Box::new(agent.clone())),
    };
    let wanted = Wanted {
        machine: hub.key.id(),
        folder: agent.folder.clone(),
        what,
        window: agent.window,
    };
    check(house, hub, &wanted)?;
    if let Some(name) = agent.name.as_ref().filter(|_| !agent.lead) {
        let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.agents()))?;
        let mut taken: Vec<_> = known.into_iter().map(|one| one.name).collect();
        taken.extend(hub.fleet.starts.names(hub.key.id()));
        let name = NameCheck::new(Named::Agent)
            .taken(&taken)
            .check(name.as_str());
        name.map_err(EngineError::from)?;
    }
    if agent.lead && hub.fleet.starts.is_lead_starting() {
        return Err(RoleError::Running.into());
    }
    let folder = places::usable(house, hub, agent.folder.as_deref(), agent.create)?;
    if agent.lead {
        // It leaves the same trace as any other choice of a lead, and ends a request of
        // an agent for the same.
        let change = Change::StartLead {
            machine: hub.key.id(),
            folder: agent.folder.clone(),
        };
        hub.update(|engine| engine.make_change(Author::Human, change, now()))?;
    }
    begun(begin(house, room, wanted, &folder)?)
}

fn begun(id: Option<String>) -> Result<StartReply, DaemonError> {
    let id = id.ok_or(RoleError::Running)?;
    Ok(StartReply::Begun { id })
}

/// The Claude session of an agent here, its folder, and whether it is offline.
fn find(hub: &Hub, agent: &Address) -> Result<(String, String, bool), DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let unknown = || EngineError::UnknownAgent(agent.clone());
        let session = engine.session_named(&agent.agent).ok_or_else(unknown)?;
        let mut all = engine.agents().into_iter();
        let one = all
            .find(|one| one.name == agent.agent)
            .ok_or_else(unknown)?;
        Ok::<_, DaemonError>((session, one.folder, one.status == AgentStatus::Offline))
    })
}

pub(super) fn again(
    house: &Arc<House>,
    room: &Room,
    agent: &Address,
    window: bool,
) -> Result<StartReply, DaemonError> {
    let hub = &room.hub;
    let (claude_session, folder, is_offline) = find(hub, agent)?;
    if !is_offline {
        return Err(StartError::Online(agent.clone()).into());
    }
    open(house, room, (claude_session, folder), agent, window)
}

fn open(
    house: &Arc<House>,
    room: &Room,
    (claude_session, folder): (String, String),
    agent: &Address,
    window: bool,
) -> Result<StartReply, DaemonError> {
    let wanted = Wanted {
        machine: room.hub.key.id(),
        folder: Some(folder.clone()),
        what: What::Again {
            claude_session,
            name: agent.agent.clone(),
        },
        window,
    };
    check(house, &room.hub, &wanted)?;
    let folder = places::usable(house, &room.hub, Some(&folder), false)?;
    begun(begin(house, room, wanted, &folder)?)
}

fn show(house: &Arc<House>, room: &Room, agent: &Address) -> Result<StartReply, DaemonError> {
    let hub = &room.hub;
    let (claude_session, folder, is_offline) = find(hub, agent)?;
    if is_offline {
        return Err(StartError::Offline(agent.clone()).into());
    }
    let place =
        hub.with(|active| Ok::<_, DaemonError>(known::place_of(&active.engine, &claude_session)))?;
    match place {
        Some(Place::Background) => {}
        Some(Place::Window) => return Err(StartError::Online(agent.clone()).into()),
        None => return Err(StartError::NotStarted(agent.clone()).into()),
    }
    let wanted = Wanted {
        machine: hub.key.id(),
        folder: Some(folder.clone()),
        what: What::Show {
            claude_session,
            name: agent.agent.clone(),
        },
        window: true,
    };
    check(house, hub, &wanted)?;
    let folder = places::usable(house, hub, Some(&folder), false)?;
    begun(begin(house, room, wanted, &folder)?)
}

async fn stop(house: &House, hub: &Hub, agent: &Address) -> Result<StartReply, DaemonError> {
    let (session, _, is_offline) = find(hub, agent)?;
    if is_offline {
        return Err(StartError::Offline(agent.clone()).into());
    }
    let place =
        hub.with(|active| Ok::<_, DaemonError>(known::place_of(&active.engine, &session)))?;
    match place {
        None => return Err(StartError::NotStarted(address(hub, &agent.agent)?).into()),
        Some(Place::Window) => {
            // The program around it ends its Claude and closes the window.
            if !fleet::end_launched(hub, &session) {
                return Err(StartError::NotStarted(agent.clone()).into());
            }
        }
        Some(Place::Background) => {
            let starter = house.starter.as_ref().ok_or(RoleError::StartUnsupported)?;
            let runner = Runner::prepare(starter, &house.folder, &house.socket).await?;
            let found = runner.find(&session).await?;
            let running = found.filter(Listed::is_running);
            if let Some(short) = running.and_then(Listed::short) {
                runner.stop(&short).await?;
            }
        }
    }
    // Not before it ended, or its last hook would make it seem to be there.
    hub.update(|engine| engine.agent_offline(&session, now()))?;
    super::ended(hub, &session);
    Ok(StartReply::Done)
}
