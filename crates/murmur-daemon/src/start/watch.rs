//! How the lead of a room is doing. That it is away is no entry in
//! the log: every machine works it out alone.

use murmur_core::{Address, Label};
use murmur_engine::{Engine, Lead};
use murmur_proto::{AgentStatus, EntryId, Leading, RoleFacts, Start};
use tokio::time::Instant;

use super::{State, summary};
use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
};

/// Which wish to wait is over, since the lead was back after it.
const WAITED: &str = "waited";

/// What this machine saw of the present choice.
pub(super) struct Seen {
    chosen: EntryId,
    /// Since when it is gone: by the steady clock, and for display.
    gone: Option<(Instant, u64)>,
    /// What screens were told last.
    shown: Leading,
}

/// Whether the one who was chosen is there. `None` if this machine cannot tell.
fn is_here(hub: &Hub, engine: &Engine, lead: &Lead) -> Option<bool> {
    let is_own = lead.machine == engine.id();
    // Without a network, others are not reachable, but that says nothing.
    let is_on_net = hub.network.client().is_none() || lock(&hub.active_net).is_some();
    if !is_own && !is_on_net {
        return None;
    }
    let agents = match is_own {
        true => engine.agents(),
        false if !lock(&hub.links).contains_key(&lead.machine) => return Some(false),
        false => engine.agents_on(lead.machine),
    };
    let is_it = |agent: &murmur_proto::AgentInfo| {
        agent.name == lead.agent && agent.status != AgentStatus::Offline
    };
    Some(engine.is_member(lead.machine) && agents.iter().any(is_it))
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
        let here = is_here(hub, engine, &lead);
        if here == Some(true) && engine.waits_since() != waited(engine)? {
            let json = serde_json::to_vec(&engine.waits_since());
            engine.set_setting(WAITED, &json.unwrap_or_default())?;
        }
        {
            let mut all = lock(&hub.fleet.starts.seen);
            let seen = all.entry(engine.id()).or_insert_with(|| Seen::new(&lead));
            if seen.chosen != lead.chosen {
                *seen = Seen::new(&lead);
            }
            if here == Some(false) {
                let (since, _) = *seen.gone.get_or_insert((Instant::now(), now()));
                let asks = since + house.timing.missing;
                if asks > Instant::now() {
                    due = due.min(asks);
                }
            } else {
                seen.gone = None;
            }
        }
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
            shown: Leading::Here,
        }
    }
}

fn waited(engine: &Engine) -> Result<Option<u64>, DaemonError> {
    let stored = engine.setting(WAITED)?;
    Ok(stored.and_then(|json| serde_json::from_slice(&json).ok()?))
}

/// How the lead is doing, for screens. The Human is asked only after
/// `Timing::missing`, and not again while they want to wait.
pub(crate) fn leading(house: &House, hub: &Hub, active: &Active) -> Leading {
    let engine = &active.engine;
    // Only the owner decides who leads, and guests hear nothing of it.
    let Some(lead) = engine.last_lead().filter(|_| engine.is_owners()) else {
        return match engine.lead() {
            Some(_) => Leading::Here,
            None => Leading::None,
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
    if is_here(hub, engine, &lead) == Some(true) {
        return Leading::Here;
    }
    let State { seen, .. } = &hub.fleet.starts;
    let gone = lock(seen)
        .get(&engine.id())
        .filter(|seen| seen.chosen == lead.chosen)
        .and_then(|seen| seen.gone);
    let Some((_, since)) = gone.filter(|(since, _)| since.elapsed() >= house.timing.missing) else {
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
    let restartable = there.is_some_and(|facts| facts.restartable.contains(&lead.agent));
    let agent = Address {
        agent: lead.agent,
        machine,
    };
    let wish = engine.waits_since();
    if wish.is_some() && waited(engine).is_ok_and(|over| over != wish) {
        return Leading::Waiting { agent };
    }
    let failure = facts.into_iter().find_map(|(_, facts)| match facts.start {
        Some(Start::Failed(failure)) => Some(failure),
        _ => None,
    });
    Leading::Away {
        agent,
        since,
        restartable,
        failure,
    }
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
