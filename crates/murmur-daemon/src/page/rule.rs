//! Which machine serves the page, as a function of what one machine knows. Each of them
//! works it out for itself, and needs no yes from another one. For a moment two can serve
//! at once. That does no harm: both show the same, and one of them stops.

use std::{cmp::Reverse, time::Duration};

use murmur_core::MachineId;
use murmur_proto::{PageChoice, PageRank};

/// What this machine does about the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The Human wants no page.
    Off,
    /// It sends browsers to the machine that serves the page.
    Lead,
    Serve,
}

/// One machine of the Human.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Seat {
    pub(super) id: MachineId,
    /// It is there, and its page can start.
    pub(super) good: bool,
    /// Since when it serves the page, if it does.
    pub(super) serves: Option<u64>,
    pub(super) rank: PageRank,
}

pub(super) struct View<'a> {
    pub(super) choice: &'a PageChoice,
    pub(super) own: Seat,
    pub(super) others: &'a [Seat],
    /// This machine has been here long enough to take the page away from another one.
    pub(super) is_steady: bool,
    /// For how long no machine has been seen that serves the page.
    pub(super) quiet: Duration,
    /// After this long, another machine takes the page over.
    pub(super) gone: Duration,
}

/// Two that serve at once are compared by this. The lower one goes on. A machine that is
/// carried away gives way, whenever it began. So a laptop that comes back does not take
/// the page from a computer that stays on.
fn order(seat: &Seat) -> (bool, u64, MachineId) {
    (seat.rank.portable, seat.serves.unwrap_or(u64::MAX), seat.id)
}

/// The best machine for the page comes first: one that stays where it is, that most others
/// reach, and that runs the longest.
fn rank(seat: &Seat) -> (bool, Reverse<usize>, u64, MachineId) {
    let PageRank {
        portable,
        reaches,
        up,
        ..
    } = seat.rank;
    (portable, Reverse(reaches), up, seat.id)
}

impl View<'_> {
    fn may(&self, id: MachineId) -> bool {
        !self.choice.never.contains(&id)
    }

    /// Who serves the page, the one that goes on first.
    pub(super) fn holder(&self) -> Option<&Seat> {
        let own = Some(&self.own).filter(|own| own.serves.is_some());
        let others = self.others.iter();
        others
            .filter(|seat| seat.good && seat.serves.is_some() && self.may(seat.id))
            .chain(own)
            .min_by_key(|seat| order(seat))
    }

    pub(super) fn part(&self) -> Part {
        if !self.choice.on {
            return Part::Off;
        }
        let own = &self.own;
        if !self.may(own.id) {
            return Part::Lead;
        }
        let serves = own.serves.is_some();
        let holder = self.holder().filter(|holder| holder.id != own.id);
        let picked = self.choice.machine.filter(|id| self.may(*id));
        if picked == Some(own.id) {
            // One that comes and goes would take the page along each time.
            return match serves || holder.is_none() || self.is_steady {
                true => Part::Serve,
                false => Part::Lead,
            };
        }
        let picked = self.others.iter().find(|seat| Some(seat.id) == picked);
        if let Some(picked) = picked.filter(|picked| picked.good) {
            if picked.serves.is_some() {
                return Part::Lead;
            }
            // Whoever has the page keeps it until the other one is there.
            if serves {
                return Part::Serve;
            }
            // It begins by itself. If it does not, somebody else has to.
            if self.quiet < self.gone * 2 {
                return Part::Lead;
            }
        }
        match (serves, holder) {
            (true, Some(_)) | (false, Some(_)) => Part::Lead,
            (true, None) => Part::Serve,
            (false, None) if self.others.is_empty() => Part::Serve,
            (false, None) => {
                let others = self.others.iter();
                let better = others
                    .filter(|seat| seat.good && self.may(seat.id) && rank(seat) < rank(own))
                    .count();
                // One after the other, so that they do not all begin at once.
                let wait = self.gone + self.gone / 2 * better as u32;
                match self.quiet >= wait {
                    true => Part::Serve,
                    false => Part::Lead,
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "rule_tests.rs"]
mod tests;
