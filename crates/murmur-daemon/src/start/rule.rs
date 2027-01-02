//! Who leads when the lead is gone. Every machine of the Human decides this alone from what
//! it knows, and acts only on itself: it starts a Claude here, or gives the lead to an agent
//! here. To start one costs money, so the log says first who does, and only one may.

use murmur_core::{Label, MachineId};
use murmur_proto::LeadLack;

/// Leads that murmur starts in one hour, whatever happens.
pub(super) const MOST_STARTS: usize = 3;

/// An agent that runs and that could lead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Candidate {
    pub(super) agent: Label,
    /// murmur started it to lead, and somebody else was chosen since.
    pub(super) is_warm: bool,
    /// It is in the middle of something.
    pub(super) is_busy: bool,
    /// It has tasks that it did not begin.
    pub(super) has_tasks: bool,
}

/// One of the Human's machines that is there now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Machine {
    pub(super) id: MachineId,
    pub(super) name: Label,
    /// It may and can start a Claude, and the account there is not known to be at its limit.
    pub(super) may_start: bool,
    /// A lead starts there now.
    pub(super) is_starting: bool,
    /// One did not start there in place of the present lead.
    pub(super) has_failed: bool,
    pub(super) agents: Vec<Candidate>,
}

/// What a machine said in the log, and how old that is here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Claim {
    pub(super) machine: MachineId,
    /// Nothing can come of it any more.
    pub(super) is_old: bool,
}

/// What this machine did about its own claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Own {
    /// None that it knows of, also after a restart of murmur.
    None,
    /// Others may have claimed at the same moment.
    Settling,
    Settled,
    Begun,
}

#[derive(Debug, Clone)]
pub(super) struct View {
    pub(super) own: MachineId,
    pub(super) has_pin: bool,
    /// Starts in the last hour.
    pub(super) recent: usize,
    /// The first one first.
    pub(super) claims: Vec<Claim>,
    pub(super) mine: Own,
    /// With this one.
    pub(super) machines: Vec<Machine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    /// Another machine acts, or something is under way.
    Wait,
    /// Say in the log that this machine starts one.
    Claim,
    Start,
    /// This agent here leads now.
    Take(Label),
    Nobody(Vec<LeadLack>),
}

impl View {
    fn machine(&self, id: MachineId) -> Option<&Machine> {
        self.machines.iter().find(|one| one.id == id)
    }

    /// The same one on every machine.
    fn first<'a>(&'a self, fits: impl Fn(&Candidate) -> bool) -> Option<(MachineId, &'a Label)> {
        let all = self
            .machines
            .iter()
            .flat_map(|machine| machine.agents.iter().map(move |one| (machine.id, one)));
        let all = all.filter(|(_, one)| fits(one));
        let best = all.min_by_key(|(id, one)| (one.has_tasks, *id, one.agent.clone()));
        best.map(|(id, one)| (id, &one.agent))
    }

    fn take(&self, (machine, agent): (MachineId, &Label)) -> Step {
        match machine == self.own {
            true => Step::Take(agent.clone()),
            false => Step::Wait,
        }
    }

    /// Starting one, or why that cannot be.
    fn start(&self) -> Result<Step, LeadLack> {
        if self.machines.iter().any(|one| one.is_starting) {
            return Ok(Step::Wait);
        }
        // What a machine claimed that is gone now counts no more.
        let claims = self.claims.iter();
        let mut claims = claims.filter_map(|claim| Some((claim, self.machine(claim.machine)?)));
        if let Some((claim, machine)) = claims.next() {
            let is_mine = machine.id == self.own;
            let is_lost = is_mine && self.mine == Own::None;
            if machine.has_failed || claim.is_old || is_lost {
                return Err(LeadLack::StartFailed(machine.name.clone()));
            }
            return Ok(match is_mine && self.mine == Own::Settled {
                true => Step::Start,
                false => Step::Wait,
            });
        }
        if !self.has_pin {
            return Err(LeadLack::NoPin);
        }
        // Somebody started one without the log, as the Human does.
        if let Some(failed) = self.machines.iter().find(|one| one.has_failed) {
            return Err(LeadLack::StartFailed(failed.name.clone()));
        }
        let able = self.machines.iter().filter(|one| one.may_start);
        let first = able.map(|one| one.id).min();
        let first = first.ok_or(LeadLack::NotAllowed)?;
        if self.recent >= MOST_STARTS {
            return Err(LeadLack::TooMany(self.recent));
        }
        Ok(match first == self.own {
            true => Step::Claim,
            false => Step::Wait,
        })
    }

    pub(super) fn step(&self) -> Step {
        if let Some(warm) = self.first(|one| one.is_warm) {
            return self.take(warm);
        }
        let lack = match self.start() {
            Ok(step) => return step,
            Err(lack) => lack,
        };
        if let Some(free) = self.first(|one| !one.is_busy) {
            return self.take(free);
        }
        let is_busy = self.first(|_| true).is_some();
        let agents = match is_busy {
            true => LeadLack::Busy,
            false => LeadLack::NoAgent,
        };
        Step::Nobody(vec![lack, agents])
    }
}

#[cfg(test)]
#[path = "rule_tests.rs"]
mod tests;
