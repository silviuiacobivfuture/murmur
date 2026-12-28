//! The main machine, the home of the session, and requests to move them. Also
//! whether the Human waits for the orchestrator.
//!
//! This is what the log says. What follows from which machines can be reached
//! right now is up to the daemon (`main_role`, `takeover`).

use murmur_core::MachineId;
use murmur_proto::{EntryId, Event, Role, RoleEnd};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Roles {}

/// Which machine this Human chose to serve the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainChoice {
    pub page: bool,
    pub main: MachineId,
    /// Who stands in. Machines that left the session are not in it.
    pub order: Vec<MachineId>,
}

/// A request to move a role that has not ended, as far as the log says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: EntryId,
    pub role: Role,
    pub holder: MachineId,
    pub to: MachineId,
    /// When this machine first had it, for its own clock.
    pub since: u64,
    /// Answers by the holder and by the receiver, each for its own side.
    pub by_holder: Option<bool>,
    pub by_receiver: Option<bool>,
    /// Answers given on a page, with the machine that signed each. Whether that
    /// one served the page is for the daemon to say.
    pub by_page: Vec<(MachineId, bool)>,
}

impl Roles {
    /// Notes an entry that counts. `is_own` says whether its author belongs to
    /// the Human of this machine; anything else has no effect here.
    ///
    /// - `Main`, `SessionHome`: the latest `at` wins. A home machine belongs to
    ///   the owner of the session, and so does whoever chooses it.
    /// - `RoleAnswered` without `page` counts only from the two machines named in
    ///   the request, and the first answer of each side stays.
    /// - `OrchestratorWait` counts for the choice it names.
    /// - `RoleClosed` counts from the holder, and `Withdrawn` also from the
    ///   machine that asked.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, received: u64) {
        let _ = (at, event, is_own, received);
    }
}

impl Engine {
    /// `None` until the Human chose. Then the daemon has a rule for who it is.
    pub fn main_choice(&self) -> Option<MainChoice> {
        None
    }

    /// Replaces the choice, signed later than the one before.
    pub fn choose_main(&mut self, choice: MainChoice, now: u64) -> Result<(), EngineError> {
        let _ = (choice, now);
        Err(EngineError::Unfinished)
    }

    /// The home that was chosen, while it is in the session. `None`: the founder,
    /// and if that one is gone the owner's machine with the lowest key.
    pub fn home_choice(&self) -> Option<MachineId> {
        None
    }

    /// Fails unless this machine and the new home belong to the owner.
    pub fn choose_home(&mut self, machine: MachineId, now: u64) -> Result<(), EngineError> {
        let _ = (machine, now);
        Err(EngineError::Unfinished)
    }

    /// Records a request. The daemon has checked that all three machines can be
    /// reached. Fails if both machines are the same or not this Human's.
    pub fn ask_role(
        &mut self,
        role: Role,
        holder: MachineId,
        to: MachineId,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let _ = (role, holder, to, now);
        Err(EngineError::Unfinished)
    }

    /// Requests that were not closed, oldest first.
    pub fn roles_asked(&self) -> Vec<Asked> {
        Vec::new()
    }

    /// Records an answer of the Human. `page` only if it came through the page
    /// of this machine.
    pub fn answer_role(
        &mut self,
        request: EntryId,
        allow: bool,
        page: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let _ = (request, allow, page, now);
        Err(EngineError::Unfinished)
    }

    pub fn close_role(
        &mut self,
        request: EntryId,
        how: RoleEnd,
        now: u64,
    ) -> Result<(), EngineError> {
        let _ = (request, how, now);
        Err(EngineError::Unfinished)
    }
}
