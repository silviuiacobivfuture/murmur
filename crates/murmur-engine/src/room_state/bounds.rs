//! Approval settings that end by themselves, and the limits of the Human. What ends is
//! taken out of the settings, so that what was there before counts again.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{MachineId, Policy};
use murmur_proto::{
    AgentRef, ApprovalOf, Change, EntryId, Level, LimitKind, LimitOf, TimedRule, WorkLimits,
};

use super::State;

/// Rules that ended, for the history of the inbox. The newest ones stay.
const MAX_ENDED: usize = 20;

#[derive(Debug, Clone)]
pub(crate) struct RuleHeld {
    pub(crate) rule: TimedRule<AgentRef, MachineId>,
    /// What the agent or the machine had before.
    pub(crate) before: Option<Policy>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Bounds {
    /// Those that count now.
    pub(crate) timed: Vec<RuleHeld>,
    /// With when each ended.
    pub(crate) ended: Vec<(RuleHeld, u64)>,
    pub(crate) seen: BTreeSet<EntryId>,
    /// With when each was set. They stay with the name of an agent that is away.
    pub(crate) limits: Vec<(LimitOf, WorkLimits, u64)>,
    /// How murmur checks a project that comes into the room. `None`: as Normal.
    pub(crate) first_level: Option<Level>,
    /// From when on the Human let an agent go on.
    pub(crate) went_on: BTreeMap<(AgentRef, LimitKind), u64>,
}

impl Bounds {
    /// Each place with its limits.
    pub(crate) fn places(&self) -> Vec<(LimitOf, WorkLimits)> {
        let all = self
            .limits
            .iter()
            .filter(|(_, limits, _)| !limits.is_empty());
        all.map(|(of, limits, _)| (of.clone(), *limits)).collect()
    }

    pub(crate) fn limits_of(&self, of: &LimitOf) -> Option<(WorkLimits, u64)> {
        let mut all = self.limits.iter();
        let found = all.find(|(place, ..)| place == of)?;
        Some((found.1, found.2))
    }

    pub(super) fn remove_agent(&mut self, agent: &AgentRef) {
        let is_its = |of: &ApprovalOf<_, _>| matches!(of, ApprovalOf::Agent(one) if one == agent);
        self.timed.retain(|held| !is_its(&held.rule.of));
        self.went_on.retain(|(one, _), _| one != agent);
    }

    /// The new name was free, or belongs to this agent from now on.
    pub(super) fn rename_agent(&mut self, from: &AgentRef, new: &AgentRef) {
        let ended = self.ended.iter_mut().map(|(held, _)| held);
        for held in self.timed.iter_mut().chain(ended) {
            if held.rule.of == ApprovalOf::Agent(from.clone()) {
                held.rule.of = ApprovalOf::Agent(new.clone());
            }
        }
        let (old, now) = (LimitOf::Agent(from.clone()), LimitOf::Agent(new.clone()));
        self.limits.retain(|(of, ..)| *of != now);
        for (of, ..) in &mut self.limits {
            if *of == old {
                *of = now.clone();
            }
        }
        for limit in LimitKind::ALL {
            if let Some(since) = self.went_on.remove(&(from.clone(), limit)) {
                self.went_on.insert((new.clone(), limit), since);
            }
        }
    }
}

impl State {
    /// What a yes at this time means for rules with an end and for limits. It comes before
    /// `grant`, which knows nothing of time.
    pub(crate) fn bound(&mut self, id: EntryId, change: &Change, at: u64) {
        let present = |agent: &AgentRef| self.new_name(agent).unwrap_or_else(|| agent.clone());
        match change {
            Change::Approval { of, .. } => self.replace_rule(&named_now(of, present)),
            Change::Timed {
                of,
                policy,
                ends,
                before,
            } => {
                let of = named_now(of, present);
                self.replace_rule(&of);
                let rule = TimedRule {
                    id,
                    of,
                    policy: *policy,
                    ends: ends.clone(),
                    since: at,
                    at: ends.moment(at),
                };
                let before = *before;
                self.bounds.timed.push(RuleHeld { rule, before });
            }
            Change::TimedOver { rule } => {
                let mut timed = self.bounds.timed.iter();
                let Some(place) = timed.position(|held| held.rule.id == *rule) else {
                    return;
                };
                let held = self.bounds.timed.remove(place);
                self.approval.retain(|setting| setting.id != *rule);
                self.bounds.ended.push((held, at));
                let surplus = self.bounds.ended.len().saturating_sub(MAX_ENDED);
                self.bounds.ended.drain(..surplus);
            }
            Change::FirstLevel { level } => self.bounds.first_level = Some(level.clone().tidy()),
            Change::TimedSeen { rule } => _ = self.bounds.seen.insert(*rule),
            Change::Limit { of, limits, at } => {
                let of = match of {
                    LimitOf::Agent(agent) => LimitOf::Agent(present(agent)),
                    of => of.clone(),
                };
                let held = self.bounds.limits_of(&of);
                // Each room gets its copy, and one of an earlier time can come later.
                if of == LimitOf::All && held.is_some_and(|(_, held)| held > *at) {
                    return;
                }
                self.bounds.limits.retain(|(place, ..)| *place != of);
                self.bounds.limits.push((of, *limits, *at));
            }
            Change::GoOn {
                agent,
                limit,
                since,
            } => {
                let agent = present(agent);
                let held = self.bounds.went_on.entry((agent, *limit)).or_default();
                *held = (*held).max(*since);
            }
            _ => {}
        }
    }

    /// Something else is set there now. So the end of the earlier rule means nothing, and
    /// that rule must not come back either.
    fn replace_rule(&mut self, of: &ApprovalOf<AgentRef, MachineId>) {
        let is_it = |held: &RuleHeld| held.rule.of == *of;
        let replaced: Vec<_> = self
            .bounds
            .timed
            .iter()
            .filter(|held| is_it(held))
            .collect();
        let replaced: Vec<_> = replaced.into_iter().map(|held| held.rule.id).collect();
        self.approval.retain(|one| !replaced.contains(&one.id));
        self.bounds.timed.retain(|held| !is_it(held));
        self.bounds.ended.retain(|(held, _)| !is_it(held));
    }
}

fn named_now(
    of: &ApprovalOf<AgentRef, MachineId>,
    present: impl Fn(&AgentRef) -> AgentRef,
) -> ApprovalOf<AgentRef, MachineId> {
    match of {
        ApprovalOf::Agent(agent) => ApprovalOf::Agent(present(agent)),
        of => of.clone(),
    }
}
