//! What becomes of a request to move a role. Nothing here looks at a clock or a
//! connection, so every case can be tested.
//!
//! - The one who has the role now decides, and no other machine: it needs an
//!   answer for its own side and one that the receiver signed for the other. One
//!   answer from its own page counts for both.
//! - If the machine that was chosen is away and replaced, whoever stands in has
//!   the role. It can give it to a third machine as usual. To get it for good
//!   itself, there is nobody else to ask. Then only an answer on a page counts,
//!   since a program on that machine could give any other.
//! - The one who decides cannot change while a request is open. If it does, or
//!   if one of the two is lost, the request is over.

use std::time::Duration;

use murmur_core::MachineId;
use murmur_engine::Asked;
use murmur_proto::RoleEnd;

/// Who has a role, as seen from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    /// The machine that was chosen, or that the rule names.
    pub(crate) named: MachineId,
    /// The one that does the work: the same, or whoever stands in.
    pub(crate) acting: MachineId,
    /// The one that was chosen cannot be reached and was replaced.
    pub(crate) is_away: bool,
}

impl Place {
    /// Who has to give the role up if `to` gets it. `None` if it has it.
    pub(super) fn holder(&self, to: MachineId) -> Option<MachineId> {
        if to != self.acting {
            return Some(self.acting);
        }
        (self.named != self.acting).then_some(self.named)
    }

    /// Whether `holder` cannot be asked, so that `to`, which stands in for it,
    /// decides alone.
    fn is_alone(&self, holder: MachineId, to: MachineId) -> bool {
        self.is_away && holder == self.named && to == self.acting && holder != to
    }

    /// Who decides about a request. `None` if it is not about how things are.
    fn judge(&self, holder: MachineId, to: MachineId) -> Option<Judge> {
        self.holder(to).filter(|known| *known == holder)?;
        let alone = self.is_alone(holder, to);
        Some(Judge {
            machine: if alone { to } else { holder },
            alone,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Judge {
    pub(super) machine: MachineId,
    /// The holder is away for good, as far as anybody can tell.
    pub(super) alone: bool,
}

/// What this machine knows about a request besides its entries.
#[derive(Debug, Clone, Copy)]
pub(super) struct Seen {
    pub(super) place: Option<Place>,
    /// Who decided when this machine first knew that.
    pub(super) judge: Option<Judge>,
    /// By the steady clock.
    pub(super) age: Duration,
    /// It was open before this machine started, or slept.
    pub(super) is_left: bool,
    /// The receiver or the one who decides is gone for too long.
    pub(super) is_lost: bool,
    /// An answer from a page that counts for both sides.
    pub(super) by_page: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Over(RoleEnd),
    /// Nobody can say who has the role at the moment.
    Unclear,
    Open {
        judge: Judge,
        is_accepted: bool,
    },
}

/// The order of these checks matters: whatever ends a request wins over an
/// answer that came too late.
pub(super) fn stage(asked: &Asked, seen: &Seen, limit: Duration) -> Stage {
    let answers = [asked.by_holder, asked.by_receiver, seen.by_page];
    if seen.is_left || seen.is_lost || answers.contains(&Some(false)) {
        return Stage::Over(RoleEnd::Withdrawn);
    }
    if seen.age >= limit {
        return Stage::Over(RoleEnd::Expired);
    }
    let Some(place) = &seen.place else {
        return Stage::Unclear;
    };
    let Some(judge) = place.judge(asked.holder, asked.to) else {
        return Stage::Over(RoleEnd::Overtaken);
    };
    if seen.judge.is_some_and(|before| before != judge) {
        return Stage::Over(RoleEnd::Withdrawn);
    }
    let [by_holder, by_receiver, by_page] = answers.map(|answer| answer == Some(true));
    let is_accepted = by_page || !judge.alone && by_holder && by_receiver;
    Stage::Open { judge, is_accepted }
}

#[cfg(test)]
#[path = "rule_tests.rs"]
mod tests;
