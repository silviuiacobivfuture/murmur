//! How the lead of a room is doing. That it is away is no entry in
//! the log: every machine works it out alone.

use murmur_core::{Address, Label};
use murmur_engine::{Engine, Lead};
use murmur_proto::{EntryId, LEAD_BEGIN, LeadAsk, LeadGone, Leading, RoleFacts, Start};
use tokio::time::Instant;

use super::{
    State,
    gone::{Sign, why},
    summary,
};
use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
    own,
};

/// What this machine saw of the present choice.
pub(super) struct Seen {
    chosen: EntryId,
    /// Since when it cannot lead: by the steady clock, and for display.
    gone: Option<(Instant, u64, LeadGone)>,
    /// Its last sign of life.
    sign: Option<Sign>,
    /// What screens were told last.
    shown: Leading,
}

/// Looks at the lead, tells screens if something changed, and returns
/// when to look again at the latest.
pub(super) fn look(house: &House, hub: &Hub) -> Instant {
    let mut due = Instant::now() + house.timing.look;
    let looked = hub.with(|active| {
        let engine = &active.engine;
        let Some(lead) = engine.last_lead() else {
            return Ok(false);
        };
        summary::tidy(&mut active.engine)?;
        let engine = &active.engine;
        let mut all = lock(&hub.fleet.starts.seen);
        let seen = all.entry(engine.id()).or_insert_with(|| Seen::new(&lead));
        if seen.chosen != lead.chosen {
            *seen = Seen::new(&lead);
        }
        let why = why(hub, active, &lead, &mut seen.sign, &house.timing);
        if let Ok(Some(why)) = &why {
            let (since, wall) = match seen.gone {
                Some((since, wall, _)) => (since, wall),
                None => (Instant::now(), now()),
            };
            seen.gone = Some((since, wall, why.clone()));
            let asks = since + house.timing.missing;
            if asks > Instant::now() {
                due = due.min(asks);
            }
        } else {
            seen.gone = None;
        }
        drop(all);
        let shown = leading(house, hub, active);
        let mut all = lock(&hub.fleet.starts.seen);
        let changed = all.get_mut(&active.engine.id()).is_some_and(|seen| {
            let changed = seen.shown != shown;
            seen.shown = shown;
            changed
        });
        Ok::<_, DaemonError>(changed)
    });
    match looked {
        Ok(true) => hub.changed(),
        Ok(false) => {}
        Err(error) => hub.problem(&error),
    }
    due
}

impl Seen {
    fn new(lead: &Lead) -> Self {
        Self {
            chosen: lead.chosen,
            gone: None,
            sign: None,
            shown: Leading::Here,
        }
    }
}

/// Since when, and why, the chosen one cannot lead, as far as this machine can tell.
pub(super) fn gone(hub: &Hub, engine: &Engine, lead: &Lead) -> Option<(Instant, LeadGone)> {
    let all = lock(&hub.fleet.starts.seen);
    let seen = all.get(&engine.id())?;
    let (since, _, why) = seen.gone.clone().filter(|_| seen.chosen == lead.chosen)?;
    Some((since, why))
}

/// How the lead is doing, for screens. A lead is away only after `Timing::missing`. That the
/// Human wanted to wait, or nobody to lead, is from before 0.9: now murmur chooses.
pub(crate) fn leading(house: &House, hub: &Hub, active: &Active) -> Leading {
    let engine = &active.engine;
    // Only the owner decides who leads, and guests hear nothing of it.
    let Some(lead) = engine.last_lead().filter(|_| engine.is_owners()) else {
        return match engine.lead() {
            Some(_) => Leading::Here,
            None => empty(hub, engine),
        };
    };
    let facts = facts(hub, engine);
    let is_starting =
        |facts: &&(Label, RoleFacts)| matches!(facts.1.start, Some(Start::Running(_)));
    if let Some((machine, _)) = facts.iter().find(is_starting) {
        return Leading::Starting {
            machine: machine.clone(),
        };
    }
    let removed = engine.lead_removed();
    // It may have come back since the last look.
    if removed.is_none()
        && matches!(why(hub, active, &lead, &mut None, &house.timing), Ok(None))
        && !is_stuck(hub, engine, &lead)
    {
        return Leading::Here;
    }
    let State { seen, follow, .. } = &hub.fleet.starts;
    let gone = lock(seen)
        .get(&engine.id())
        .filter(|seen| seen.chosen == lead.chosen)
        .and_then(|seen| seen.gone.clone());
    let lasts = |(since, _, why): &(Instant, u64, LeadGone)| {
        // One that is there can go on by itself, such as after an error.
        let limit = match why {
            LeadGone::MachineAway | LeadGone::Closed | LeadGone::Left | LeadGone::Removed => {
                house.timing.missing
            }
            LeadGone::Limit | LeadGone::Failed(_) | LeadGone::Stuck => house.timing.lead_takes,
        };
        since.elapsed() >= limit
    };
    let gone = gone.filter(lasts).map(|(_, since, _)| since);
    // Nobody waits for one that the Human removed.
    let Some(since) = removed.or(gone) else {
        return Leading::Here;
    };
    let Some(machine) = engine.last_name(lead.machine) else {
        return Leading::None;
    };
    let there = match lead.machine == engine.id() {
        true => Some(hub.fleet.own(engine)),
        false if lock(&hub.links).contains_key(&lead.machine) => hub.fleet.of(lead.machine),
        false => None,
    };
    let restartable =
        removed.is_none() && there.is_some_and(|facts| facts.restartable.contains(&lead.agent));
    let agent = Address {
        agent: lead.agent,
        machine,
    };
    let failure = facts.into_iter().find_map(|(_, facts)| match facts.start {
        Some(Start::Failed(failure)) => Some(failure),
        _ => None,
    });
    Leading::Away {
        agent,
        since,
        restartable,
        failure,
        missing: lock(follow)
            .get(&engine.id())
            .and_then(|follow| follow.missing(lead.chosen)),
        removed: removed.is_some(),
    }
}

/// A room that never had a lead. It says so only if murmur can do nothing about it.
fn empty(hub: &Hub, engine: &Engine) -> Leading {
    if !engine.is_owners() || own::is_group(hub) {
        return Leading::None;
    }
    let starting = facts(hub, engine)
        .into_iter()
        .find_map(|(name, facts)| matches!(facts.start, Some(Start::Running(_))).then_some(name));
    if let Some(machine) = starting {
        return Leading::Starting { machine };
    }
    let all = lock(&hub.fleet.starts.follow);
    let follow = all.get(&engine.id());
    let missing = follow.and_then(|follow| follow.missing(LEAD_BEGIN));
    let agent = "lead".parse().ok();
    match (missing, agent, engine.last_name(engine.id())) {
        (Some(missing), Some(agent), Some(machine)) => Leading::Away {
            agent: Address { agent, machine },
            since: 0,
            restartable: false,
            failure: None,
            missing: Some(missing),
            removed: true,
        },
        _ => Leading::None,
    }
}

/// What the Human has to do so that this room gets a lead.
pub(crate) fn asks(hub: &Hub, engine: &Engine) -> Option<LeadAsk> {
    let chosen = engine.last_lead().map_or(LEAD_BEGIN, |lead| lead.chosen);
    let all = lock(&hub.fleet.starts.follow);
    all.get(&engine.id())?.asks(chosen)
}

/// Whether any machine that is there may start one.
pub(crate) fn can_start(hub: &Hub, engine: &Engine) -> bool {
    let facts = facts(hub, engine);
    facts.iter().any(|(_, facts)| facts.start_allowed)
}

/// Only the look that saw its signs of life knows this.
fn is_stuck(hub: &Hub, engine: &Engine, lead: &Lead) -> bool {
    gone(hub, engine, lead).is_some_and(|(_, why)| why == LeadGone::Stuck)
}

/// What the Human's machines say that are there now, this one first.
fn facts(hub: &Hub, engine: &Engine) -> Vec<(Label, RoleFacts)> {
    let mut own = RoleFacts::default();
    hub.fleet.starts.describe(engine, &mut own);
    let mut all: Vec<_> = engine
        .last_name(engine.id())
        .map(|name| (name, own))
        .into_iter()
        .collect();
    let links = lock(&hub.links);
    let others = engine.machines().into_iter();
    all.extend(
        others
            .filter(|(id, _)| engine.is_same_human(*id) && links.contains_key(id))
            .filter_map(|(id, name)| Some((name, hub.fleet.of(id)?.roles?))),
    );
    all
}
