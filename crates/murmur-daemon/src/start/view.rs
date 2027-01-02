//! What `rule` needs to know about the machines and agents of a room.

use std::collections::BTreeMap;

use murmur_core::{Address, MachineId, Policy};
use murmur_engine::Lead;
use murmur_proto::{
    AgentInfo, AgentRef, AgentStatus, LastTurn, LeadGone, RoleFacts, Start, TaskState, TurnEnd,
    Unready,
};

use super::{
    follow::Follow,
    gone::can_lead,
    record,
    rule::{Candidate, Claim, MOST_ROUTERS, Machine, Own, Pause, View},
};
use crate::{
    DaemonError, guard,
    house::House,
    hub::{Active, Hub, lock, now},
    seen::{Reach, reach},
    tasks,
};

/// An account that was at its limit works again at the latest after this long.
const LIMIT_MILLIS: u64 = 5 * 60 * 60 * 1000;

pub(super) type Others = BTreeMap<MachineId, Reach>;

/// How the other machines of the Human can be reached. Not while the engine is held, see
/// `seen::reach`.
pub(super) fn others(hub: &Hub) -> Others {
    let own = hub.key.id();
    let all = hub.with(|active| {
        let engine = &active.engine;
        let all = engine.machines().into_iter();
        let all = all.filter(|(id, _)| *id != own && engine.is_own_member(*id));
        Ok::<_, DaemonError>(all.map(|(id, _)| id).collect::<Vec<_>>())
    });
    let all = all.unwrap_or_default().into_iter();
    all.map(|id| (id, reach(hub, id))).collect()
}

/// An agent there was stopped by the limit of the account a short time ago.
fn is_at_limit(turns: &BTreeMap<murmur_core::Label, LastTurn>) -> bool {
    turns.values().any(|last| {
        let is_limit = matches!(&last.end, TurnEnd::Error { kind, .. }
            if LeadGone::of_error(kind) == LeadGone::Limit);
        is_limit && now().saturating_sub(last.at) < LIMIT_MILLIS
    })
}

/// `lead` is the one that is gone, or stands for none if nobody ever led.
pub(super) fn view(
    house: &House,
    hub: &Hub,
    active: &Active,
    (lead, why): (&Lead, &LeadGone),
    others: &Others,
) -> Result<View, DaemonError> {
    let engine = &active.engine;
    let own = engine.id();
    let asking = tasks::asking(active);
    let busy: Vec<_> = engine
        .tasks()
        .into_iter()
        .filter_map(|task| match task.info.state {
            TaskState::InWork => Some((task.info.worker?, true)),
            TaskState::Review => Some((task.info.reviewer?, true)),
            TaskState::ToDo => Some((task.info.worker?, false)),
            _ => None,
        })
        .collect();
    let is_router = engine.has_router();
    let mut machines = Vec::new();
    for (id, name) in engine.machines() {
        // Only those of the owner. A guest's word about its machine counts for nothing.
        if !engine.is_own_member(id) {
            continue;
        }
        let (facts, turns, agents) = if id == own {
            let mut facts = RoleFacts::default();
            hub.fleet.starts.describe(engine, &mut facts);
            (facts, tasks::turns::own(engine), engine.agents())
        } else {
            let Some(Reach::Direct(Some(facts))) = others.get(&id) else {
                continue;
            };
            let turns = hub.fleet.of(id).unwrap_or_default().turns;
            (facts.clone(), turns, engine.agents_on(id))
        };
        // An older version could not do its part.
        if !facts.follows {
            continue;
        }
        let candidate = |info: &AgentInfo| {
            let agent = AgentRef {
                machine: id,
                agent: info.name.clone(),
            };
            let is_it = |one: &Address| one.agent == info.name && one.machine == name;
            let is_lead = id == lead.machine && info.name == lead.agent;
            (!is_lead && can_lead(info, turns.get(&info.name))).then(|| Candidate {
                agent: info.name.clone(),
                is_warm: engine.was_started_to_lead(&agent),
                is_busy: info.status == AgentStatus::Working
                    || asking.iter().any(&is_it)
                    || busy.iter().any(|(one, works)| *works && is_it(one)),
                has_tasks: busy.iter().any(|(one, _)| is_it(one)),
                blocks: info.policy.policy == Policy::Block,
            })
        };
        let record = facts.record.unwrap_or_default();
        let is_limit = *why == LeadGone::Limit && id == lead.machine;
        let is_limit = is_limit || is_at_limit(&turns);
        machines.push(Machine {
            id,
            may_start: facts.start_allowed,
            unready: is_limit.then_some(Unready::Limit).or(record.unready),
            // The router is in no room, so it has rules of its own.
            points: if is_router {
                0
            } else {
                record.points(!agents.is_empty())
            },
            is_starting: matches!(facts.start, Some(Start::Running(_))),
            has_failed: matches!(facts.start, Some(Start::Failed(_))),
            agents: agents.iter().filter_map(candidate).collect(),
            name,
        });
    }
    let timing = &house.timing;
    let lasts = record::lasts(timing);
    let claims = engine.lead_starts().into_iter();
    let claims = claims.map(|(machine, received)| Claim {
        machine,
        // One from the future is from a clock that was wrong, and would never end.
        is_old: received.saturating_add(lasts) <= now() || received > now().saturating_add(lasts),
    });
    let settles = match others.is_empty() {
        // Nobody else can have claimed.
        true => std::time::Duration::ZERO,
        false => timing.lead_settles,
    };
    let (mine, began) = {
        let all = lock(&hub.fleet.starts.follow);
        let follow = all.get(&own);
        let mine = follow.map_or(Own::None, |one| one.own(lead.chosen, settles));
        (mine, follow.map(Follow::began).unwrap_or_default())
    };
    let times = engine.lead_start_times();
    let pause = match is_router {
        true => match record::ages(&times, &began, record::WITHIN_ROUTER).len() {
            count if count >= MOST_ROUTERS => Pause::TooMany(count),
            _ => Pause::Over,
        },
        false => Pause::after(
            &record::ages(&times, &began, record::WITHIN),
            timing.lead_again,
        ),
    };
    Ok(View {
        own,
        // `router::note_start` looked for it.
        has_pin: is_router || guard::stored_pin(engine)?.1.is_some(),
        is_router,
        pause,
        claims: claims.collect(),
        mine,
        machines,
    })
}
