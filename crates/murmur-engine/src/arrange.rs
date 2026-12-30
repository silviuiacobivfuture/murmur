//! What the Human arranged for all of their machines: the name of the room,
//! which conversations the lists leave out, and what they said about a new
//! version. For each, the latest word counts.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId, Recipient, Timestamp};
use murmur_proto::{AgentRef, Event, RemovedTalk, Talk, UpdateAnswer};

use crate::{Engine, EngineError, members::Moment, versions::MAX_VERSION};

/// Versions that the Human can have said something about.
const MAX_UPDATES: usize = 50;

#[derive(Debug, Default)]
pub(crate) struct Arranged {
    room: Option<(Moment, Label)>,
    talks: BTreeMap<Talk, (Moment, bool)>,
    /// By version. Each keeps its answer when there is a newer one.
    updates: BTreeMap<String, (Moment, UpdateAnswer)>,
}

fn is_later(at: Moment, held: Option<Moment>) -> bool {
    held.is_none_or(|held| held < at)
}

impl Arranged {
    /// `is_own`: by a machine of this Human. `is_owners`: by one of the Human who
    /// owns the room.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, is_owners: bool) {
        match event {
            Event::RoomRenamed { name }
                if is_owners && is_later(at, self.room.as_ref().map(|held| held.0)) =>
            {
                self.room = Some((at, name.clone()));
            }
            Event::ConversationRemoved { with, removed }
                if is_own && is_later(at, self.talks.get(with).map(|held| held.0)) =>
            {
                self.talks.insert(with.clone(), (at, *removed));
            }
            Event::UpdateAnswered { version, answer }
                if is_own
                    && version.len() <= MAX_VERSION
                    && is_later(at, self.updates.get(version).map(|held| held.0)) =>
            {
                self.updates.insert(version.clone(), (at, *answer));
                if self.updates.len() > MAX_UPDATES {
                    let oldest = self.updates.iter().min_by_key(|(_, held)| held.0);
                    let oldest = oldest.map(|(version, _)| version.clone());
                    oldest.and_then(|version| self.updates.remove(&version));
                }
            }
            _ => {}
        }
    }
}

impl Engine {
    /// The name that the owner gave the room since it was created. `None` if it
    /// still has its first one, which the engine does not know.
    pub fn room_name(&self) -> Option<Label> {
        self.arranged.room.as_ref().map(|(_, name)| name.clone())
    }

    /// Whether another room of this machine has the name is for the caller to
    /// check.
    pub fn rename_room(&mut self, name: Label, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        if self.room_name().as_ref() == Some(&name) {
            return Ok(());
        }
        let replaced = self.arranged.room.as_ref().map(|(at, _)| at.0);
        self.record_over(replaced, Event::RoomRenamed { name }, now)?;
        Ok(())
    }

    /// Leaves a conversation out of the lists on all machines of this Human,
    /// until it has a newer message. The agent may be gone already.
    pub fn remove_conversation(
        &mut self,
        with: &Recipient,
        removed: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let with = match with {
            Recipient::Group(group) => Talk::Group(group.clone()),
            Recipient::Agent(address) => Talk::Agent(AgentRef {
                machine: self.require_machine(&address.machine)?,
                agent: address.agent.clone(),
            }),
        };
        let held = self.arranged.talks.get(&with);
        if !removed && held.is_none_or(|(_, removed)| !removed) {
            return Ok(());
        }
        let replaced = held.map(|(at, _)| at.0);
        let event = Event::ConversationRemoved { with, removed };
        self.record_over(replaced, event, now)?;
        Ok(())
    }

    /// Those that were removed and not taken back. One with a message later than
    /// `at` is shown all the same.
    pub fn removed_conversations(&self) -> Vec<RemovedTalk> {
        let removed = self.arranged.talks.iter().filter(|(_, held)| held.1);
        removed
            .filter_map(|(with, (at, _))| {
                let with = match with {
                    Talk::Group(group) => Recipient::Group(group.clone()),
                    Talk::Agent(AgentRef { machine, agent }) => Recipient::Agent(Address {
                        agent: agent.clone(),
                        machine: self.name_of(*machine)?,
                    }),
                };
                Some(RemovedTalk { with, at: at.0 })
            })
            .collect()
    }

    fn name_of(&self, machine: MachineId) -> Option<Label> {
        self.members.name(machine)
    }

    /// For all machines of this Human.
    pub fn answer_update(
        &mut self,
        version: String,
        answer: UpdateAnswer,
        now: u64,
    ) -> Result<(), EngineError> {
        let replaced = self.last_update_answer().map(|(_, (at, _))| at.0);
        let event = Event::UpdateAnswered { version, answer };
        self.record_over(replaced, event, now)?;
        Ok(())
    }

    /// What the Human said last about a new version, and when.
    pub fn update_answer(&self) -> Option<(&str, UpdateAnswer, Timestamp)> {
        let (version, (at, answer)) = self.last_update_answer()?;
        Some((version, *answer, at.0))
    }

    /// What the Human said about this version, and when.
    pub fn update_answer_to(&self, version: &str) -> Option<(UpdateAnswer, Timestamp)> {
        let (at, answer) = self.arranged.updates.get(version)?;
        Some((*answer, at.0))
    }

    fn last_update_answer(&self) -> Option<(&String, &(Moment, UpdateAnswer))> {
        self.arranged.updates.iter().max_by_key(|(_, held)| held.0)
    }
}
