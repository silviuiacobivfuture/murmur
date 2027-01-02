//! Whether a change makes sense: what it is about is there, belongs to this Human,
//! and is not so already.

use std::collections::BTreeSet;

use murmur_core::{MachineId, NameError, Named, command_problem, is_hidden};
use murmur_proto::{
    AgentRef, ApprovalOf, Change, Held, Level, MAX_PROGRAM, MAX_PROJECTS, Preset, ProjectRef,
    Refused,
};

use crate::{Engine, EngineError};

/// Whether the Human sees a character as what it is.
pub(crate) fn is_shown(c: char) -> bool {
    !c.is_control() && !is_hidden(c)
}

/// Without characters that would show the Human something else than what they allow.
/// All other texts in a change are names, which have none.
pub(crate) fn tidy(mut change: Change) -> Change {
    let tidy = |text: &mut String| text.retain(is_shown);
    match &mut change {
        Change::Plane {
            address,
            workspace,
            account,
        } => {
            tidy(address);
            tidy(workspace);
            if let Some(account) = account {
                tidy(&mut account.0);
            }
        }
        Change::Projects { projects } => {
            for project in projects.iter_mut() {
                tidy(&mut project.id.0);
                tidy(&mut project.key);
            }
            projects.sort_by(|a, b| (&a.key, &a.id).cmp(&(&b.key, &b.id)));
            projects.dedup_by(|a, b| a.id == b.id);
        }
        Change::Work {
            project: Some(project),
            ..
        } => {
            tidy(&mut project.id.0);
            tidy(&mut project.key);
        }
        Change::Level {
            project,
            key,
            level,
            ..
        } => {
            tidy(&mut project.0);
            tidy(key);
            *level = level.clone().tidy();
        }
        Change::FirstLevel { level } => *level = level.clone().tidy(),
        Change::Pace { project, key, .. } => {
            tidy(&mut project.0);
            tidy(key);
        }
        Change::Program {
            project,
            key,
            command,
        } => {
            tidy(&mut project.0);
            tidy(key);
            let typed = command.take().map(|typed| typed.trim().to_owned());
            *command = typed.filter(|typed| !typed.is_empty());
        }
        Change::You {
            person: Some(person),
        } => tidy(&mut person.name),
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

    pub(crate) fn require_own(&self, agent: &AgentRef) -> Result<(), EngineError> {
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
                | Change::Timed { .. }
                | Change::TimedOver { .. }
                | Change::TimedSeen { .. }
                | Change::Limit { .. }
                | Change::GoOn { .. }
                | Change::MoveAgent { .. }
                | Change::Leave { .. }
                | Change::Run { .. }
                | Change::Typed { .. }
                | Change::ForGuest { .. }
        );
        if !is_personal && !self.is_owners() {
            return Err(Refused::NotRoomOwner.into());
        }
        match change {
            Change::Approval { of, .. } => match of {
                ApprovalOf::Machine(machine) => self.require_own_machine(*machine),
                ApprovalOf::Agent(agent) => self.require_own(agent),
                // Each Human decides about their own agents, one by one.
                ApprovalOf::Room if !self.is_owners() => Err(Refused::NotRoomOwner.into()),
                ApprovalOf::Room => Ok(()),
            },
            Change::Timed { .. }
            | Change::TimedOver { .. }
            | Change::TimedSeen { .. }
            | Change::Limit { .. }
            | Change::GoOn { .. } => self.check_bound(change),
            // One that still waits from before 0.9 ends with this too.
            Change::Lead { .. } | Change::StartLead { .. } => {
                Err(Refused::Held(Held::LeadAlways).into())
            }
            Change::Include { agent, .. } => self.require_own(agent),
            Change::MoveAgent { agent, .. } => {
                self.require_own(agent)?;
                let address = self.address_of(agent);
                address.map_or(Ok(()), |address| self.require_not_lead(&address))
            }
            Change::ForGuest { agent, claude, .. } => {
                self.require_own(agent)?;
                // Only its machine knows which Claude has the name now.
                let is_it = agent.machine != self.id()
                    || self.session_named(&agent.agent).as_ref() == Some(claude);
                is_it.then_some(()).ok_or(EngineError::RequestEnded)
            }
            Change::Leave { machine } => self.require_own_machine(*machine),
            // The Human must see all of it, whoever wrote the entry.
            Change::Run {
                machine,
                command,
                folder,
                user,
            } => {
                self.require_own_machine(*machine)?;
                let texts = [Some(command), folder.as_ref(), Some(user)];
                let is_bad = |text: &String| command_problem(text).is_some();
                match texts.into_iter().flatten().any(is_bad) {
                    true => Err(Refused::ChangeUnreadable.into()),
                    false => Ok(()),
                }
            }
            Change::Typed {
                machine, command, ..
            } => {
                self.require_own_machine(*machine)?;
                match command_problem(command) {
                    Some(_) => Err(Refused::ChangeUnreadable.into()),
                    None => Ok(()),
                }
            }
            Change::Work { agent, project } => {
                self.require_own(agent)?;
                let held = self.project_of(agent).map(|held| &held.id);
                if held == project.as_ref().map(|new| &new.id) {
                    return Ok(());
                }
                self.require_free(agent)?;
                let Some(project) = project else {
                    return Ok(());
                };
                // The one that it leaves may go with it.
                let others = self.own_agents().into_iter().filter(|one| one != agent);
                let chosen = self.room_state().projects.iter();
                let mut all: BTreeSet<_> = others
                    .filter_map(|one| self.project_of(&one).map(|held| held.id.clone()))
                    .chain(chosen.map(|one| one.id.clone()))
                    .collect();
                all.insert(project.id.clone());
                match all.len() > MAX_PROJECTS {
                    true => Err(Refused::RoomProjects(MAX_PROJECTS).into()),
                    false => Ok(()),
                }
            }
            Change::Projects { projects } => self.check_projects(projects),
            Change::Pace {
                project, key, rule, ..
            } => {
                if !self.projects().iter().any(|one| one.id == *project) {
                    return Err(Refused::PlaneProject(key.clone()).into());
                }
                match rule.and_then(|rule| rule.problem()) {
                    Some(problem) => Err(Refused::Pace(problem).into()),
                    None => Ok(()),
                }
            }
            Change::Level { project, key, .. } => {
                let known = self.projects();
                match known.iter().any(|one| one.id == *project) {
                    true => Ok(()),
                    false => Err(Refused::PlaneProject(key.clone()).into()),
                }
            }
            Change::Program {
                project,
                key,
                command,
            } => {
                if !self.projects().iter().any(|one| one.id == *project) {
                    return Err(Refused::PlaneProject(key.clone()).into());
                }
                let Some(command) = command else {
                    return Ok(());
                };
                let is_plain = !command.contains(char::is_control);
                match is_plain
                    && command_problem(command).is_none()
                    && command.chars().count() <= MAX_PROGRAM
                {
                    true => Ok(()),
                    false => Err(Refused::TaskForm(format!(
                        "the command has to be one line that you can read, with {MAX_PROGRAM} \
                         characters at most"
                    ))
                    .into()),
                }
            }
            _ => Ok(()),
        }
    }

    /// Every project that an agent has stays one of the room.
    fn check_projects(&self, projects: &[ProjectRef]) -> Result<(), EngineError> {
        if projects.len() > MAX_PROJECTS {
            return Err(Refused::RoomProjects(MAX_PROJECTS).into());
        }
        if !projects.is_empty() && self.room_state().plane.is_none() {
            return Err(Refused::PlaneNotConnected.into());
        }
        for agent in self.own_agents() {
            let held = self.project_of(&agent);
            let lost = held.filter(|held| projects.iter().all(|one| one.id != held.id));
            if let Some(project) = lost {
                return Err(Refused::ProjectUsed {
                    project: project.key.clone(),
                    agent: agent.agent.to_string(),
                }
                .into());
            }
        }
        Ok(())
    }

    /// Whether everything is so already.
    pub(crate) fn is_nothing(&self, change: &Change) -> bool {
        let state = self.room_state();
        match change {
            Change::Approval { of, policy } => match of {
                ApprovalOf::Machine(machine) if *machine == self.id() => {
                    self.agents.machine_policy == *policy
                }
                ApprovalOf::Agent(agent) if agent.machine == self.id() => {
                    self.agents.policy_of(&agent.agent) == *policy
                        && !state.kept.contains_key(agent)
                }
                // It may have changed there since.
                ApprovalOf::Machine(_) | ApprovalOf::Agent(_) => false,
                ApprovalOf::Room => {
                    let named = self.named_in(change);
                    let all_count = || named.iter().all(|one| state.counts(one));
                    let keeps = state.kept_for_lead.is_some()
                        || named.iter().any(|one| state.kept.contains_key(one));
                    state.present() == *policy && !keeps && (policy.is_none() || all_count())
                }
            },
            Change::Include { agent, .. } => state.counts(agent),
            Change::Work { agent, project } => state.work.get(agent) == project.as_ref(),
            Change::FirstLevel { level } => {
                let set = state.bounds.first_level.clone();
                set.unwrap_or_else(|| Level::of(Preset::Normal)) == *level
            }
            Change::RoomTasks { on } => state.tasks == *on,
            Change::RoomFinisher { finisher } => state.finisher == *finisher,
            Change::RoomLeadBegins { allowed } => state.lead_begins == *allowed,
            Change::Level { project, level, .. } => state.level_of(project) == *level,
            Change::Pace {
                project,
                phase,
                rule,
                ..
            } => {
                let held = state.pace_of(project);
                phase.is_none_or(|new| new == held.phase) && rule.is_none_or(|new| new == held.rule)
            }
            Change::Program {
                project, command, ..
            } => state.programs.get(project) == command.as_ref(),
            Change::Plane { address, .. } if address.is_empty() => state.plane.is_none(),
            Change::Plane {
                address,
                workspace,
                account,
            } => {
                state.plane.as_ref() == Some(&(address.clone(), workspace.clone()))
                    && state.account == *account
            }
            Change::Projects { projects } => state.projects == *projects,
            Change::You { person } => state.you == *person,
            Change::RenameRoom { name } => self.room_name().as_ref() == Some(name),
            Change::TimedOver { .. }
            | Change::TimedSeen { .. }
            | Change::Limit { .. }
            | Change::GoOn { .. } => self.is_bound_already(change),
            // The end is new, even if the policy is not.
            Change::Timed { .. }
            // The daemon keeps the one of now.
            | Change::StartModel { .. }
            | Change::Lead { .. }
            | Change::StartLead { .. }
            | Change::MoveAgent { .. }
            | Change::Leave { .. }
            | Change::PlaneKey { .. }
            | Change::Run { .. }
            | Change::ForGuest { .. }
            | Change::Typed { .. } => false,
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
