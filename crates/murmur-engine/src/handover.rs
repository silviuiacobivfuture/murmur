//! What a new orchestrator has to know, taken from the log of its machine.

use murmur_core::{Label, MachineId};
use murmur_proto::EntryId;

use crate::{Engine, EngineError, steer::Chosen};

/// Who leads the session, as it was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lead {
    /// The entry that chose it.
    pub chosen: EntryId,
    pub machine: MachineId,
    pub agent: Label,
}

impl Engine {
    /// The last choice, also if that agent is gone. `None`: nobody ever led.
    pub fn lead(&self) -> Option<Lead> {
        self.orchestrator.as_ref().map(Chosen::lead)
    }

    /// Records that the Human wants to wait for the present orchestrator.
    pub fn wait_for_orchestrator(&mut self, now: u64) -> Result<(), EngineError> {
        let _ = now;
        Err(EngineError::Unfinished)
    }

    /// When the Human said that they want to wait for the present choice, in
    /// Unix milliseconds. A later choice ends it.
    pub fn waits_since(&self) -> Option<u64> {
        None
    }

    /// Open tasks of the Human, messages under way, open questions, dialogs and
    /// approvals, the last answers, agents and teams, in at most `limit` bytes.
    /// What agents wrote is marked as theirs. It says that the conversation
    /// before is not part of it.
    pub fn handover(&self, limit: usize) -> Result<String, EngineError> {
        let _ = limit;
        Err(EngineError::Unfinished)
    }
}
