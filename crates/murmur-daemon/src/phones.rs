//! Phones that every page of this Human lets in, and the passes with which a
//! phone gets into the page of another machine (`murmur_web::passes`).
//!
//! The log knows each phone by an ID, and who was removed. A cookie works only
//! on the machine that gave it, whose list (`murmur_web::Phones`) has the same
//! IDs.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, KnownPass};
use murmur_proto::{Device, Pass, PhoneId, Reply, Secret};
use murmur_web::{
    Book, Found, Given as GivenBy, Ticket, WebError, hash_of, mark_of, new_code, seal_of,
};
use tokio::task::block_in_place;

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    main_role::{holder, may_serve},
    profile::random,
    shared, web,
};

/// Passes that were used on this machine, by their hash.
const USED: &str = "passes_used";
/// A pass is as good as a paired phone, so a forgotten one must end.
const PASS_MILLIS: u64 = 90 * DAY_MILLIS;
/// A phone gets a new one in time, whenever its page is open.
const RENEW_MILLIS: u64 = 30 * DAY_MILLIS;
/// As long as a code of the machine that serves the page.
const PAIR_MILLIS: u64 = 5 * 60 * 1000;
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

/// Where a phone of this Human can go, and the address of the page there: first
/// the machine that serves it, then those that stand in.
fn places(house: &House, engine: &Engine, hub: &Hub) -> Vec<(MachineId, Label, String)> {
    let holder = holder(house);
    let order = engine.main_choice().map_or_else(Vec::new, |choice| {
        [choice.main].into_iter().chain(choice.order).collect()
    });
    let rank = |id: &MachineId| {
        let place = order.iter().position(|other| other == id);
        (Some(*id) != holder, place.unwrap_or(usize::MAX), *id)
    };
    let machines = engine.machines().into_iter();
    let mut places: Vec<_> = machines
        .filter(|(id, _)| *id != engine.id() && engine.is_same_human(*id))
        .filter_map(|(id, name)| {
            // Also of one that is away, with what it said last.
            let facts = hub.fleet.of(id)?.roles?;
            let url = facts.page_url.clone().filter(|_| may_serve(&facts))?;
            Some((id, name, url))
        })
        .collect();
    places.sort_by_key(|(id, ..)| rank(id));
    places
}

/// Makes a pass for each machine that may stand in, for a phone that is paired
/// here, except those that it `held` already. Only the phone gets the codes;
/// the log has their hashes.
pub(crate) fn passes(
    house: &House,
    phone: PhoneId,
    held: &[String],
) -> Result<Vec<Pass>, DaemonError> {
    let room = web::room(house);
    let hub = &*room.hub;
    if !hub.web.knows(phone) {
        return Err(WebError::NotPaired.into());
    }
    let held: Vec<_> = held.iter().filter_map(|mark| hash_of(mark)).collect();
    let mut passes = Vec::new();
    let mut new = Vec::new();
    hub.with(|active| {
        let engine = &active.engine;
        for (id, machine, url) in places(house, engine, hub) {
            let is_good = |hash: &&[u8; 32]| {
                let since = engine.given_pass(hash, phone, id);
                since.and_then(age).is_some_and(|age| age < RENEW_MILLIS)
            };
            let (code, hash) = match held.iter().find(is_good) {
                Some(hash) => (Secret(String::new()), *hash),
                None if hub.web.given.may_give(phone, id) => {
                    let (code, hash) = new_code(false)?;
                    new.push((id, hash));
                    (code, hash)
                }
                None => continue,
            };
            passes.push(Pass {
                machine,
                seal: seal_of(hash, &url),
                url,
                code,
                mark: mark_of(hash),
            });
        }
        Ok::<_, DaemonError>(())
    })?;
    if !new.is_empty() {
        hub.update(|engine| {
            let mut new = new.into_iter();
            new.try_for_each(|(id, hash)| engine.give_pass(phone, id, hash, false, now()))
        })?;
    }
    Ok(passes)
}

/// Makes a code that pairs a new phone with the machine that serves the page,
/// from any other one. `None` if none can be reached.
pub(crate) fn pair_there(house: &House, hub: &Hub) -> Result<Option<Reply>, DaemonError> {
    let Some(there) = holder(house) else {
        return Ok(None);
    };
    let facts = hub.fleet.of(there).and_then(|facts| facts.roles);
    let Some(url) = facts.and_then(|facts| facts.page_url) else {
        return Ok(None);
    };
    let (code, hash) = new_code(true)?;
    let phone = PhoneId(random()?);
    hub.update(|engine| engine.give_pass(phone, there, hash, true, now()))?;
    Ok(Some(Reply::PairCode {
        url: format!("{url}#pair={}", code.0),
        expires: now() + PAIR_MILLIS,
    }))
}

/// All phones that a page lets in, or could: those that are paired here first.
pub(crate) fn names(hub: &Hub) -> Vec<Label> {
    let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.phones()));
    let known = known.unwrap_or_default().into_iter().map(|(_, name)| name);
    let mut seen = BTreeSet::new();
    let all = hub.web.phones().into_iter().chain(known);
    all.filter(|name| seen.insert(name.clone())).collect()
}

/// Since when each phone gets into the page here, and through which machine.
pub(crate) fn devices(house: &House, hub: &Hub) -> Vec<Device> {
    let name_of = |given: GivenBy| {
        let mut rooms = house.rooms().into_iter();
        rooms.find_map(|room| room.hub.machine_name(given.by))
    };
    let phones = hub.web.phones.list().into_iter();
    let device = |phone: murmur_web::Phone| Device {
        through: phone.given.and_then(name_of),
        name: phone.name,
        since: phone.paired,
    };
    phones.map(device).collect()
}

/// Whether a phone was let in by a machine that is not one of the Human's any
/// more, or could have been. The page may have been that of another session at
/// that time, where the machines have other keys.
fn is_over(house: &House, phone: PhoneId, given: GivenBy) -> Result<bool, DaemonError> {
    let mut is_known = false;
    for room in house.rooms() {
        if !room.hub.has_session() {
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

/// Removes a phone everywhere. What has the same name is the same device: it was
/// paired on several machines before they knew each other's phones.
pub(crate) fn remove(hub: &Hub, name: &Label) -> Result<(), DaemonError> {
    block_in_place(|| hub.web.phones.identify())?;
    let here = hub.web.phones.list().into_iter();
    let here = here.filter(|phone| phone.name == *name);
    let mut ids: BTreeSet<_> = here.filter_map(|phone| phone.id).collect();
    hub.update(|engine| {
        let known = engine.phones().into_iter();
        ids.extend(known.filter(|(_, known)| known == name).map(|(id, _)| id));
        let mut all = ids.iter();
        all.try_for_each(|id| engine.set_phone(*id, None, now()))
    })?;
    if ids.is_empty() {
        return Err(WebError::UnknownPhone(name.clone()).into());
    }
    let is_out = |phone: &murmur_web::Phone| phone.id.is_some_and(|id| ids.contains(&id));
    let done = block_in_place(|| hub.web.phones.shut_out(is_out));
    hub.changed();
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
        let hub = web::room(&house).hub.clone();
        if hub.has_session() && !hub.is_removed() {
            // The next change tries again.
            let _ = tend(&house, &hub);
        }
        if changes.changed().await.is_err() {
            return;
        }
        tokio::time::sleep(TOGETHER).await;
    }
}

fn tend(house: &House, hub: &Hub) -> Result<(), DaemonError> {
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
                .filter(|id| engine.gave_unaware(**id))
                .copied()
                .collect::<Vec<_>>()
                .into_iter();
            unaware.try_for_each(|id| engine.set_phone(id, None, now()))
        })?;
        let is_out = |phone: &murmur_web::Phone| {
            phone.given.is_some() && phone.id.is_some_and(|id| over.contains(&id))
        };
        block_in_place(|| phones.shut_out(is_out))?;
        hub.changed();
    }
    let here = phones.list();
    let (removed, unnamed) = hub.with(|active| {
        let engine = &active.engine;
        let known: BTreeSet<_> = engine.phones().into_iter().map(|(id, _)| id).collect();
        let ids = here
            .iter()
            .filter_map(|phone| Some((phone.id?, &phone.name)));
        let (removed, others): (Vec<_>, Vec<_>) =
            ids.partition(|(id, _)| engine.is_phone_removed(*id));
        let unnamed = others.into_iter().filter(|(id, _)| !known.contains(id));
        Ok::<_, DaemonError>((removed, unnamed.collect::<Vec<_>>()))
    })?;
    if !removed.is_empty() {
        let is_out =
            |phone: &murmur_web::Phone| removed.iter().any(|(id, _)| Some(*id) == phone.id);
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

/// What the page asks about phones, answered from the log of its session.
pub(crate) struct Known(pub(crate) Arc<OnceLock<Weak<Hub>>>);

impl Known {
    fn with<T>(
        &self,
        action: impl FnOnce(&Hub) -> Result<T, DaemonError>,
    ) -> Result<T, DaemonError> {
        let hub = self.0.get().and_then(Weak::upgrade);
        action(&*hub.ok_or(DaemonError::NoSession)?)
    }
}

fn used(engine: &Engine) -> Result<Vec<[u8; 32]>, DaemonError> {
    let stored = shared::load::<Vec<[u8; 32]>>(engine, USED)?;
    Ok(stored.map_or_else(Vec::new, |(_, used)| used))
}

/// The pass, if it still lets its phone in.
fn good(engine: &Engine, hash: &[u8; 32]) -> Result<Option<KnownPass>, DaemonError> {
    let Some(pass) = engine.find_pass(hash) else {
        return Ok(None);
    };
    let limit = match pass.pairs {
        true => PAIR_MILLIS,
        false => PASS_MILLIS,
    };
    let is_good = age(pass.since).is_some_and(|age| age < limit)
        && engine.is_newest_pass(hash)
        && !used(engine)?.contains(hash);
    Ok(is_good.then_some(pass))
}

impl Book for Known {
    fn redeem(&self, hash: [u8; 32], pairs: bool) -> Result<Option<Ticket>, String> {
        let redeemed = self.with(|hub| {
            // One at a time, since this holds the engine.
            hub.with(|active| {
                let engine = &active.engine;
                let found = good(engine, &hash)?;
                let Some(pass) = found.filter(|pass| pass.pairs == pairs) else {
                    return Ok(None);
                };
                let mut used = used(engine)?;
                // Those that are too old by now need not be remembered.
                used.retain(|hash| {
                    let pass = engine.find_pass(hash);
                    pass.is_none_or(|pass| age(pass.since).is_none_or(|age| age < PASS_MILLIS))
                });
                used.push(hash);
                // Before the phone gets anything for it.
                shared::save_here(engine, USED, &used)?;
                let mut known = engine.phones().into_iter();
                let name = known
                    .find(|(id, _)| *id == pass.phone)
                    .map(|(_, name)| name);
                Ok::<_, DaemonError>(Some(Ticket {
                    phone: pass.phone,
                    name,
                    given: GivenBy {
                        by: pass.by,
                        at: pass.at,
                    },
                }))
            })
        });
        redeemed.map_err(|error| error.to_string())
    }

    fn find(&self, beginning: [u8; 16]) -> Option<Found> {
        let found = self.with(|hub| {
            hub.with(|active| {
                let engine = &active.engine;
                let hash = engine.pass_like(beginning);
                let hash = hash.filter(|hash| engine.find_pass(hash).is_some());
                let found = hash.map(|hash| {
                    let is_good = good(engine, &hash)?.is_some();
                    Ok::<_, DaemonError>(Found { hash, is_good })
                });
                found.transpose()
            })
        });
        found.ok()?
    }

    fn names(&self) -> Vec<Label> {
        self.with(|hub| Ok(names(hub))).unwrap_or_default()
    }

    fn join(&self, phone: PhoneId, name: &Label) -> Result<(), String> {
        let joined = self
            .with(|hub| hub.update(|engine| engine.set_phone(phone, Some(name.clone()), now())));
        joined.map_err(|error| error.to_string())
    }
}
