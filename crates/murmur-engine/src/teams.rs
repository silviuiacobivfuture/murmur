//! Named groups of agents, with what they are for. An agent can be in many, on any
//! machine.

use murmur_core::{Address, Label, MachineId, NameCheck, Named};
use murmur_proto::{
    AgentRef, Author, Change, Event, MAX_MEMBERS, MAX_TEAMS, MemberInfo, Packed, ProjectInfo,
    Refused, TeamInfo, TeamPatch, TeamSettings, Written,
};

use crate::{
    Engine, EngineError,
    team_state::{State, Team, Text, present},
};

impl Engine {
    pub(crate) fn team_state(&self) -> &State {
        self.teams.state()
    }

    /// Whether agents of a machine count in a team here. An invited Human can
    /// put their own ones into any team, but then only they themselves reach
    /// them there. Otherwise they would get what others write to the team.
    pub(crate) fn counts_in_team(&self, team: &Label, machine: MachineId) -> bool {
        self.members.contains(machine)
            && (self.members.is_owners(machine)
                || self.is_same_human(machine)
                || self.team_state().is_let_in(team, machine))
    }

    /// Those members that are in the room and count here.
    pub(crate) fn members_of(&self, name: &Label, team: &Team) -> Vec<AgentRef> {
        let members = team.members.keys();
        let there = members.filter(|one| self.counts_in_team(name, one.machine));
        there.cloned().collect()
    }

    pub(crate) fn address_of(&self, agent: &AgentRef) -> Option<Address> {
        Some(Address {
            agent: agent.agent.clone(),
            machine: self.members.name(agent.machine)?,
        })
    }

    /// Adds an agent or takes it out. If the team has approval settings, only the
    /// Human can do that, see `ask_change`.
    pub fn set_team(
        &mut self,
        team: Label,
        agent: Address,
        member: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let machine = self.require_machine(&agent.machine)?;
        if member {
            self.require_agent(&agent)?;
        } else if !self.is_owners() {
            self.require_same_human(machine)?;
        }
        let agent = AgentRef {
            agent: agent.agent,
            machine,
        };
        let change = Change::Member {
            team: team.clone(),
            agent: agent.clone(),
            member,
            settings: Vec::new(),
        };
        match self.is_nothing(&change) {
            // As an owner it can still let in the agent of another Human.
            true if !member || self.is_let_in(&team, machine) => return Ok(()),
            true => {}
            false if self.outcome(&change)?.guarded => return Err(Refused::ChangeByHand.into()),
            false => {}
        }
        self.require_joinable(&team, &agent, member)?;
        self.change_member(team, agent, member, now)
    }

    fn is_let_in(&self, team: &Label, machine: MachineId) -> bool {
        !self.is_owners()
            || self.members.is_owners(machine)
            || self.team_state().is_let_in(team, machine)
    }

    pub(crate) fn require_joinable(
        &self,
        name: &Label,
        agent: &AgentRef,
        member: bool,
    ) -> Result<(), EngineError> {
        let team = self.team_state().teams.get(name);
        if !self.is_owners() {
            self.require_same_human(agent.machine)?;
            // It would look as if the others reached the agent there.
            let members = team.map(|team| self.members_of(name, team));
            let mut members = members.unwrap_or_default().into_iter();
            let is_shared = members.any(|one| !self.is_same_human(one.machine));
            if member && is_shared && !self.team_state().is_let_in(name, agent.machine) {
                let agent = self.address_of(agent).ok_or(EngineError::Internal)?;
                return Err(EngineError::SharedTeam(name.clone(), agent));
            }
        }
        match team {
            _ if !member => Ok(()),
            Some(team) => {
                let members = self.members_of(name, team);
                match members.len() >= MAX_MEMBERS && !members.contains(agent) {
                    true => Err(Refused::TeamFull(MAX_MEMBERS).into()),
                    false => Ok(()),
                }
            }
            None => {
                NameCheck::new(Named::Team).check(name.as_str())?;
                self.require_room_for_team()
            }
        }
    }

    fn require_room_for_team(&self) -> Result<(), EngineError> {
        match self.teams().len() >= MAX_TEAMS {
            true => Err(Refused::TeamsFull(MAX_TEAMS).into()),
            false => Ok(()),
        }
    }

    pub(crate) fn change_member(
        &mut self,
        team: Label,
        agent: AgentRef,
        member: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let last = self
            .teams
            .last(|id| self.is_same_human(id), Some((&team, &agent)));
        let AgentRef { machine, agent } = agent;
        let event = Event::TeamChanged {
            team,
            machine,
            agent,
            member,
        };
        self.record_over(last, event, now)?;
        Ok(())
    }

    /// Records something about teams as later than all that this Human did there.
    pub(crate) fn record_for_teams(
        &mut self,
        event: Event,
        now: u64,
    ) -> Result<murmur_proto::EntryId, EngineError> {
        let last = self.teams.last(|id| self.is_same_human(id), None);
        self.record_over(last, event, now)
    }

    /// All teams. Agents on removed machines do not count.
    pub fn teams(&self) -> Vec<TeamInfo> {
        let teams = self.team_state().teams.iter();
        let infos = teams.filter_map(|(name, team)| {
            let refs = self.sorted_members(name, team);
            let is_there = !refs.is_empty() || team.is_made;
            is_there.then(|| TeamInfo {
                name: name.clone(),
                members: refs.into_iter().map(|(address, _)| address).collect(),
                settings: Some(self.settings_of(name, team)),
            })
        });
        infos.collect()
    }

    fn sorted_members(&self, name: &Label, team: &Team) -> Vec<(Address, AgentRef)> {
        let members = self.members_of(name, team).into_iter();
        let mut members: Vec<_> = members
            .filter_map(|one| Some((self.address_of(&one)?, one)))
            .collect();
        members.sort_by(|(a, _), (b, _)| (&a.agent, &a.machine).cmp(&(&b.agent, &b.machine)));
        members
    }

    /// All about one team, for display.
    pub fn team_settings(&self, team: &Label) -> Option<TeamSettings> {
        let known = self.team_state().teams.get(team)?;
        Some(self.settings_of(team, known))
    }

    fn settings_of(&self, name: &Label, team: &Team) -> TeamSettings {
        let written = |text: &Text| {
            let by = text.by.clone();
            Written {
                text: text.text.clone(),
                machine: by.as_ref().and_then(|(_, id, _)| self.members.name(*id)),
                at: by.as_ref().map_or(0, |(.., at)| *at),
                by: by.map(|(by, ..)| by),
                before: text.before.clone(),
            }
        };
        let member = |(agent, one): (Address, AgentRef)| MemberInfo {
            agent,
            roles: team.members.get(&one).cloned().unwrap_or_default(),
            approval: team.own.get(&one).and_then(|own| present(own)),
            // Nothing here is about the agents of other Humans.
            counts: team.counts(&one) || !self.is_same_human(one.machine),
        };
        let members = self.sorted_members(name, team).into_iter();
        let project = |project: &crate::team_state::Project| ProjectInfo {
            id: project.id.clone(),
            key: project.key.clone(),
            name: project.key.clone(),
            review: project.review.as_ref().map(|state| state.0.clone()),
            open: 0,
        };
        TeamSettings {
            purpose: written(&team.purpose),
            done: written(&team.done),
            rules: written(&team.rules),
            language: team.language,
            approval: present(&team.approval),
            members: members.map(member).collect(),
            tasks: team.tasks,
            projects: team.projects.iter().map(project).collect(),
            finisher: team.finisher,
            lead_begins: team.lead_begins,
        }
    }

    /// Changes the free fields of a team, and creates it if there is none.
    pub fn set_team_fields(
        &mut self,
        by: Author,
        team: Label,
        patch: TeamPatch,
        now: u64,
    ) -> Result<(), EngineError> {
        self.require_author(&by)?;
        let change = Change::Team {
            team: team.clone(),
            patch: patch.clone(),
        };
        self.check_change(&change)?;
        if self.is_nothing(&change) {
            return Ok(());
        }
        if self.outcome(&change)?.guarded {
            return Err(Refused::ChangeByHand.into());
        }
        self.write_patch(by, team, patch, now)
    }

    pub(crate) fn check_patch(&self, name: &Label, patch: &TeamPatch) -> Result<(), EngineError> {
        if !self.is_owners() {
            return Err(Refused::NotRoomOwner.into());
        }
        patch.check()?;
        let Some(team) = self.team_state().teams.get(name) else {
            let is_new = patch.name.as_ref().is_none_or(|new| new == name);
            if patch.deleted || !is_new {
                return Err(EngineError::UnknownTeam(name.clone()));
            }
            if let Some(one) = patch.roles.first() {
                return Err(self.not_member(name, &one.agent));
            }
            NameCheck::new(Named::Team).check(name.as_str())?;
            return self.require_room_for_team();
        };
        if let Some(new) = &patch.name {
            let others = self.team_state().teams.keys().filter(|one| *one != name);
            let others: Vec<_> = others.cloned().collect();
            let check = NameCheck::new(Named::Team).taken(&others).now(name);
            check.check(new.as_str())?;
        }
        let mut roles = patch.roles.iter();
        match roles.find(|one| !team.members.contains_key(&one.agent)) {
            Some(one) => Err(self.not_member(name, &one.agent)),
            None => Ok(()),
        }
    }

    pub(crate) fn not_member(&self, team: &Label, agent: &AgentRef) -> EngineError {
        let shown = self.address_of(agent).map(|address| address.to_string());
        Refused::TeamNotMember {
            team: team.to_string(),
            agent: shown.unwrap_or_else(|| agent.agent.to_string()),
        }
        .into()
    }

    pub(crate) fn write_patch(
        &mut self,
        by: Author,
        team: Label,
        mut patch: TeamPatch,
        now: u64,
    ) -> Result<(), EngineError> {
        let state = self.team_state();
        let before = state.teams.get(&team).map(|known| {
            let let_in = |one: &AgentRef| {
                self.members.is_owners(one.machine) || state.is_let_in(&team, one.machine)
            };
            let members = self.members_of(&team, known).into_iter();
            members.filter(let_in).collect::<Vec<_>>()
        });
        if before.is_none() {
            // It is not the one that had this name before.
            patch.name = Some(team.clone());
            patch.language = patch.language.or(Some(state.language));
        }
        let moves_to = patch.name.clone().filter(|name| *name != team);
        let is_over = patch.deleted || moves_to.is_some();
        self.transact(now, |engine| {
            let event = Event::TeamSet {
                team: team.clone(),
                by,
                patch: Packed::new(&patch).map_err(|_| EngineError::Internal)?,
            };
            engine.record_for_teams(event, now)?;
            // Machines with murmur 0.3 know only this.
            for agent in before.unwrap_or_default() {
                if is_over {
                    engine.change_member(team.clone(), agent.clone(), false, now)?;
                }
                if let Some(new) = moves_to.clone().filter(|_| !patch.deleted) {
                    engine.change_member(new, agent, true, now)?;
                }
            }
            Ok(())
        })
    }

    /// Moves the memberships of an agent on this machine to its new name, or
    /// ends them.
    pub(crate) fn rename_in_teams(
        &mut self,
        old: &Label,
        new: Option<&Label>,
        chosen: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let agent = |name: &Label| AgentRef {
            machine: self.id(),
            agent: name.clone(),
        };
        let (from, to) = (agent(old), new.map(agent));
        let teams = self.team_state().teams.iter();
        let teams: Vec<_> = teams
            .filter(|(_, team)| team.members.contains_key(&from))
            .map(|(name, _)| name.clone())
            .collect();
        if let Some(to) = &to {
            let event = Event::AgentRenamed {
                from: old.clone(),
                to: to.agent.clone(),
                chosen,
            };
            self.record_for_teams(event, now)?;
        }
        // Machines with murmur 0.3 know only this.
        for team in teams {
            self.change_member(team.clone(), from.clone(), false, now)?;
            if let Some(to) = &to {
                self.change_member(team, to.clone(), true, now)?;
            }
        }
        Ok(())
    }

    /// Takes agents of this machine out of teams if they are not there any more,
    /// for example because they were added while they left.
    pub(crate) fn tidy_teams(&mut self, now: u64) -> Result<(), EngineError> {
        let own = self.id();
        let mut gone = Vec::new();
        for (name, team) in &self.team_state().teams {
            let here = team.members.keys().filter(|one| one.machine == own);
            let missing = here.filter(|one| !self.agents.has(&one.agent));
            gone.extend(missing.map(|one| (name.clone(), one.clone())));
        }
        for (team, agent) in gone {
            self.change_member(team, agent, false, now)?;
        }
        Ok(())
    }
}
