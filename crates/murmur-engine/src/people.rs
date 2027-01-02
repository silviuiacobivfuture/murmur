//! The Humans in the room, and what each of them decides about.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId, NameError, Named, check_name, is_murmurs};
use murmur_proto::{Event, HumanId};

use crate::{
    Engine, EngineError,
    members::{Moment, with_suffix},
};

/// More than anybody needs in one room.
const MAX_HUMANS: usize = 64;

/// The latest name of each Human. `None` is the owner.
#[derive(Debug, Default)]
pub(crate) struct Names(BTreeMap<Option<HumanId>, (Moment, Label)>);

impl Names {
    pub(crate) fn learn(&mut self, at: Moment, human: Option<HumanId>, name: &Label) {
        if self.0.get(&human).is_none_or(|(held, _)| *held < at) {
            self.0.insert(human, (at, name.clone()));
        }
    }
}

impl Engine {
    /// Whom a machine belongs to. `None` is the owner of the room, and also
    /// the answer for a machine that is not in it.
    pub fn human_of(&self, machine: MachineId) -> Option<HumanId> {
        self.members.human(machine).flatten()
    }

    pub fn human_name(&self, human: Option<HumanId>) -> Option<Label> {
        let (_, name) = self.names.0.get(&human)?;
        let Some(HumanId(MachineId([a, b, ..]))) = human else {
            return Some(name.clone());
        };
        // Nobody may look like somebody else. The owner is always who they say.
        let mut others = self.names.0.iter().filter(|(other, _)| **other != human);
        if others.any(|(_, (_, known))| known == name) {
            return with_suffix(name, a, b);
        }
        Some(name.clone())
    }

    /// By the name that this machine shows for them, which is never that of two.
    pub fn human_named(&self, name: &Label) -> Result<Option<HumanId>, EngineError> {
        let humans = self.humans().into_iter().map(|(human, _)| human);
        let mut found = humans.filter(|human| self.human_name(*human).as_ref() == Some(name));
        found
            .next()
            .ok_or_else(|| EngineError::UnknownHuman(name.clone()))
    }

    /// Whether this machine belongs to the Human who owns the room.
    pub fn is_owners(&self) -> bool {
        self.members.is_owners(self.id())
    }

    /// How often this machine was removed. A removal ends if the machine that made it
    /// was removed before, and then this one is a member again.
    pub fn own_removals(&self) -> u64 {
        self.members.removals_of(self.id()) as u64
    }

    pub fn has_guests(&self) -> bool {
        self.members.has_guests()
    }

    pub fn is_same_human(&self, machine: MachineId) -> bool {
        self.members.same_human(machine, self.id())
    }

    /// Whether a machine is known to belong to somebody else.
    pub fn is_foreign(&self, machine: MachineId) -> bool {
        let known = |machine| self.members.human(machine);
        known(machine)
            .zip(known(self.id()))
            .is_some_and(|(theirs, own)| theirs != own)
    }

    /// Whether this machine is known to be in somebody else's room.
    pub fn is_foreign_room(&self) -> bool {
        self.human_of(self.id()).is_some()
    }

    /// Names a Human. The owner also names those who are invited.
    pub fn name_human(
        &mut self,
        human: Option<HumanId>,
        name: Label,
        now: u64,
    ) -> Result<(), EngineError> {
        if human != self.human_of(self.id()) {
            self.require_owner()?;
        }
        let known = self.names.0.get(&human);
        if known.is_some_and(|(_, known)| *known == name) {
            return Ok(());
        }
        match self.check_human_name(&name) {
            Err(EngineError::TooManyHumans) if known.is_some() => {}
            checked => checked?,
        }
        let replaced = known.map(|((at, ..), _)| *at);
        self.record_over(replaced, Event::HumanNamed { human, name }, now)?;
        Ok(())
    }

    /// Fails if a new Human cannot have this name.
    pub fn check_human_name(&self, name: &Label) -> Result<(), EngineError> {
        let taken: Vec<_> = self
            .names
            .0
            .values()
            .map(|(_, name)| name.clone())
            .collect();
        check_name(Named::Human, name.as_str())?;
        if taken.contains(name) {
            return Err(NameError::taken(Named::Human, name, None, &taken).into());
        }
        if self.names.0.len() >= MAX_HUMANS {
            return Err(EngineError::TooManyHumans);
        }
        Ok(())
    }

    /// Enrols the first machine of a Human who was invited, after it has proved
    /// that it holds the invitation. They admit their further ones themselves.
    pub fn admit_human(
        &mut self,
        human_name: Label,
        machine: MachineId,
        name: Label,
        now: u64,
    ) -> Result<(), EngineError> {
        self.require_owner()?;
        if self.members.contains(machine) {
            return Ok(());
        }
        self.check_human_name(&human_name)?;
        self.transact(now, |engine| {
            let id = HumanId(machine);
            engine.record(Event::MachineOf { machine, human: id }, now)?;
            engine.record(Event::MachineJoined { machine, name }, now)?;
            let human = Some(id);
            engine.record(
                Event::HumanNamed {
                    human,
                    name: human_name,
                },
                now,
            )?;
            Ok(())
        })
    }

    /// Says whose machine this is before it is admitted, as its first entry.
    /// Whoever admits it for somebody else then does not admit it at all, so
    /// that the owner cannot take over a machine they invited.
    pub fn declare(&mut self, human: HumanId, now: u64) -> Result<(), EngineError> {
        let machine = self.id();
        self.record(Event::MachineOf { machine, human }, now)?;
        Ok(())
    }

    /// Says once whose machine this is, so that no other Human can claim it.
    pub fn declare_human(&mut self, now: u64) -> Result<(), EngineError> {
        let machine = self.id();
        match self.human_of(machine) {
            Some(human) if !self.members.has_declared(machine) => {
                self.record(Event::MachineOf { machine, human }, now)?;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Every Human in the room, the owner first, with their machines.
    pub fn humans(&self) -> Vec<(Option<HumanId>, Vec<Label>)> {
        let mut humans: BTreeMap<_, Vec<Label>> = BTreeMap::new();
        for (machine, name) in self.machines() {
            humans.entry(self.human_of(machine)).or_default().push(name);
        }
        // By name, so that every machine shows the same order.
        humans.values_mut().for_each(|machines| machines.sort());
        humans.into_iter().collect()
    }

    /// What of this Human has the name of murmur itself, from before nothing could
    /// get it any more.
    pub fn called_murmur(&self) -> Vec<(Named, String)> {
        let is_murmurs = |name: &Label| is_murmurs(name.as_str());
        let mut found = Vec::new();
        let machines = self.machines().into_iter();
        for (machine, name) in machines.filter(|(id, _)| self.is_same_human(*id)) {
            let agents = match machine == self.id() {
                true => self.agents(),
                false => self.agents_on(machine),
            };
            let agents = agents.into_iter().map(|agent| agent.name);
            for agent in agents.filter(is_murmurs) {
                found.push((Named::Agent, format!("{agent}@{name}")));
            }
            if is_murmurs(&name) {
                found.push((Named::Machine, name.to_string()));
            }
        }
        let own = self.human_name(self.human_of(self.id()));
        let own = own.filter(is_murmurs);
        found.extend(own.map(|name| (Named::Human, name.to_string())));
        found
    }

    /// Removes a Human who was invited, with all of their machines.
    pub fn remove_human(&mut self, name: &Label, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        let mut known = self.names.0.keys().filter(|human| human.is_some());
        let found = known.find(|human| self.human_name(**human).as_ref() == Some(name));
        let human = found.and_then(|human| *human);
        let human = human.ok_or_else(|| EngineError::UnknownHuman(name.clone()))?;
        for (machine, name) in self.machines() {
            if self.human_of(machine) == Some(human) {
                self.remove(&name, now)?;
            }
        }
        Ok(())
    }

    pub(crate) fn require_owner(&self) -> Result<(), EngineError> {
        if self.is_owners() {
            Ok(())
        } else {
            Err(EngineError::OwnerOnly)
        }
    }

    /// Each Human decides about their own machines and agents.
    /// Finds a machine of this Human by its name.
    pub fn own_machine(&self, name: &Label) -> Result<MachineId, EngineError> {
        let machine = self.require_machine(name)?;
        self.require_same_human(machine)?;
        Ok(machine)
    }

    pub(crate) fn require_same_human(&self, machine: MachineId) -> Result<(), EngineError> {
        if self.is_same_human(machine) {
            Ok(())
        } else {
            let name = self.members.name(machine);
            Err(EngineError::NotYours(name.ok_or(EngineError::Internal)?))
        }
    }
}
