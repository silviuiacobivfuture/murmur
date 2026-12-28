//! A machine that has the role gives it up only with its own signature.
//!
//! Every machine of the Human can write a choice into the log, also one whose
//! murmur was changed, and nobody else can see whether the Human accepted it. So
//! whoever has the role, and had it without a break, puts it right again if
//! another machine gave it away, and tells the Human. A machine that was gone
//! cannot know what happened meanwhile, and follows the latest choice.
//!
//! During a split, the Human may have given the role to somebody who then holds
//! it as well. Two that both insist would never end, so the new one remembers
//! from whom it has the role (`Debt`), and yields to that one.

use std::time::Instant;

use murmur_core::{Label, MachineId};
use murmur_engine::{EngineError, MainChoice};
use serde::{Deserialize, Serialize};

use super::{
    around::{Around, Reach},
    keep,
    mind::Mind,
    rule::Part,
};
use crate::{
    DaemonError, RoleError, Timing,
    hub::{Hub, now},
};

/// Kept in the session with the page.
pub(super) const DEBT: &str = "page_debt";

/// From whom this machine has a role.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Debt {
    /// Who had it before and did not sign that. It can have it back, until it
    /// was seen to agree.
    owed: Option<MachineId>,
}

impl Debt {
    /// Notes a new choice, after the one that named `before`.
    pub(crate) fn note(
        &mut self,
        own: MachineId,
        before: MachineId,
        author: MachineId,
        to: MachineId,
    ) {
        if to == own && before != own {
            self.owed = (author != before).then_some(before);
        }
    }

    /// The former holder knows that it does not have the role any more.
    pub(crate) fn forgive(&mut self, agrees: impl FnOnce(MachineId) -> bool) {
        self.owed = self.owed.filter(|former| !agrees(*former));
    }

    /// Whether a choice takes a role away from the machine `own` that has it, and
    /// that one should not put up with it.
    pub(crate) fn is_theft(&self, own: MachineId, author: MachineId, to: MachineId) -> bool {
        let is_former = self.owed == Some(author) && author == to;
        author != own && to != own && !is_former
    }
}

/// What this machine has, for `Mind`.
#[derive(Default)]
pub(super) struct Claim {
    /// The main machine for which it serves: itself, or the one it stands in
    /// for. Only while nothing interrupted that.
    pub(super) held: Option<MachineId>,
    /// Since when it serves for that one. It insists only after a while: until
    /// then somebody else may have the role, who had not heard of this.
    pub(super) since: Option<(MachineId, Instant)>,
    pub(super) debt: Debt,
    /// When it last had to insist.
    pub(super) contested: Option<Instant>,
}

impl Claim {
    /// This machine may have lost what it had while it was away.
    pub(super) fn pause(&mut self) {
        (self.held, self.since) = (None, None);
    }
}

/// Tells the Human that a machine did what only they may do.
pub(crate) fn report(hub: &Hub, author: MachineId) {
    let unknown = || "unknown".parse::<Label>().ok();
    if let Some(name) = hub.machine_name(author).or_else(unknown) {
        hub.problem(&RoleError::Taken(name).into());
    }
}

impl Mind {
    /// Looks at a new choice before anything follows from it. Afterwards
    /// `around` has the one that counts here.
    pub(super) fn defend(
        &mut self,
        hub: &Hub,
        around: &mut Around,
        timing: &Timing,
        instant: Instant,
    ) -> Result<(), DaemonError> {
        let own = around.own;
        let mut debt = self.claim.debt.clone();
        debt.forgive(|former| {
            let former = around.others.get(&former);
            matches!(former, Some(Reach::Direct(Some(facts))) if !facts.serving)
        });
        if let (Some((_, before)), Some((id, choice))) = (&self.choice, &around.choice) {
            debt.note(own, before.main, id.author, choice.main);
        }
        if debt != self.claim.debt {
            keep(hub, DEBT, &debt)?;
            self.claim.debt = debt;
        }
        let Some((id, choice)) = around.choice.clone() else {
            return Ok(());
        };
        let Some((old, before)) = self.choice.clone().filter(|(old, _)| *old != id) else {
            return Ok(());
        };
        let Some(held) = self.claim.held.filter(|held| *held != choice.main) else {
            return Ok(());
        };
        // A stand-in that gets the role for good did not lose it.
        let debt = &self.claim.debt;
        if choice.main == own || !debt.is_theft(own, id.author, choice.main) {
            self.claim.pause();
            return Ok(());
        }
        let main = match around.names.contains_key(&held) {
            true => held,
            // It left, so this machine has what it had.
            false => own,
        };
        let right = MainChoice {
            // Whether there is a page at all is not what this is about.
            page: choice.page,
            main,
            order: before.order.clone(),
        };
        let recently = |at: Instant| instant.duration_since(at) < timing.look;
        let written = match self.claim.contested.is_some_and(recently) {
            true => Err(EngineError::Overruled.into()),
            false => hub.update(|engine| {
                engine.choose_main(right, now())?;
                Ok::<_, EngineError>(engine.main_chosen().zip(engine.main_choice()))
            }),
        };
        // If that did not work, the page stays here all the same, and it is tried
        // again.
        let Ok(Some(written)) = written else {
            around.choice = Some((old, before));
            return Ok(());
        };
        self.claim.contested = Some(instant);
        report(hub, id.author);
        self.go_on(around, written);
        Ok(())
    }

    /// This machine has what it had, under a new entry.
    pub(super) fn go_on(
        &mut self,
        around: &mut Around,
        written: (murmur_proto::EntryId, MainChoice),
    ) {
        let main = written.1.main;
        self.past.extend(self.serves.flatten().map(|id| (id, main)));
        around.choice = Some(written);
        self.learn(around);
    }

    /// Notes what this machine has after a look.
    pub(super) fn hold(
        &mut self,
        around: &Around,
        part: Part,
        is_shown: bool,
        timing: &Timing,
        instant: Instant,
    ) {
        let own = around.own;
        let since = self.claim.since;
        self.claim.since = match part {
            Part::Serve {
                under,
                is_sure: true,
            } if is_shown && under.is_some() && under == around.choice_id() => {
                let main = around.chosen().unwrap_or(own);
                let same = since.filter(|(before, _)| *before == main);
                same.or(Some((main, instant)))
            }
            // It is still the main machine while there is no page.
            Part::Off => since.filter(|(main, _)| *main == own),
            // The new one is not there yet.
            Part::Serve { is_sure: true, .. } => since,
            _ => None,
        };
        let long = |at: Instant| instant.duration_since(at) >= timing.missing;
        let held = self.claim.since.filter(|(_, at)| long(*at));
        self.claim.held = held.map(|(main, _)| main);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_holder_gives_a_role_away() {
        let [own, other, third] = [1, 2, 3].map(|n| MachineId([n; 32]));
        for (owed, author, to, theft) in [
            (None, own, other, false),
            (None, other, own, false),
            (None, other, other, true),
            (None, other, third, true),
            // It never agreed that this machine has the role.
            (Some(other), other, other, false),
            (Some(other), other, third, true),
            (Some(other), third, third, true),
        ] {
            assert_eq!(Debt { owed }.is_theft(own, author, to), theft);
        }
    }

    #[test]
    fn whoever_did_not_agree_is_remembered_until_it_does() {
        let [own, other, third] = [1, 2, 3].map(|n| MachineId([n; 32]));
        let owed = |before, author, to| {
            let mut debt = Debt::default();
            debt.note(own, before, author, to);
            debt.owed
        };
        assert_eq!(owed(other, own, own), Some(other));
        assert_eq!(owed(other, third, own), Some(other));
        assert_eq!(owed(other, other, own), None);
        assert_eq!(owed(own, other, own), None);
        assert_eq!(owed(other, third, third), None);
        let mut debt = Debt { owed: Some(other) };
        debt.forgive(|_| false);
        assert_eq!(debt.owed, Some(other));
        debt.forgive(|former| former == other);
        assert_eq!(debt.owed, None);
    }
}
