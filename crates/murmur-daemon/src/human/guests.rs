//! Answers a person who got access to agents of this machine, see `murmur_proto::Share`.
//!
//! Who asks is the key of the connection. What they may do is looked up for each
//! request, in the same step that does it.

use murmur_core::{Address, Label};
use murmur_engine::EngineError;
use murmur_net::Peer;
use murmur_proto::{Activity, GuestAct, GuestAnswer, GuestAsk, ShareVerdict};

use crate::{
    DaemonError,
    drive::{self, Who},
    fleet,
    house::House,
    hub::{Hub, now},
    start,
};

pub(super) async fn answer(
    house: &House,
    hub: &Hub,
    peer: &Peer,
    ask: GuestAsk,
) -> Result<GuestAnswer, DaemonError> {
    let act = match ask {
        GuestAsk::Look { before } => {
            let view = hub.with(|active| {
                let view = active.engine.guest_view(peer.id, before, now())?;
                Ok::<_, DaemonError>(view)
            })?;
            return Ok(match view {
                Ok(view) => GuestAnswer::View(Box::new(view)),
                Err(refusal) => GuestAnswer::Refused(refusal),
            });
        }
        GuestAsk::Drive { agent } => {
            let may = hub.with(|active| {
                Ok::<_, DaemonError>(active.engine.guest_may_drive(peer.id, &agent, now()))
            })?;
            return Ok(match may {
                Ok(since) => {
                    let mut state = drive::look(hub, &agent, Who::Guest(None))?;
                    state.runs.retain(|run| run.at >= since);
                    GuestAnswer::Drive(Box::new(state))
                }
                Err(refusal) => GuestAnswer::Refused(refusal),
            });
        }
        GuestAsk::Act(act) => act,
    };
    // It always starts the way it ran before, which may be without questions. So only the
    // owner allows that, now or before.
    let act = match act {
        GuestAct::Start { agent, .. } => GuestAct::Start {
            agent,
            unasked: true,
        },
        act => act,
    };
    let done = hub.update(|engine| {
        let verdict = engine.act_for_guest(peer.id, &act, now())?;
        if let Ok(ShareVerdict::AsksOwner(_)) = verdict {
            engine.ask_for_guest(peer.id, &act, now())?;
        }
        Ok::<_, EngineError>(verdict)
    })?;
    hub.tell(Activity::HistoryChanged);
    match done {
        Err(refusal) => return Ok(GuestAnswer::Refused(refusal)),
        Ok(ShareVerdict::AsksOwner(danger)) => return Ok(GuestAnswer::AsksOwner(danger)),
        Ok(ShareVerdict::Allowed) => {}
    }
    match &act {
        GuestAct::Stop { agent } => {
            start::stop(house, hub, &here(hub, agent)?).await?;
            hub.update(|engine| engine.note_done(peer.id, &act, now()))?;
        }
        GuestAct::Run { agent, run } => {
            let name = name_of(hub, peer)?;
            let at = here(hub, agent)?;
            drive::run(house, hub, &at, run.clone(), Who::Guest(name.as_ref())).await?;
            hub.update(|engine| engine.note_done(peer.id, &act, now()))?;
        }
        GuestAct::Set { agent, set } => {
            let at = here(hub, agent)?;
            drive::set(house, hub, &at, set.clone(), Who::Guest(None)).await?;
            hub.update(|engine| engine.note_done(peer.id, &act, now()))?;
        }
        GuestAct::Start { agent, .. } => {
            start_again(house, hub, agent)?;
            hub.update(|engine| engine.note_done(peer.id, &act, now()))?;
        }
        _ => {}
    }
    Ok(GuestAnswer::Done)
}

/// Refused here if this machine starts nothing, so that nobody is told of a start that
/// never comes.
pub(crate) fn start_again(house: &House, hub: &Hub, agent: &Label) -> Result<(), DaemonError> {
    if let Some(ended) = fleet::restart_here(hub, agent) {
        start::check_open(house, hub)?;
        start::wake(hub, ended);
    }
    Ok(())
}

fn name_of(hub: &Hub, peer: &Peer) -> Result<Option<Label>, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>(engine.human_name(engine.human_of(peer.id)))
    })
}

fn here(hub: &Hub, agent: &Label) -> Result<Address, DaemonError> {
    let machine = hub.machine_name(hub.key.id());
    Ok(Address {
        agent: agent.clone(),
        machine: machine.ok_or(EngineError::Internal)?,
    })
}
