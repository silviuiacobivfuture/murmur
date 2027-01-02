//! This Human asks others on the net: who is there, to join a room, and for an agent.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::{Label, MachineId, NameError, Named};
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{
    AGENT_KNOCK_MILLIS, AroundReply, KNOCK_MILLIS, Knock, KnockWant, MAX_WHY, NetAnswer, NetAsked,
    NetPerson, NetQuestion, NetRoom, NetState, PeopleReply, Reply,
};
use tokio::{
    task::JoinSet,
    time::{sleep, timeout},
};

use super::{Asked, cancel, home, invitation, question::question, without};
use crate::{
    AroundError, DaemonError, InvitationError, entering,
    house::{House, Room, hex},
    hub::{lock, now},
    invite,
    profile::random,
};

/// Between two questions about what became of a request.
const EVERY: Duration = Duration::from_secs(20);
/// The least time, also if somebody looks at it all the time.
const PAUSE: Duration = Duration::from_secs(1);
/// Of this Human at once, with the answers that wait to be read.
const MAX_ASKED: usize = 30;
/// Of one machine. Nobody shows more.
const MAX_ROOMS: usize = 50;

pub(super) type Neighbour = (SocketAddr, Option<String>);

pub(super) async fn look(house: &House) -> Result<Reply, DaemonError> {
    let own = house.network.candidates().await?;
    let all = without(&own, house.network.neighbours().await?);
    let count = all.len();
    let mut looks = JoinSet::new();
    for (address, account) in all {
        let net = house.first().net.clone();
        looks.spawn(async move {
            let asked = question(&net, (address, None), &NetQuestion::Who).await;
            let Ok((machine, NetAnswer::Person { name, mut rooms })) = asked else {
                return None;
            };
            rooms.truncate(MAX_ROOMS);
            Some(NetPerson {
                name,
                account,
                address,
                machine,
                rooms,
            })
        });
    }
    let mut people: Vec<_> = looks.join_all().await.into_iter().flatten().collect();
    people.sort_by(|a, b| (&a.name, &a.account, a.address).cmp(&(&b.name, &b.account, b.address)));
    let silent = count - people.len();
    let found = AroundReply::Found { people, silent };
    Ok(Reply::People(PeopleReply::Around(found)))
}

fn reason(why: &str) -> Result<String, DaemonError> {
    let why = why.trim();
    match (1..=MAX_WHY).contains(&why.len()) {
        true => Ok(why.into()),
        false => Err(EngineError::WishReason.into()),
    }
}

/// Asks for the first time, and keeps it if it waits now or could not be said yet.
async fn begin(house: &House, mut one: Asked) -> Result<(), DaemonError> {
    if lock(&house.around.kept).asked.len() >= MAX_ASKED {
        return Err(AroundError::TooMany.into());
    }
    let net = house.first().net.clone();
    let to = (one.address, Some(one.machine));
    match question(&net, to, &knock(&one)).await {
        Ok((_, NetAnswer::Busy)) => return Err(EngineError::KnockBusy.into()),
        Ok((_, NetAnswer::NameTaken)) => return Err(AroundError::NameTaken.into()),
        Ok((_, NetAnswer::Gone | NetAnswer::Person { .. })) => {
            return Err(AroundError::Gone.into());
        }
        Ok((_, answer)) => apply(&mut one, answer),
        // Somebody else is at this address now.
        Err(DaemonError::Net(NetError::WrongMachine)) => return Err(AroundError::Gone.into()),
        Err(_) => one.info.state = NetState::Away,
    }
    house.around.change(house, |kept| kept.asked.push(one))?;
    if let Some(home) = home(house) {
        home.hub.changed();
    }
    Ok(())
}

fn knock(one: &Asked) -> NetQuestion {
    NetQuestion::Knock(Knock {
        nonce: one.nonce.clone(),
        name: one.name.clone(),
        why: one.info.why.clone(),
        want: one.want.clone(),
    })
}

fn info(person: Option<Label>, room: Label, why: String) -> Result<NetAsked, DaemonError> {
    Ok(NetAsked {
        id: hex(&random::<4>()?),
        person,
        room,
        is_agent: false,
        why,
        millis: None,
        at: now(),
        state: NetState::Waits,
        since: now(),
        answer: String::new(),
    })
}

pub(super) async fn join(
    house: &House,
    (address, machine): (SocketAddr, MachineId),
    room: NetRoom,
    name: Label,
    why: String,
) -> Result<(), DaemonError> {
    let why = reason(&why)?;
    let _alone = house.around.asking.lock().await;
    let in_it = |one: &Arc<Room>| one.hub.room_id().is_some_and(|id| hex(&id) == room.id);
    if house.rooms().iter().any(in_it) {
        return Err(AroundError::AlreadyIn.into());
    }
    let is_same = |one: &Asked| {
        let is_it = matches!(&one.want, KnockWant::Join { room: wanted } if *wanted == room.id);
        is_it && one.info.state.is_open()
    };
    if lock(&house.around.kept).asked.iter().any(is_same) {
        return Err(AroundError::AskedAlready.into());
    }
    let one = Asked {
        info: info(room.owner, room.name, why)?,
        nonce: hex(&random::<16>()?),
        address,
        machine,
        name,
        want: KnockWant::Join { room: room.id },
        home: None,
        code: None,
    };
    begin(house, one).await
}

pub(super) async fn agent(
    house: &House,
    room: &Arc<Room>,
    (address, machine): (SocketAddr, MachineId),
    of: Label,
    (why, millis): (String, Option<u64>),
) -> Result<(), DaemonError> {
    let why = reason(&why)?;
    let _alone = house.around.asking.lock().await;
    let hub = &room.hub;
    // As for any invitation, see `invite::create`. The password was asked for before.
    let (own, name) = hub.with(|active| {
        let engine = &active.engine;
        if !engine.is_owners() {
            return Err(EngineError::OwnerOnly.into());
        }
        engine.check_human_name(&of)?;
        let own = engine.human_name(None).ok_or(InvitationError::NameNeeded)?;
        if own == of {
            let taken = NameError::taken(Named::Human, &of, None, &[]);
            return Err(EngineError::from(taken).into());
        }
        let open = invite::list(active);
        if open.iter().any(|one| one.human.as_ref() == Some(&of)) {
            return Err(AroundError::AskedAlready.into());
        }
        Ok::<_, DaemonError>((own, active.room_name()))
    })?;
    let Reply::Invited { code, .. } = invite::issue(room, Some(of.clone()), false).await? else {
        return Err(EngineError::Internal.into());
    };
    let info = NetAsked {
        is_agent: true,
        millis,
        ..info(Some(of.clone()), name.clone(), why)?
    };
    let one = Asked {
        info,
        nonce: hex(&random::<16>()?),
        address,
        machine,
        name: own,
        want: KnockWant::Agent {
            room: name,
            code,
            millis,
        },
        home: hub.room_id(),
        code: None,
    };
    let begun = begin(house, one).await;
    if begun.is_err() {
        cancel(hub, &of);
    }
    begun
}

/// What the other side said.
fn apply(one: &mut Asked, answer: NetAnswer) {
    let before = one.info.state;
    let is_agent = one.info.is_agent;
    one.info.state = match answer {
        NetAnswer::Waits => NetState::Waits,
        NetAnswer::No { mut why } => {
            why.truncate(why.floor_char_boundary(MAX_WHY));
            one.info.answer = why;
            NetState::Refused
        }
        // One that would make this a machine of somebody else is no answer.
        NetAnswer::Come { code } if !is_agent && invitation(&code).is_ok() => {
            one.code = Some(code);
            NetState::Ready
        }
        NetAnswer::Coming if is_agent => NetState::Coming,
        NetAnswer::Expired => NetState::Expired,
        NetAnswer::Busy => NetState::Busy,
        NetAnswer::NameTaken => NetState::NameTaken,
        NetAnswer::Come { .. } | NetAnswer::Coming | NetAnswer::Gone | NetAnswer::Person { .. } => {
            NetState::Gone
        }
    };
    if one.info.state != before {
        one.info.since = now();
    }
}

fn place(house: &House, one: &Asked) -> Option<Arc<Room>> {
    let mut rooms = house.rooms().into_iter();
    rooms.find(|room| one.home.is_some() && room.hub.room_id() == one.home)
}

/// Once the person is in the room, the request goes on as between two people there.
fn goes_on(house: &House, one: &Asked) -> bool {
    let (Some(room), Some(of)) = (place(house, one), &one.info.person) else {
        return false;
    };
    let hub = &room.hub;
    let is_there = |engine: &murmur_engine::Engine| engine.human_named(of).is_ok();
    if !hub
        .with(|active| Ok::<_, DaemonError>(is_there(&active.engine)))
        .unwrap_or_default()
    {
        return false;
    }
    let (why, millis) = (&one.info.why, one.info.millis);
    let asked = hub.update(|engine| engine.ask_for_agent(of, why, millis, now()));
    asked.is_ok()
}

/// What became of it. `None` if nothing is left to do about it.
async fn follow(house: &House, mut one: Asked) -> Option<Asked> {
    if goes_on(house, &one) {
        return None;
    }
    let limit = match one.info.is_agent {
        true => AGENT_KNOCK_MILLIS,
        false => KNOCK_MILLIS,
    };
    let net = house.first().net.clone();
    let to = (one.address, Some(one.machine));
    match question(&net, to, &knock(&one)).await {
        Ok((_, answer)) => apply(&mut one, answer),
        Err(_) if now() >= one.info.at.saturating_add(limit) => {
            (one.info.state, one.info.since) = (NetState::Expired, now());
        }
        Err(_) if one.info.state == NetState::Waits => one.info.state = NetState::Away,
        Err(_) => {}
    }
    if one.info.is_agent
        && one.info.state.is_answer()
        && let (Some(room), Some(of)) = (place(house, &one), &one.info.person)
    {
        cancel(&room.hub, of);
    }
    Some(one)
}

/// Asks again and again what became of the open requests.
pub(crate) async fn run(house: Arc<House>) {
    if let Ok(profile) = house.profile() {
        house.around.load(&profile);
    }
    loop {
        let home = home(&house);
        let alone = house.around.asking.lock().await;
        let all = lock(&house.around.kept).asked.clone();
        let mut looks = JoinSet::new();
        for one in all.into_iter().filter(|one| one.info.state.is_open()) {
            let house = house.clone();
            looks.spawn(async move { (one.info.clone(), follow(&house, one).await) });
        }
        let mut is_news = false;
        for (before, now) in looks.join_all().await {
            if now.as_ref().is_some_and(|now| now.info == before) {
                continue;
            }
            is_news = true;
            let changed = house.around.change(&house, |kept| match now {
                Some(now) => {
                    let mut all = kept.asked.iter_mut();
                    if let Some(one) = all.find(|one| one.info.id == before.id) {
                        *one = now;
                    }
                }
                None => kept.asked.retain(|one| one.info.id != before.id),
            });
            if let (Err(error), Some(home)) = (changed, &home) {
                home.hub.problem(&error);
            }
        }
        drop(alone);
        if let Some(home) = home.filter(|_| is_news) {
            home.hub.changed();
        }
        sleep(PAUSE).await;
        let _ = timeout(EVERY, house.around.wake.notified()).await;
    }
}

fn find(house: &House, id: &str) -> Result<Asked, DaemonError> {
    let kept = lock(&house.around.kept);
    let found = kept.asked.iter().find(|one| one.info.id == id);
    Ok(found.cloned().ok_or(AroundError::Unknown)?)
}

fn forget(house: &House, id: &str) -> Result<(), DaemonError> {
    let gone = |kept: &mut super::Kept| kept.asked.retain(|one| one.info.id != id);
    house.around.change(house, gone)?;
    if let Some(home) = home(house) {
        home.hub.changed();
    }
    Ok(())
}

/// Takes a request back, or puts an answer away.
pub(super) async fn back(house: &House, id: &str) -> Result<(), DaemonError> {
    let _alone = house.around.asking.lock().await;
    let one = find(house, id)?;
    if let (Some(room), Some(of)) = (place(house, &one), &one.info.person) {
        cancel(&room.hub, of);
    }
    if one.info.state.is_open() || one.info.state == NetState::Ready {
        let net = house.first().net.clone();
        let nonce = one.nonce.clone();
        // If they cannot be reached, a later yes finds nobody who takes it.
        let to = (one.address, Some(one.machine));
        let _ = question(&net, to, &NetQuestion::Back { nonce }).await;
    }
    forget(house, id)
}

pub(super) async fn enter(
    house: &House,
    id: &str,
    machine: Label,
) -> Result<Arc<Room>, DaemonError> {
    let _alone = house.around.asking.lock().await;
    let one = find(house, id)?;
    let code = one.code.as_ref().ok_or(AroundError::NoAnswer)?;
    let invitation = invitation(code)?;
    let entered = entering::accept(house, (invitation, None), machine, true).await?;
    forget(house, id)?;
    Ok(entered)
}
