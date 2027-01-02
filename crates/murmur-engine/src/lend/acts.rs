//! What this Human does with wishes: asking, lending, refusing and ending.

use std::collections::BTreeSet;

use murmur_core::{Address, Label};
use murmur_proto::{
    AgentRef, Danger, EntryId, Event, LendAnswer, Loan, MAX_WHY, OPEN_WISHES, Packed, PersonBond,
    ShareLevel, WISHES_A_DAY, WishState,
};

use super::{DAY, Human};
use crate::{Engine, EngineError};

impl Engine {
    fn bond(&mut self, to: Human, bond: &PersonBond, now: u64) -> Result<EntryId, EngineError> {
        let bond = Packed::new(bond).map_err(|_| EngineError::Internal)?;
        self.record(Event::Bond { to, bond }, now)
    }

    /// Asks a person for an agent of theirs.
    pub fn ask_for_agent(
        &mut self,
        of: &Label,
        why: &str,
        millis: Option<u64>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let to = self.other_human(of)?;
        if self.is_person_blocked(to) {
            return Err(EngineError::PersonBlocked(of.clone()));
        }
        let why = why.trim();
        if why.is_empty() || why.len() > MAX_WHY {
            return Err(EngineError::WishReason);
        }
        let own = self.human_of(self.id());
        let all = self.wishes(now);
        let mine = all.iter().filter(|wish| wish.from == own && wish.to == to);
        let (mut open, mut today) = (0, 0);
        for wish in mine {
            open += usize::from(wish.state == WishState::Waits);
            today += usize::from(wish.asked.at.0.millis.saturating_add(DAY) > now);
        }
        if open >= OPEN_WISHES || today >= WISHES_A_DAY {
            return Err(EngineError::TooManyWishes(of.clone()));
        }
        let asked = PersonBond::AgentAsked {
            why: why.to_owned(),
            millis,
        };
        self.bond(to, &asked, now)
    }

    fn wish_to_answer(&self, id: EntryId, now: u64) -> Result<(Human, [u8; 32]), EngineError> {
        let own = self.human_of(self.id());
        let wish = self.agent_wish(id, now).filter(|wish| wish.to == own);
        match wish {
            Some(wish) if wish.state == WishState::Waits => {
                let mark = self.mark(id).ok_or(EngineError::WishOver)?;
                Ok((wish.from, mark))
            }
            _ => Err(EngineError::WishOver),
        }
    }

    /// The yes: one agent of this Human, within limits. That they want it is for the
    /// caller.
    pub fn lend(
        &mut self,
        wish: EntryId,
        agent: &Address,
        (level, until): (ShareLevel, Option<u64>),
        trusted: BTreeSet<Danger>,
        now: u64,
    ) -> Result<(), EngineError> {
        let (to, seen) = self.wish_to_answer(wish, now)?;
        let machine = self.find_agent(agent)?;
        self.require_same_human(machine)?;
        let loan = Loan {
            agent: AgentRef {
                machine,
                agent: agent.agent.clone(),
            },
            level,
            until,
            trusted,
        };
        let answer = LendAnswer::Lent(loan);
        self.transact(now, |engine| {
            engine.bond(to, &PersonBond::Answered { wish, seen, answer }, now)?;
            engine.pin_loans(now)
        })
    }

    pub fn refuse_wish(&mut self, wish: EntryId, why: &str, now: u64) -> Result<(), EngineError> {
        let (to, seen) = self.wish_to_answer(wish, now)?;
        let why = why.trim();
        if why.len() > MAX_WHY {
            return Err(EngineError::WishReason);
        }
        let answer = LendAnswer::No { why: why.into() };
        self.bond(to, &PersonBond::Answered { wish, seen, answer }, now)?;
        Ok(())
    }

    /// Who is blocked keeps no agent of this Human, and lends none.
    pub(crate) fn end_all_with(&mut self, who: Human, now: u64) -> Result<(), EngineError> {
        let own = self.human_of(self.id());
        let all = self.wishes(now).into_iter();
        let open = all.filter(|wish| {
            let is_mine = wish.from == own && wish.to == who;
            let is_theirs = wish.from == who && wish.to == own;
            wish.state == WishState::Lent && (is_mine || is_theirs)
                || wish.state == WishState::Waits && is_mine
        });
        let open: Vec<_> = open.map(|wish| wish.id).collect();
        for wish in open {
            self.bond(who, &PersonBond::Ended { wish }, now)?;
        }
        Ok(())
    }

    /// Ends a loan, or takes a wish back. What is over already stays so.
    pub fn end_agent_wish(&mut self, id: EntryId, now: u64) -> Result<(), EngineError> {
        let own = self.human_of(self.id());
        let wish = self.agent_wish(id, now).ok_or(EngineError::WishOver)?;
        let other = match (wish.from == own, wish.to == own) {
            (true, _) => wish.to,
            (_, true) => wish.from,
            _ => return Err(EngineError::WishOver),
        };
        match wish.state {
            WishState::Lent => {}
            // Only who asked can take it back. The other one says no.
            WishState::Waits if wish.from == own => {}
            _ => return Ok(()),
        }
        self.bond(other, &PersonBond::Ended { wish: id }, now)?;
        Ok(())
    }
}
