//! What a new lead has to know, taken from the log of its machine.
//!
//! It is read by a Claude that knows nothing else, so it goes from what matters
//! most to what matters least. `past` reads the log, `board`, `tasks`, `talk` and `people`
//! each write a part of it, and `layout` makes them fit.

mod board;
mod layout;
mod notes;
mod past;
mod people;
mod talk;
mod tasks;

use murmur_core::{Label, MachineId};
use murmur_proto::EntryId;

use self::past::Past;
pub(crate) use self::past::short;
use crate::{Engine, EngineError, steer::Chosen};

/// Who leads the room, as it was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lead {
    /// The entry that chose it.
    pub chosen: EntryId,
    pub machine: MachineId,
    pub agent: Label,
    /// When it was signed, in Unix milliseconds.
    pub at: u64,
}

impl Engine {
    /// The last choice, also if that agent is gone. `None`: nobody ever led.
    pub fn last_lead(&self) -> Option<Lead> {
        self.lead.as_ref().map(Chosen::lead)
    }

    /// What a machine is or was called, also after it left.
    pub fn last_name(&self, machine: MachineId) -> Option<Label> {
        self.members.name(machine)
    }

    /// Notes of earlier leads, open tasks, proposals, tasks of the Human and what became of them, who works on what, what
    /// waits for the Human, messages under way, the last results and decisions,
    /// and projects, in at most `limit` bytes. What agents wrote is marked as theirs
    /// and never as an instruction. It says that the conversation before is not
    /// part of it.
    ///
    /// To be called before the new lead is chosen, since it names the
    /// one that led until now. An error if this machine is not the owner's.
    pub fn handover(&self, limit: usize) -> Result<String, EngineError> {
        self.require_owner()?;
        let past = Past::read(self, limit)?;
        let tasks = tasks::Tasks::find(&past);
        let sections = [
            notes::notes(self),
            board::section(self),
            notes::proposals(self),
            tasks.section(&past),
            people::agents(&past, &tasks),
            people::waiting(&past),
            talk::unanswered(&past, &tasks),
            talk::results(&past, &tasks),
            talk::decisions(&past),
            people::projects(self),
        ];
        Ok(layout::lay_out(&past.intro(), &sections, limit))
    }
}
