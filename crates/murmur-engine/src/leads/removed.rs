//! A room always has a lead, so nobody removes it. Older versions could: such a one is not
//! away. Nobody waits for it, and it does not lead again by itself when its Claude joins
//! again. murmur chooses another one.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{EntryId, Held, Refused};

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

    /// Refuses what would take the lead out of the room. The router is in no room, and the
    /// Human turns it off.
    pub fn require_not_lead(&self, address: &Address) -> Result<(), EngineError> {
        match self.is_owners() && !self.has_router() && self.lead().as_ref() == Some(address) {
            true => Err(Refused::Held(Held::LeadStays(address.agent.clone())).into()),
            false => Ok(()),
        }
    }

    /// Removes an agent on any machine, because the Human wants that. A lead stays.
    pub fn dismiss_agent(&mut self, address: &Address, now: u64) -> Result<(), EngineError> {
        self.require_not_lead(address)?;
        self.remove_agent(address, now)
    }

    /// As `disable_agent`, for a Claude that is to leave the room and not for one that
    /// murmur itself takes out. A lead stays.
    pub fn take_out(&mut self, claude_session: &str, now: u64) -> Result<(), EngineError> {
        let address = self.address(claude_session)?;
        self.require_not_lead(&address)?;
        self.disable_agent(claude_session, now)
    }
}
