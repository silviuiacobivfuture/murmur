//! How the room works: what it is for, what each agent does in it, and in which project.
//! The projects of a room are those that its agents have.

use murmur_core::{Address, EVERYBODY, Label, MachineId};
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, ContextOf, ContextRefused, ContextWay, ContextWish,
    EntryId, Event, Lack, Level, Packed, PlaneId, Preset, ProjectInfo, ProjectRef, Refused,
    RoomBrief, RoomPatch, RoomSettings, TaskState, Work, WorkRole, Written, group_of,
};

use crate::{
    Engine, EngineError,
    room_state::{State, Text},
};

impl Engine {
    pub(crate) fn room_state(&self) -> &State {
        self.room_log.state()
    }

    pub(crate) fn address_of(&self, agent: &AgentRef) -> Option<Address> {
        Some(Address {
            agent: agent.agent.clone(),
            machine: self.members.name(agent.machine)?,
        })
    }

    /// Every agent of the room that is known here, whether its machine is there or not.
    pub(crate) fn all_agents(&self) -> Vec<AgentRef> {
        let of = |machine: MachineId| {
            let known = match machine == self.id() {
                true => self.agents(),
                // As long as it was not heard since the start, the log says who was there.
                false if !self.remote_agents.contains_key(&machine) => {
                    return self.room_state().agents_on(machine);
                }
                false => self.agents_on(machine),
            };
            let known = known.into_iter().map(|info| AgentRef {
                machine,
                agent: info.name,
            });
            known.collect()
        };
        let machines = self.machines().into_iter();
        machines.flat_map(|(machine, _)| of(machine)).collect()
    }

    /// Those that this Human decides about. Only they get tasks and projects.
    pub(crate) fn own_agents(&self) -> Vec<AgentRef> {
        let mut agents = self.all_agents();
        agents.retain(|one| self.is_same_human(one.machine));
        agents
    }

    pub(crate) fn roles_of(&self, agent: &AgentRef) -> Vec<WorkRole> {
        let leads = self.lead_ref().as_ref() == Some(agent);
        self.room_state().roles_of(agent, leads)
    }

    pub(crate) fn project_of(&self, agent: &AgentRef) -> Option<&ProjectRef> {
        self.room_state().work.get(agent)
    }

    /// Those of agents that are there, and those that the Human chose, by key.
    pub(crate) fn projects(&self) -> Vec<ProjectRef> {
        let agents = self.own_agents();
        let mut all: Vec<_> = agents
            .iter()
            .filter_map(|agent| self.project_of(agent).cloned())
            .chain(self.room_state().projects.iter().cloned())
            .collect();
        all.sort_by(|a, b| (&a.key, &a.id).cmp(&(&b.key, &b.id)));
        all.dedup_by(|a, b| a.id == b.id);
        all
    }

    /// What the room is not ready without. Agents that are away count as there.
    pub fn lacks(&self) -> Vec<Lack> {
        let lead = self.lead_ref();
        let has_lead = lead.as_ref().is_some_and(|lead| {
            let address = self.address_of(lead);
            address.is_some_and(|address| self.require_agent(&address).is_ok())
        });
        let has_worker = self.own_agents().iter().any(|agent| {
            lead.as_ref() != Some(agent) && self.roles_of(agent).contains(&WorkRole::Worker)
        });
        let lacks = [(has_lead, Lack::Lead), (has_worker, Lack::Worker)];
        let missing = lacks.into_iter().filter(|(is_there, _)| !is_there);
        missing.map(|(_, lack)| lack).collect()
    }

    /// A text for display.
    pub(crate) fn as_written(&self, text: &Text) -> Written {
        let by = text.by.clone();
        Written {
            text: text.text.clone(),
            machine: by.as_ref().and_then(|(_, id, _)| self.members.name(*id)),
            at: by.as_ref().map_or(0, |(.., at)| *at),
            by: by.map(|(by, ..)| by),
            before: text.before.clone(),
        }
    }

    /// How the room works in short, for a list of rooms.
    pub fn brief(&self) -> RoomBrief {
        let state = self.room_state();
        RoomBrief {
            lead: self.lead(),
            approval: state.present(),
            tasks: state.tasks,
            net: self.room_net().and_then(|id| self.net_name(id)),
        }
    }

    /// All about how the room works, for display.
    pub fn room_settings(&self) -> RoomSettings {
        let state = self.room_state();
        let mut agents: Vec<_> = self
            .own_agents()
            .iter()
            .filter_map(|one| {
                Some(Work {
                    agent: self.address_of(one)?,
                    roles: self.roles_of(one),
                    project: self.project_of(one).map(|project| project.key.clone()),
                    counts: state.counts(one),
                })
            })
            .collect();
        agents.sort_by(|a, b| {
            (&a.agent.agent, &a.agent.machine).cmp(&(&b.agent.agent, &b.agent.machine))
        });
        let lack = |project: &PlaneId| {
            let lack = self.board.plane_lack(project);
            lack.map_or_else(Default::default, |one| {
                (one.states.clone(), one.off.clone())
            })
        };
        let projects = self
            .projects()
            .into_iter()
            .map(|project| (lack(&project.id), project));
        let projects = projects.map(|((missing, off), project)| ProjectInfo {
            missing,
            off,
            name: project.key.clone(),
            key: project.key,
            review: project.review.map(|state| state.0),
            level: state.level_of(&project.id),
            program: state.programs.get(&project.id).cloned(),
            id: project.id,
            open: 0,
        });
        RoomSettings {
            purpose: self.as_written(&state.purpose),
            done: self.as_written(&state.done),
            rules: self.as_written(&state.rules),
            language: state.language,
            approval: state.present(),
            agents,
            tasks: state.tasks,
            projects: projects.collect(),
            finisher: state.finisher,
            lead_begins: state.lead_begins,
            lacks: self.lacks(),
            paces: self.paces(),
            limits: self.limits(),
            timed: self.rules(),
        }
    }

    /// Changes the texts of the room and the roles of its agents. New rules by an agent
    /// only become a proposal, whose ID this returns.
    pub fn set_room(
        &mut self,
        by: Author,
        mut patch: RoomPatch,
        now: u64,
    ) -> Result<Option<EntryId>, EngineError> {
        self.require_author(&by)?;
        if !self.is_owners() {
            return Err(Refused::NotRoomOwner.into());
        }
        patch.check()?;
        for one in &patch.roles {
            self.require_own(&one.agent)?;
        }
        let held = &self.room_state().rules;
        if patch.over.as_deref().is_some_and(|over| over != held.id()) {
            return Err(ContextRefused::Changed.into());
        }
        let by_agent = matches!(by, Author::Agent(_));
        let rules = patch.rules.take_if(|new| by_agent && *new != held.text);
        self.transact(now, |engine| {
            if !engine.is_same_room(&patch) {
                let by = by.clone();
                let patch = Packed::new(&patch).map_err(|_| EngineError::Internal)?;
                engine.record_for_room(Event::RoomSet { by, patch }, now)?;
            }
            let Some(text) = rules else {
                return Ok(None);
            };
            let wish = ContextWish {
                way: ContextWay::Replace,
                text,
                why: String::new(),
            };
            engine.wish(by, ContextOf::Room, wish, now).map(Some)
        })
    }

    /// What a team of 0.4 said about an agent ends with a new setting for it. An
    /// entry about the room comes first, since then teams count no longer.
    pub(crate) fn leave_teams(&mut self, change: &Change, now: u64) -> Result<(), EngineError> {
        let (Change::Approval {
            of: ApprovalOf::Agent(agent),
            ..
        }
        | Change::Timed {
            of: ApprovalOf::Agent(agent),
            ..
        }) = change
        else {
            return Ok(());
        };
        if self.room_state().kept.contains_key(agent) {
            let by = Author::Human;
            let patch = Packed::new(&RoomPatch::<AgentRef>::default());
            let patch = patch.map_err(|_| EngineError::Internal)?;
            self.record_for_room(Event::RoomSet { by, patch }, now)?;
        }
        Ok(())
    }

    /// How murmur checks projects that come into the room.
    pub(crate) fn first_level(&self) -> Level {
        let set = self.room_state().bounds.first_level.clone();
        set.unwrap_or_else(|| Level::of(Preset::Normal))
    }

    /// How murmur checks a project that nobody had here before this change. `None` if
    /// it brings none.
    pub(crate) fn new_project(&self, change: &Change) -> Option<Change> {
        let Change::Work { project, .. } = change else {
            return None;
        };
        let project = project.as_ref()?;
        let is_new = self.room_state().is_new_project(&project.id);
        is_new.then(|| Change::Level {
            project: project.id.clone(),
            key: project.key.clone(),
            level: self.first_level(),
            first: true,
        })
    }

    /// Writes it down, since projects from before the levels have no such entry.
    pub(crate) fn begin_level(
        &mut self,
        first: Option<Change>,
        now: u64,
    ) -> Result<(), EngineError> {
        let Some(first) = first else {
            return Ok(());
        };
        let id = self.record_ask(Author::Human, String::new(), &first, now)?;
        self.record_answer(id, true, Vec::new(), now)
    }

    fn is_same_room(&self, patch: &RoomPatch) -> bool {
        let state = self.room_state();
        let texts = [
            (&state.purpose, &patch.purpose),
            (&state.done, &patch.done),
            (&state.rules, &patch.rules),
        ];
        let is_same = |(held, new): (&Text, &Option<String>)| {
            new.as_ref().is_none_or(|new| *new == held.text)
        };
        texts.into_iter().all(is_same)
            && patch.language.is_none_or(|new| new == state.language)
            && patch.roles.iter().all(|one| {
                let mut new = one.roles.clone();
                new.sort_unstable();
                new.dedup();
                // Said once, it stays also when another agent leads.
                state.roles.get(&one.agent) == Some(&new)
            })
    }

    /// An agent keeps its project as long as it has a task there that is not over.
    /// While tasks are off nobody could end one, so then it does not hold the agent.
    pub(crate) fn require_free(&self, agent: &AgentRef) -> Result<(), EngineError> {
        let address = self.address_of(agent);
        let tasks = self.open_tasks();
        let held = tasks.iter().find(|(task, _)| {
            task.info.worker == address
                && matches!(task.info.state, TaskState::InWork | TaskState::Review)
        });
        match held.filter(|_| address.is_some()) {
            Some((task, _)) => Err(Refused::ProjectInUse(task.info.key.clone()).into()),
            None => Ok(()),
        }
    }

    /// Whom a message to a group is for: everybody, or those of a project.
    pub(crate) fn members_of(&self, group: &Label) -> Vec<AgentRef> {
        if group.as_str() == EVERYBODY {
            return self.all_agents();
        }
        let mut agents = self.own_agents();
        agents.retain(|one| {
            let project = self.project_of(one);
            project.is_some_and(|project| group_of(&project.key) == group.as_str())
        });
        agents
    }

    /// Records something about the room as later than all that this Human did there.
    pub(crate) fn record_for_room(
        &mut self,
        event: Event,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let last = self.room_log.last(|id| self.is_same_human(id));
        self.record_over(last, event, now)
    }
}
