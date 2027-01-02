//! What screens, the terminal and other machines ask about starting agents.
//!
//! The machine that has to do it checks everything itself: that the Human is behind it
//! (`human`), that they allowed starts there, the folder, and that the asking machine
//! is theirs.

use std::sync::Arc;

use murmur_core::{Address, MachineId, NameCheck, Named};
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{
    AgentStatus, Area, Author, Change, EntryId, Knows, NamedChange, NewAgent, PeerAnswer,
    PeerAsked, Reply, Sender, StartAsk, StartReply, Tune, WishAnswer,
};

use super::{
    allowing::allow_by,
    begin::{self, address, begin, check},
    claude::Runner,
    known::{self, Place},
    open::Listed,
    options::check_model,
    places,
    state::{Wanted, What},
    told, windows,
};
use crate::{
    DaemonError, RoleError, StartError,
    clients::By,
    fleet,
    house::{House, Room},
    hub::{Hub, now},
    human::{self, Shown},
};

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
            StartAsk::Keep => {
                told::keep(house)?;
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
    if let StartAsk::Allow { .. } = ask {
        return allow_by(house, hub, (machine, &name), ask).await;
    }
    let is_wish = matches!(ask, StartAsk::Wish { .. });
    if !is_wish {
        human::decides(hub, Area::Starts, &Shown::Here(by)).await?;
    }
    if machine != hub.key.id() {
        let pin = match is_wish {
            true => None,
            false => Some((Knows::Pin, human::carried(hub, Area::Starts, by)?)),
        };
        let asked = human::ask(hub, machine, &PeerAsked::Start(ask), pin).await;
        return match asked.map_err(|error| error.or_away(StartError::Away(name)))? {
            PeerAnswer::Start(reply) => Ok(Reply::Start(reply)),
            _ => Err(NetError::Incompatible.into()),
        };
    }
    let house = hub.fleet.house().ok_or(EngineError::Internal)?;
    let reply = answer(&house, hub, machine, ask, Shown::Here(by)).await?;
    Ok(Reply::Start(reply))
}

/// Before a yes is written down: whether the Human who says it can prove it to the
/// machine where a lead is to start.
pub(crate) fn may_ask(hub: &Hub, change: &NamedChange, by: &By) -> Result<(), DaemonError> {
    let Change::StartLead { machine, .. } = change else {
        return Ok(());
    };
    let name = hub.machine_name(hub.key.id());
    match name.as_ref() == Some(machine) {
        true => Ok(()),
        false => human::carried(hub, Area::Starts, by).map(|_| ()),
    }
}

/// Another machine of this Human asks for a lead. Nothing happens unless that is
/// allowed here, and `replaces` is still the newest choice.
pub(crate) async fn ordered(
    hub: &Hub,
    folder: Option<String>,
    replaces: Option<EntryId>,
    shown: Shown<'_>,
) -> Result<(), DaemonError> {
    human::decides(hub, Area::Starts, &shown).await?;
    let wanted = Wanted {
        machine: hub.key.id(),
        folder,
        what: What::Lead {
            replaces,
            tune: Tune::default(),
            why: None,
        },
        window: false,
    };
    super::want(hub, wanted);
    Ok(())
}

/// Does it on this machine, in the room of `hub`.
pub(crate) async fn answer(
    house: &Arc<House>,
    hub: &Hub,
    asker: MachineId,
    ask: StartAsk,
    shown: Shown<'_>,
) -> Result<StartReply, DaemonError> {
    let machine = hub.key.id();
    let mut rooms = house.rooms().into_iter();
    let room = rooms.find(|room| room.hub.key.id() == machine);
    let room = room.ok_or(DaemonError::NoRoom)?;
    let is_proven = human::decides(hub, Area::Starts, &shown).await;
    if !matches!(ask, StartAsk::Wish { .. } | StartAsk::Look { .. }) {
        is_proven.clone()?;
    }
    Ok(match ask {
        StartAsk::Look { .. } => {
            StartReply::Place(Box::new(places::look(house, hub, is_proven.is_ok()).await?))
        }
        StartAsk::Browse { folder, .. } => {
            let list = || places::browse(house, hub, folder.as_deref());
            StartReply::Folders(tokio::task::block_in_place(list)?)
        }
        StartAsk::New { agent, .. } => new(house, &room, agent)?,
        StartAsk::Again { agent, window } => {
            let window = window.unwrap_or_else(|| windows::shows(house, hub));
            again(house, &room, &agent, window)?
        }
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
            let (said, answered) = match agent {
                None => (WishAnswer::No, StartReply::Done),
                Some(agent) => (WishAnswer::Yes, new(house, &room, agent)?),
            };
            hub.fleet.starts.end_wish(machine, &id, said)?;
            hub.changed();
            answered
        }
        StartAsk::Allow { .. }
        | StartAsk::Keep
        | StartAsk::Desktop { .. }
        | StartAsk::Opened { .. }
        | StartAsk::Take { .. }
        | StartAsk::Ran { .. } => return Err(NetError::Incompatible.into()),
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
            tune: agent.tune(),
            why: None,
        },
        false => What::New(Box::new(agent.clone())),
    };
    let wanted = Wanted {
        machine: hub.key.id(),
        folder: agent.folder.clone(),
        what,
        window: agent.window.unwrap_or_else(|| windows::shows(house, hub)),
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

pub(crate) async fn stop(
    house: &House,
    hub: &Hub,
    agent: &Address,
) -> Result<StartReply, DaemonError> {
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
