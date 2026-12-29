//! What a change would do: who may then write to whom without asking the Human. It is
//! worked out by making the change on a copy of what is known now.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Line, MachineId, Policy, PolicySource, Resolved, Verdict};
use murmur_proto::{AgentInfo, AgentRef, ApprovalOf, Change, EntryId, Finisher, Flow, Outcome};

use crate::{
    Engine, EngineError,
    team_state::{State, present, team_of},
};

/// What somebody set. `None` while that is not known, as for a machine that has not
/// been there since this one started.
type Known = Option<Option<Policy>>;

/// Everything that decides about messages between agents.
#[derive(Clone)]
struct View {
    teams: State,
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
        self.teams
            .verdict((from, to), shares, self.lead.as_ref(), own)
    }

    /// Whether a verdict rests on something that is not known.
    fn is_guess(&self, to: &AgentRef, because: &Line) -> bool {
        match because {
            Line::Member { .. } | Line::Agent => false,
            Line::Team { .. } => self.agent(to).is_none(),
            Line::Machine => self.agent(to).is_none(),
            Line::Default => self.agent(to).is_none() || self.machine(to.machine).is_none(),
        }
    }

    fn make(&mut self, change: &Change, members: &[AgentRef]) {
        match change {
            Change::Approval {
                of: ApprovalOf::Machine(machine),
                policy,
            } => _ = self.machines.insert(*machine, Some(*policy)),
            Change::Approval {
                of: ApprovalOf::Agent(agent),
                policy,
            } => _ = self.agents.insert(agent.clone(), Some(*policy)),
            Change::Lead { agent } => self.lead = Some(agent.clone()),
            Change::Team { team, patch } => {
                let nobody = (murmur_proto::Author::Somebody, MachineId([0; 32]), 0);
                self.teams.patch(team, patch, &nobody);
            }
            // No entry has this ID, and the setting is the latest one.
            change => self.teams.grant(NEW, change, members),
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

    pub(crate) fn lead_ref(&self) -> Option<AgentRef> {
        let lead = self.last_lead()?;
        Some(AgentRef {
            machine: lead.machine,
            agent: lead.agent,
        })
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
        let teams = self.team_state().clone();
        for (name, team) in &teams.teams {
            for member in self.members_of(name, team) {
                agents.entry(member).or_insert(None);
            }
        }
        let own = machines.keys().filter(|id| self.is_same_human(**id));
        View {
            own: own.copied().collect(),
            lead: self.lead_ref(),
            teams,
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
        self.team_state()
            .verdict((from, to), shares, lead.as_ref(), settings)
    }

    /// For whom a yes to this change counts.
    pub(crate) fn named_in(&self, change: &Change) -> Vec<AgentRef> {
        let Some(name) = team_of(change) else {
            return Vec::new();
        };
        if let Change::Member { agent, member, .. } = change {
            return member.then(|| agent.clone()).into_iter().collect();
        }
        let Some(team) = self.team_state().teams.get(name) else {
            return Vec::new();
        };
        let mut members = self.members_of(name, team);
        members.retain(|one| self.is_same_human(one.machine));
        match change {
            Change::Approval {
                of: ApprovalOf::Member { agent, .. },
                ..
            } => members.retain(|one| one == agent || team.counts(one)),
            Change::Approval { .. } => {}
            _ => members.clear(),
        }
        members
    }

    /// The agents that can get messages in another way after the change.
    fn receivers(&self, change: &Change, before: &View, after: &View) -> BTreeSet<AgentRef> {
        let all = || after.agents.keys().cloned();
        let mut found: BTreeSet<_> = match change {
            Change::Approval {
                of: ApprovalOf::Machine(machine),
                ..
            } => all().filter(|one| one.machine == *machine).collect(),
            Change::Approval {
                of: ApprovalOf::Agent(agent),
                ..
            } => [agent.clone()].into(),
            Change::Approval { .. } | Change::Member { .. } | Change::Team { .. } => {
                let of = |view: &View| {
                    let team = team_of(change).and_then(|name| view.teams.teams.get(name));
                    let members = team.map(|team| team.members.keys().cloned().collect::<Vec<_>>());
                    members.unwrap_or_default()
                };
                of(before)
                    .into_iter()
                    .chain(of(after))
                    .chain(after.lead.clone())
                    .collect()
            }
            Change::Lead { .. } => all().collect(),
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
        if let Change::Member { agent, .. } = change {
            after.agents.entry(agent.clone()).or_insert(None);
        }
        let mut flows = Vec::new();
        let (mut is_looser, mut unknown) = (false, BTreeSet::new());
        for to in self.receivers(change, &before, &after) {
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
                    before.is_guess(&to, &old.because) || after.is_guess(&to, &new.because);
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
        let guarded =
            change.is_always_guarded() || loosens || !flows.is_empty() || self.is_guarded(change);
        let addresses = members.iter().filter_map(|one| self.address_of(one));
        let mut outcome = Outcome {
            flows,
            members: addresses.collect(),
            loosens,
            notes: self.notes(change, &unknown),
            guarded,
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

    /// Whether the end of these memberships has to be confirmed, also if it does not
    /// matter for the agents that are there now.
    fn is_guarded(&self, change: &Change) -> bool {
        let team = team_of(change).and_then(|name| self.team_state().teams.get(name));
        team.is_some_and(|team| match change {
            Change::Member { .. } => team.in_force().next().is_some(),
            Change::Team { patch, .. } => patch.deleted && team.is_guarded(),
            _ => false,
        })
    }

    /// For what agents that come later would meet, and what else they could then do
    /// without the Human.
    fn lets_more_pass(&self, change: &Change, before: &View) -> bool {
        match change {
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
                    ApprovalOf::Team(team) => {
                        let team = before.teams.teams.get(team);
                        team.and_then(|team| present(&team.approval))
                    }
                    ApprovalOf::Member { team, agent } => {
                        let team = before.teams.teams.get(team);
                        let own = team.and_then(|team| team.own.get(agent));
                        own.and_then(|own| present(own))
                    }
                };
                loosens(held.unwrap_or_default(), *policy)
            }
            // What is set for its machine counts then. The settings of a team hold only
            // for those that they name, so they are all in the flows.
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
            Change::StartLead { .. } | Change::Plane { .. } | Change::MoveAgent { .. } => true,
            Change::You { person } => person.is_some(),
            Change::Tasks { on, .. } | Change::Project { on, .. } => *on,
            Change::LeadBegins { allowed, .. } => *allowed,
            Change::Finisher { finisher, .. } => *finisher == Finisher::Reviewer,
            _ => false,
        }
    }

    fn notes(&self, change: &Change, unknown: &BTreeSet<MachineId>) -> Vec<String> {
        let name = |id: &MachineId| self.members.name(*id);
        let mut notes: Vec<_> = unknown
            .iter()
            .filter_map(name)
            .map(|name| format!("{name} is away, so what is set there now is not known."))
            .collect();
        match change {
            Change::Approval {
                policy: Some(Policy::Auto),
                of: ApprovalOf::Team(_),
            } => notes.push(
                "Every program on the machines of these agents can then write to them without you."
                    .into(),
            ),
            Change::StartLead {
                folder: Some(folder),
                ..
            } => notes.push(format!("It starts in the folder {folder}.")),
            // The key is only what whoever asks calls it.
            Change::Project {
                project,
                key,
                on: true,
                ..
            } => {
                let teams = self.team_state().teams.values();
                let mut all = teams.flat_map(|team| &team.projects);
                if all.any(|one| one.key == *key && one.id != *project) {
                    notes.push(format!("Another project here is called {key} too."));
                }
                notes.push(format!("The ID of this project in Plane is {}.", project.0));
            }
            Change::MoveAgent { .. } => notes.push(
                "It leaves its teams here, and its settings end. In the other room, what is set \
                 for its machine there counts."
                    .into(),
            ),
            Change::Leave { machine } => notes.extend(
                name(machine).map(|name| format!("{name} deletes what it has of this room.")),
            ),
            _ => {}
        }
        notes
    }
}
