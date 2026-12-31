//! The texts that tell agents how to work: writing them, their versions, and what an
//! agent gets of them. The one of a room is its rules, in `room_state`. That of an agent
//! is there too, since both follow the order of the log.
//!
//! The text for all agents is in the log of every room of the Human. Each version says
//! itself when it was written, so its copies are the same everywhere, and `spread` of
//! the daemon carries them from room to room.

mod global;
mod read;
pub(crate) mod text;
mod wishes;

use std::collections::BTreeMap;

use murmur_core::{Address, MachineId};
use murmur_proto::{
    AgentRef, Author, ContextEntry, ContextEvent, ContextInfo, ContextOf, ContextRefused,
    ContextVersion, EntryId, Event, KEPT_CONTEXTS, MAX_CONTEXT, MAX_RULES, Packed, RoomPatch,
    check_context,
};

use self::{
    text::{Text, global_id},
    wishes::Wishes,
};
use crate::{Engine, EngineError, members::Moment, room_log::Step};

#[derive(Debug, Default)]
pub(crate) struct Contexts {
    /// The versions of the text for all agents, by when each was written.
    global: BTreeMap<(u64, String), ContextEntry>,
    wishes: Wishes,
}

impl Contexts {
    fn learn_global(&mut self, entry: ContextEntry) {
        self.global.insert((entry.at, global_id(&entry)), entry);
        while self.global.len() > KEPT_CONTEXTS {
            self.global.pop_first();
        }
    }

    fn now(&self) -> Option<(&str, &ContextEntry)> {
        let ((_, id), entry) = self.global.last_key_value()?;
        Some((id, entry))
    }
}

fn is_valid(entry: &ContextEntry) -> bool {
    check_context(&entry.text).is_ok()
}

impl Engine {
    pub(crate) fn learn_context(&mut self, at: Moment, received: u64, event: &ContextEvent) {
        let (_, author, _) = at;
        let step = match event {
            ContextEvent::Set(entry) if self.is_own_word(author) => {
                let Some(entry) = entry.read().ok().filter(is_valid) else {
                    return;
                };
                match entry.agent.clone() {
                    None => return self.contexts.learn_global(entry),
                    Some(agent) if self.is_own_word(agent.machine) => {
                        Step::Context { agent, entry }
                    }
                    Some(_) => return,
                }
            }
            ContextEvent::Shown { agent, text } if self.may_shape_agent(author, agent) => {
                Step::Shown {
                    agent: agent.clone(),
                    text: text.clone().filter(|text| check_context(text).is_ok()),
                }
            }
            ContextEvent::Set(_) | ContextEvent::Shown { .. } => return,
            ContextEvent::Wished { .. } | ContextEvent::Answered { .. } => {
                return self.contexts.wishes.learn(at, received, event);
            }
        };
        self.room_log.learn(at, received, step);
    }

    fn may_shape_agent(&mut self, author: MachineId, agent: &AgentRef) -> bool {
        self.note_unsure(author);
        self.note_unsure(agent.machine);
        self.members.same_human(author, agent.machine)
    }

    /// Whether the Human of `reader` may see an entry of another Human about a text.
    pub(crate) fn may_see_context(&self, event: &ContextEvent, reader: MachineId) -> bool {
        match event {
            ContextEvent::Set(_) => false,
            ContextEvent::Shown { .. } => true,
            ContextEvent::Wished { of, .. } => match of {
                ContextOf::Agent(agent) => self.members.same_human(agent.machine, reader),
                ContextOf::Global | ContextOf::Room => false,
            },
            ContextEvent::Answered { to, .. } => self.members.same_human(*to, reader),
        }
    }

    /// Which text is meant, as entries hold it.
    pub(crate) fn meant_text(&self, of: ContextOf) -> Result<ContextOf<AgentRef>, EngineError> {
        of.map(|address: Address| {
            self.require_agent(&address)?;
            Ok(AgentRef {
                machine: self.require_machine(&address.machine)?,
                agent: address.agent,
            })
        })
    }

    pub(crate) fn named_text(&self, of: &ContextOf<AgentRef>) -> Option<ContextOf> {
        let present = |agent: AgentRef| {
            let state = self.room_state();
            let agent = state.new_name(&agent).unwrap_or(agent);
            self.address_of(&agent).ok_or(())
        };
        of.clone().map(present).ok()
    }

    /// Whether the text of an agent is this Human's to write.
    pub(crate) fn require_own_text(&self, of: &ContextOf<AgentRef>) -> Result<(), EngineError> {
        match of {
            ContextOf::Global => Ok(()),
            ContextOf::Room if self.is_owners() => Ok(()),
            ContextOf::Room => Err(murmur_proto::Refused::NotRoomOwner.into()),
            ContextOf::Agent(agent) if self.is_same_human(agent.machine) => Ok(()),
            ContextOf::Agent(agent) => {
                let human = self.human_name(self.human_of(agent.machine));
                let human = human.map_or("another Human".into(), Into::into);
                Err(ContextRefused::NotYours(human).into())
            }
        }
    }

    fn versions_of(&self, text: &Text) -> Vec<ContextVersion> {
        let name = |by: &text::By| self.members.name(by.1);
        let version = |one: &text::Version| ContextVersion {
            id: one.id.clone(),
            text: one.text.clone(),
            by: one.by.0.clone(),
            machine: name(&one.by),
            at: one.by.2,
            from: one.from.clone(),
            unseen: one.unseen,
        };
        let mut all: Vec<_> = text.versions.iter().rev().map(version).collect();
        // Several teams of 0.4 have one text together, which nobody wrote like that.
        if let (true, Some(by)) = (all.is_empty(), &text.by) {
            all.push(ContextVersion {
                id: String::new(),
                text: text.text.clone(),
                by: by.0.clone(),
                machine: name(by),
                at: by.2,
                from: None,
                unseen: false,
            });
        }
        all
    }

    /// The newest first.
    pub(crate) fn text_versions(&self, of: &ContextOf<AgentRef>) -> Vec<ContextVersion> {
        let state = self.room_state();
        match of {
            ContextOf::Global => self.global_versions(),
            ContextOf::Room => self.versions_of(&state.rules),
            ContextOf::Agent(agent) => {
                let text = state.texts.get(agent);
                text.map_or(Vec::new(), |text| self.versions_of(text))
            }
        }
    }

    /// A text with its versions. Of an agent of another Human only what they share.
    pub fn context(&self, of: ContextOf) -> Result<ContextInfo, EngineError> {
        let meant = self.meant_text(of.clone())?;
        let may_write = self.require_own_text(&meant).is_ok();
        let state = self.room_state();
        let shown = match &meant {
            ContextOf::Agent(agent) => state.shown.get(agent),
            ContextOf::Global | ContextOf::Room => None,
        };
        let is_open = may_write || matches!(meant, ContextOf::Room);
        let versions = match (is_open, shown) {
            (true, _) => self.text_versions(&meant),
            (false, None) => Vec::new(),
            (false, Some(text)) => vec![ContextVersion {
                id: String::new(),
                text: text.clone(),
                by: Author::Human,
                machine: None,
                at: 0,
                from: None,
                unseen: false,
            }],
        };
        Ok(ContextInfo {
            most: match meant {
                ContextOf::Room => MAX_RULES,
                ContextOf::Global | ContextOf::Agent(_) => MAX_CONTEXT,
            },
            of,
            versions,
            may_write,
            shared: shown.is_some(),
            subagents: self.subagents_read(),
            notes: Vec::new(),
        })
    }

    /// Writes a text. What an agent writes only becomes a proposal, whose ID this
    /// returns. `over`: the version that the writer saw.
    pub fn set_context(
        &mut self,
        by: Author,
        of: ContextOf,
        text: String,
        over: Option<String>,
        now: u64,
    ) -> Result<Option<EntryId>, EngineError> {
        let of = self.meant_text(of)?;
        if let Author::Agent(_) = by {
            let wish = murmur_proto::ContextWish {
                way: murmur_proto::ContextWay::Replace,
                text,
                why: String::new(),
            };
            return self.wish(by, of, wish, now).map(Some);
        }
        self.write_text(by, of, text, over, None, now)?;
        Ok(None)
    }

    /// The one place that writes them, for a Human.
    fn write_text(
        &mut self,
        by: Author,
        of: ContextOf<AgentRef>,
        text: String,
        over: Option<String>,
        from: Option<String>,
        now: u64,
    ) -> Result<(), EngineError> {
        self.require_own_text(&of)?;
        check_context(&text)?;
        let versions = self.text_versions(&of);
        let (held, id) = versions
            .first()
            .map_or(("", ""), |one| (&one.text, &one.id));
        if over.as_deref().is_some_and(|over| over != id) {
            return Err(ContextRefused::Changed.into());
        }
        if text == held {
            return Ok(());
        }
        // The next one needs to know what this one replaced on purpose.
        let over = Some(id.to_owned());
        match of {
            ContextOf::Global => {
                let subagents = self.subagents_read();
                self.write_global(by, text, over, from, subagents, now)
            }
            ContextOf::Room => {
                let patch = RoomPatch {
                    rules: Some(text),
                    over,
                    from,
                    ..RoomPatch::default()
                };
                self.set_room(by, patch, now).map(|_| ())
            }
            ContextOf::Agent(agent) => {
                let is_shown = self.room_state().shown.contains_key(&agent);
                let entry = ContextEntry {
                    agent: Some(agent.clone()),
                    text: text.clone(),
                    by,
                    machine: self.own_name()?,
                    at: now,
                    over,
                    from,
                    subagents: false,
                };
                self.transact(now, |engine| {
                    let entry = Packed::new(&entry).map_err(|_| EngineError::Internal)?;
                    let event = Event::Context(ContextEvent::Set(entry));
                    engine.record_for_room(event, now)?;
                    match is_shown {
                        true => engine.record_shown(agent, Some(text), now),
                        false => Ok(()),
                    }
                })
            }
        }
    }

    /// Writes an older version again, as a new one. `None` takes the one before.
    pub fn put_context_back(
        &mut self,
        by: Author,
        of: ContextOf,
        version: Option<&str>,
        now: u64,
    ) -> Result<(), EngineError> {
        let of = self.meant_text(of)?;
        self.require_own_text(&of)?;
        let versions = self.text_versions(&of);
        let held = versions.first().map_or("", |held| held.text.as_str());
        let mut older = versions.iter().skip(1);
        let found = match version {
            Some(id) => versions.iter().find(|one| one.id == id),
            // A change of a setting has the same text again.
            None => older.find(|one| one.text != held),
        };
        // Before the first version there was none.
        let text = match (found, version) {
            (Some(found), _) => found.text.clone(),
            (None, None) if !held.is_empty() && versions.len() < KEPT_CONTEXTS => String::new(),
            _ => return Err(ContextRefused::NoVersion.into()),
        };
        self.write_text(by, of, text, None, None, now)
    }

    /// Whether the other Humans of the room can read the text of an agent.
    pub fn share_context(
        &mut self,
        agent: Address,
        shared: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let of = self.meant_text(ContextOf::Agent(agent))?;
        self.require_own_text(&of)?;
        let ContextOf::Agent(agent) = of else {
            return Err(EngineError::Internal);
        };
        let state = self.room_state();
        if state.shown.contains_key(&agent) == shared {
            return Ok(());
        }
        let text = state.texts.get(&agent).map(|text| text.text.clone());
        let text = shared.then(|| text.unwrap_or_default());
        self.record_shown(agent, text, now)
    }

    fn record_shown(
        &mut self,
        agent: AgentRef,
        text: Option<String>,
        now: u64,
    ) -> Result<(), EngineError> {
        let event = Event::Context(ContextEvent::Shown { agent, text });
        self.record_for_room(event, now)?;
        Ok(())
    }
}
