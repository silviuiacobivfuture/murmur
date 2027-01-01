//! The other machines of the Human: who may play, and the settings that all of them share.
//! It goes through the group of the own machines, so the rooms they are in do not matter.

use std::{sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_net::Peer;
use murmur_proto::{
    NewsKind, PeerAsk, PeerSounds, PeerSoundsReply, PeerWork, PeerWorkReply, Reply, SoundCall,
    SoundKind, SoundMachine, SoundPlace, SoundRank, SoundReply, SoundSettings, SoundState,
    SoundWhy, WorkAnswer,
};
use tokio::{task::JoinSet, time::timeout};

use super::{calls::key, go_on, minute, own_id, places};
use crate::{
    DaemonError,
    host::{hear, say},
    house::House,
    hub::{Hub, lock, now},
    shared,
};

/// A machine that says nothing for this long is asleep, or its lid was just closed.
const PATIENCE: Duration = Duration::from_millis(1_000);

pub(super) fn settings(house: &House) -> SoundSettings {
    let stored = house.own.group().and_then(|group| {
        let stored = group.with(|active| Ok::<_, DaemonError>(places::stored(&active.engine)));
        stored.ok().flatten()
    });
    let read = stored.and_then(|(_, json)| serde_json::from_str(&json).ok());
    read.unwrap_or_default()
}

/// Changes them for all machines.
pub(super) fn change(
    house: &House,
    action: impl FnOnce(&mut SoundSettings),
) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    let mut settings = settings(house);
    action(&mut settings);
    let json = serde_json::to_string(&settings);
    let json = json.map_err(|error| DaemonError::Io(error.to_string()))?;
    shared::change_here(&group, places::SETTINGS, json)?;
    house.tell_all(&murmur_proto::Activity::StatusChanged);
    Ok(())
}

/// For `Facts`, only in the group itself.
pub(crate) fn facts(engine: &Engine, group: Option<[u8; 16]>) -> Option<(u64, String)> {
    places::stored(engine).filter(|_| group == Some(engine.room().id))
}

/// Another machine said something about itself. The newest settings win.
pub(crate) fn heard(hub: &Arc<Hub>, peer: MachineId) -> Result<(), DaemonError> {
    let Some(house) = hub.fleet.house() else {
        return Ok(());
    };
    if !house
        .own
        .group()
        .is_some_and(|group| Arc::ptr_eq(&group, hub))
    {
        return Ok(());
    }
    let Some(new) = hub.fleet.of(peer).and_then(|facts| facts.sounds) else {
        return Ok(());
    };
    if serde_json::from_str::<SoundSettings>(&new.1).is_err() {
        return Ok(());
    }
    // Asked first, because an update wakes every task.
    let is_new = hub.with(|active| {
        let stored = places::stored(&active.engine);
        Ok::<_, DaemonError>(stored.is_none_or(|stored| stored < new))
    })?;
    if is_new {
        hub.update_from(peer, |engine| {
            shared::adopt(engine, places::SETTINGS, &new, now())
        })?;
        house.tell_all(&murmur_proto::Activity::StatusChanged);
    }
    Ok(())
}

pub(super) fn own_name(house: &House) -> Option<Label> {
    let hub = house
        .own
        .group()
        .unwrap_or_else(|| house.first().hub.clone());
    hub.machine_name(hub.key.id())
}

pub(super) fn find(house: &House, name: &Label) -> Result<MachineId, DaemonError> {
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    group.with(|active| Ok::<_, DaemonError>(active.engine.own_machine(name)?))
}

fn peers(house: &House) -> Vec<Peer> {
    let Some(group) = house.own.group() else {
        return Vec::new();
    };
    let links = lock(&group.links);
    let greeted = links.values().filter(|link| link.greeted);
    greeted.map(|link| link.peer.clone()).collect()
}

async fn ask(peer: Peer, ask: Arc<String>) -> Option<(MachineId, PeerSoundsReply)> {
    let exchange = async {
        let (mut send, mut receive) = peer.connection.open_bi().await.ok()?;
        // A sound has to be soon, and is small.
        let _ = send.set_priority(1);
        let ask = PeerAsk::Work(ask.to_string());
        say(&mut send, &ask).await.ok()?;
        let _ = send.finish();
        hear::<WorkAnswer>(&mut receive).await.ok()
    };
    let WorkAnswer::Given(json) = timeout(PATIENCE, exchange).await.ok()?? else {
        return None;
    };
    match serde_json::from_str(&json).ok()? {
        PeerWorkReply::Sounds(reply) => Some((peer.id, *reply)),
        _ => None,
    }
}

/// Asks all that are there. One that is too old, or does not answer, is left out.
pub(super) async fn ask_all(house: &House, what: &PeerSounds) -> Vec<(MachineId, PeerSoundsReply)> {
    let Ok(json) = serde_json::to_string(&PeerWork::Sounds(Box::new(what.clone()))) else {
        return Vec::new();
    };
    let json = Arc::new(json);
    let mut asked: JoinSet<_> = peers(house)
        .into_iter()
        .map(|peer| ask(peer, json.clone()))
        .collect();
    let mut answers = Vec::new();
    while let Some(answer) = asked.join_next().await {
        answers.extend(answer.ok().flatten());
    }
    answers
}

pub(super) async fn tell_all(house: &House, what: &PeerSounds) {
    ask_all(house, what).await;
}

/// Answers another machine. `work::answer` found out that it is one of the Human's.
pub(crate) async fn answer(
    hub: &Arc<Hub>,
    from: MachineId,
    ask: PeerSounds,
) -> Option<PeerSoundsReply> {
    let house = hub.fleet.house()?;
    if !house
        .own
        .group()
        .is_some_and(|group| Arc::ptr_eq(&group, hub))
    {
        return None;
    }
    let state = &house.sounds;
    Some(match ask {
        PeerSounds::May {
            rank,
            calls,
            instead,
        } => {
            // Nobody speaks for another machine.
            if rank.machine != from {
                return None;
            }
            let places = places::all(&house).await;
            let own = places.first().map(|place| place.rank);
            let own = own.filter(|own| own.why != SoundWhy::Mute);
            let (reply, resumed) = {
                let mut floor = lock(&state.floor);
                let before = floor.number();
                let reply = floor.asked(state.at(), rank, &calls, &instead, own);
                (reply, floor.resume(before))
            };
            if let Some((number, ask)) = resumed {
                let task_house = house.clone();
                // Not one of the room's own tasks: the answer must not wait for it.
                house.spawn(async move { go_on(&task_house, &places, number, ask).await });
            }
            state.wake.notify_one();
            reply
        }
        PeerSounds::Done { calls, last } => {
            lock(&state.floor).heard(state.at(), &calls);
            state.keep_last(last);
            state.wake.notify_one();
            PeerSoundsReply::Noted
        }
        PeerSounds::Failed { calls } => {
            lock(&state.floor).failed(state.at(), from, &calls);
            state.wake.notify_one();
            PeerSoundsReply::Noted
        }
        PeerSounds::Show => {
            let (machine, rank) = own(&house).await?;
            PeerSoundsReply::Shown {
                machine,
                rank,
                last: state.last(),
            }
        }
    })
}

type Best = Option<(SoundRank, Option<String>)>;

/// This machine as the others show it.
async fn own(house: &House) -> Option<(SoundMachine, Best)> {
    let state = &house.sounds;
    let places = places::all(house).await;
    let best = places
        .first()
        .filter(|best| best.rank.why != SoundWhy::Mute);
    let best = best.map(|best| (best.rank, best.page.as_ref().map(|(_, name)| name.clone())));
    let (player, problem) = match places::check(state).await {
        Ok(player) => (player, None),
        Err(problem) => (String::new(), Some(problem)),
    };
    let machine = SoundMachine {
        name: own_name(house)?,
        is_this: false,
        online: true,
        volume: Some(places::volume(house)),
        used: places::used(state).await,
        problem,
        player,
    };
    Some((machine, best))
}

pub(super) async fn show(house: &House) -> Result<Reply, DaemonError> {
    let (own, others) = tokio::join!(own(house), ask_all(house, &PeerSounds::Show));
    let (mut this, best) = own.ok_or(DaemonError::NoRoom)?;
    this.is_this = true;
    let mut best: Vec<_> = best
        .map(|(rank, page)| (rank, this.name.clone(), page))
        .into_iter()
        .collect();
    let mut machines = vec![this];
    for (_, reply) in others {
        let PeerSoundsReply::Shown {
            machine,
            rank,
            last,
        } = reply
        else {
            continue;
        };
        house.sounds.keep_last(last);
        best.extend(rank.map(|(rank, page)| (rank, machine.name.clone(), page)));
        machines.push(machine);
    }
    best.sort_by_key(|(rank, ..)| *rank);
    let settings = settings(house);
    let known = house.own.group().map(|group| {
        let known = group.with(|active| Ok::<_, DaemonError>(active.engine.machines()));
        known.unwrap_or_default()
    });
    let known = known.unwrap_or_default();
    let links = peers(house);
    for (id, name) in &known {
        if machines.iter().all(|machine| machine.name != *name) {
            machines.push(SoundMachine {
                name: name.clone(),
                is_this: false,
                online: links.iter().any(|peer| peer.id == *id),
                volume: None,
                used: None,
                problem: None,
                player: String::new(),
            });
        }
    }
    machines[1..].sort_by(|a, b| a.name.cmp(&b.name));
    let chosen = known.iter().find(|(id, _)| Some(*id) == settings.machine);
    let state = SoundState {
        chosen: chosen.map(|(_, name)| name.clone()),
        silence: settings.silence(now(), minute()),
        plays: best
            .into_iter()
            .next()
            .map(|(rank, machine, page)| SoundPlace {
                machine,
                page,
                why: rank.why,
            }),
        machines,
        last: house.sounds.last(),
        settings,
    };
    Ok(Reply::Sounds(SoundReply::State(Box::new(state))))
}

/// Machines of the Human that went away and stayed away. Only while this one sees others
/// or knows its own network: it may be the one that is cut off.
pub(super) fn away(house: &House) -> Vec<SoundCall> {
    let Some(group) = house.own.group() else {
        return Vec::new();
    };
    let own = own_id(house);
    let there: Vec<_> = lock(&group.links).keys().copied().collect();
    // A network without Tailscale is not known by name.
    let is_on_net = group.network.client().is_none() || lock(&group.active_net).is_some();
    if there.is_empty() && !is_on_net {
        return Vec::new();
    }
    let machines = group.with(|active| Ok::<_, DaemonError>(active.engine.machines()));
    let missing = house.timing.missing.as_millis() as u64;
    let is_away = |id: &MachineId| {
        let left = group.fleet.left_at(*id);
        *id != own && left > 0 && !there.contains(id) && now().saturating_sub(left) > missing
    };
    let machines = machines.unwrap_or_default().into_iter();
    machines
        .filter(|(id, _)| is_away(id))
        .map(|(id, _)| SoundCall {
            key: key(&[b"away", &id.0]),
            kind: SoundKind::Machines,
            news: Some(NewsKind::Offline),
            late: false,
            again: true,
        })
        .collect()
}
