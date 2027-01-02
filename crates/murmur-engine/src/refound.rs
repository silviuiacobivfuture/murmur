//! A room that goes on from a backup when none of its machines is left.
//!
//! No key of a machine is in a backup, so nobody can write in the name of one that was
//! lost. A new machine with a key of its own founds the room again: same ID, same log, but
//! it is the root of trust now. It admits the founder of before, so the whole chain of
//! admissions and removals in the old log counts as it did. Then it removes every machine
//! that was still there, after the last entry that the backup has of it. So what they
//! wrote stays, and what they write later counts nowhere.
//!
//! Only a machine that joins through this one takes it as the founder. One that is left
//! from before never heard of it, and does not connect. The two rooms cannot mix.

use std::path::Path;

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{
    AgentRef, AgentRoles, Author, Change, ContextOf, Event, ProjectRef, RoomPatch, WorkRole,
};
use murmur_store::Snapshot;
use serde::{Deserialize, Serialize};

use crate::{Engine, EngineError};

/// What a backup says about who was in a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Former {
    pub founder: MachineId,
    pub founder_name: Option<Label>,
    /// The machine that made the backup.
    pub machine: MachineId,
    /// Those that were not removed, by name.
    pub present: Vec<(MachineId, Label)>,
    pub lead: Option<Address>,
}

/// An agent that does not come back by itself, since its folder is not on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftBehind {
    pub agent: Label,
    pub folder: String,
}

/// What was said about the agents of the machine that made the backup. In the log it
/// belongs to that machine, so it is said again about the same agents on this one.
#[derive(Debug, Default)]
pub struct Said {
    roles: Vec<(Label, Vec<WorkRole>)>,
    work: Vec<(Label, ProjectRef)>,
    texts: Vec<(Label, String)>,
    /// Those for whom the approval setting of the room counts.
    counts: Vec<Label>,
}

impl Engine {
    /// Who is in the room, and all that is stored of it, both from the same moment.
    pub fn for_backup(&self) -> Result<(Former, Snapshot), EngineError> {
        let founder = self.room.founder;
        let former = Former {
            founder,
            founder_name: self.members.name(founder),
            machine: self.id(),
            present: self.machines(),
            lead: self.lead(),
        };
        Ok((former, self.store.snapshot()?))
    }

    /// The first entries of this machine in a room from a backup. The store has the log of
    /// before, and this machine is the founder in `RoomId`.
    pub fn refound(&mut self, name: Label, former: &Former, now: u64) -> Result<Said, EngineError> {
        let machine = self.id();
        if self.versions.seen(machine) != 0 || former.present.iter().any(|(id, _)| *id == machine) {
            return Err(EngineError::Internal);
        }
        // What others asked the machine of before to do is over.
        self.transact(now, |engine| engine.carry_out(Vec::new(), now))?;
        let said = self.transact(now, |engine| {
            engine.record(Event::MachineJoined { machine, name }, now)?;
            let root = former.founder_name.clone();
            let root = root.or_else(|| former.present.first().map(|(_, name)| name.clone()));
            engine.record(
                Event::MachineJoined {
                    machine: former.founder,
                    name: root.ok_or(EngineError::Internal)?,
                },
                now,
            )?;
            // From here on the old log counts.
            engine.refresh(now)?;
            let said = engine.said_about(former.machine);
            for (gone, _) in &former.present {
                let last = engine.versions.seen(*gone);
                engine.record(
                    Event::MachineRemoved {
                        machine: *gone,
                        last,
                    },
                    now,
                )?;
            }
            engine.refresh(now)?;
            if let Some(net) = engine.room_net().cloned() {
                engine.register(net, machine, true, now)?;
            }
            Ok(said)
        })?;
        match self.machines().as_slice() {
            [(only, _)] if *only == machine => Ok(said),
            _ => Err(EngineError::Internal),
        }
    }

    /// Keeps the agents whose folder is here, and makes the lead one again if it is among
    /// them. Returns the others.
    pub fn keep_agents(
        &mut self,
        (former, said): (&Former, Said),
        is_here: impl Fn(&Path) -> bool,
        now: u64,
    ) -> Result<Vec<LeftBehind>, EngineError> {
        let gone = self.transact(now, |engine| {
            let gone = engine
                .agents
                .keep_those(|folder| is_here(Path::new(folder)));
            engine.save_agents()?;
            Ok(gone)
        })?;
        self.say_again(said, now);
        let lead = former.lead.as_ref().filter(|lead| {
            let own = former.present.iter().find(|(id, _)| *id == former.machine);
            own.is_some_and(|(_, name)| *name == lead.machine)
        });
        if let Some(lead) = lead.filter(|lead| self.agents.has(&lead.agent))
            && let Some(machine) = self.members.name(self.id())
        {
            let agent = lead.agent.clone();
            self.set_lead(&Address { agent, machine }, now)?;
        }
        Ok(gone
            .into_iter()
            .map(|(agent, folder)| LeftBehind { agent, folder })
            .collect())
    }

    fn said_about(&self, machine: MachineId) -> Said {
        let state = self.room_state();
        let its = |one: &&AgentRef| one.machine == machine;
        let roles = state.roles.iter().filter(|(one, _)| its(one));
        let work = state.work.iter().filter(|(one, _)| its(one));
        let texts = state.texts.iter().filter(|(one, _)| its(one));
        let named = state.in_force().into_iter().flat_map(|last| &last.named);
        Said {
            roles: roles.map(|(a, it)| (a.agent.clone(), it.clone())).collect(),
            work: work.map(|(a, it)| (a.agent.clone(), it.clone())).collect(),
            texts: texts
                .map(|(a, it)| (a.agent.clone(), it.text.clone()))
                .collect(),
            counts: named.filter(its).map(|one| one.agent.clone()).collect(),
        }
    }

    /// What does not count any more, such as a project that left the room, is left out.
    /// That must not hold up the rest.
    fn say_again(&mut self, said: Said, now: u64) {
        let machine = self.id();
        let here = |agent: Label| AgentRef { machine, agent };
        let has = |engine: &Self, agent: &Label| engine.agents.has(agent);
        for (agent, roles) in said.roles {
            if has(self, &agent) {
                let agent = here(agent);
                let patch = RoomPatch {
                    roles: vec![AgentRoles { agent, roles }],
                    ..RoomPatch::default()
                };
                let _ = self.set_room(Author::Human, patch, now);
            }
        }
        let work = said.work.into_iter().map(|(agent, project)| {
            let project = Some(project);
            (
                agent.clone(),
                Change::Work {
                    agent: here(agent),
                    project,
                },
            )
        });
        let counts = said.counts.into_iter().map(|agent| {
            let settings = Vec::new();
            (
                agent.clone(),
                Change::Include {
                    agent: here(agent),
                    settings,
                },
            )
        });
        for (agent, change) in work.chain(counts) {
            if has(self, &agent) {
                let _ = self.make_change(Author::Human, change, now);
            }
        }
        for (agent, text) in said.texts {
            if has(self, &agent)
                && let Some(machine) = self.members.name(machine)
            {
                let of = ContextOf::Agent(Address { agent, machine });
                let _ = self.set_context(Author::Human, of, text, None, now);
            }
        }
    }
}
