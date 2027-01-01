//! Answers a person who got access to agents of this machine, see `murmur_proto::Share`.
//!
//! Who asks is the key of the connection. What they may do is looked up for each
//! request, in the same step that does it.

use murmur_core::{Address, Label};
use murmur_engine::EngineError;
use murmur_net::Peer;
use murmur_proto::{Activity, Danger, GuestAct, GuestAnswer, GuestAsk, ShareVerdict};

use crate::{
    DaemonError,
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
        GuestAsk::Act(act) => act,
    };
    let done = hub.update(|engine| {
        let verdict = match &act {
            // It may run with rights that the guest does not know, so the Human decides.
            GuestAct::Start { .. } => engine
                .guest_verdict(peer.id, &act, now())
                .map(|_| ShareVerdict::AsksOwner(Danger::StartUnasked)),
            _ => engine.act_for_guest(peer.id, &act, now())?,
        };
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
    if let GuestAct::Stop { agent } = &act {
        start::stop(house, hub, &here(hub, agent)?).await?;
    }
    Ok(GuestAnswer::Done)
}

fn here(hub: &Hub, agent: &Label) -> Result<Address, DaemonError> {
    let machine = hub.machine_name(hub.key.id());
    Ok(Address {
        agent: agent.clone(),
        machine: machine.ok_or(EngineError::Internal)?,
    })
}
