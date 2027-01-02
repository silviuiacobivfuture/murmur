//! Who leads when the lead is gone, or when nobody ever led. Every machine of the Human
//! decides this alone from what it knows, and acts only on itself: it gives the lead to an
//! agent here, or starts a Claude here. To start one costs money, so the log says first who
//! does, and only one may.

use std::{cmp::Reverse, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_proto::{LeadLack, PlaceWhy, Unready};

/// Leads that murmur starts in one day, whatever happens.
pub(super) const MOST_STARTS: usize = 6;
/// The same for the router, in one hour.
pub(super) const MOST_ROUTERS: usize = 3;
/// How long a start waits after the one before, by how many there were in the last day.
/// Each is so many times `Timing::lead_again`.
const WAITS: [u32; MOST_STARTS] = [0, 1, 5, 15, 30, 60];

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
    /// The others cannot reach it with messages.
    pub(super) blocks: bool,
}

impl Candidate {
    /// It can lead at once, and nothing stays undone for that.
    fn fits(&self) -> bool {
        !self.is_busy && !self.has_tasks && !self.blocks
    }
}

/// One of the Human's machines that is there now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Machine {
    pub(super) id: MachineId,
    pub(super) name: Label,
    /// The Human allowed starts there.
    pub(super) may_start: bool,
    /// Why Claude Code could not start there all the same.
    pub(super) unready: Option<Unready>,
    /// See `Record::points`.
    pub(super) points: i64,
    /// A lead starts there now.
    pub(super) is_starting: bool,
    /// The last one did not start there in place of the present lead.
    pub(super) has_failed: bool,
    pub(super) agents: Vec<Candidate>,
}

impl Machine {
    /// The smallest one is the best. The key decides at last, so that all machines find the
    /// same one.
    fn rank(&self) -> (Reverse<i64>, MachineId) {
        (Reverse(self.points), self.id)
    }

    fn can_start(&self) -> bool {
        self.may_start && self.unready.is_none()
    }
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

/// Whether the starts before allow another one now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pause {
    Over,
    Lasts,
    /// So many started, so the Human has to look.
    TooMany(usize),
}

impl Pause {
    /// By how long ago each start of the last day was. `again` is the first wait.
    pub(super) fn after(ages: &[Duration], again: Duration) -> Self {
        let Some(wait) = WAITS.get(ages.len()) else {
            return Self::TooMany(ages.len());
        };
        match ages.iter().min() {
            Some(last) if *last < again * *wait => Self::Lasts,
            _ => Self::Over,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct View {
    pub(super) own: MachineId,
    pub(super) has_pin: bool,
    /// The router is in no room, where no other agent is. It starts once for each absence.
    pub(super) is_router: bool,
    pub(super) pause: Pause,
    /// The first one first, and one for each machine.
    pub(super) claims: Vec<Claim>,
    pub(super) mine: Own,
    /// With this one.
    pub(super) machines: Vec<Machine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    /// Another machine acts, or something is under way.
    Wait,
    /// Say in the log that this machine starts one, and why this one.
    Claim(PlaceWhy),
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
    fn first(&self, fits: impl Fn(&Candidate) -> bool) -> Option<(MachineId, &Label)> {
        let of = |machine: &'_ Machine| (machine.rank(), machine.id);
        let all = self.machines.iter().flat_map(|machine| {
            let agents = machine.agents.iter().filter(|one| fits(one));
            agents.map(move |one| (of(machine), one))
        });
        let best = all.min_by_key(|((rank, _), one)| (one.has_tasks, *rank, one.agent.clone()));
        best.map(|((_, id), one)| (id, &one.agent))
    }

    fn take(&self, (machine, agent): (MachineId, &Label)) -> Step {
        match machine == self.own {
            true => Step::Take(agent.clone()),
            false => Step::Wait,
        }
    }

    fn is_dead(&self, claim: &Claim, machine: &Machine) -> bool {
        let is_lost = machine.id == self.own && self.mine == Own::None;
        machine.has_failed || claim.is_old || is_lost
    }

    /// Starting one, or why that cannot be.
    fn start(&self) -> Result<Step, LeadLack> {
        if self.machines.iter().any(|one| one.is_starting) {
            return Ok(Step::Wait);
        }
        // What a machine claimed that is gone now counts no more.
        let claims = self.claims.iter();
        let mut claims = claims.filter_map(|claim| Some((claim, self.machine(claim.machine)?)));
        let first = match self.is_router {
            true => claims.next(),
            false => claims.find(|(claim, machine)| !self.is_dead(claim, machine)),
        };
        if let Some((claim, machine)) = first {
            if self.is_dead(claim, machine) {
                return Err(LeadLack::StartFailed(machine.name.clone()));
            }
            let is_due = machine.id == self.own && self.mine == Own::Settled;
            return Ok(if is_due { Step::Start } else { Step::Wait });
        }
        if !self.has_pin {
            return Err(LeadLack::NoPin);
        }
        // Somebody started one without the log, as the Human does.
        if let Some(failed) = self.machines.iter().find(|one| one.has_failed)
            && self.is_router
        {
            return Err(LeadLack::StartFailed(failed.name.clone()));
        }
        let able: Vec<_> = self.machines.iter().filter(|one| one.can_start()).collect();
        // Where it just failed it may fail again.
        let best = able.iter().min_by_key(|one| (one.has_failed, one.rank()));
        let Some(best) = best else {
            let allowed = self.machines.iter().filter(|one| one.may_start);
            let first = allowed.min_by_key(|one| one.rank());
            let unready = first.and_then(|one| Some((one.name.clone(), one.unready?)));
            return Err(unready.map_or(LeadLack::NotAllowed, |(name, what)| {
                LeadLack::Unready(name, what)
            }));
        };
        match self.pause {
            Pause::Over => {}
            Pause::Lasts => return Err(LeadLack::Soon),
            Pause::TooMany(count) => return Err(LeadLack::TooMany(count)),
        }
        let why = match able.len() {
            1 => PlaceWhy::Only,
            _ => PlaceWhy::Best,
        };
        Ok(match best.id == self.own {
            true => Step::Claim(why),
            false => Step::Wait,
        })
    }

    pub(super) fn step(&self) -> Step {
        if let Some(warm) = self.first(|one| one.is_warm) {
            return self.take(warm);
        }
        // One that is there costs nothing.
        if let Some(free) = self.first(Candidate::fits).filter(|_| !self.is_router) {
            return self.take(free);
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
