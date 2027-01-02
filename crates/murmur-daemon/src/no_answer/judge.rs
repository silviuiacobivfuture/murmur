//! Why an agent does not answer, by what is known about it. The most certain cause comes
//! first. Nothing here looks at anything by itself.

use murmur_core::{Address, Label};
use murmur_proto::{AgentStatus, Cause, Delivery, Gone, LastTurn, NoAnswer, TurnEnd};

/// A message may wait for a step of this length before it is worth a word.
pub(super) const LONG_STEP: u64 = 5 * 60 * 1000;
/// An agent that is free gets its messages at once.
pub(super) const PATIENT: u64 = 2 * 60 * 1000;
/// A turn that fails again at once was no answer.
pub(super) const REALLY_WORKS: u64 = 20 * 1000;
/// Screens say for so long that it answers again. The same cause within this time is one
/// more of the same.
const KEPT: u64 = 30 * 60 * 1000;

#[derive(Debug, Clone)]
pub(super) enum Machine {
    There,
    /// It may be back in a moment.
    Unsure,
    Gone(Gone, u64),
}

/// What is known about one agent.
pub(super) struct Seen {
    pub(super) machine: Machine,
    pub(super) status: AgentStatus,
    /// When that changed. 0 if nobody knows.
    pub(super) since: u64,
    pub(super) last: Option<LastTurn>,
    /// Claude Code asks the Human something there.
    pub(super) is_asking: bool,
    /// Messages on their way to it, oldest first, with when they came.
    pub(super) waits: Vec<(Delivery, u64)>,
    /// Whose agent it is, if it is not one of this Human.
    pub(super) human: Option<Label>,
    pub(super) now: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Judged {
    Fine,
    /// Nobody can say, so what was said before stays.
    Keep,
    Not(Cause, u64),
}

pub(super) fn judge(seen: &Seen) -> Judged {
    match &seen.machine {
        Machine::There => {}
        Machine::Unsure => return Judged::Keep,
        Machine::Gone(gone, since) => return Judged::Not(Cause::Machine(gone.clone()), *since),
    }
    let end = seen.last.as_ref();
    if seen.status == AgentStatus::Offline {
        return match end.map(|last| (&last.end, last.at)) {
            Some((TurnEnd::Gone, at)) => Judged::Not(Cause::Ended, at),
            Some((TurnEnd::Closed, at)) => Judged::Not(Cause::Closed, at),
            // murmur started a moment ago, and does not know yet.
            _ if seen.since == 0 => Judged::Keep,
            _ => Judged::Not(Cause::Closed, seen.since),
        };
    }
    if seen.is_asking {
        return Judged::Not(Cause::AsksHuman, seen.since);
    }
    let waits_since = |state: Delivery, patience: u64| {
        let found = seen.waits.iter().find(|(it, _)| *it == state);
        let at = found.map(|(_, at)| *at)?;
        (seen.now.saturating_sub(at) >= patience).then_some(at)
    };
    if seen.status == AgentStatus::Idle
        && let Some(last) = end
    {
        match &last.end {
            TurnEnd::Error { kind, until } => {
                return Judged::Not(Cause::of_error(kind, until.as_deref()), last.at);
            }
            TurnEnd::Interrupted => return Judged::Not(Cause::Interrupted, last.at),
            TurnEnd::Later | TurnEnd::Silent | TurnEnd::Closed | TurnEnd::Gone => {}
        }
    }
    if let Some(at) = waits_since(Delivery::AwaitingApproval, PATIENT) {
        let human = seen.human.clone();
        return Judged::Not(Cause::Approval { human }, at);
    }
    if seen.status == AgentStatus::Working {
        let waits = [Delivery::Ready, Delivery::Received].map(|it| waits_since(it, LONG_STEP));
        return match waits.into_iter().flatten().min() {
            Some(at) => Judged::Not(Cause::Works, at),
            None if seen.now.saturating_sub(seen.since) < REALLY_WORKS => Judged::Keep,
            None => Judged::Fine,
        };
    }
    if let Some(at) = waits_since(Delivery::Ready, PATIENT) {
        return Judged::Not(Cause::Quiet, at);
    }
    match waits_since(Delivery::Received, PATIENT) {
        Some(at) => Judged::Not(Cause::Inbox, at),
        None => Judged::Fine,
    }
}

/// What is new about an agent.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum News {
    None,
    Began,
    Over,
}

/// Goes on with what was said about an agent before.
pub(super) fn step(
    before: Option<NoAnswer>,
    judged: Judged,
    agent: &Address,
    now: u64,
) -> (Option<NoAnswer>, News) {
    let before = before.filter(|it| it.over.is_none_or(|over| now.saturating_sub(over) < KEPT));
    let (cause, since) = match judged {
        Judged::Keep => return (before, News::None),
        Judged::Not(cause, since) => (cause, since),
        Judged::Fine => {
            return match before {
                Some(it) if it.over.is_some() => (Some(it), News::None),
                Some(it) if it.cause.is_told_over() => {
                    let over = Some(now);
                    let waits = Vec::new();
                    (Some(NoAnswer { over, waits, ..it }), News::Over)
                }
                _ => (None, News::None),
            };
        }
    };
    let mut new = NoAnswer::new(agent.clone(), cause, since);
    let Some(before) = before.filter(|it| it.cause.is_like(&new.cause)) else {
        return (Some(new), News::Began);
    };
    // A machine that is gone is one time, also if more is known about it later.
    let is_again = before.over.is_some()
        || (before.since < since && !matches!(new.cause, Cause::Machine(_)) && new.cause.is_stop());
    new.times = before.times.saturating_add(u32::from(is_again));
    let news = if is_again { News::Began } else { News::None };
    (Some(new), news)
}

#[cfg(test)]
mod tests;
