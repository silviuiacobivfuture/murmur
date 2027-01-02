//! People on the same net who share no room with this Human: what each shows, and how one
//! asks another to let them into a room, or for an agent.
//!
//! Nobody shows anything until they turn it on. `host` answers others, and only notes what
//! they want. `ask` is the other side: it looks around, asks, and keeps asking until there
//! is an answer. Both ways end in an invitation, which lets in one person under the name
//! that the owner saw.

mod ask;
mod host;
mod question;

use std::{
    collections::HashSet,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError, KnockState};
use murmur_proto::{
    Activity, AroundAsk, AroundReply, BlockedSource, EntryId, Invitation, KnockWant, NetAsked,
    NetTimes, PeopleReply, Reply, Secret, Waiting,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as AsyncMutex, Notify};

pub(crate) use ask::run;
pub(crate) use host::answer;

use crate::{
    DaemonError, InvitationError, LoginError,
    clients::By,
    entering,
    house::{House, Room},
    hub::{Active, Hub, lock, now},
    invite,
    profile::{AROUND, Profile},
    requests::After,
};

/// A request of this Human.
#[derive(Clone, Serialize, Deserialize)]
struct Asked {
    info: NetAsked,
    /// What the other side knows it by.
    nonce: String,
    address: SocketAddr,
    /// Nobody else gets the request, even at the same address.
    machine: MachineId,
    /// What this Human calls themselves there.
    name: Label,
    want: KnockWant,
    /// The own room that the agent is for.
    #[serde(default)]
    home: Option<[u8; 16]>,
    /// The yes to join.
    #[serde(default)]
    code: Option<Secret>,
}

/// Of this machine, as it is stored.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// What others on the net see. Nothing at first.
    name: Option<Label>,
    asked: Vec<Asked>,
}

#[derive(Default)]
pub(crate) struct State {
    kept: Mutex<Kept>,
    /// The room in whose Inbox it is what belongs to no room.
    home: Mutex<Option<[u8; 16]>>,
    /// One request of others after the other, so that none counts twice.
    taking: AsyncMutex<()>,
    /// One thing after the other for the own requests too.
    asking: AsyncMutex<()>,
    wake: Notify,
}

impl State {
    fn load(&self, profile: &Profile) {
        // Without it, nothing is shown, which is never wrong.
        let kept: Option<Kept> = profile.load(AROUND).ok().flatten();
        *lock(&self.kept) = kept.unwrap_or_default();
    }

    fn change<T>(
        &self,
        house: &House,
        change: impl FnOnce(&mut Kept) -> T,
    ) -> Result<T, DaemonError> {
        let mut kept = lock(&self.kept);
        let mut next = kept.clone();
        let done = change(&mut next);
        house.profile()?.save(AROUND, &next)?;
        *kept = next;
        Ok(done)
    }
}

/// What became of requests of this Human, for the Inbox of one room. It is called while
/// that room is held, so it touches no other.
pub(crate) fn answers(house: &House, room: &[u8; 16]) -> Vec<(u64, Waiting)> {
    if lock(&house.around.home).as_ref() != Some(room) {
        return Vec::new();
    }
    let kept = lock(&house.around.kept);
    let all = kept.asked.iter().map(|one| one.info.clone());
    let answered = all.filter(|one| one.state.is_answer());
    answered
        .map(|asked| (asked.since, Waiting::NetAnswer { asked }))
        .collect()
}

/// When somebody last asked, and when somebody last answered, for who tells the Human.
pub(crate) fn times(house: &House, active: &Active) -> NetTimes {
    let knocks = active.engine.knocks_waiting(now()).into_iter();
    let answers = answers(house, &active.enrolment.room).into_iter();
    NetTimes {
        asked: knocks.map(|knock| knock.at).max(),
        answered: answers.map(|(since, _)| since).max(),
    }
}

/// The first room that this machine is in.
fn home(house: &House) -> Option<Arc<Room>> {
    let mut rooms = house.rooms().into_iter();
    let found = rooms.find(|room| room.hub.is_in_room() && !room.hub.is_removed());
    *lock(&house.around.home) = found.as_ref().and_then(|room| room.hub.room_id());
    found
}

/// An invitation that came over the net. One that makes this a machine of the other person
/// is never taken: they could then decide here.
fn invitation(code: &Secret) -> Result<Invitation, InvitationError> {
    let invitation: Invitation = code.0.parse().map_err(|_| InvitationError::Invalid)?;
    match invitation.is_own {
        true => Err(InvitationError::JoinsInviter),
        false => Ok(invitation),
    }
}

pub(crate) async fn handle(
    house: &House,
    room: &Arc<Room>,
    ask: AroundAsk,
    by: &By,
) -> Result<(Reply, After), DaemonError> {
    // The rule of each says the same.
    if by.is_agent {
        return Err(LoginError::Agent.into());
    }
    let hub = &room.hub;
    let reply = match ask {
        AroundAsk::Look => ask::look(house).await?,
        AroundAsk::Mine => mine(house, hub),
        AroundAsk::FindMe { name } => {
            if name.is_some() && home(house).is_none() {
                return Err(DaemonError::NoRoom);
            }
            house.around.change(house, |kept| kept.name = name)?;
            hub.changed();
            Reply::Done
        }
        AroundAsk::ShowRoom { shown } => {
            hub.update(|engine| engine.show_room(shown, now()))?;
            Reply::Done
        }
        AroundAsk::AskJoin {
            address,
            machine,
            room: wanted,
            name,
            why,
        } => {
            ask::join(house, (address, machine), wanted, name, why).await?;
            Reply::Done
        }
        AroundAsk::AskAgent {
            address,
            machine,
            of,
            why,
            millis,
        } => {
            ask::agent(house, room, (address, machine), of, (why, millis)).await?;
            Reply::Done
        }
        AroundAsk::Back { id } => {
            ask::back(house, &id).await?;
            Reply::Done
        }
        AroundAsk::Enter { id, machine } => {
            let entered = ask::enter(house, &id, machine).await?;
            return Ok((Reply::Done, After::Entered(entered)));
        }
        AroundAsk::Yes { knock } => return yes(house, hub, knock).await,
        AroundAsk::No { knock, why, block } => {
            no(house, hub, knock, &why, block)?;
            Reply::Done
        }
        AroundAsk::Unblock { source } => {
            in_all(house, |engine| engine.unblock_source(&source, now()))?;
            Reply::Done
        }
    };
    Ok((reply, After::Nothing))
}

fn mine(house: &House, hub: &Hub) -> Reply {
    // Somebody looks, so the newest answer is wanted.
    house.around.wake.notify_one();
    let kept = lock(&house.around.kept).clone();
    let here = hub.with(|active| {
        let engine = &active.engine;
        let shown = engine.is_owners().then(|| engine.is_room_shown());
        let knocks = engine.knocks_waiting(now());
        Ok::<_, DaemonError>((shown, knocks, engine.blocked_sources()))
    });
    // Without a room there are still the requests of this Human.
    let (shown, knocks, blocked) = here.unwrap_or_default();
    Reply::People(PeopleReply::Around(AroundReply::Mine {
        name: kept.name,
        shown,
        asked: kept.asked.into_iter().map(|one| one.info).collect(),
        knocks,
        blocked,
    }))
}

async fn yes(house: &House, hub: &Arc<Hub>, id: EntryId) -> Result<(Reply, After), DaemonError> {
    let found = hub.with(|active| Ok::<_, DaemonError>(active.engine.knocked(id, now())))?;
    let waits = found.filter(|one| one.state == KnockState::Waits);
    let found = waits.ok_or(EngineError::KnockOver)?;
    let entered = match &found.knock.want {
        KnockWant::Join { .. } => None,
        KnockWant::Agent { code, .. } => {
            let invitation = invitation(code)?;
            let machine = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
            // First of all: if they are away, the request stays open.
            Some(entering::accept(house, (invitation, None), machine, true).await?)
        }
    };
    hub.update(|engine| engine.answer_knock(id, None, now()))?;
    hub.tell(Activity::StatusChanged);
    Ok((Reply::Done, entered.map_or(After::Nothing, After::Entered)))
}

fn no(
    house: &House,
    hub: &Hub,
    id: EntryId,
    why: &str,
    is_blocked: bool,
) -> Result<(), DaemonError> {
    let source = hub.update(|engine| {
        let found = engine.knocked(id, now());
        engine.answer_knock(id, Some(why), now())?;
        Ok::<_, EngineError>(found.map(|one| BlockedSource {
            source: one.source,
            name: one.knock.name,
        }))
    })?;
    if let Some(source) = source.filter(|_| is_blocked) {
        in_all(house, |engine| engine.block_source(&source, now()))?;
    }
    hub.tell(Activity::StatusChanged);
    Ok(())
}

/// In each room, since they could ask for another one.
fn in_all(
    house: &House,
    change: impl Fn(&mut Engine) -> Result<(), EngineError>,
) -> Result<(), DaemonError> {
    for room in house.rooms() {
        if room.hub.is_in_room() && !room.hub.is_removed() {
            room.hub.update(&change)?;
        }
    }
    Ok(())
}

/// Makes the invitation of a request useless.
fn cancel(hub: &Hub, name: &Label) {
    // It was used or is too old, which is the same.
    let _ = invite::cancel(hub, &Some(name.clone()));
}

/// The addresses of this Human's machines are no neighbours.
fn without(own: &[SocketAddr], all: Vec<(SocketAddr, Option<String>)>) -> Vec<ask::Neighbour> {
    let own: HashSet<_> = own.iter().collect();
    let mut all = all;
    all.retain(|(address, _)| !own.contains(address));
    all
}
