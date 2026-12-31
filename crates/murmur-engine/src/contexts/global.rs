//! The text for all agents of a Human. It is in the log of each of their rooms.

use murmur_proto::{
    Author, ContextEntry, ContextEvent, ContextRefused, ContextVersion, Event, KEPT_CONTEXTS,
    Packed,
};

use super::{
    is_valid,
    text::{global_id, is_unseen},
};
use crate::{Engine, EngineError};

impl Engine {
    pub(super) fn global_versions(&self) -> Vec<ContextVersion> {
        let mut before = "";
        let mut all: Vec<_> = Vec::new();
        for ((at, id), entry) in &self.contexts.global {
            all.push(ContextVersion {
                id: id.clone(),
                text: entry.text.clone(),
                by: entry.by.clone(),
                machine: Some(entry.machine.clone()),
                at: *at,
                from: entry.from.clone(),
                unseen: is_unseen(before, entry.over.as_deref()),
            });
            before = id;
        }
        // The oldest one here had others before it that are gone.
        if let Some(oldest) = all.first_mut() {
            oldest.unseen = false;
        }
        all.reverse();
        all
    }

    /// Whether subagents get the texts too.
    pub fn subagents_read(&self) -> bool {
        self.contexts.now().is_some_and(|(_, now)| now.subagents)
    }

    pub(super) fn write_global(
        &mut self,
        by: Author,
        text: String,
        over: Option<String>,
        from: Option<String>,
        subagents: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let held = self.contexts.now().map(|(_, held)| held);
        if by != Author::Human && held.is_some_and(|held| held.by == Author::Human) {
            return Err(ContextRefused::Unproven.into());
        }
        let entry = ContextEntry {
            agent: None,
            text,
            by,
            machine: self.own_name()?,
            // Later than what it replaces, whatever the clock says.
            at: held.map_or(now, |held| now.max(held.at.saturating_add(1))),
            over,
            from,
            subagents,
        };
        self.record_global(&entry, now)
    }

    pub(super) fn record_global(
        &mut self,
        entry: &ContextEntry,
        now: u64,
    ) -> Result<(), EngineError> {
        let entry = Packed::new(entry).map_err(|_| EngineError::Internal)?;
        self.record(Event::Context(ContextEvent::Set(entry)), now)?;
        Ok(())
    }

    /// The versions of the text for all agents that this room knows.
    pub fn global_context(&self) -> Vec<ContextEntry> {
        self.contexts.global.values().cloned().collect()
    }

    /// Whether `take_global_context` would add something.
    pub fn lacks_global_context(&self, entries: &[ContextEntry]) -> bool {
        !self.new_of(entries).is_empty()
    }

    fn new_of(&self, entries: &[ContextEntry]) -> Vec<ContextEntry> {
        let held = &self.contexts.global;
        let is_full = held.len() >= KEPT_CONTEXTS;
        let oldest = held.first_key_value().map(|(key, _)| key.clone());
        let is_new = |entry: &&ContextEntry| {
            let key = (entry.at, global_id(entry));
            let is_kept = !is_full || oldest.as_ref().is_none_or(|oldest| key > *oldest);
            entry.agent.is_none() && is_valid(entry) && is_kept && !held.contains_key(&key)
        };
        entries.iter().filter(is_new).cloned().collect()
    }

    /// Takes over versions that were written in another room of this Human. Returns
    /// whether any was new here. Those that are too old to be kept are left out.
    pub fn take_global_context(
        &mut self,
        entries: &[ContextEntry],
        now: u64,
    ) -> Result<bool, EngineError> {
        let new = self.new_of(entries);
        if new.is_empty() {
            return Ok(false);
        }
        self.transact(now, |engine| {
            for entry in &new {
                engine.record_global(entry, now)?;
            }
            Ok(true)
        })
    }

    /// Whether subagents get the texts too. It goes with the text for all agents.
    pub fn set_subagents_read(
        &mut self,
        by: Author,
        on: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        if self.subagents_read() == on {
            return Ok(());
        }
        let held = self.contexts.now();
        let (id, text) = held.map_or(Default::default(), |(id, held)| {
            (id.to_owned(), held.text.clone())
        });
        self.write_global(by, text, Some(id), None, on, now)
    }
}
