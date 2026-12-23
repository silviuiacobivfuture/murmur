//! Named groups of agents. An agent can be in many, on any machine.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{Event, TeamInfo};

use crate::{Engine, EngineError, members::Moment};

/// Keeps the latest change for each team and agent, so machines that receive
/// changes in different orders still agree.
#[derive(Debug, Default)]
pub(crate) struct Teams(BTreeMap<(Label, MachineId, Label), Change>);

#[derive(Debug)]
struct Change {
    at: Moment,
    member: bool,
}

impl Teams {
    pub(crate) fn change(&mut self, key: (Label, MachineId, Label), member: bool, at: Moment) {
        if self.0.get(&key).is_none_or(|current| current.at < at) {
            self.0.insert(key, Change { at, member });
        }
    }
}

impl Engine {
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
        let current = self.teams.0.get(&key);
        let replaced = current.map(|change| change.at.0);
        if current.is_some_and(|change| change.member) != member {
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
        for ((name, machine, agent), change) in &self.teams.0 {
            if !change.member || !self.members.contains(*machine) {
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
            .0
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
