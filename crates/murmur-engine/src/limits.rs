//! Rules that end by themselves, and how much agents may do without the Human. What an agent
//! did is for the daemon to measure.

use murmur_core::{Label, MachineId, Policy};
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, Counting, EndProblem, Ends, EntryId, LimitKind, LimitOf,
    LimitRefused, LimitRow, NamedRule, RULE_ENDED_MILLIS, Refused, RuleNotice, TaskId, counting,
};

use crate::{Engine, EngineError, room_state::RuleHeld};

/// What an agent may not ask for, and an end that cannot be.
pub(crate) fn check_bounds(by: &Author, change: &Change, now: u64) -> Result<(), EngineError> {
    match change {
        Change::Limit { .. }
        | Change::GoOn { .. }
        | Change::TimedOver { .. }
        | Change::TimedSeen { .. }
            if *by != Author::Human =>
        {
            Err(Refused::Limit(LimitRefused::ByHand).into())
        }
        Change::Timed { ends, .. } => ends
            .check(now)
            .map_err(|problem| Refused::Limit(problem).into()),
        _ => Ok(()),
    }
}

impl Engine {
    /// What the limits of each place are, for people.
    pub(crate) fn limits(&self) -> Vec<LimitRow> {
        let places = self.room_state().bounds.places().into_iter();
        let rows = places.filter_map(|(of, limits)| {
            let of = of.map(|agent| self.address_of(&agent).ok_or(())).ok()?;
            Some(LimitRow { of, limits })
        });
        let mut rows: Vec<_> = rows.collect();
        // All rooms first, then this one, then its agents.
        rows.sort_by(|one, other| other.of.cmp(&one.of));
        rows
    }

    /// What counts for an agent of this machine, each from the nearest place.
    pub fn limits_for(&self, agent: &Label) -> Vec<Counting> {
        let places = self.room_state().bounds.places();
        match places.is_empty() {
            true => Vec::new(),
            false => counting(&places, &self.own_ref(agent)),
        }
    }

    /// How many agents may work at once, in this room and in all rooms.
    pub fn at_once(&self) -> (Option<u32>, Option<u32>) {
        let bounds = &self.room_state().bounds;
        let of = |of| bounds.limits_of(&of).and_then(|(limits, _)| limits.at_once);
        match of(LimitOf::Room) {
            Some(0) => (None, None),
            room => (room, of(LimitOf::All).filter(|most| *most > 0)),
        }
    }

    /// The limits for all rooms as this one knows them, and when they were set.
    pub fn limits_of_all(&self) -> Option<(murmur_proto::WorkLimits, u64)> {
        self.room_state().bounds.limits_of(&LimitOf::All)
    }

    /// Up to which stop the Human let an agent go on.
    pub fn went_on(&self, agent: &Label, limit: LimitKind) -> Option<u64> {
        let key = (self.own_ref(agent), limit);
        self.room_state().bounds.went_on.get(&key).copied()
    }

    fn own_ref(&self, agent: &Label) -> AgentRef {
        AgentRef {
            machine: self.id(),
            agent: agent.clone(),
        }
    }

    fn rule_named(&self, held: &RuleHeld) -> Option<NamedRule> {
        let rule = held.rule.clone();
        let of = rule.of.map(
            &mut |agent| self.address_of(&agent).ok_or(()),
            &mut |machine: MachineId| self.members.name(machine).ok_or(()),
        );
        Some(NamedRule {
            id: rule.id,
            of: of.ok()?,
            policy: rule.policy,
            ends: rule.ends,
            since: rule.since,
            at: rule.at,
        })
    }

    /// Rules that count now and have an end, the next one first.
    pub(crate) fn rules(&self) -> Vec<NamedRule> {
        let timed = self.room_state().bounds.timed.iter();
        let mut rules: Vec<_> = timed.filter_map(|held| self.rule_named(held)).collect();
        rules.sort_by_key(|rule| (rule.at.unwrap_or(u64::MAX), rule.id));
        rules
    }

    /// Of which rules the Human should hear now.
    pub fn rule_notices(&self, now: u64) -> Vec<RuleNotice> {
        let bounds = &self.room_state().bounds;
        let soon = bounds.timed.iter().filter(|held| held.rule.is_soon(now));
        let soon = soon.map(|held| (held, None));
        let ended = bounds.ended.iter().filter(|(held, at)| {
            let is_new = now < at.saturating_add(RULE_ENDED_MILLIS);
            // Whoever said that it may end needs no second word.
            is_new && !bounds.seen.contains(&held.rule.id)
        });
        let ended = ended.map(|(held, at)| (held, Some(*at)));
        let shown = soon.filter(|(held, _)| !bounds.seen.contains(&held.rule.id));
        let notices = shown.chain(ended).filter_map(|(held, ended)| {
            let rule = self.rule_named(held)?;
            Some(RuleNotice { rule, ended })
        });
        notices.collect()
    }

    /// The next moment at which a rule ends or the Human should hear of it.
    pub fn next_end(&self, now: u64) -> Option<u64> {
        let timed = self.room_state().bounds.timed.iter();
        let moments = timed.filter_map(|held| held.rule.at).flat_map(|at| {
            let soon = at.saturating_sub(murmur_proto::RULE_SOON_MILLIS);
            [soon, at]
        });
        moments.filter(|at| *at > now).min()
    }

    fn is_due(&self, held: &RuleHeld, now: u64) -> bool {
        match (&held.rule.ends, held.rule.at) {
            (Ends::Task { id: Some(id), .. }, _) => self.is_over(id),
            // Nobody could ever end it.
            (Ends::Task { id: None, .. }, _) => true,
            (_, Some(at)) => at <= now,
            (_, None) => false,
        }
    }

    /// Whether a task is done or cancelled. One that is not known here is not.
    fn is_over(&self, task: &TaskId) -> bool {
        let id = self.present_id(task);
        let mut tasks = self.tasks().into_iter();
        let found = tasks.find(|task| task.id.as_ref() == Some(&id));
        found.is_some_and(|task| !task.info.state.is_open())
    }

    /// Whether the end of a rule came so near in this time that the Human should hear of it.
    pub fn has_rules_soon(&self, since: u64, now: u64) -> bool {
        let mut timed = self.room_state().bounds.timed.iter();
        timed.any(|held| held.rule.is_soon(now) && !held.rule.is_soon(since))
    }

    /// Whether `end_rules` has something to do.
    pub fn has_due_rules(&self, now: u64) -> bool {
        let mut timed = self.room_state().bounds.timed.iter();
        timed.any(|held| self.is_due(held, now))
    }

    /// Ends the rules whose time came. Every machine does it by itself, so that none lets
    /// something pass because another one is off. Returns whether one ended.
    pub fn end_rules(&mut self, now: u64) -> Result<bool, EngineError> {
        let timed = self.room_state().bounds.timed.iter();
        let due: Vec<_> = timed
            .filter(|held| self.is_due(held, now))
            .map(|held| held.rule.id)
            .collect();
        for rule in &due {
            self.make_change(Author::Human, Change::TimedOver { rule: *rule }, now)?;
        }
        Ok(!due.is_empty())
    }

    /// Gives an agent or a machine the policy that it had before the rule. The machine
    /// itself does it, and the one where the rule was made, for an older murmur there.
    pub(crate) fn restore(&mut self, rule: EntryId, now: u64) -> Result<(), EngineError> {
        let ended = self.room_state().bounds.ended.iter().rev();
        let Some((held, _)) = ended.into_iter().find(|(held, _)| held.rule.id == rule) else {
            return Ok(());
        };
        let held = held.clone();
        let (machine, agent) = match held.rule.of {
            ApprovalOf::Room => return Ok(()),
            ApprovalOf::Machine(machine) => (machine, None),
            ApprovalOf::Agent(agent) => (agent.machine, Some(agent.agent)),
        };
        if machine == self.id() {
            let now_set = match &agent {
                Some(agent) => self.agents.policy_of(agent),
                None => self.agents.machine_policy,
            };
            // Somebody set something else there since.
            if now_set != Some(held.rule.policy) {
                return Ok(());
            }
        } else if rule.author != self.id() || !self.members.contains(machine) {
            return Ok(());
        }
        self.change_policy(machine, agent, held.before, now)
    }

    /// Fills in which task ends a rule, and what comes after it.
    pub(crate) fn complete_end(&self, change: &mut Change) {
        let Change::Timed {
            of, ends, before, ..
        } = change
        else {
            return;
        };
        if let Ends::Task { key, id } = ends {
            *id = self.task_id(key);
        }
        let mut timed = self.room_state().bounds.timed.iter();
        *before = match (timed.find(|held| held.rule.of == *of), &*of) {
            (_, ApprovalOf::Room) => None,
            // The end of the rule that it replaces.
            (Some(held), _) => held.before,
            // What is not known must not let more pass later.
            (None, of) => self.held_by(of).unwrap_or(Some(Policy::Ask)),
        };
    }

    pub(crate) fn check_bound(&self, change: &Change) -> Result<(), EngineError> {
        match change {
            Change::Timed { ends, .. } => {
                self.check_change(&change.plain())?;
                let Ends::Task { id, .. } = ends else {
                    return Ok(());
                };
                let id = id.as_ref().map(|id| self.present_id(id));
                let mut tasks = self.tasks().into_iter();
                let is_open =
                    tasks.any(|task| id.is_some() && task.id == id && task.info.state.is_open());
                match is_open {
                    true => Ok(()),
                    false => Err(Refused::Limit(LimitRefused::End(EndProblem::Task)).into()),
                }
            }
            Change::Limit { of, limits, .. } => {
                if let LimitOf::Agent(agent) = of {
                    self.require_own(agent)?;
                }
                let for_agent = matches!(of, LimitOf::Agent(_));
                limits
                    .check(for_agent)
                    .map_err(|problem| Refused::Limit(problem).into())
            }
            Change::GoOn { agent, .. } => self.require_own(agent),
            _ => Ok(()),
        }
    }

    pub(crate) fn is_bound_already(&self, change: &Change) -> bool {
        let bounds = &self.room_state().bounds;
        match change {
            Change::TimedOver { rule } => bounds.timed.iter().all(|held| held.rule.id != *rule),
            Change::TimedSeen { rule } => bounds.seen.contains(rule),
            Change::Limit { of, limits, .. } => {
                let held = bounds.limits_of(of).map(|(held, _)| held);
                held.unwrap_or_default() == *limits
            }
            Change::GoOn {
                agent,
                limit,
                since,
            } => {
                let held = bounds.went_on.get(&(agent.clone(), *limit));
                held.is_some_and(|held| held >= since)
            }
            _ => false,
        }
    }
}
