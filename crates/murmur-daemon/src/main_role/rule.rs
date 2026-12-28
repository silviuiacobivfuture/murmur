//! Who serves the page, worked out by each machine alone. Nothing here looks at
//! a clock or a connection, so every case can be tested.
//!
//! Two pages at once do no harm, since every action is an entry in the log. So
//! machines need not agree at every moment, only soon.
//!
//! - The first in the order serves. Another one does so only after it saw all
//!   before it missing for `Timing::missing`.
//! - Whoever served all the time keeps the page. If two did, in a network that
//!   was split, the first in the order does.
//! - A main machine that was gone does not take the page back from whoever stands
//!   in. It asks.
//! - Each says for which choice it serves (`RoleFacts::under`). So a new choice
//!   of the Human counts at once, and one that stood in for longer knows that it
//!   is over.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use murmur_core::MachineId;
use murmur_proto::EntryId;

use crate::Timing;

/// For which choice somebody serves. `None` while there is none.
pub(super) type Under = Option<EntryId>;

/// Another machine as it is seen from here.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Seen {
    /// It can be reached, and its page can start.
    pub(super) is_good: bool,
    /// How long that has been so, or not so.
    pub(super) lasts: Duration,
    /// It serves the page, and for how long. Still so for a while after it was
    /// lost.
    pub(super) serves: Option<(Under, Duration)>,
}

pub(super) struct View<'a> {
    pub(super) timing: &'a Timing,
    pub(super) own: MachineId,
    /// The main machine, those who stand in, then all others of the Human.
    pub(super) order: &'a [MachineId],
    pub(super) choice: Option<EntryId>,
    /// Earlier choices that named the same main machine.
    pub(super) same: &'a BTreeSet<EntryId>,
    /// The Human wants a page.
    pub(super) page: bool,
    /// It was on here before there was a choice.
    pub(super) wanted: bool,
    pub(super) others: &'a BTreeMap<MachineId, Seen>,
    /// How long this machine has been on the network. `None` if it is not.
    pub(super) own_net: Option<Duration>,
    /// Enough was heard from the others to know whether one of them serves.
    pub(super) is_settled: bool,
    /// This machine has served without a break, and for which choice.
    pub(super) serves: Option<Under>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// There is no page at all.
    Off,
    /// The page is somewhere else, or not wanted here.
    Idle,
    Serve {
        under: Under,
        /// Others are told. Not yet if one of them may be standing in.
        is_sure: bool,
    },
}

impl View<'_> {
    fn is_current(&self, under: Under) -> bool {
        under == self.choice || under.is_some_and(|under| self.same.contains(&under))
    }

    /// Whether another machine serves for the present choice.
    fn current(&self, machine: &Seen) -> bool {
        machine
            .serves
            .is_some_and(|(under, _)| self.is_current(under))
    }

    /// Who stands in for this machine, which came back.
    pub(super) fn stand_in(&self) -> Option<MachineId> {
        let mut order = self.order.iter();
        let found = order.find(|id| self.others.get(id).is_some_and(|seen| self.current(seen)));
        found.copied()
    }

    /// Whether this machine can tell that others are gone, and not itself.
    fn may_judge(&self) -> bool {
        self.own_net.is_some_and(|net| net >= self.timing.own_net)
    }

    fn is_gone(&self, machine: &MachineId) -> bool {
        let seen = self.others.get(machine).copied().unwrap_or_default();
        !seen.is_good && seen.lasts >= self.timing.missing
    }

    pub(super) fn part(&self) -> Part {
        if !self.page {
            return Part::Off;
        }
        if self.choice.is_none() {
            // As before there were main machines, until one is chosen.
            return match self.wanted {
                true => Part::Serve {
                    under: None,
                    is_sure: true,
                },
                false => Part::Idle,
            };
        }
        // It was removed.
        let Some(place) = self.order.iter().position(|id| *id == self.own) else {
            return Part::Off;
        };
        let serve = |is_sure| Part::Serve {
            under: self.choice,
            is_sure,
        };
        let before = &self.order[..place];
        let Some(main) = before.first() else {
            return match self.serves {
                Some(_) => serve(true),
                None if self.stand_in().is_some() => Part::Idle,
                None => serve(self.is_settled),
            };
        };
        match self.serves {
            Some(under) if self.is_current(under) => {
                // Long enough that one which just woke up has noticed.
                let is_back = |id| {
                    self.others.get(id).is_some_and(|seen| {
                        let serves = seen.serves.map(|(_, lasts)| lasts);
                        seen.is_good && self.current(seen) && serves >= Some(self.timing.look)
                    })
                };
                match before.iter().any(is_back) {
                    true => Part::Idle,
                    false => serve(true),
                }
            }
            // The Human chose again since. The page stays until it is there.
            Some(under) => {
                let mut others = self.others.values();
                if others.any(|seen| seen.is_good && self.current(seen)) {
                    Part::Idle
                } else if self.may_judge() && self.is_gone(main) {
                    serve(true)
                } else {
                    Part::Serve {
                        under,
                        is_sure: true,
                    }
                }
            }
            None => {
                let is_served = self.others.values().any(|seen| seen.serves.is_some());
                let is_next = before.iter().all(|id| self.is_gone(id));
                match !is_served && is_next && self.may_judge() {
                    true => serve(true),
                    false => Part::Idle,
                }
            }
        }
    }

    /// Whether this main machine should ask for the role now: it is back, and
    /// both it and the one that stands in stayed for a while.
    pub(super) fn may_ask(&self, up: Duration) -> bool {
        let calm = self.timing.calm;
        let is_calm = |id: MachineId| {
            let seen = self.others.get(&id);
            seen.is_some_and(|seen| seen.is_good && seen.lasts >= calm)
        };
        self.page
            && self.order.first() == Some(&self.own)
            && self.part() == Part::Idle
            && up >= calm
            && self.stand_in().is_some_and(is_calm)
    }
}

/// How good a place a machine is for the page, of those where it was on before
/// there was a main one. The highest wins: first of all where a phone is paired
/// and where the most sessions can be seen, so that no phone loses anything.
pub(super) fn rank(
    phones: usize,
    sessions: usize,
    is_founder: bool,
    machine: MachineId,
) -> impl Ord {
    let key = std::cmp::Reverse(machine);
    (phones > 0, sessions, phones, is_founder, key)
}

#[cfg(test)]
#[path = "rule_tests.rs"]
mod tests;
