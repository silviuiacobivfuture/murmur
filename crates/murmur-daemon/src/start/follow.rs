//! Puts another lead in place of one that is gone. `gone` says whether it is, `rule` who
//! follows, and this does it on this machine.

use std::collections::BTreeMap;

use murmur_core::MachineId;
use murmur_engine::{Engine, Lead};
use murmur_proto::{
    AgentInfo, AgentRef, AgentStatus, EntryId, LeadGone, Leading, SeenGone, Start, TaskState, Tune,
};
use tokio::time::Instant;

use super::{
    gone::{Steady, can_lead, is_on_net},
    rule::{Candidate, Claim, Machine, Own, Step, View},
    state::{Wanted, What},
    watch,
};
use crate::{
    DaemonError, guard,
    house::House,
    hub::{Active, Hub, lock, now},
    main_role::{Reach, reach},
    own, tasks,
};

const HOUR_MILLIS: u64 = 60 * 60 * 1000;

/// What this machine knows about the lead of one room. None of it outlasts the daemon, so
/// after a restart it starts nobody a second time.
#[derive(Default)]
pub(crate) struct Follow {
    steady: Steady,
    /// For the Human's other machines.
    seen: Option<SeenGone>,
    /// Its own claim to start one in place of this choice.
    claimed: Option<(EntryId, Instant, bool)>,
    /// Why nobody can lead, in plain words, and for which choice.
    lacks: Option<(EntryId, String)>,
}

impl Follow {
    pub(super) fn seen(&self) -> Option<SeenGone> {
        self.seen.clone()
    }

    pub(super) fn missing(&self, chosen: EntryId) -> Option<String> {
        let lacks = self.lacks.as_ref().filter(|(of, _)| *of == chosen);
        lacks.map(|(_, words)| words.clone())
    }

    fn own(&self, chosen: EntryId, settles: std::time::Duration) -> Own {
        match self.claimed {
            Some((of, _, true)) if of == chosen => Own::Begun,
            Some((of, at, false)) if of == chosen && at.elapsed() >= settles => Own::Settled,
            Some((of, ..)) if of == chosen => Own::Settling,
            _ => Own::None,
        }
    }
}

/// In the settings of a room that was made here: nobody led it yet.
const FIRST: &str = "first_lead";

/// A new room gets a lead at once, if murmur may start one.
pub(crate) fn wants_first(hub: &Hub) {
    let noted = hub.with(|active| Ok::<_, DaemonError>(active.engine.set_setting(FIRST, b"1")?));
    if let Err(error) = noted {
        hub.problem(&error);
    }
    hub.fleet.starts.look.notify_one();
}

/// Starts the first lead of a room that was made here, once. If the Human opened an agent
/// meanwhile, that one leads.
fn first(house: &House, hub: &Hub, steady: Option<Instant>) -> Result<(), DaemonError> {
    let waits = hub.with(|active| {
        let engine = &active.engine;
        let is_new = engine.setting(FIRST)?.is_some_and(|set| !set.is_empty());
        if is_new && engine.last_lead().is_some() {
            engine.set_setting(FIRST, &[])?;
            return Ok(false);
        }
        Ok::<_, DaemonError>(is_new && engine.is_owners())
    })?;
    let is_settled = steady.is_some_and(|since| since.elapsed() >= house.timing.lead_settles);
    // Without the permission it waits, and the list for a new room says what is missing.
    let is_starting = lock(&hub.fleet.starts.attempts)
        .iter()
        .any(|one| one.machine == hub.key.id() && one.is_lead() && one.is_running());
    if !waits || !is_settled || is_starting || super::check_open(house, hub).is_err() {
        return Ok(());
    }
    hub.with(|active| Ok::<_, DaemonError>(active.engine.set_setting(FIRST, &[])?))?;
    let what = What::Lead {
        replaces: None,
        tune: Tune::default(),
        why: None,
    };
    let wanted = Wanted {
        machine: hub.key.id(),
        folder: None,
        what,
        window: false,
    };
    super::want(hub, wanted);
    Ok(())
}

type Others = BTreeMap<MachineId, Reach>;

/// Looks at the lead of a room, and returns when to look again at the latest.
pub(super) fn look(house: &House, hub: &Hub) -> Instant {
    let own = hub.key.id();
    let mut due = Instant::now() + house.timing.look;
    let others = hub.with(|active| {
        let engine = &active.engine;
        let all = engine.machines().into_iter();
        let all = all.filter(|(id, _)| *id != own && engine.is_own_member(*id));
        Ok::<_, DaemonError>(all.map(|(id, _)| id).collect::<Vec<_>>())
    });
    // Not while the engine is held, see `main_role::reach`.
    let others = others.unwrap_or_default().into_iter();
    let others: Others = others.map(|id| (id, reach(hub, id))).collect();
    let steady = {
        let mut all = lock(&hub.fleet.starts.follow);
        let steady = &mut all.entry(own).or_default().steady;
        steady.note(&house.timing, is_on_net(hub))
    };
    if let Err(error) = first(house, hub, steady) {
        hub.problem(&error);
    }
    let looked = hub.with(|active| {
        let found = match active
            .engine
            .last_lead()
            .filter(|_| active.engine.is_owners())
            // Nobody follows a router that the Human turned off.
            .filter(|_| !active.engine.has_router() || active.engine.is_router_on())
        {
            Some(lead) => {
                let why = gone(house, hub, active, &lead, steady, &mut due);
                why.map(|why| (lead, why))
            }
            None => None,
        };
        let seen = found.as_ref().map(|(lead, why)| SeenGone {
            chosen: lead.chosen,
            why: why.clone(),
        });
        let has_changed = {
            let mut all = lock(&hub.fleet.starts.follow);
            let follow = all.entry(own).or_default();
            std::mem::replace(&mut follow.seen, seen.clone()) != seen
        };
        let Some((lead, why)) = found else {
            let mut all = lock(&hub.fleet.starts.follow);
            let had = all.entry(own).or_default().lacks.take().is_some();
            return Ok((has_changed || had, None));
        };
        if !agree(&lead, &others) {
            return Ok((has_changed, None));
        }
        let step = view(house, hub, active, &lead, &why, &others)?.step();
        // A Claude costs something. So none starts before the Human wrote to the router.
        let waits = active.engine.has_router() && !active.engine.is_router_needed();
        let step = match step {
            Step::Take(agent) => Step::Take(agent),
            _ if waits => Step::Wait,
            step => step,
        };
        Ok::<_, DaemonError>((has_changed, Some((lead, why, step))))
    });
    let done = looked.and_then(|(has_changed, step)| {
        let acted = match step {
            Some((lead, why, step)) => act(hub, &lead, why, step)?,
            None => false,
        };
        Ok(has_changed || acted)
    });
    match done {
        Ok(true) => {
            hub.changed();
            hub.fleet.starts.look.notify_one();
        }
        Ok(false) => {}
        Err(error) => hub.problem(&error),
    }
    if lock(&hub.fleet.starts.follow)
        .get(&own)
        .is_some_and(|one| one.claimed.is_some_and(|(_, _, begun)| !begun))
    {
        due = due.min(Instant::now() + house.timing.lead_settles);
    }
    due
}

/// Why the lead is gone, if it has been for long enough, and this machine was awake and on
/// the network all that time.
fn gone(
    house: &House,
    hub: &Hub,
    active: &Active,
    lead: &Lead,
    steady: Option<Instant>,
    due: &mut Instant,
) -> Option<LeadGone> {
    let (since, why) = watch::gone(hub, &active.engine, lead)?;
    // Nobody was in the place of the router yet, so nobody can come back.
    let is_empty = active.engine.has_router() && why == LeadGone::Left;
    let takes = match is_empty {
        true => house.timing.lead_settles,
        false => house.timing.lead_takes,
    };
    let asks = since.max(steady?) + takes;
    if asks > Instant::now() {
        *due = (*due).min(asks);
        return None;
    }
    let waits = matches!(watch::leading(house, hub, active), Leading::Waiting { .. });
    (!waits).then_some(why)
}

/// Whether all machines of the Human that are there see the same. If one of them sees the
/// lead, only the network between the others is broken.
fn agree(lead: &Lead, others: &Others) -> bool {
    others.iter().all(|(id, reach)| match reach {
        Reach::Gone => true,
        // It is there, and says in a moment what it sees.
        Reach::Silent => false,
        // Others reach the machine of the lead.
        Reach::Through(_) if *id == lead.machine => false,
        Reach::Through(_) => true,
        Reach::Direct(facts) => {
            let facts = facts.as_ref().filter(|facts| facts.follows);
            // An older version has no say, since it does nothing about it either.
            facts.is_none_or(|facts| {
                let seen = facts.lead_gone.as_ref();
                seen.is_some_and(|seen| seen.chosen == lead.chosen)
            })
        }
    })
}

fn view(
    house: &House,
    hub: &Hub,
    active: &Active,
    lead: &Lead,
    why: &LeadGone,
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
    let mut machines = Vec::new();
    for (id, name) in engine.machines() {
        if !engine.is_own_member(id) {
            continue;
        }
        let (facts, turns, agents) = if id == own {
            let mut facts = murmur_proto::RoleFacts::default();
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
            let is_it = |one: &murmur_core::Address| one.agent == info.name && one.machine == name;
            let is_lead = id == lead.machine && info.name == lead.agent;
            (!is_lead && can_lead(info, turns.get(&info.name))).then(|| Candidate {
                agent: info.name.clone(),
                is_warm: engine.was_started_to_lead(&agent),
                is_busy: info.status == AgentStatus::Working
                    || asking.iter().any(&is_it)
                    || busy.iter().any(|(one, works)| *works && is_it(one)),
                has_tasks: busy.iter().any(|(one, _)| is_it(one)),
            })
        };
        let is_at_limit = *why == LeadGone::Limit && id == lead.machine;
        machines.push(Machine {
            id,
            may_start: facts.start_allowed && !is_at_limit,
            is_starting: matches!(facts.start, Some(Start::Running(_))),
            has_failed: matches!(facts.start, Some(Start::Failed(_))),
            agents: agents.iter().filter_map(candidate).collect(),
            name,
        });
    }
    let timing = &house.timing;
    let lasts = timing.start_silent + timing.lead_takes + timing.lead_settles;
    let lasts = u64::try_from(lasts.as_millis()).unwrap_or(u64::MAX);
    let claims = engine.lead_starts().into_iter();
    let claims = claims.map(|(machine, received)| Claim {
        machine,
        is_old: received.saturating_add(lasts) <= now(),
    });
    let mine = lock(&hub.fleet.starts.follow)
        .get(&own)
        .map_or(Own::None, |one| one.own(lead.chosen, timing.lead_settles));
    Ok(View {
        own,
        // `router::note_start` looked for it.
        has_pin: engine.has_router() || guard::stored_pin(engine)?.1.is_some(),
        recent: engine.lead_starts_since(now().saturating_sub(HOUR_MILLIS)),
        claims: claims.collect(),
        mine,
        machines,
    })
}

/// Does its step on this machine. Returns whether something changed.
fn act(hub: &Hub, lead: &Lead, why: LeadGone, step: Step) -> Result<bool, DaemonError> {
    let own = hub.key.id();
    let note = |change: &dyn Fn(&mut Follow) -> bool| {
        let mut all = lock(&hub.fleet.starts.follow);
        change(all.entry(own).or_default())
    };
    let words = match &step {
        Step::Nobody(lacks) => {
            let of_router = own::is_group(hub);
            let words = lacks.iter().map(|lack| match of_router {
                true => lack.of_router(),
                false => lack.words(),
            });
            let words: Vec<_> = words.filter(|words| !words.is_empty()).collect();
            Some((lead.chosen, words.join(" ")))
        }
        _ => None,
    };
    let is_other = note(&|follow| {
        let before = std::mem::replace(&mut follow.lacks, words.clone());
        before != words
    });
    match step {
        Step::Wait | Step::Nobody(_) => return Ok(is_other),
        Step::Claim => {
            hub.update(|engine| engine.claim_lead_start(why, now()))?;
            note(&|follow| {
                follow.claimed = Some((lead.chosen, Instant::now(), false));
                true
            });
        }
        Step::Start => {
            note(&|follow| {
                if let Some((_, _, begun)) = &mut follow.claimed {
                    *begun = true;
                }
                true
            });
            let what = What::Lead {
                replaces: Some(lead.chosen),
                tune: Tune::default(),
                why: Some(why),
            };
            let wanted = Wanted {
                machine: own,
                folder: None,
                what,
                window: false,
            };
            super::want(hub, wanted);
        }
        Step::Take(agent) => hub.update(|engine: &mut Engine| {
            let Some(session) = engine.session_named(&agent) else {
                return Ok(());
            };
            engine
                .take_lead(&session, lead.chosen, why.clone(), false, now())
                .map(|_| ())
        })?,
    }
    Ok(true)
}
