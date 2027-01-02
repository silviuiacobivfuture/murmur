//! What each agent did since the last word of the Human. It is kept, so that a restart of
//! murmur is no way around a limit.

use std::{
    collections::{BTreeMap, HashMap},
    time::{Duration, Instant},
};

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AgentStatus, AtLimit, Counting, LimitFacts, LimitKind, LimitUse, PlanWindow};
use serde::{Deserialize, Serialize};

use crate::hub::{Active, Hub, lock, now};

/// In the settings of the room, by Claude session.
const METERS: &str = "limits";
const MINUTE: u64 = 60_000;
/// Time is counted in pieces that are not shorter, unless the agent just stopped.
const PIECE: Duration = Duration::from_secs(5);

/// An agent reached a limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Held {
    pub(super) limit: LimitKind,
    pub(super) most: u32,
    pub(super) used: u32,
    pub(super) since: u64,
    /// When Claude's own window ends.
    #[serde(default)]
    pub(super) until: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Meter {
    /// Milliseconds of work.
    pub(super) worked: u64,
    pub(super) starts: u32,
    /// Percent, as Claude Code said it last. Nothing if that is over or not known.
    pub(super) five_hour: Option<u32>,
    pub(super) week: Option<u32>,
    pub(super) held: Vec<Held>,
    /// Limits of Claude's usage that do not count for now, until the end of the window.
    pub(super) passes: BTreeMap<LimitKind, Option<u64>>,
    /// Messages that wait.
    pub(super) waits: u32,
    /// The stop that the agent itself was told of.
    pub(super) told: Option<u64>,
    /// It can go on, and does not know it yet.
    pub(super) is_free: bool,
}

pub(super) type All = BTreeMap<String, Meter>;

pub(super) fn load(engine: &Engine) -> All {
    let stored = engine.setting(METERS).ok().flatten();
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    // If it is damaged, the count begins again.
    stored.and_then(read).unwrap_or_default()
}

pub(super) fn save(engine: &Engine, all: &All) -> Result<(), EngineError> {
    let json = serde_json::to_vec(all).unwrap_or_default();
    engine.set_setting(METERS, &json)
}

/// What is known of one of Claude's windows now.
#[derive(Debug, Clone, Copy, Default)]
struct Window {
    percent: Option<u32>,
    resets: Option<u64>,
}

fn window(plan: &[PlanWindow], limit: LimitKind, now: u64) -> Window {
    let kind = match limit {
        LimitKind::FiveHour => "five_hour",
        LimitKind::Week => "seven_day",
        LimitKind::AtOnce | LimitKind::Minutes | LimitKind::Starts => return Window::default(),
    };
    let found = plan.iter().find(|window| window.kind == kind);
    // After its end nobody knows the number until the next answer of Claude.
    let found = found.filter(|window| window.resets.is_none_or(|resets| now < resets));
    found.map_or(Window::default(), |window| Window {
        percent: Some(window.percent),
        resets: window.resets,
    })
}

impl Meter {
    fn used(&self, limit: LimitKind) -> Option<u32> {
        match limit {
            LimitKind::AtOnce => None,
            LimitKind::Minutes => Some(u32::try_from(self.worked / MINUTE).unwrap_or(u32::MAX)),
            LimitKind::Starts => Some(self.starts),
            LimitKind::FiveHour => self.five_hour,
            LimitKind::Week => self.week,
        }
    }

    /// Whether it gets nothing more, whoever else works.
    pub(super) fn is_stopped(&self) -> bool {
        self.held.iter().any(|held| held.limit != LimitKind::AtOnce)
    }

    pub(super) fn held(&self, limit: LimitKind) -> Option<&Held> {
        self.held.iter().find(|held| held.limit == limit)
    }

    pub(super) fn release(&mut self, limit: LimitKind) {
        let was_stopped = self.is_stopped();
        self.held.retain(|held| held.limit != limit);
        self.is_free |= was_stopped && !self.is_stopped() && self.told.is_some();
    }

    /// Compares what it did with the limits that count. `went_on`: up to which stop the
    /// Human let it go on.
    fn judge(
        &mut self,
        counting: &[Counting],
        went_on: impl Fn(LimitKind) -> Option<u64>,
        plan: &[PlanWindow],
        now: u64,
    ) {
        for limit in LimitKind::ALL {
            if limit == LimitKind::AtOnce {
                // `hold` decides about this one when something waits.
                continue;
            }
            let Some(most) = counting.iter().find(|one| one.kind == limit) else {
                self.passes.remove(&limit);
                self.release(limit);
                continue;
            };
            let most = most.most;
            let window = window(plan, limit, now);
            match limit {
                LimitKind::FiveHour => self.five_hour = window.percent,
                LimitKind::Week => self.week = window.percent,
                _ => {}
            }
            let passed = went_on(limit);
            let may_go = self
                .held(limit)
                .is_some_and(|held| passed.is_some_and(|passed| passed >= held.since));
            if may_go {
                match limit {
                    LimitKind::Minutes => self.worked = 0,
                    LimitKind::Starts => self.starts = 0,
                    _ => _ = self.passes.insert(limit, window.resets),
                }
                self.release(limit);
            }
            let used = self.used(limit);
            let is_over = used.is_some_and(|used| used >= most);
            let has_pass = self
                .passes
                .get(&limit)
                .is_some_and(|until| is_over && until.is_none_or(|until| now < until));
            if !has_pass {
                self.passes.remove(&limit);
            }
            let Some(used) = used.filter(|_| is_over && !has_pass) else {
                self.release(limit);
                continue;
            };
            match self.held.iter_mut().find(|held| held.limit == limit) {
                Some(held) => {
                    (held.most, held.used, held.until) = (most, used, window.resets);
                }
                None => self.held.push(Held {
                    limit,
                    most,
                    used,
                    // After the last one, even if the clock went back.
                    since: passed.map_or(now, |passed| now.max(passed.saturating_add(1))),
                    until: window.resets,
                }),
            }
            self.is_free = false;
        }
    }

    /// The Human wrote to it. That is what these limits count from.
    fn word(&mut self) {
        (self.worked, self.starts, self.is_free) = (0, 0, false);
        self.held
            .retain(|held| matches!(held.limit, LimitKind::FiveHour | LimitKind::Week));
        if !self.is_stopped() {
            self.told = None;
        }
    }
}

/// How long an agent worked since the last look.
fn worked(
    ticks: &mut HashMap<String, Instant>,
    session: &str,
    works: bool,
    longest: Duration,
) -> Duration {
    let now = Instant::now();
    let Some(last) = ticks.get(session).copied() else {
        if works {
            ticks.insert(session.to_owned(), now);
        }
        return Duration::ZERO;
    };
    let passed = now.saturating_duration_since(last);
    match works {
        true if passed < PIECE => return Duration::ZERO,
        true => _ = ticks.insert(session.to_owned(), now),
        false => _ = ticks.remove(session),
    }
    // The machine slept, and the agent with it.
    passed.min(longest)
}

/// Looks at every agent of this machine. Returns whether one stopped or can go on, or has
/// used another part of its plan: the other machines may have been told before this look.
pub(crate) fn measure(hub: &Hub, active: &Active) -> Result<bool, EngineError> {
    let engine = &active.engine;
    let before = load(engine);
    let has_most = engine.at_once() != (None, None);
    let mut after = All::new();
    let mut ticks = lock(&hub.limits.ticks);
    let longest = hub.board.look().saturating_mul(2).max(PIECE);
    for agent in engine.agents() {
        let Some(session) = engine.session_named(&agent.name) else {
            continue;
        };
        let counting = engine.limits_for(&agent.name);
        let known = before.get(&session).cloned();
        if counting.is_empty() && known.is_none() {
            continue;
        }
        let mut meter = known.unwrap_or_default();
        if counting.is_empty() {
            ticks.remove(&session);
            (meter.worked, meter.starts) = (0, 0);
        } else {
            let works = agent.status == AgentStatus::Working;
            let passed = worked(&mut ticks, &session, works, longest);
            meter.worked = meter.worked.saturating_add(passed.as_millis() as u64);
        }
        if !has_most {
            meter.release(LimitKind::AtOnce);
        }
        let plan = hub.fleet.drive.plan(&session);
        let went_on = |limit| engine.went_on(&agent.name, limit);
        meter.judge(&counting, went_on, &plan, now());
        if !counting.is_empty() || meter != Meter::default() {
            after.insert(session, meter);
        }
    }
    drop(ticks);
    if after == before {
        return Ok(false);
    }
    save(engine, &after)?;
    Ok(stops_of(&after) != stops_of(&before) || plans_of(&after) != plans_of(&before))
}

fn plans_of(all: &All) -> Vec<(&String, Option<u32>, Option<u32>)> {
    let all = all.iter();
    all.map(|(session, meter)| (session, meter.five_hour, meter.week))
        .collect()
}

fn stops_of(all: &All) -> Vec<(&String, LimitKind, u64, bool)> {
    let all = all.iter();
    all.flat_map(|(session, meter)| {
        let held = meter.held.iter();
        held.map(move |held| (session, held.limit, held.since, meter.is_free))
    })
    .collect()
}

/// The Human wrote to this agent, typed in its Claude or answered it there.
pub(crate) fn word(engine: &Engine, session: &str) -> Result<(), EngineError> {
    let mut all = load(engine);
    let Some(meter) = all.get_mut(session) else {
        return Ok(());
    };
    let before = meter.clone();
    meter.word();
    match *meter == before {
        true => Ok(()),
        false => save(engine, &all),
    }
}

/// The Human began a new conversation in the Claude of an agent, which is a word of theirs.
pub(super) fn carry(engine: &Engine, from: &str, to: &str) -> Result<(), EngineError> {
    let mut all = load(engine);
    let Some(mut meter) = all.remove(from) else {
        return Ok(());
    };
    meter.word();
    all.insert(to.to_owned(), meter);
    save(engine, &all)
}

/// It started a subagent. That one goes on, also beyond the limit.
pub(crate) fn starts_subagent(engine: &Engine, session: &str) -> Result<(), EngineError> {
    let Some(name) = engine.agents_where(|one| one == session).into_iter().next() else {
        return Ok(());
    };
    if engine.limits_for(&name).is_empty() {
        return Ok(());
    }
    let mut all = load(engine);
    let meter = all.entry(session.to_owned()).or_default();
    meter.starts = meter.starts.saturating_add(1);
    save(engine, &all)
}

/// What the other machines of the Human and all screens learn.
pub(crate) fn facts(engine: &Engine) -> BTreeMap<Label, LimitFacts> {
    let all = load(engine);
    if all.is_empty() {
        return BTreeMap::new();
    }
    let agents = engine.agents().into_iter();
    let facts = agents.filter_map(|agent| {
        let meter = all.get(&engine.session_named(&agent.name)?)?;
        let works = agent.status == AgentStatus::Working;
        // One that waits for a place is not at rest for its own sake.
        let first = meter.held.iter().max_by_key(|held| held.limit);
        let reached = first.map(|held| AtLimit {
            agent: agent.name.clone(),
            limit: held.limit,
            most: held.most,
            used: held.used,
            since: held.since,
            until: held.until,
            works: works && held.limit != LimitKind::AtOnce,
            waits: meter.waits,
        });
        let used = LimitUse {
            minutes: meter.used(LimitKind::Minutes).unwrap_or_default(),
            starts: meter.starts,
            five_hour: meter.five_hour,
            week: meter.week,
        };
        Some((agent.name, LimitFacts { used, reached }))
    });
    facts.collect()
}

#[cfg(test)]
#[path = "meter_tests.rs"]
mod tests;
