//! What a change would do: who may then write to whom without asking the Human. It is
//! worked out by making the change on a copy of what is known now.

mod notes;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Line, MachineId, Policy, PolicySource, Resolved, Verdict};
use murmur_proto::{AgentInfo, AgentRef, ApprovalOf, Change, EntryId, Finisher, Flow, Outcome};

use crate::{Engine, EngineError, room_state::State};

/// What somebody set. `None` while that is not known, as for a machine that has not
/// been there since this one started.
type Known = Option<Option<Policy>>;

/// Everything that decides about messages between agents.
#[derive(Clone)]
struct View {
    room: State,
    lead: Option<AgentRef>,
    agents: BTreeMap<AgentRef, Known>,
    machines: BTreeMap<MachineId, Known>,
    /// The machines of this Human. They decide only about these.
    own: BTreeSet<MachineId>,
}

impl View {
    fn agent(&self, agent: &AgentRef) -> Known {
        self.agents.get(agent).copied().flatten()
    }

    fn machine(&self, machine: MachineId) -> Known {
        self.machines.get(&machine).copied().flatten()
    }

    fn verdict(&self, from: &AgentRef, to: &AgentRef) -> Verdict {
        let shares = self.own.contains(&from.machine) && self.own.contains(&to.machine);
        let own = (self.agent(to).flatten(), self.machine(to.machine).flatten());
        self.room
            .verdict((from, to), shares, self.lead.as_ref(), own)
    }

    /// Whether a verdict rests on something that is not known.
    fn is_guess(&self, to: &AgentRef, because: Line) -> bool {
        match because {
            Line::Agent => false,
            Line::Room | Line::Machine | Line::Kept => self.agent(to).is_none(),
            Line::Default => self.agent(to).is_none() || self.machine(to.machine).is_none(),
        }
    }

    fn make(&mut self, change: &Change, members: &[AgentRef]) {
        self.room.bound(NEW, change, 0);
        match &change.plain() {
            Change::Approval {
                of: ApprovalOf::Machine(machine),
                policy,
            } => _ = self.machines.insert(*machine, Some(*policy)),
            Change::Approval {
                of: ApprovalOf::Agent(agent),
                policy,
            } => {
                self.agents.insert(agent.clone(), Some(*policy));
                self.room.kept.remove(agent);
            }
            Change::Lead { agent } => self.lead = Some(agent.clone()),
            // No entry has this ID, and the setting is the latest one.
            change => self.room.grant(NEW, change, members),
        }
    }
}

const NEW: EntryId = EntryId {
    author: MachineId([0; 32]),
    sequence: 0,
};

/// What the settings of an agent say, from what its machine tells about it.
fn told(info: &AgentInfo) -> Option<Policy> {
    (info.policy.source == PolicySource::Agent).then_some(info.policy.policy)
}

fn machine_says(policy: Resolved) -> Option<Policy> {
    (policy.source == PolicySource::Machine).then_some(policy.policy)
}

/// Whether more passes without the Human, and not only that they are asked again.
fn loosens(before: Policy, after: Policy) -> bool {
    after.is_looser_than(Policy::Ask) && after.is_looser_than(before)
}

impl Engine {
    /// What another machine says about agents there without a policy of their own.
    pub fn set_remote_policy(&mut self, machine: MachineId, policy: Option<Resolved>) {
        match policy {
            Some(policy) => _ = self.remote_policies.insert(machine, machine_says(policy)),
            None => _ = self.remote_policies.remove(&machine),
        }
    }

    /// Who was chosen, unless the Human removed it since.
    pub(crate) fn lead_ref(&self) -> Option<AgentRef> {
        let lead = self.last_lead().filter(|_| self.lead_removed().is_none())?;
        Some(AgentRef {
            machine: lead.machine,
            agent: lead.agent,
        })
    }

    /// What is set for an agent, or for the agents of a machine.
    pub(crate) fn held_by(&self, of: &ApprovalOf<AgentRef, MachineId>) -> Known {
        match of {
            ApprovalOf::Agent(agent) => self.view().agent(agent),
            ApprovalOf::Machine(machine) => self.view().machine(*machine),
            ApprovalOf::Room => Some(self.room_state().present()),
        }
    }

    fn view(&self) -> View {
        let mut agents = BTreeMap::new();
        let mut machines = BTreeMap::new();
        for (id, _) in self.machines() {
            let is_here = id == self.id();
            let known = match is_here {
                true => self.agents(),
                false => self.agents_on(id),
            };
            let of_machine = match is_here {
                true => Some(self.agents.machine_policy),
                false => self.remote_policies.get(&id).copied().or_else(|| {
                    let sources = known.iter().map(|info| info.policy);
                    let mut general = sources.filter(|one| one.source != PolicySource::Agent);
                    general.next().map(machine_says)
                }),
            };
            machines.insert(id, of_machine);
            for info in &known {
                let agent = AgentRef {
                    machine: id,
                    agent: info.name.clone(),
                };
                agents.insert(agent, Some(told(info)));
            }
        }
        // Of a machine that was not heard since the start, only the names are known.
        for agent in self.all_agents() {
            agents.entry(agent).or_insert(None);
        }
        let own = machines.keys().filter(|id| self.is_same_human(**id));
        View {
            own: own.copied().collect(),
            lead: self.lead_ref(),
            room: self.room_state().clone(),
            agents,
            machines,
        }
    }

    /// Which setting decides about a message between two agents, and what it says.
    pub(crate) fn verdict(&self, from: &AgentRef, to: &AgentRef) -> Verdict {
        let is_here = to.machine == self.id();
        let settings = match is_here {
            true => {
                let own = self.agents.policy_of(&to.agent);
                (own, self.agents.machine_policy)
            }
            false => {
                let mut known = self.agents_on(to.machine).into_iter();
                let known = known.find(|info| info.name == to.agent);
                let own = known.as_ref().and_then(told);
                (own, known.and_then(|info| machine_says(info.policy)))
            }
        };
        let shares = self.is_same_human(from.machine) && self.is_same_human(to.machine);
        let lead = self.lead_ref();
        self.room_state()
            .verdict((from, to), shares, lead.as_ref(), settings)
    }

    /// For whom a yes to this change counts.
    pub(crate) fn named_in(&self, change: &Change) -> Vec<AgentRef> {
        match &change.plain() {
            Change::Include { agent, .. } => vec![agent.clone()],
            Change::Approval {
                of: ApprovalOf::Room,
                ..
            } => self.own_agents(),
            _ => Vec::new(),
        }
    }

    /// The agents that can get messages in another way after the change.
    fn receivers(&self, change: &Change, after: &View) -> BTreeSet<AgentRef> {
        let all = || after.agents.keys().cloned();
        let mut found: BTreeSet<_> = match &change.plain() {
            Change::Approval {
                of: ApprovalOf::Machine(machine),
                ..
            } => all().filter(|one| one.machine == *machine).collect(),
            Change::Approval {
                of: ApprovalOf::Agent(agent),
                ..
            } => [agent.clone()].into(),
            Change::Approval { .. } | Change::Include { .. } | Change::Lead { .. } => {
                all().collect()
            }
            _ => BTreeSet::new(),
        };
        // Each Human decides about their own agents.
        found.retain(|one| self.is_same_human(one.machine));
        found
    }

    /// What a change does to messages between agents, as things are now.
    pub fn outcome(&self, change: &Change) -> Result<Outcome, EngineError> {
        let before = self.view();
        let mut after = before.clone();
        let members = self.named_in(change);
        after.make(change, &members);
        let mut flows = Vec::new();
        let (mut is_looser, mut unknown) = (false, BTreeSet::new());
        for to in self.receivers(change, &after) {
            let Some(address) = self.address_of(&to) else {
                continue;
            };
            let mut groups: BTreeMap<(u8, u8), Flow> = BTreeMap::new();
            for from in after.agents.keys().filter(|from| **from != to) {
                let (old, new) = (before.verdict(from, &to), after.verdict(from, &to));
                if old == new {
                    continue;
                }
                let is_guess =
                    before.is_guess(&to, old.because) || after.is_guess(&to, new.because);
                if is_guess {
                    unknown.insert(to.machine);
                }
                if old.policy == new.policy && !is_guess {
                    continue;
                }
                is_looser |= loosens(old.policy, new.policy) || is_guess;
                let key = (old.policy as u8, new.policy as u8);
                let flow = groups.entry(key).or_insert_with(|| Flow {
                    from: Vec::new(),
                    to: address.clone(),
                    before: old.policy,
                    after: new.policy,
                });
                flow.from.extend(self.address_of(from));
            }
            flows.extend(groups.into_values());
        }
        let loosens = is_looser || self.lets_more_pass(change, &before);
        let addresses = members.iter().filter_map(|one| self.address_of(one));
        let mut outcome = Outcome {
            flows,
            members: addresses.collect(),
            loosens,
            notes: self.notes(change, &unknown),
            guarded: true,
            seen: String::new(),
        };
        outcome.seen = self.seal(change, &outcome)?;
        Ok(outcome)
    }

    /// Stands for the change and its outcome.
    fn seal(&self, change: &Change, outcome: &Outcome) -> Result<String, EngineError> {
        let json = serde_json::to_vec(&(self.named(change), outcome));
        let hash = blake3::hash(&json.map_err(|_| EngineError::Internal)?);
        Ok(hash.to_hex()[..32].to_owned())
    }

    /// For what agents that come later would meet, and what else they could then do
    /// without the Human.
    fn lets_more_pass(&self, change: &Change, before: &View) -> bool {
        match &change.plain() {
            Change::Approval {
                of,
                policy: Some(policy),
            } => {
                let held = match of {
                    ApprovalOf::Machine(id) => before.machine(*id).flatten(),
                    ApprovalOf::Agent(agent) => {
                        let machine = before.machine(agent.machine).flatten();
                        before.agent(agent).flatten().or(machine)
                    }
                    ApprovalOf::Room => before.room.present(),
                };
                loosens(held.unwrap_or_default(), *policy)
            }
            // What is set for its machine counts then. The setting of the room holds only
            // for those that it names, so they are all in the flows.
            Change::Approval {
                of: ApprovalOf::Agent(agent),
                policy: None,
            } => match (before.agent(agent), before.machine(agent.machine)) {
                (Some(held), Some(machine)) => loosens(
                    held.or(machine).unwrap_or_default(),
                    machine.unwrap_or_default(),
                ),
                _ => true,
            },
            // Nobody but the Human says how much agents do.
            Change::Limit { .. }
            | Change::GoOn { .. }
            | Change::StartLead { .. }
            | Change::Plane { .. }
            | Change::MoveAgent { .. }
            | Change::ForGuest { .. }
            // Agents run it, or the task is finished without it.
            | Change::Program { .. }
            | Change::Run { .. } => true,
            Change::You { person } => person.is_some(),
            Change::RoomTasks { on } => *on,
            Change::Work { project, .. } => project.is_some(),
            Change::Projects { projects } => !projects.is_empty(),
            Change::RoomLeadBegins { allowed } => *allowed,
            Change::FirstLevel { level } => level.is_looser_than(&self.first_level()),
            Change::Level { project, level, .. } => {
                level.is_looser_than(&before.room.level_of(project))
            }
            Change::RoomFinisher { finisher } => *finisher == Finisher::Reviewer,
            _ => false,
        }
    }
}
