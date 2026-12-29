//! The room that a machine is in.

use murmur_core::Label;
use murmur_engine::Engine;

use crate::profile::Enrolment;

pub(crate) struct Active {
    pub(crate) enrolment: Enrolment,
    pub(crate) engine: Engine,
    /// Agents that lost the name of the lead: when, their old and their new name.
    pub(crate) freed: Vec<(u64, Label, Label)>,
}

impl Active {
    /// What the room is called now. The enrolment has the name that it had when
    /// this machine joined.
    pub(crate) fn room_name(&self) -> Label {
        let renamed = self.engine.room_name();
        renamed.unwrap_or_else(|| self.enrolment.name.clone())
    }
}
