//! Which machine was chosen for a role, and choosing another one.

use std::collections::BTreeSet;

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{EntryId, Event, Role};

use super::MainChoice;
use crate::{Engine, EngineError};

impl Engine {
    /// `None` until the Human chose. Then the daemon has a rule for who it is.
    pub fn main_choice(&self) -> Option<MainChoice> {
        let (_, choice) = self.roles.main.as_ref()?;
        // The machines of other Humans have a role only among their own.
        self.is_same_human(choice.main).then(|| MainChoice {
            order: self.stand_ins(choice),
            ..*choice
        })
    }

    /// The entry of the latest choice, by which machines tell whether they act on
    /// the same one.
    pub fn main_chosen(&self) -> Option<EntryId> {
        self.main_choice()?;
        let ((_, author, sequence), _) = self.roles.main.as_ref()?;
        Some(EntryId {
            author: *author,
            sequence: *sequence,
        })
    }

    /// The order of a choice, without the main machine and those that left.
    fn stand_ins(&self, choice: &MainChoice) -> Vec<MachineId> {
        let mut seen = BTreeSet::from([choice.main]);
        let order = choice.order.iter().copied();
        order
            .filter(|machine| self.is_own_member(*machine) && seen.insert(*machine))
            .collect()
    }

    /// Replaces the choice, signed later than the one before. Fails if the main
    /// machine is not one of this Human's.
    pub fn choose_main(&mut self, choice: MainChoice, now: u64) -> Result<(), EngineError> {
        self.require_own_member(choice.main)?;
        let order = self.stand_ins(&choice);
        let choice = MainChoice { order, ..choice };
        // It stays in the log for good, so the same is not said twice.
        if self.main_choice().as_ref() == Some(&choice) {
            return Ok(());
        }
        self.write_main(choice, now)
    }

    /// Makes `to` the main machine because the Human accepted that. This is
    /// written even if it was chosen before: whoever stands in for it gives the
    /// role back that way.
    pub fn give_main(&mut self, to: MachineId, now: u64) -> Result<(), EngineError> {
        self.require_own_member(to)?;
        let order = self
            .main_choice()
            .map_or_else(Vec::new, |known| known.order);
        let choice = MainChoice {
            page: true,
            main: to,
            order,
        };
        let order = self.stand_ins(&choice);
        self.write_main(MainChoice { order, ..choice }, now)
    }

    fn write_main(&mut self, choice: MainChoice, now: u64) -> Result<(), EngineError> {
        let replaced = self
            .last_chosen(Role::Main)
            .max(self.last_asked(Role::Main));
        let MainChoice { page, main, order } = choice;
        self.record_over(replaced, Event::Main { page, main, order }, now)?;
        Ok(())
    }

    pub(super) fn last_chosen(&self, role: Role) -> Option<Timestamp> {
        match role {
            Role::Main => self.roles.main.as_ref().map(|((at, ..), _)| *at),
            Role::Home => self.roles.home.as_ref().map(|((at, ..), _)| *at),
        }
    }

    /// The home that was chosen, while it is in the session. `None`: the founder,
    /// and if that one is gone the owner's machine with the lowest key. Always
    /// `None` on the machines of guests, who are not told.
    pub fn home_choice(&self) -> Option<MachineId> {
        let (_, home) = self.roles.home.as_ref()?;
        (self.is_owners() && self.is_own_member(*home)).then_some(*home)
    }

    /// The entry of the latest choice of a home, if that machine is still there.
    pub fn home_chosen(&self) -> Option<EntryId> {
        self.home_choice()?;
        let ((_, author, sequence), _) = self.roles.home.as_ref()?;
        Some(EntryId {
            author: *author,
            sequence: *sequence,
        })
    }

    /// Fails unless this machine and the new home belong to the owner.
    pub fn choose_home(&mut self, machine: MachineId, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        self.require_own_member(machine)?;
        if self.home_choice() == Some(machine) {
            return Ok(());
        }
        let replaced = self
            .last_chosen(Role::Home)
            .max(self.last_asked(Role::Home));
        self.record_over(replaced, Event::SessionHome { machine }, now)?;
        Ok(())
    }

    /// When the latest open request for a role was signed. A choice made here
    /// counts as later than those, whatever the clocks say, so that every machine
    /// sees that it came after them.
    fn last_asked(&self, role: Role) -> Option<Timestamp> {
        let asked = self.roles.requests.values().filter_map(|known| known.asked);
        asked
            .filter(|asked| asked.role == role)
            .map(|asked| asked.at.0)
            .max()
    }
}
