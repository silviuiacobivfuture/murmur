//! Whether a change makes sense: what it is about is there, belongs to this Human,
//! and is not so already.

use murmur_core::{MachineId, NameError, Named, is_hidden};
use murmur_proto::{AgentRef, ApprovalOf, Change, MAX_PROJECTS, Refused, TeamPatch};

use crate::{
    Engine, EngineError,
    team_state::{Team, present, team_of},
};

/// Whether the Human sees a character as what it is.
pub(crate) fn is_shown(c: char) -> bool {
    !c.is_control() && !is_hidden(c)
}

/// Without characters that would show the Human something else than what they allow.
/// All other texts in a change are names, which have none.
pub(crate) fn tidy(mut change: Change) -> Change {
    let tidy = |text: &mut String| text.retain(is_shown);
    match &mut change {
        Change::Plane { address, workspace } => {
            tidy(address);
            tidy(workspace);
        }
        Change::Project { project, key, .. } => {
            tidy(&mut project.0);
            tidy(key);
        }
        Change::You {
            person: Some(person),
        } => tidy(&mut person.name),
        Change::StartLead {
            folder: Some(folder),
            ..
        } => tidy(folder),
        _ => {}
    }
    change
}

impl Engine {
    fn require_ref(&self, agent: &AgentRef) -> Result<(), EngineError> {
        if !self.members.contains(agent.machine) {
            let name = self.members.name(agent.machine);
            return Err(name.map_or(EngineError::Internal, EngineError::UnknownMachine));
        }
        let address = self.address_of(agent).ok_or(EngineError::Internal)?;
        self.require_agent(&address)
    }

    fn require_own(&self, agent: &AgentRef) -> Result<(), EngineError> {
        self.require_ref(agent)?;
        self.require_same_human(agent.machine)
    }

    fn require_own_machine(&self, machine: MachineId) -> Result<(), EngineError> {
        if !self.members.contains(machine) {
            let name = self.members.name(machine);
            return Err(name.map_or(EngineError::Internal, EngineError::UnknownMachine));
        }
        self.require_same_human(machine)
    }

    pub(crate) fn check_change(&self, change: &Change) -> Result<(), EngineError> {
        if matches!(change, Change::PlaneKey { .. }) {
            return Err(Refused::ChangeByHand.into());
        }
        let is_personal = matches!(
            change,
            Change::Approval { .. }
                | Change::Member { .. }
                | Change::MoveAgent { .. }
                | Change::Leave { .. }
        );
        if !is_personal && !self.is_owners() {
            return Err(Refused::NotRoomOwner.into());
        }
        if let Change::Member {
            team,
            agent,
            member,
            ..
        } = change
        {
            if *member {
                self.require_ref(agent)?;
            }
            return self.require_joinable(team, agent, *member);
        }
        if let Change::Team { team, patch } = change {
            return self.check_patch(team, patch);
        }
        let name = team_of(change);
        let team = name.map(|name| {
            let team = self.team_state().teams.get(name);
            team.ok_or_else(|| EngineError::UnknownTeam(name.clone()))
        });
        let team = team.transpose()?;
        match change {
            Change::Approval { of, .. } => match of {
                ApprovalOf::Machine(machine) => self.require_own_machine(*machine),
                ApprovalOf::Agent(agent) => self.require_own(agent),
                // Each Human decides about their own agents, one by one.
                ApprovalOf::Team(_) if !self.is_owners() => Err(Refused::NotRoomOwner.into()),
                ApprovalOf::Team(_) => Ok(()),
                ApprovalOf::Member { team: name, agent } => {
                    self.require_same_human(agent.machine)?;
                    match team.is_some_and(|team| team.members.contains_key(agent)) {
                        true => Ok(()),
                        false => Err(self.not_member(name, agent)),
                    }
                }
            },
            // It speaks for the owner, so it is one of theirs.
            Change::Lead { agent } | Change::MoveAgent { agent, .. } => self.require_own(agent),
            Change::StartLead { machine, .. } | Change::Leave { machine } => {
                self.require_own_machine(*machine)
            }
            Change::Project {
                project, on: true, ..
            } => {
                let teams = self.team_state().teams.values();
                let known = teams.flat_map(|team| team.projects.iter().map(|one| &one.id));
                let mut all: std::collections::BTreeSet<_> = known.collect();
                all.insert(project);
                match all.len() > MAX_PROJECTS {
                    true => Err(Refused::TeamProjects(MAX_PROJECTS).into()),
                    false => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    /// Whether everything is so already.
    pub(crate) fn is_nothing(&self, change: &Change) -> bool {
        let state = self.team_state();
        let team = team_of(change).and_then(|name| state.teams.get(name));
        let is_team = |same: &dyn Fn(&Team) -> bool| team.is_some_and(same);
        match change {
            Change::Approval { of, policy } => match of {
                ApprovalOf::Machine(machine) if *machine == self.id() => {
                    self.agents.machine_policy == *policy
                }
                ApprovalOf::Agent(agent) if agent.machine == self.id() => {
                    self.agents.policy_of(&agent.agent) == *policy
                }
                // It may have changed there since.
                ApprovalOf::Machine(_) | ApprovalOf::Agent(_) => false,
                ApprovalOf::Team(_) => is_team(&|team| {
                    let named = self.named_in(change);
                    let counts = |one: &AgentRef| match team.approval.last() {
                        Some(last) => last.named.contains(one),
                        None => true,
                    };
                    present(&team.approval) == *policy
                        && (policy.is_none() || named.iter().all(counts))
                }),
                ApprovalOf::Member { agent, .. } => is_team(&|team| {
                    let own = team.own.get(agent).map(|own| present(own));
                    own.flatten() == *policy && (policy.is_none() || team.counts(agent))
                }),
            },
            Change::Lead { agent } => {
                self.lead_ref().as_ref() == Some(agent) && self.lead().is_some()
            }
            Change::Member { agent, member, .. } => match member {
                true => is_team(&|team| team.members.contains_key(agent) && team.counts(agent)),
                false => !is_team(&|team| team.members.contains_key(agent)),
            },
            Change::Team { patch, .. } => is_team(&|team| changes_nothing(team, patch)),
            Change::Tasks { on, .. } => is_team(&|team| team.tasks == *on),
            Change::Project {
                project,
                on,
                key,
                review,
                ..
            } => is_team(&|team| {
                let held = team.projects.iter().find(|one| one.id == *project);
                match held {
                    Some(held) => *on && held.key == *key && held.review == *review,
                    None => !on,
                }
            }),
            Change::Finisher { finisher, .. } => is_team(&|team| team.finisher == *finisher),
            Change::LeadBegins { allowed, .. } => is_team(&|team| team.lead_begins == *allowed),
            Change::Plane { address, workspace } => {
                state.plane.as_ref() == Some(&(address.clone(), workspace.clone()))
            }
            Change::You { person } => state.you == *person,
            Change::RenameRoom { name } => self.room_name().as_ref() == Some(name),
            Change::StartLead { .. }
            | Change::MoveAgent { .. }
            | Change::Leave { .. }
            | Change::PlaneKey { .. } => false,
        }
    }

    /// The one check of a new name for an agent on another machine, as far as that
    /// can be told from here.
    pub(crate) fn check_remote_name(
        &self,
        agent: &AgentRef,
        name: &murmur_core::Label,
    ) -> Result<(), EngineError> {
        let known = self.agents_on(agent.machine).into_iter();
        let names = known.map(|info| info.name);
        let others: Vec<_> = names.filter(|one| *one != agent.agent).collect();
        let check = murmur_core::NameCheck::new(Named::Agent)
            .taken(&others)
            .now(&agent.agent)
            .leads(self.lead_ref().as_ref() == Some(agent));
        check
            .check(name.as_str())
            .map_err(|error: NameError| error)?;
        Ok(())
    }
}

fn changes_nothing(team: &Team, patch: &TeamPatch) -> bool {
    let same = |text: &crate::team_state::Text, new: &Option<String>| {
        new.as_ref().is_none_or(|new| *new == text.text)
    };
    !patch.deleted
        && patch.name.is_none()
        && same(&team.purpose, &patch.purpose)
        && same(&team.done, &patch.done)
        && same(&team.rules, &patch.rules)
        && patch.language.is_none_or(|new| new == team.language)
        && patch.roles.iter().all(|one| {
            let held = team.members.get(&one.agent);
            held.is_some_and(|held| {
                held.len() == one.roles.len() && one.roles.iter().all(|r| held.contains(r))
            })
        })
}
