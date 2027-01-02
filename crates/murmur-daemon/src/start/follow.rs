//! Puts another lead in place of one that is gone, and the first one into a room that has
//! none. `gone` says whether it is gone, `view` who is there, `rule` who follows, and this
//! does it on this machine.

use murmur_engine::{Engine, Lead};
use murmur_proto::{EntryId, LEAD_BEGIN, LeadAsk, LeadGone, LeadLack, SeenGone};
use tokio::time::Instant;

use super::{
    gone::{Steady, is_on_net},
    record,
    rule::{Own, Step},
    state::{Wanted, What},
    view::{Others, others, view},
    watch,
};
use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
    own,
    seen::Reach,
};

/// What this machine knows about the lead of one room. None of it outlasts the daemon, so
/// after a restart it starts nobody a second time.
#[derive(Default)]
pub(crate) struct Follow {
    steady: Steady,
    /// For the Human's other machines.
    seen: Option<SeenGone>,
    /// Its own claim to start one in place of this choice.
    claimed: Option<(EntryId, Instant, bool)>,
    /// Why nobody can lead, in plain words, for which choice, and what the Human has to do.
    lacks: Option<(EntryId, String, Option<LeadAsk>)>,
    /// When this machine claimed a start. The clock of the log can be wrong, and this one
    /// cannot.
    began: Vec<Instant>,
}

impl Follow {
    pub(super) fn seen(&self) -> Option<SeenGone> {
        self.seen.clone()
    }

    pub(super) fn missing(&self, chosen: EntryId) -> Option<String> {
        let lacks = self.lacks.as_ref().filter(|(of, ..)| *of == chosen);
        lacks.map(|(_, words, _)| words.clone())
    }

    pub(super) fn asks(&self, chosen: EntryId) -> Option<LeadAsk> {
        let lacks = self.lacks.as_ref().filter(|(of, ..)| *of == chosen);
        lacks.and_then(|(.., asks)| *asks)
    }

    pub(super) fn began(&self) -> Vec<Instant> {
        self.began.clone()
    }

    pub(super) fn own(&self, chosen: EntryId, settles: std::time::Duration) -> Own {
        match self.claimed {
            Some((of, _, true)) if of == chosen => Own::Begun,
            Some((of, at, false)) if of == chosen && at.elapsed() >= settles => Own::Settled,
            Some((of, ..)) if of == chosen => Own::Settling,
            _ => Own::None,
        }
    }
}

/// In the settings of a room that was made here, so this machine knows all of its log.
const FIRST: &str = "first_lead";

/// A new room gets a lead at once, if murmur may start one.
pub(crate) fn wants_first(hub: &Hub) {
    let noted = hub.update(|engine| {
        engine.set_setting(FIRST, b"1")?;
        engine.keep_lead(true, now())
    });
    if let Err(error) = noted {
        hub.problem(&error);
    }
    hub.fleet.starts.look.notify_one();
}

/// Stands for the lead of a room that never had one. No machine has this key.
fn nobody() -> Option<Lead> {
    Some(Lead {
        chosen: LEAD_BEGIN,
        machine: LEAD_BEGIN.author,
        agent: "lead".parse().ok()?,
        at: 0,
    })
}

/// Whether it is sure that nobody ever led. A machine that just joined has not read all of
/// the log, and must not take the room for an empty one.
fn is_sure(engine: &Engine, others: &Others) -> Result<bool, DaemonError> {
    let is_made_here = engine.setting(FIRST)?.is_some_and(|set| !set.is_empty());
    // `agree` looked that none of them says something else.
    let says_so = |reach: &Reach| matches!(reach, Reach::Direct(Some(facts)) if facts.follows);
    Ok(is_made_here || others.is_empty() || others.values().any(says_so))
}

/// After the update from a version in which the Human chose: the present lead stays, and no
/// such choice counts any more. Not before the other machines could tell what they know.
fn keep(house: &House, hub: &Hub, steady: Option<Instant>) -> Result<(), DaemonError> {
    let has_old = hub.with(|active| Ok::<_, DaemonError>(active.engine.has_old_lead()))?;
    let is_settled = steady.is_some_and(|since| since.elapsed() >= house.timing.lead_settles);
    match has_old && is_settled {
        true => hub.update(|engine| engine.keep_lead(false, now())),
        false => Ok(()),
    }
}

/// Looks at the lead of a room, and returns when to look again at the latest.
pub(super) fn look(house: &House, hub: &Hub) -> Instant {
    let own = hub.key.id();
    let mut due = Instant::now() + house.timing.look;
    let others = others(hub);
    let steady = {
        let mut all = lock(&hub.fleet.starts.follow);
        let steady = &mut all.entry(own).or_default().steady;
        steady.note(&house.timing, is_on_net(hub))
    };
    if let Err(error) = keep(house, hub, steady) {
        hub.problem(&error);
    }
    let looked = hub.with(|active| {
        let engine = &active.engine;
        let is_ours = engine.is_owners() && engine.is_own_member(own);
        let found = match engine.last_lead() {
            _ if !is_ours => None,
            // Nobody follows a router that the Human turned off.
            Some(_) if engine.has_router() && !engine.is_router_on() => None,
            Some(lead) => {
                let why = gone(house, hub, active, &lead, steady, &mut due);
                why.map(|why| (lead, why))
            }
            // The group of the machines has no lead before the Human wants a router.
            None if own::is_place(hub) => None,
            None => {
                let settled = steady.map(|since| since + house.timing.lead_settles);
                let is_settled = settled.is_some_and(|at| at <= Instant::now());
                due = settled
                    .filter(|_| !is_settled)
                    .map_or(due, |at| due.min(at));
                nobody()
                    .filter(|_| is_settled)
                    .map(|lead| (lead, LeadGone::Left))
            }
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
        let is_empty = lead.chosen == LEAD_BEGIN;
        if !agree(&lead, &others) || (is_empty && !is_sure(&active.engine, &others)?) {
            return Ok((has_changed, None));
        }
        let step = view(house, hub, active, (&lead, &why), &others)?.step();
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
            Some((lead, why, step)) => act(house, hub, &lead, why, step)?,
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
    let engine = &active.engine;
    // Nobody was in the place of the router yet, so nobody can come back. Nor can a lead
    // whose machine left the room, or that an older version removed.
    let is_over = (engine.has_router() && why == LeadGone::Left)
        || engine.lead_removed().is_some()
        || !engine.is_member(lead.machine);
    let takes = match is_over {
        true => house.timing.lead_settles,
        false => house.timing.lead_takes,
    };
    let asks = since.max(steady?) + takes;
    if asks > Instant::now() {
        *due = (*due).min(asks);
        return None;
    }
    Some(why)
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

/// Does its step on this machine. Returns whether something changed.
fn act(
    house: &House,
    hub: &Hub,
    lead: &Lead,
    why: LeadGone,
    step: Step,
) -> Result<bool, DaemonError> {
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
            // One that is busy now leads as soon as it is free.
            let waits = lacks.contains(&LeadLack::Busy);
            let asks = lacks.iter().find_map(LeadLack::asks).filter(|_| !waits);
            Some((lead.chosen, words.join(" "), asks))
        }
        _ => None,
    };
    let is_other = note(&|follow| {
        let before = std::mem::replace(&mut follow.lacks, words.clone());
        before != words
    });
    match step {
        Step::Wait | Step::Nobody(_) => return Ok(is_other),
        Step::Claim(place) => {
            let record = hub.fleet.starts.record.told().unwrap_or_default();
            // What came of the one before says nothing about this one.
            hub.fleet.starts.forget_failed(own);
            hub.update(|engine| engine.claim_lead_start(why, (place, record), now()))?;
            note(&|follow| {
                follow.claimed = Some((lead.chosen, Instant::now(), false));
                follow.began.retain(|at| at.elapsed() < record::WITHIN);
                follow.began.push(Instant::now());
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
                replaces: lead.chosen,
                why,
            };
            let wanted = Wanted {
                machine: own,
                folder: None,
                what,
                window: super::windows::shows(house, hub),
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
