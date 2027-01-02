//! What is written down about requests from the net.

use murmur_core::MachineId;
use murmur_proto::{
    ALL_KNOCKS_A_DAY, BlockedSource, EntryId, Event, KNOCKS_A_DAY, Knock, MAX_WHY, OPEN_KNOCKS,
    Packed, PersonBond,
};

use super::KnockState;
use crate::{Engine, EngineError};

const DAY: u64 = 24 * 60 * 60 * 1000;

impl Engine {
    /// Only the machines of this Human get it.
    fn note_own(&mut self, bond: &PersonBond, now: u64) -> Result<EntryId, EngineError> {
        let bond = Packed::new(bond).map_err(|_| EngineError::Internal)?;
        let to = self.human_of(self.id());
        self.record(Event::Bond { to, bond }, now)
    }

    /// Somebody on the net asks. Nothing is written once there are too many, so that
    /// strangers cannot fill the log.
    pub fn take_knock(
        &mut self,
        knock: Knock,
        from: MachineId,
        source: String,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let is_named = (1..=MAX_WHY).contains(&knock.why.trim().len());
        if !is_named || knock.nonce.len() > 64 || source.len() > 300 {
            return Err(EngineError::WishReason);
        }
        if self.is_source_blocked(&source) {
            return Err(EngineError::KnockBusy);
        }
        let (mut open, mut today, mut all) = (0, 0, 0);
        for (id, asked) in &self.knocks.asked {
            let Some(one) = self.judge_knock(*id, asked, now) else {
                continue;
            };
            let is_today = one.at.saturating_add(DAY) > now;
            all += usize::from(is_today);
            if one.source == source {
                today += usize::from(is_today);
                open += usize::from(one.state == KnockState::Waits);
            }
        }
        if open >= OPEN_KNOCKS || today >= KNOCKS_A_DAY || all >= ALL_KNOCKS_A_DAY {
            return Err(EngineError::KnockBusy);
        }
        let asked = PersonBond::Knocked {
            knock,
            from,
            source,
        };
        self.note_own(&asked, now)
    }

    /// The yes, or the no with its reason. That the Human wants it is for the caller.
    pub fn answer_knock(
        &mut self,
        id: EntryId,
        no: Option<&str>,
        now: u64,
    ) -> Result<(), EngineError> {
        let found = self.knocked(id, now);
        found
            .filter(|one| one.state == KnockState::Waits)
            .ok_or(EngineError::KnockOver)?;
        let seen = self.mark(id).ok_or(EngineError::KnockOver)?;
        let no = no.map(|why| why.trim().to_owned());
        if no.as_ref().is_some_and(|why| why.len() > MAX_WHY) {
            return Err(EngineError::WishReason);
        }
        let answer = PersonBond::KnockAnswered {
            knock: id,
            seen,
            no,
        };
        self.note_own(&answer, now).map(|_| ())
    }

    pub fn knock_back(&mut self, id: EntryId, now: u64) -> Result<(), EngineError> {
        self.note_own(&PersonBond::KnockBack { knock: id }, now)
            .map(|_| ())
    }

    pub fn show_room(&mut self, shown: bool, now: u64) -> Result<(), EngineError> {
        if !self.is_owners() {
            return Err(EngineError::OwnerOnly);
        }
        if self.is_room_shown() != shown {
            self.note_own(&PersonBond::RoomShown { shown }, now)?;
        }
        Ok(())
    }

    pub fn block_source(&mut self, one: &BlockedSource, now: u64) -> Result<(), EngineError> {
        match self.is_source_blocked(&one.source) {
            true => Ok(()),
            false => self.note_blocked(one, true, now),
        }
    }

    pub fn unblock_source(&mut self, source: &str, now: u64) -> Result<(), EngineError> {
        let all = self.blocked_sources();
        match all.iter().find(|one| one.source == source) {
            Some(one) => self.note_blocked(one, false, now),
            None => Ok(()),
        }
    }

    fn note_blocked(
        &mut self,
        one: &BlockedSource,
        blocked: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let BlockedSource { source, name } = one.clone();
        let bond = PersonBond::SourceBlocked {
            source,
            name,
            blocked,
        };
        self.note_own(&bond, now).map(|_| ())
    }
}
