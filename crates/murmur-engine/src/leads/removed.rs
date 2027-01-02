//! A lead that the Human removed from the room. It is not away: nobody waits for it, and it
//! does not lead again by itself when its Claude joins again. Only a new choice ends that.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{Author, Change, EntryId, LeadStep};

use super::Choices;
use crate::{Engine, EngineError, members::Moment};

/// By the choice that ended: the first entry that said so, and when that was, by the clock
/// of whoever wrote it and never later than it arrived here.
#[derive(Debug, Default)]
pub(super) struct Removals(BTreeMap<EntryId, (Moment, u64)>);

impl Choices {
    pub(super) fn end(&mut self, chosen: EntryId, at: Moment, received: u64) {
        let new = (at, at.0.millis.min(received));
        let known = self.1.0.entry(chosen).or_insert(new);
        *known = (*known).min(new);
    }

    /// Whether the Human had removed the lead of this choice before `at`.
    pub(crate) fn has_ended(&self, chosen: EntryId, at: Moment) -> bool {
        let ended = self.1.0.get(&chosen);
        ended.is_some_and(|(ended, _)| *ended < at)
    }

    /// Whether, and since when in Unix milliseconds.
    pub(super) fn ended(&self, chosen: EntryId) -> Option<u64> {
        self.1.0.get(&chosen).map(|(_, since)| *since)
    }
}

impl Engine {
    /// Since when the Human has removed the one that was chosen last, in Unix
    /// milliseconds. `None` if they did not, or chose somebody since.
    pub fn lead_removed(&self) -> Option<u64> {
        let lead = self.lead.as_ref()?;
        self.board.people.choices.ended(lead.lead().chosen)
    }

    /// Removes an agent on any machine, because the Human wants that.
    pub fn dismiss_agent(&mut self, address: &Address, now: u64) -> Result<(), EngineError> {
        // A router has no role that anybody gives out again.
        let leads = self.lead().as_ref() == Some(address) && !self.has_router();
        let chosen = self.last_lead().map(|lead| lead.chosen);
        let Some(chosen) = chosen.filter(|_| leads && self.is_owners()) else {
            return self.remove_agent(address, now);
        };
        self.transact(now, |engine| {
            engine.step(&LeadStep::Removed { replaces: chosen }, now)?;
            engine.remove_agent(address, now)
        })
    }

    /// The same for the lead, with who leads next. Both happen or none of it.
    pub fn replace_lead(
        &mut self,
        old: &Address,
        next: Change,
        by: Author,
        now: u64,
    ) -> Result<(), EngineError> {
        // Else the room would have a lead that is nowhere.
        if let Change::Lead { agent } = &next {
            let named = self.address_of(agent).ok_or(EngineError::RequestEnded)?;
            self.require_agent(&named)?;
            // Of a machine that was not heard since the start, only the log knows them.
            let known = self.all_agents();
            let is_heard = known.iter().any(|one| one.machine == agent.machine);
            if is_heard && !known.contains(agent) {
                return Err(EngineError::UnknownAgent(named));
            }
        }
        self.transact(now, |engine| {
            // First, since a new lead can take the name of the old one away.
            engine.dismiss_agent(old, now)?;
            engine.make_change(by, next, now)
        })
    }
}
