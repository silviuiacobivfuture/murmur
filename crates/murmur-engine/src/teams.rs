//! Named groups of agents. An agent can be in many, on any machine.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{Event, TeamInfo};

use crate::{Engine, EngineError, members::Moment};

/// Keeps the latest change for each team and agent, so machines that receive
/// changes in different orders still agree.
#[derive(Debug, Default)]
pub(crate) struct Teams {
    changes: BTreeMap<(Label, MachineId, Label), Change>,
    /// What the owner last said about agents of a machine in a team. It stays
    /// when such an agent gets another name.
    let_in: BTreeMap<(Label, MachineId), Change>,
}

#[derive(Debug)]
struct Change {
    at: Moment,
    member: bool,
}

impl Teams {
    pub(crate) fn change(&mut self, key: (Label, MachineId, Label), member: bool, at: Moment) {
        latest(&mut self.changes, key, Change { at, member });
    }

    pub(crate) fn let_in(&mut self, team: &Label, machine: MachineId, member: bool, at: Moment) {
        latest(
            &mut self.let_in,
            (team.clone(), machine),
            Change { at, member },
        );
    }

    fn is_let_in(&self, team: &Label, machine: MachineId) -> bool {
        let said = self.let_in.get(&(team.clone(), machine));
        said.is_some_and(|change| change.member)
    }
}

fn latest<K: Ord>(changes: &mut BTreeMap<K, Change>, key: K, new: Change) {
    if changes.get(&key).is_none_or(|current| current.at < new.at) {
        changes.insert(key, new);
    }
}

impl Engine {
    /// Whether agents of a machine count in a team here. An invited Human can
    /// put their own ones into any team, but then only they themselves reach
    /// them there. Otherwise they would get what others write to the team.
    fn counts_in_team(&self, team: &Label, machine: MachineId) -> bool {
        self.members.contains(machine)
            && (self.members.is_owners(machine)
                || self.is_same_human(machine)
                || self.teams.is_let_in(team, machine))
    }

    pub fn set_team(
        &mut self,
        team: Label,
        agent: Address,
        member: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        if member {
            self.require_agent(&agent)?;
        }
        let machine = self.require_machine(&agent.machine)?;
        if !self.is_owners() {
            self.require_same_human(machine)?;
            // It would look as if the others reached the agent there.
            let teams = self.teams();
            let is_shared = teams
                .iter()
                .find(|known| known.name == team)
                .is_some_and(|known| {
                    let mut machines = known
                        .members
                        .iter()
                        .filter_map(|m| self.members.find(&m.machine));
                    machines.any(|member| !self.is_same_human(member))
                });
            if member && is_shared && !self.teams.is_let_in(&team, machine) {
                return Err(EngineError::SharedTeam(team, agent));
            }
        }
        self.change_team(team, machine, agent.agent, member, now)
    }

    fn change_team(
        &mut self,
        team: Label,
        machine: MachineId,
        agent: Label,
        member: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let key = (team.clone(), machine, agent.clone());
        let current = self.teams.changes.get(&key);
        let replaced = current.map(|change| change.at.0);
        let is_changed = current.is_some_and(|change| change.member) != member;
        // The agent's own Human may have put it there before.
        let lets_in = self.is_owners()
            && !self.members.is_owners(machine)
            && self.teams.is_let_in(&team, machine) != member;
        if is_changed || lets_in {
            let event = Event::TeamChanged {
                team,
                machine,
                agent,
                member,
            };
            self.record_over(replaced, event, now)?;
        }
        Ok(())
    }

    /// Teams with at least one member. Agents on removed machines do not count.
    pub fn teams(&self) -> Vec<TeamInfo> {
        let mut teams: Vec<TeamInfo> = Vec::new();
        for ((name, machine, agent), change) in &self.teams.changes {
            if !change.member || !self.counts_in_team(name, *machine) {
                continue;
            }
            let Some(machine) = self.members.name(*machine) else {
                continue;
            };
            let agent = agent.clone();
            let member = Address { agent, machine };
            match teams.last_mut() {
                Some(team) if team.name == *name => team.members.push(member),
                _ => teams.push(TeamInfo {
                    name: name.clone(),
                    members: vec![member],
                    settings: None,
                }),
            }
        }
        for team in &mut teams {
            team.members
                .sort_by(|a, b| (&a.agent, &a.machine).cmp(&(&b.agent, &b.machine)));
        }
        teams
    }

    /// Moves the memberships of an agent on this machine to its new name, or
    /// ends them.
    pub(crate) fn rename_in_teams(
        &mut self,
        old: &Label,
        new: Option<&Label>,
        now: u64,
    ) -> Result<(), EngineError> {
        let own = self.id();
        let teams: Vec<Label> = self
            .teams
            .changes
            .iter()
            .filter(|((_, machine, agent), change)| {
                *machine == own && agent == old && change.member
            })
            .map(|((team, ..), _)| team.clone())
            .collect();
        for team in teams {
            self.change_team(team.clone(), own, old.clone(), false, now)?;
            if let Some(new) = new {
                self.change_team(team, own, new.clone(), true, now)?;
            }
        }
        Ok(())
    }
}
