//! Signing in on the page: the password of murmur, once for each device. And what the
//! Human hears of it on all of their machines.

use std::net::{IpAddr, SocketAddr};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    MAX_SIGN_INS, MAX_TRIES, NEW_SIGN_IN_MILLIS, PageFacts, PageTry, PhoneId, Secret, SignIn,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{choice, home, pause};
use crate::{
    DaemonError, PageError, door,
    house::House,
    hub::{Hub, now},
    log::events,
    own::{self, password::typed_on_page},
    shared,
};

const TRIES: &str = "page_tries";
/// What the other machines said of theirs. They may be off after a restart of this one.
const THEIRS: &str = "page_tries_of_others";
const SIGN_INS: &str = "page_sign_ins";

type Theirs = Vec<(MachineId, Vec<PageTry>)>;

/// The newest sign-ins on all machines, and those that the Human knows.
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    all: Vec<SignIn>,
    known: Vec<PhoneId>,
}

/// As JSON, so that later versions can add to it.
fn load<T: DeserializeOwned + Default>(engine: &Engine, name: &str) -> Result<T, DaemonError> {
    let stored = shared::load::<String>(engine, name)?;
    let read = stored.and_then(|(_, json)| serde_json::from_str(&json).ok());
    Ok(read.unwrap_or_default())
}

fn save<T: Serialize>(engine: &Engine, name: &str, value: &T) -> Result<(), DaemonError> {
    let json = serde_json::to_string(value).map_err(|_| EngineError::Internal)?;
    shared::save_here(engine, name, &json)
}

/// For `Facts`, only in the group of the Human's machines.
pub(crate) fn facts(engine: &Engine, group: Option<[u8; 16]>) -> Option<PageFacts> {
    if group != Some(engine.room().id) {
        return None;
    }
    let seen: Seen = load(engine, SIGN_INS).ok()?;
    Some(PageFacts {
        choice: choice::load(engine).ok()?,
        tries: load(engine, TRIES).ok()?,
        sign_ins: seen.all,
        known: seen.known,
    })
}

/// Another machine said something about itself.
pub(crate) fn heard(hub: &Hub, peer: MachineId) -> Result<(), DaemonError> {
    if !own::is_group(hub) || !hub.trusts(peer) {
        return Ok(());
    }
    let Some(facts) = hub.fleet.of(peer).and_then(|facts| facts.page) else {
        return Ok(());
    };
    keep(hub, peer, &facts.tries)?;
    if let Some(new) = &facts.choice {
        choice::adopt(hub, peer, new)?;
    }
    change(hub, |seen| {
        let new = facts.sign_ins.iter().take(MAX_SIGN_INS);
        // A time far ahead would push out all others.
        let new = new.filter(|one| one.at <= now().saturating_add(shared::MAX_AHEAD));
        seen.all.extend(new.cloned());
        seen.known.extend(facts.known.iter().take(MAX_SIGN_INS));
    })
}

/// Changes what is known of the sign-ins. Nothing is written if that is nothing new.
fn change(hub: &Hub, action: impl FnOnce(&mut Seen)) -> Result<(), DaemonError> {
    let is_new = hub.with(|active| {
        let before: Seen = load(&active.engine, SIGN_INS)?;
        let mut seen = before.clone();
        action(&mut seen);
        seen.all.sort();
        seen.all.dedup_by_key(|one| one.device);
        let extra = seen.all.len().saturating_sub(MAX_SIGN_INS);
        seen.all.drain(..extra);
        seen.known.sort();
        seen.known.dedup();
        // Of one that is not in the list any more there is nothing left to know.
        let all = &seen.all;
        seen.known
            .retain(|id| all.iter().any(|one| one.device == *id));
        if seen == before {
            return Ok::<_, DaemonError>(false);
        }
        save(&active.engine, SIGN_INS, &seen)?;
        Ok(true)
    })?;
    if is_new {
        tell(hub);
    }
    Ok(())
}

/// The group has no screens of its own.
fn tell(hub: &Hub) {
    hub.changed();
    if let Some(house) = hub.fleet.house() {
        for room in house.rooms() {
            room.hub.changed();
        }
    }
}

/// Those that the Human said nothing about yet, the newest first.
pub(super) fn new(hub: &Hub) -> Vec<SignIn> {
    let found = hub.with(|active| {
        let engine = &active.engine;
        let seen: Seen = load(engine, SIGN_INS)?;
        let devices = engine.phones();
        let is_open = |one: &SignIn| {
            !seen.known.contains(&one.device)
                && devices.iter().any(|(id, _)| *id == one.device)
                && now() < one.at.saturating_add(NEW_SIGN_IN_MILLIS)
        };
        let open = seen.all.iter().rev().filter(|one| is_open(one));
        Ok::<_, DaemonError>(open.cloned().collect())
    });
    found.unwrap_or_default()
}

/// "That was me."
pub(super) fn know(house: &House, device: PhoneId) -> Result<(), DaemonError> {
    change(&home(house), |seen| seen.known.push(device))
}

/// A device is in. All machines hear its name and say that it is new.
pub(crate) fn signed_in(
    hub: &Hub,
    device: PhoneId,
    name: &Label,
    from: IpAddr,
) -> Result<(), DaemonError> {
    hub.update(|engine| engine.set_phone(device, Some(name.clone()), now()))?;
    let machine = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
    events::signed_in(hub, name, from);
    change(hub, |seen| {
        seen.all.push(SignIn {
            at: now(),
            device,
            name: name.clone(),
            from,
            machine,
        });
    })
}

/// Keeps what another machine counted, so that a restart helps nobody who guesses.
fn keep(hub: &Hub, peer: MachineId, tries: &[PageTry]) -> Result<(), DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let mut theirs: Theirs = load(engine, THEIRS)?;
        let tries = &tries[..tries.len().min(MAX_TRIES)];
        let before = theirs.iter().find(|(id, _)| *id == peer);
        if before.map_or(&[][..], |(_, before)| before) == tries {
            return Ok(());
        }
        let own = crate::seen::machines(active);
        theirs.retain(|(id, _)| *id != peer && own.contains_key(id));
        theirs.push((peer, tries.to_vec()));
        save(engine, THEIRS, &theirs)
    })
}

/// What the other machines of the Human counted, also those that are away by now.
fn others(hub: &Hub) -> Result<Vec<PageTry>, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let own = crate::seen::machines(active);
        let theirs: Theirs = load(engine, THEIRS)?;
        let others = theirs.into_iter();
        let others = others.filter(|(id, _)| *id != engine.id() && own.contains_key(id));
        Ok::<_, DaemonError>(others.flat_map(|(_, tries)| tries).collect())
    })
}

/// Compares the password that somebody typed on the page. An error tells whether it was
/// wrong, or how long to wait.
pub(super) async fn check(
    house: &House,
    password: Secret,
    name: &Label,
    from: IpAddr,
) -> Result<(), DaemonError> {
    // One at a time, or many at once would all be the first.
    let _one = house.page_state.checking.lock().await;
    let hub = house.own.group().ok_or(PageError::NoPassword)?;
    let from = from.to_canonical();
    let is_own = hub
        .door
        .is_own(&hub.network, SocketAddr::new(from, 0))
        .await;
    let who = (from, is_own);
    let theirs = others(&hub)?;
    hub.with(|active| {
        let engine = &active.engine;
        let mut tries: Vec<PageTry> = load(engine, TRIES)?;
        if let Some(seconds) = pause::wait(&tries, &theirs, who, now()) {
            return Err(PageError::Pause(seconds).into());
        }
        // Before it is compared, so that a crash cannot hide it.
        pause::note_wrong(&mut tries, who, now());
        save(engine, TRIES, &tries)
    })?;
    hub.changed();
    if let Err(error) = typed_on_page(house, password).await {
        door::note_wrong(&hub, from)?;
        events::sign_in_failed(&hub, name, from, &error);
        return Err(error);
    }
    hub.with(|active| {
        let mut tries: Vec<PageTry> = load(&active.engine, TRIES)?;
        pause::note_right(&mut tries, who, now());
        save(&active.engine, TRIES, &tries)
    })?;
    hub.changed();
    Ok(())
}
