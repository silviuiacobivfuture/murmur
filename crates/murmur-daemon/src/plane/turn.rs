//! Whose turn it is: whether this machine reads for all, and what it has to write.

use std::{collections::BTreeMap, time::Instant};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{AccountId, AgentStatus, EntryId, PlaneSeat};

use super::{
    Live,
    asker::{Asker, Used},
    authors::is_one,
    elect::{Elected, Seat, elect, is_there},
    kept::Link,
    orders::Orders,
    port, share, story,
};
use crate::{
    DaemonError, Timing,
    hub::{self, Hub, is_removed, lock, now},
};

/// What a round needs from the engine.
pub(super) struct Facts {
    pub(super) account: AccountId,
    pub(super) used: Used,
    pub(super) orders: Orders,
    pub(super) is_busy: bool,
}

impl Asker {
    /// Finds out who reads, and what this machine has to do. `None` if nothing.
    pub(super) fn learn(
        &mut self,
        hub: &Hub,
        timing: &Timing,
    ) -> Result<Option<Facts>, DaemonError> {
        #[cfg(test)]
        let mut is_prepared = false;
        let machines = hub.with(|active| {
            let engine = &mut active.engine;
            #[cfg(test)]
            {
                is_prepared = super::tests::log::prepare(engine);
            }
            let is_over = is_removed(engine) || !engine.is_owners();
            let machines = engine.machines().into_iter().map(|(id, _)| id);
            let machines = machines.filter(|id| *id != engine.id() && engine.is_same_human(*id));
            Ok::<_, DaemonError>((!is_over).then(|| machines.collect::<Vec<_>>()))
        })?;
        #[cfg(test)]
        if is_prepared {
            hub.changed();
        }
        let Some(machines) = machines else {
            return Ok(None);
        };
        let now = Instant::now();
        self.gone.retain(|id, _| machines.contains(id));
        for id in &machines {
            match is_there(hub, *id) {
                true => _ = self.gone.remove(id),
                false => _ = self.gone.entry(*id).or_insert(now),
            }
        }
        let kept = hub.fleet.accounts.now();
        let (facts, is_new) = hub.with(|active| {
            let engine = &mut active.engine;
            let mut live = lock(&hub.plane.live);
            share::load(engine, &mut live);
            live.seats.retain(|id, _| machines.contains(id));
            let recovers = timing.plane.longest_retry;
            live.fails = live.fails.filter(|since| since.elapsed() < recovers);
            let before = (live.elected, live.reads);
            let link = kept.kept.of(engine);
            if link == Link::Nothing && live.list.is_some() {
                // It was disconnected, here or on another machine.
                share::forget(engine, &mut live)?;
            }
            self.choose(&mut live, hub, &link, &machines, timing);
            let mut is_new = before != (live.elected, live.reads);
            if link != Link::Nothing {
                is_new |= share::take_refused(engine, &mut live)?;
            }
            let Link::Here(one, key) = link else {
                return Ok::<_, DaemonError>((None, is_new));
            };
            let before = match is_one(&key) {
                true => port::before(engine, live.list.as_ref().map(|one| &one.list)),
                false => BTreeMap::new(),
            };
            let facts = Facts {
                account: one.id.clone(),
                used: (one.changed, key),
                orders: Orders {
                    reads: live.elected == Elected::Own,
                    own: Some(engine.id()),
                    others: self.writers(&live, &machines, timing),
                    before,
                    stories: match live.elected == Elected::Own {
                        true => engine.stories(hub::now().saturating_sub(story::RECENT)),
                        false => Vec::new(),
                    },
                    ..orders(engine, &live)
                },
                is_busy: is_busy(engine),
            };
            Ok((Some(facts), is_new))
        })?;
        self.tell(hub, facts.as_ref());
        if is_new {
            hub.changed();
        }
        Ok(facts)
    }

    fn choose(
        &mut self,
        live: &mut Live,
        hub: &Hub,
        link: &Link,
        machines: &[MachineId],
        timing: &Timing,
    ) {
        if *link == Link::Nothing {
            (live.elected, live.reads) = (Elected::Waiting, None);
            return;
        }
        let own = Seat {
            id: hub.key.id(),
            has_key: matches!(link, Link::Here(..)),
            reads: live.reads,
            fails: live.fails.is_some(),
        };
        let there = machines.iter().filter(|id| !self.gone.contains_key(id));
        let heard = there.clone().filter_map(|id| {
            let seat = live.seats.get(id)?;
            Some(Seat {
                id: *id,
                has_key: seat.has_key,
                reads: seat.reads,
                fails: seat.fails,
            })
        });
        let seats: Vec<_> = heard.chain([own]).collect();
        // Whoever just came says in a moment what it does.
        let all_told = there.clone().all(|id| live.seats.contains_key(id));
        let lease = timing.plane.lease;
        let quiet = self.quiet.get_or_insert_with(Instant::now).elapsed();
        let is_settled =
            quiet >= lease || all_told && self.gone.values().all(|since| since.elapsed() >= lease);
        live.elected = elect(&seats, own.id, is_settled, (quiet, lease));
        if matches!(live.elected, Elected::Own | Elected::Other(_)) {
            self.quiet = None;
        }
        live.reads = match live.elected {
            Elected::Own => live.reads.or_else(|| Some(now())),
            _ => None,
        };
    }

    /// The machines that write what was done on them. One that was seen a moment ago
    /// may only restart.
    fn writers(&self, live: &Live, machines: &[MachineId], timing: &Timing) -> Vec<MachineId> {
        let writes = |id: &&MachineId| {
            let is_gone = |since: &Instant| since.elapsed() >= timing.missing;
            let can = |seat: &PlaneSeat| seat.has_key && !seat.fails;
            !self.gone.get(id).is_some_and(is_gone) && live.seats.get(id).is_none_or(can)
        };
        machines.iter().filter(writes).copied().collect()
    }

    /// The other own machines lend requests to one that reads, so they hear of it.
    fn tell(&self, hub: &Hub, facts: Option<&Facts>) {
        let reads = facts.filter(|facts| facts.orders.reads);
        let reads = reads.map(|facts| facts.account.clone());
        let is_new = {
            let mut all = lock(&hub.fleet.accounts.reads);
            let before = match &reads {
                Some(account) => all.insert(hub.key.id(), account.clone()),
                None => all.remove(&hub.key.id()),
            };
            before != reads
        };
        let house = hub.fleet.house().filter(|_| is_new);
        if let Some(group) = house.and_then(|house| house.own.group()) {
            group.changed();
        }
    }
}

fn is_busy(engine: &Engine) -> bool {
    let others = engine.machines().into_iter();
    let others = others.flat_map(|(id, _)| engine.agents_on(id));
    let mut all = engine.agents().into_iter().chain(others);
    all.any(|agent| agent.status == AgentStatus::Working)
}

fn orders(engine: &Engine, live: &Live) -> Orders {
    let versions = engine.versions();
    let seen = engine.machines().into_iter().map(|(id, _)| EntryId {
        author: id,
        sequence: versions.seen(id),
    });
    let acts = port::unsent(engine);
    let list = live.list.as_ref().map(|list| list.list.tasks.as_slice());
    Orders {
        texts: port::texts(engine, &acts, list.unwrap_or_default()),
        given: port::given(engine),
        acts,
        workers: port::workers(engine),
        seen: seen.collect(),
        ..Orders::default()
    }
}
