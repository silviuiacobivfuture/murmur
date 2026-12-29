//! All about the teams of a room at one moment, and how each entry changes it.
//! It knows nothing about who may do what: `derive` leaves out what does not count.
//!
//! An approval setting counts only for a pair of agents that the Human saw when
//! they said yes to it. So each setting names its members, and older ones are kept:
//! if two machines were apart, a pair goes on with the last setting that named both,
//! or with a stricter one that came later.

mod team;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Policy, TeamSays, Verdict, resolve};
use murmur_proto::{
    AgentRef, ApprovalOf, Change, EntryId, Language, PlanePerson, TeamPatch, TeamRole,
};

use self::team::By;
pub(crate) use self::team::{Project, Team, Text, present};

#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub(crate) teams: BTreeMap<Label, Team>,
    /// What the owner last said about agents of a machine in a team. It stays
    /// when such an agent gets another name.
    let_in: BTreeSet<(Label, MachineId)>,
    /// Where teams and agents went that had this name.
    moved: BTreeMap<Label, Label>,
    renamed: BTreeMap<AgentRef, Label>,
    /// Of the team that was changed last, for the next new one.
    pub(crate) language: Language,
    pub(crate) plane: Option<(String, String)>,
    pub(crate) you: Option<PlanePerson>,
}

impl State {
    pub(crate) fn is_let_in(&self, team: &Label, machine: MachineId) -> bool {
        self.let_in.contains(&(team.clone(), machine))
    }

    /// The present name of a team that had this one.
    pub(crate) fn team_name(&self, name: &Label) -> Label {
        follow(name.clone(), self.moved.len(), |name| {
            let is_there = self.teams.contains_key(name);
            self.moved.get(name).filter(|_| !is_there).cloned()
        })
    }

    /// The name that an agent got after this one.
    pub(crate) fn new_name(&self, agent: &AgentRef) -> Option<AgentRef> {
        let last = follow(agent.clone(), self.renamed.len(), |agent| {
            let next = self.renamed.get(agent)?.clone();
            Some(AgentRef {
                agent: next,
                machine: agent.machine,
            })
        });
        (last != *agent).then_some(last)
    }

    /// All names that led to this one.
    pub(crate) fn former_names(&self, agent: &AgentRef) -> Vec<Label> {
        let of_machine = self
            .renamed
            .keys()
            .filter(|old| old.machine == agent.machine);
        let led_here = of_machine.filter(|old| self.new_name(old).as_ref() == Some(agent));
        led_here.map(|old| old.agent.clone()).collect()
    }

    fn member(&self, team: &Team, agent: &AgentRef) -> AgentRef {
        match team.members.contains_key(agent) {
            true => agent.clone(),
            false => self.new_name(agent).unwrap_or_else(|| agent.clone()),
        }
    }

    /// What another Human says about their own agents. It founds no team of the owner
    /// and takes no name from one, whatever time their machine claims.
    pub(crate) fn wish_member(&mut self, team: &Label, agent: &AgentRef, member: bool) {
        let team = self.team_name(team);
        let is_owners = self.teams.get(&team).is_some_and(|team| team.is_owners);
        self.set_member(&team, agent, member);
        if let Some(team) = self.teams.get_mut(&team) {
            team.is_owners = is_owners;
        }
    }

    pub(crate) fn set_member(&mut self, team: &Label, agent: &AgentRef, member: bool) {
        if !member {
            if let Some(known) = self.teams.get_mut(team) {
                known.remove(agent);
            }
            return self.drop_empty(team);
        }
        self.moved.remove(team);
        let team = self.teams.entry(team.clone()).or_default();
        team.is_owners = true;
        let roles = team.members.entry(agent.clone());
        roles.or_insert_with(|| vec![TeamRole::Worker]);
    }

    pub(crate) fn let_in(&mut self, team: &Label, machine: MachineId, member: bool) {
        let key = (team.clone(), machine);
        match member {
            true => _ = self.let_in.insert(key),
            false => _ = self.let_in.remove(&key),
        }
    }

    fn drop_empty(&mut self, team: &Label) {
        if self.teams.get(team).is_some_and(Team::is_over) {
            self.teams.remove(team);
        }
    }

    /// An agent is gone from the room, with all that was said about it.
    pub(crate) fn remove_agent(&mut self, agent: &AgentRef) {
        for team in self.teams.values_mut() {
            team.remove(agent);
        }
        self.teams.retain(|_, team| !team.is_over());
    }

    pub(crate) fn rename_agent(&mut self, from: &AgentRef, to: &Label) {
        let new = AgentRef {
            machine: from.machine,
            agent: to.clone(),
        };
        for team in self.teams.values_mut() {
            team.rename(from, &new);
        }
        self.renamed.remove(&new);
        self.renamed.insert(from.clone(), to.clone());
    }

    pub(crate) fn patch(&mut self, name: &Label, patch: &TeamPatch, by: &By) {
        // A new team says its own name, so it is not taken for the one that had it.
        let is_new = patch.name.as_ref() == Some(name);
        if is_new {
            self.moved.remove(name);
        }
        let name = self.team_name(name);
        if patch.deleted {
            self.teams.remove(&name);
            return self.let_in.retain(|(team, _)| *team != name);
        }
        let team = self.teams.entry(name.clone()).or_default();
        team.write(patch, by);
        self.language = team.language;
        for one in &patch.roles {
            if let Some(team) = self.teams.get(&name) {
                let agent = self.member(team, &one.agent);
                let team = self.teams.get_mut(&name);
                if let Some(roles) = team.and_then(|team| team.members.get_mut(&agent)) {
                    roles.clone_from(&one.roles);
                    roles.sort_unstable();
                    roles.dedup();
                }
            }
        }
        if let Some(new) = patch.name.as_ref().filter(|new| **new != name) {
            self.rename_team(&name, new);
        }
    }

    /// Two machines that were apart can choose the same name. The first keeps it.
    fn rename_team(&mut self, from: &Label, to: &Label) {
        let is_owners = |team: &Team| team.is_owners || team.is_made;
        if self.teams.get(to).is_some_and(is_owners) {
            return;
        }
        let Some(mut team) = self.teams.remove(from) else {
            return;
        };
        if let Some(wished) = self.teams.remove(to) {
            for (agent, roles) in wished.members {
                team.members.entry(agent).or_insert(roles);
            }
        }
        self.teams.insert(to.clone(), team);
        self.moved.remove(to);
        self.moved.insert(from.clone(), to.clone());
        let let_in = std::mem::take(&mut self.let_in).into_iter();
        let renamed = let_in.map(|(team, machine)| match team == *from {
            true => (to.clone(), machine),
            false => (team, machine),
        });
        self.let_in = renamed.collect();
    }

    /// What follows from a yes. `members`: for whom it counts.
    pub(crate) fn grant(&mut self, id: EntryId, change: &Change, members: &[AgentRef]) {
        match change {
            Change::Plane { address, workspace } => {
                let plane = Some((address.clone(), workspace.clone()));
                if self.plane != plane {
                    // Somebody from the old one is nobody there.
                    self.you = None;
                }
                self.plane = plane;
                return;
            }
            Change::You { person } => {
                self.you.clone_from(person);
                return;
            }
            Change::Member {
                team,
                agent,
                member: false,
                ..
            } => return self.set_member(&self.team_name(team), &agent.clone(), false),
            _ => {}
        }
        let Some(name) = team_of(change).map(|name| self.team_name(name)) else {
            return;
        };
        if let Change::Member { agent, .. } = change {
            self.set_member(&name, agent, true);
        }
        let Some(team) = self.teams.get(&name) else {
            return;
        };
        let known: Vec<_> = members.iter().map(|one| self.member(team, one)).collect();
        let about = match change {
            Change::Approval {
                of: ApprovalOf::Member { agent, .. },
                ..
            } => Some(self.member(team, agent)),
            _ => None,
        };
        let Some(team) = self.teams.get_mut(&name) else {
            return;
        };
        let named = known
            .into_iter()
            .filter(|one| team.members.contains_key(one));
        let named: BTreeSet<_> = named.collect();
        team.grant(id, change, about, named);
    }

    /// The one rule for approvals. `shares`: both agents are of the same Human.
    pub(crate) fn verdict(
        &self,
        (from, to): (&AgentRef, &AgentRef),
        shares: bool,
        lead: Option<&AgentRef>,
        (agent, machine): (Option<Policy>, Option<Policy>),
    ) -> Verdict {
        let teams = self.teams.iter().filter(|_| shares);
        let says = teams.map(|(name, team)| {
            let [member, all] = team.says(from, to, lead);
            TeamSays {
                team: name,
                member,
                all,
            }
        });
        resolve(&says.collect::<Vec<_>>(), agent, machine)
    }

    /// The strictest thing that any team says about messages to an agent.
    pub(crate) fn strictest_for(&self, agent: &AgentRef) -> Option<Policy> {
        let all = self.teams.values().filter_map(|t| t.strictest_for(agent));
        all.reduce(Policy::stricter)
    }
}

/// The team that a change is about.
pub(crate) fn team_of(change: &Change) -> Option<&Label> {
    match change {
        Change::Approval {
            of: ApprovalOf::Team(team) | ApprovalOf::Member { team, .. },
            ..
        }
        | Change::Member { team, .. }
        | Change::Team { team, .. }
        | Change::Tasks { team, .. }
        | Change::Project { team, .. }
        | Change::Finisher { team, .. }
        | Change::LeadBegins { team, .. } => Some(team),
        _ => None,
    }
}

/// Goes on as long as there is a next one. Names can go round in a circle.
fn follow<T>(mut now: T, most: usize, next: impl Fn(&T) -> Option<T>) -> T {
    for _ in 0..most {
        match next(&now) {
            Some(new) => now = new,
            None => break,
        }
    }
    now
}
