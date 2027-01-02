//! Whether the lead can still lead, as this machine sees it.

use murmur_core::Address;
use murmur_engine::{Engine, Lead};
use murmur_proto::{AgentInfo, AgentStatus, LastTurn, LeadGone, TurnEnd};
use tokio::time::Instant;

use crate::{
    Timing,
    hub::{Active, Hub, lock, now},
    tasks,
};

/// What an agent shows of itself, and since when that is the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Sign {
    shown: (String, u64),
    since: Instant,
}

/// For how long this machine runs without a break, with a network. Whoever wakes up does
/// not know yet what happened meanwhile.
#[derive(Debug, Default)]
pub(crate) struct Steady {
    /// The steady clock can stand still during sleep, and the other one can be set.
    last: Option<(Instant, u64)>,
    since: Option<Instant>,
}

impl Steady {
    pub(super) fn note(&mut self, timing: &Timing, is_on_net: bool) -> Option<Instant> {
        let (instant, wall) = (Instant::now(), now());
        let before = self.last.replace((instant, wall));
        let slept = before.is_some_and(|(then, wall_then)| {
            let wall = u128::from(wall.saturating_sub(wall_then));
            wall.max(instant.duration_since(then).as_millis()) >= timing.asleep.as_millis()
        });
        if slept || !is_on_net {
            self.since = None;
        }
        if is_on_net {
            self.since.get_or_insert(instant);
        }
        self.since
    }
}

/// Without a network, others are not reachable, but that says nothing.
pub(super) fn is_on_net(hub: &Hub) -> bool {
    hub.network.client().is_none() || lock(&hub.active_net).is_some()
}

/// Why the one who was chosen cannot lead. `Ok(None)` if it can, and `Err` if this machine
/// cannot tell.
pub(super) fn why(
    hub: &Hub,
    active: &Active,
    lead: &Lead,
    sign: &mut Option<Sign>,
    timing: &Timing,
) -> Result<Option<LeadGone>, ()> {
    let engine: &Engine = &active.engine;
    // Also if its Claude joined again since. Others read this, see `LeadGone::Removed`.
    if engine.lead_removed().is_some() {
        return Ok(Some(LeadGone::Left));
    }
    let is_own = lead.machine == engine.id();
    if !is_own && !is_on_net(hub) {
        return Err(());
    }
    if !engine.is_member(lead.machine) {
        return Ok(Some(LeadGone::Left));
    }
    let agents = match is_own {
        true => engine.agents(),
        false if !lock(&hub.links).contains_key(&lead.machine) => {
            return Ok(Some(LeadGone::MachineAway));
        }
        false => engine.agents_on(lead.machine),
    };
    let Some(agent) = agents.into_iter().find(|agent| agent.name == lead.agent) else {
        return Ok(Some(LeadGone::Left));
    };
    let turns = match is_own {
        true => tasks::turns::own(engine),
        false => hub.fleet.of(lead.machine).unwrap_or_default().turns,
    };
    let shown = (agent.activity, agent.since);
    if sign.as_ref().is_none_or(|before| before.shown != shown) {
        let since = Instant::now();
        *sign = Some(Sign { shown, since });
    }
    let end = turns.get(&lead.agent).map(|last| &last.end);
    Ok(match (agent.status, end) {
        (AgentStatus::Offline, _) => Some(LeadGone::Closed),
        (AgentStatus::Idle, Some(TurnEnd::Error { kind, .. })) => Some(LeadGone::of_error(kind)),
        (AgentStatus::Idle, _) => None,
        (AgentStatus::Working, _) => {
            let is_still = sign
                .as_ref()
                .is_some_and(|sign| sign.since.elapsed() >= timing.lead_stuck);
            let waits = || {
                let asking = tasks::asking(active).into_iter();
                let machine = engine.last_name(lead.machine);
                let is_it = |one: &Address| {
                    one.agent == lead.agent && Some(&one.machine) == machine.as_ref()
                };
                asking.into_iter().any(|one| is_it(&one))
            };
            // One that waits for the Human is not stuck.
            (is_still && !waits()).then_some(LeadGone::Stuck)
        }
    })
}

/// Whether an agent runs and its account lets it.
pub(super) fn can_lead(info: &AgentInfo, last: Option<&LastTurn>) -> bool {
    let has_failed =
        last.is_some_and(|last| matches!(last.end, TurnEnd::Error { .. } | TurnEnd::Interrupted));
    info.status != AgentStatus::Offline && !has_failed
}
