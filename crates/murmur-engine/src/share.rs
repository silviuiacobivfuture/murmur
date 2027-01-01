//! What a Human lets other people do with their agents in this room.
//!
//! The word of each Human counts for their own agents only. Nothing here changes who
//! is who: a guest stays a guest, and all that they do is done by a machine of the
//! Human who gave the access, after `Engine::guest_verdict`.

use std::collections::BTreeMap;

use murmur_core::MachineId;
use murmur_proto::{EntryId, Event, GuestAct, HumanId, Packed, Share, ShareRefusal, ShareVerdict};

use crate::{Engine, EngineError, members::Moment};

/// `None` is the owner of the room.
type Human = Option<HumanId>;
/// Who gave it, and who got it.
type Between = (Human, Human);

#[derive(Debug, Default)]
pub(crate) struct Shares(BTreeMap<Between, (Moment, Option<Share>)>);

impl Shares {
    pub(crate) fn learn(&mut self, at: Moment, between: Between, share: Option<&Packed<Share>>) {
        if self.0.get(&between).is_none_or(|(held, _)| *held < at) {
            // Nobody gets more than what this version understands.
            let share = share.and_then(|share| share.read().ok());
            self.0.insert(between, (at, share));
        }
    }
}

impl Engine {
    /// Gives a person in this room access to agents of this Human, or changes it.
    /// `None` ends it. Who the Human is, and that they want it, is for the caller.
    pub fn share(
        &mut self,
        with: Human,
        share: Option<Share>,
        now: u64,
    ) -> Result<(), EngineError> {
        let own = self.human_of(self.id());
        let held = self.shares.0.get(&(own, with));
        if share.is_none() && held.is_none_or(|(_, held)| held.is_none()) {
            return Ok(());
        }
        if let Some(share) = &share {
            let is_here = self
                .machines()
                .iter()
                .any(|(id, _)| self.human_of(*id) == with);
            if !is_here || own == with {
                return Err(EngineError::NoSuchGuest);
            }
            for machine in &share.machines {
                self.require_same_human(*machine)?;
            }
        }
        let replaced = held.map(|(at, _)| at.0);
        let share = share.map(|share| Packed::new(&share)).transpose();
        let share = share.map_err(|_| EngineError::Internal)?;
        self.record_over(replaced, Event::Shared { with, share }, now)?;
        Ok(())
    }

    /// What this Human gave and did not end. Some may have expired.
    pub fn shares_given(&self) -> Vec<(Human, Share)> {
        let own = self.human_of(self.id());
        let given = self.shares.0.iter().filter(|((by, _), _)| *by == own);
        given
            .filter_map(|((_, with), (_, share))| Some((*with, share.clone()?)))
            .collect()
    }

    /// What this Human got, and from whom.
    pub fn shares_got(&self) -> Vec<(Human, Share)> {
        let own = self.human_of(self.id());
        let got = self.shares.0.iter().filter(|((_, with), _)| *with == own);
        got.filter_map(|((by, _), (_, share))| Some((*by, share.clone()?)))
            .collect()
    }

    /// The access of whoever the machine `asker` belongs to, to this machine.
    /// `asker` is the key of the connection, never something that was said on it.
    pub fn guest_share(&self, asker: MachineId, now: u64) -> Result<(Human, &Share), ShareRefusal> {
        let own = self.human_of(self.id());
        let guest = match self.members.human(asker) {
            Some(guest) if guest != own && self.members.contains(asker) => guest,
            _ => return Err(ShareRefusal::NoAccess),
        };
        let held = self.shares.0.get(&(own, guest));
        let share = held.and_then(|(_, share)| share.as_ref());
        let share = share.ok_or(ShareRefusal::NoAccess)?;
        share.may_look(self.id(), now)?;
        Ok((guest, share))
    }

    /// Whether a guest may have this done here.
    pub fn guest_verdict(
        &self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<(Human, ShareVerdict), ShareRefusal> {
        let (guest, share) = self.guest_share(asker, now)?;
        let verdict = share.may_act(act, self.is_looser(act), self.id(), now)?;
        Ok((guest, verdict))
    }

    /// Whether messages would reach the agent with fewer questions than now.
    fn is_looser(&self, act: &GuestAct) -> bool {
        use murmur_core::Policy::{Ask, Auto, Block, Inbox};
        let strictness = |policy| match policy {
            Auto => 0,
            Inbox => 1,
            Ask => 2,
            Block => 3,
        };
        match act {
            GuestAct::Policy { agent, policy } => {
                let own = self.agents.policy_of(agent);
                let present = own.unwrap_or_else(|| self.machine_policy().policy);
                strictness(*policy) < strictness(present)
            }
            _ => false,
        }
    }

    /// Writes down what a guest had done here, in the same step as what came of it.
    pub fn note_guest(
        &mut self,
        who: Human,
        act: &GuestAct,
        entry: Option<EntryId>,
        now: u64,
    ) -> Result<(), EngineError> {
        let act = Packed::new(act).map_err(|_| EngineError::Internal)?;
        self.record(Event::GuestDid { who, act, entry }, now)?;
        Ok(())
    }
}
