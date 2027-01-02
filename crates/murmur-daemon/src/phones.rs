//! Devices that are signed in on the page, and the passes with which one gets into the
//! page of another machine (`murmur_web::passes`).
//!
//! The log of the group knows each device by an ID, and who was removed. So does the log
//! of the room that had the page before there was a group: what it says still counts. A
//! cookie works only on the machine that gave it, whose list (`murmur_web::Phones`) has
//! the same IDs.

mod book;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{Device, Pass, PhoneId, SIGNED_IN_MILLIS, Secret};
use murmur_web::{Given as GivenBy, Phone, WebError, hash_of, mark_of, new_code, seal_of};
use tokio::task::block_in_place;

pub(crate) use self::book::Known;
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    page, web,
};

/// A pass is as good as a sign-in, so one that nobody uses ends after the same time.
const PASS_MILLIS: u64 = SIGNED_IN_MILLIS;
/// A device gets a new one in time, whenever its page is open.
const RENEW_MILLIS: u64 = 10 * DAY_MILLIS;
/// A clock may be set back a little. If it is far behind, nothing can be said
/// about the age of a pass.
const CLOCK_MILLIS: u64 = 60 * 1000;
const DAY_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// How many passes a phone gets for one machine in a day. A browser that keeps
/// nothing asks each time, and every pass stays in the log.
const MAX_A_DAY: usize = 8;
const DAY: Duration = Duration::from_millis(DAY_MILLIS);
/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(50);

/// Of a page over http, and over https if it has that.
type Urls = (String, Option<String>);

/// When each phone got a pass for each machine.
#[derive(Default)]
pub(crate) struct Given(Mutex<HashMap<(PhoneId, MachineId), Vec<Instant>>>);

impl Given {
    /// Whether one more is not too many. Counts it.
    fn may_give(&self, phone: PhoneId, machine: MachineId) -> bool {
        let mut all = lock(&self.0);
        all.retain(|_, times| {
            times.retain(|at| at.elapsed() < DAY);
            !times.is_empty()
        });
        let times = all.entry((phone, machine)).or_default();
        let may = times.len() < MAX_A_DAY;
        if may {
            times.push(Instant::now());
        }
        may
    }
}

/// Age by this machine's clock, if it can be told.
fn age(since: u64) -> Option<u64> {
    let now = now();
    match since <= now + CLOCK_MILLIS {
        true => Some(now.saturating_sub(since)),
        false => None,
    }
}

/// The logs that know the devices: the one of the group first, and then that of the room
/// that had the page before.
fn logs(house: &House, home: &Arc<Hub>) -> Vec<Arc<Hub>> {
    let room = web::room(house).hub.clone();
    let before = Some(room).filter(|room| !Arc::ptr_eq(room, home) && room.is_in_room());
    [home.clone()].into_iter().chain(before).collect()
}

/// Devices of the room that had the page go on in the group, with the same cookies.
pub(crate) fn bring(house: &House, home: &Arc<Hub>) -> Result<(), DaemonError> {
    block_in_place(|| {
        for before in logs(house, home).iter().skip(1) {
            home.web.adopt(&before.web)?;
        }
        Ok(home.web.phones.tidy()?)
    })
}

/// Where a device of this Human can go, and the address of the page there: first
/// the machine that serves it, then all others.
fn places(house: &House, engine: &Engine, hub: &Hub) -> Vec<(MachineId, Label, Urls)> {
    let holder = page::holder(house);
    let machines = engine.machines().into_iter();
    let mut places: Vec<_> = machines
        .filter(|(id, _)| *id != engine.id() && engine.is_same_human(*id))
        .filter_map(|(id, name)| {
            // Also of one that is away, with what it said last.
            let facts = hub.fleet.of(id)?.roles?;
            let url = facts.page_url.clone().filter(|_| facts.able)?;
            Some((id, name, (url, facts.secure_url)))
        })
        .collect();
    places.sort_by_key(|(id, ..)| (Some(*id) != holder, *id));
    places
}

/// Makes a pass for each other machine, for a device that is signed in
/// here, except those that it `held` already. Only the phone gets the codes;
/// the log has their hashes.
pub(crate) fn passes(
    house: &House,
    phone: PhoneId,
    held: &[String],
) -> Result<Vec<Pass>, DaemonError> {
    let home = page::home(house);
    let hub = &*home;
    if !hub.web.knows(phone) {
        return Err(WebError::SignedOut.into());
    }
    let held: Vec<_> = held.iter().filter_map(|mark| hash_of(mark)).collect();
    let mut passes = Vec::new();
    let mut new = Vec::new();
    hub.with(|active| {
        let engine = &active.engine;
        for (id, machine, (url, secure_url)) in places(house, engine, hub) {
            let is_good = |hash: &&[u8; 32]| {
                let since = engine.given_pass(hash, phone, id);
                since.and_then(age).is_some_and(|age| age < RENEW_MILLIS)
            };
            let (code, hash) = match held.iter().find(is_good) {
                Some(hash) => (Secret(String::new()), *hash),
                None if hub.web.given.may_give(phone, id) => {
                    let (code, hash) = new_code()?;
                    new.push((id, hash));
                    (code, hash)
                }
                None => continue,
            };
            passes.push(Pass {
                machine,
                seal: seal_of(hash, &url),
                url,
                secure_url,
                code,
                mark: mark_of(hash),
            });
        }
        Ok::<_, DaemonError>(())
    })?;
    if !new.is_empty() {
        hub.update(|engine| {
            let mut new = new.into_iter();
            new.try_for_each(|(id, hash)| engine.give_pass(phone, id, hash, now()))
        })?;
    }
    Ok(passes)
}

/// All phones that a page lets in, or could: those that are paired here first.
pub(crate) fn names(hub: &Hub) -> Vec<Label> {
    let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.phones()));
    let known = known.unwrap_or_default().into_iter().map(|(_, name)| name);
    let mut seen = BTreeSet::new();
    let all = hub.web.phones().into_iter().chain(known);
    all.filter(|name| seen.insert(name.clone())).collect()
}

/// Since when each device gets into the page, and through which machine. One that signed
/// in on another machine and was never here has no time of its own yet.
pub(crate) fn devices(house: &House, hub: &Hub) -> Vec<Device> {
    let name_of = |given: GivenBy| {
        let places = house.rooms().into_iter().chain(house.own.places());
        let mut names = places.filter_map(|room| room.hub.machine_name(given.by));
        names.next()
    };
    let here = hub.web.phones.list();
    let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.phones_since()));
    let known = known.unwrap_or_default().into_iter();
    let elsewhere = known.filter(|(id, ..)| here.iter().all(|phone| phone.id != Some(*id)));
    let elsewhere: Vec<_> = elsewhere
        .map(|(id, name, since)| Device {
            name,
            since,
            through: None,
            id: Some(id),
            used: None,
        })
        .collect();
    let device = |phone: Phone| Device {
        through: phone.given.and_then(name_of),
        name: phone.name,
        since: phone.paired,
        id: phone.id,
        used: Some(phone.used),
    };
    here.into_iter().map(device).chain(elsewhere).collect()
}

/// Whether a phone was let in by a machine that is not one of the Human's any
/// more, or could have been. The page may have been that of another room at
/// that time, where the machines have other keys.
fn is_over(house: &House, phone: PhoneId, given: GivenBy) -> Result<bool, DaemonError> {
    let mut is_known = false;
    for room in house.rooms().into_iter().chain(house.own.places()) {
        if !room.hub.is_in_room() {
            continue;
        }
        let (is_member, is_doubtful) = room.hub.with(|active| {
            let engine = &active.engine;
            let is_doubtful = engine.is_doubtful(phone, given.at);
            Ok::<_, DaemonError>((engine.is_own_member(given.by), is_doubtful))
        })?;
        if is_doubtful {
            return Ok(true);
        }
        is_known |= is_member;
    }
    Ok(!is_known)
}

/// Removes a device everywhere. What has the same name is the same device: it signed in
/// on several machines before they knew each other's devices.
pub(crate) fn remove(house: &House, name: &Label) -> Result<(), DaemonError> {
    let home = page::home(house);
    block_in_place(|| home.web.phones.identify())?;
    let here = home.web.phones.list().into_iter();
    let here = here.filter(|phone| phone.name == *name);
    let mut ids: BTreeSet<_> = here.filter_map(|phone| phone.id).collect();
    for log in logs(house, &home) {
        let known = log.with(|active| Ok::<_, DaemonError>(active.engine.phones()))?;
        let known = known.into_iter().filter(|(_, known)| known == name);
        ids.extend(known.map(|(id, _)| id));
    }
    if ids.is_empty() {
        return Err(WebError::UnknownPhone(name.clone()).into());
    }
    end(house, &ids.into_iter().collect::<Vec<_>>())
}

/// Ends these on all machines. The older log hears of those that it knows, since a
/// machine that was not updated yet reads only that one.
pub(crate) fn end(house: &House, ids: &[PhoneId]) -> Result<(), DaemonError> {
    let home = page::home(house);
    for (place, log) in logs(house, &home).iter().enumerate() {
        log.update(|engine| {
            let known: BTreeSet<_> = engine.phones().into_iter().map(|(id, _)| id).collect();
            let mut ids = ids.iter().filter(|id| place == 0 || known.contains(id));
            ids.try_for_each(|id| engine.set_phone(*id, None, now()))
        })?;
    }
    let is_out = |phone: &Phone| phone.id.is_some_and(|id| ids.contains(&id));
    let done = block_in_place(|| home.web.phones.shut_out(is_out));
    home.changed();
    done?;
    Ok(())
}

/// Compares the phones that have a cookie here with the log, whenever something
/// changes: names those that it does not know, and shuts out those that were
/// removed on another machine or came with one that was removed.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        let hub = page::home(&house);
        if hub.is_in_room() && !hub.is_removed() {
            // The next change tries again.
            let _ = tend(&house, &hub);
        }
        if changes.changed().await.is_err() {
            return;
        }
        tokio::time::sleep(TOGETHER).await;
    }
}

fn tend(house: &House, hub: &Arc<Hub>) -> Result<(), DaemonError> {
    let phones = &hub.web.phones;
    block_in_place(|| phones.identify())?;
    let mut over = Vec::new();
    for phone in phones.list() {
        if let (Some(id), Some(given)) = (phone.id, phone.given)
            && is_over(house, id, given)?
        {
            over.push(id);
        }
    }
    if !over.is_empty() {
        // If it was sent on from here in the meantime, the others cannot tell.
        hub.update(|engine| {
            let mut unaware = over
                .iter()
                .filter(|id| engine.gave_unaware(**id) || engine.named_doubtful(**id))
                .copied()
                .collect::<Vec<_>>()
                .into_iter();
            unaware.try_for_each(|id| engine.set_phone(id, None, now()))
        })?;
        let is_out =
            |phone: &Phone| phone.given.is_some() && phone.id.is_some_and(|id| over.contains(&id));
        block_in_place(|| phones.shut_out(is_out))?;
        hub.changed();
    }
    let here = phones.list();
    // Also those that a machine removed that was not updated yet.
    let logs = logs(house, hub);
    let was_removed = |id: PhoneId| {
        logs.iter().skip(1).any(|log| {
            let removed = log.with(|a| Ok::<_, DaemonError>(a.engine.is_phone_removed(id)));
            removed.unwrap_or(false)
        })
    };
    let before: BTreeSet<_> = here.iter().filter_map(|phone| phone.id).collect();
    let before: BTreeSet<_> = before.into_iter().filter(|id| was_removed(*id)).collect();
    let (removed, unnamed) = hub.with(|active| {
        let engine = &active.engine;
        let known: BTreeSet<_> = engine.phones().into_iter().map(|(id, _)| id).collect();
        // The machine that let it in can have been removed since the look above. Without its
        // name it must not get a new one: the next look shuts it out.
        let is_over = |id, phone: &Phone| {
            let given = phone.given.as_ref();
            given.is_some_and(|given| engine.is_doubtful(id, given.at))
        };
        let ids = here
            .iter()
            .filter_map(|phone| Some((phone.id.filter(|id| !is_over(*id, phone))?, &phone.name)));
        let (removed, others): (Vec<_>, Vec<_>) =
            ids.partition(|(id, _)| before.contains(id) || engine.is_phone_removed(*id));
        let unnamed = others.into_iter().filter(|(id, _)| !known.contains(id));
        Ok::<_, DaemonError>((removed, unnamed.collect::<Vec<_>>()))
    })?;
    if !removed.is_empty() {
        let is_out = |phone: &Phone| removed.iter().any(|(id, _)| Some(*id) == phone.id);
        block_in_place(|| phones.shut_out(is_out))?;
    }
    if !unnamed.is_empty() {
        hub.update(|engine| {
            let mut unnamed = unnamed.into_iter();
            unnamed.try_for_each(|(id, name)| engine.set_phone(id, Some(name.clone()), now()))
        })?;
    }
    Ok(())
}
