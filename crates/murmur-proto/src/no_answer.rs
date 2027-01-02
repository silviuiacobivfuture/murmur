//! Why an agent does not answer. The one type and the one set of words for that, so that the
//! window, the page, the command and the log never say different things.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::Gone;

mod gone;

/// The most certain ones come first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// Its machine is gone.
    Machine(Gone),
    /// Its Claude said that it ends.
    Closed,
    /// Its Claude is gone without a word.
    Ended,
    /// The plan allows no more for now. `until` is what Claude Code itself says about the
    /// end of it, and `None` if it says nothing.
    Limit {
        until: Option<String>,
    },
    Payment,
    SignedOut,
    /// Another error, as Claude Code calls it.
    Fault {
        kind: String,
    },
    /// Somebody pressed Esc.
    Interrupted,
    /// Claude Code asks for a permission or an answer, and goes on after that.
    AsksHuman,
    /// Its messages need a yes. `human`: of somebody else.
    Approval {
        human: Option<Label>,
    },
    /// It works on a long step, and messages wait meanwhile.
    Works,
    /// Messages for it wait for its next turn, by its policy.
    Inbox,
    /// Nothing says why.
    Quiet,
}

/// What a Human reads about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub what: String,
    pub means: String,
    pub next: String,
}

impl Words {
    pub(super) fn new(
        what: impl Into<String>,
        means: impl Into<String>,
        next: impl Into<String>,
    ) -> Self {
        Self {
            what: what.into(),
            means: means.into(),
            next: next.into(),
        }
    }
}

impl Cause {
    /// From the error with which a turn ended, as Claude Code names it.
    pub fn of_error(kind: &str, until: Option<&str>) -> Self {
        match kind {
            "rate_limit" => Self::Limit {
                until: until.map(Into::into),
            },
            "billing_error" | "account_on_hold" => Self::Payment,
            "authentication_failed" | "oauth_org_not_allowed" | "cloud_credential_error" => {
                Self::SignedOut
            }
            kind => Self::Fault { kind: kind.into() },
        }
    }

    /// Whether it cannot work, whoever writes to it. The others are states that pass.
    pub fn is_stop(&self) -> bool {
        !matches!(
            self,
            Self::AsksHuman | Self::Approval { .. } | Self::Works | Self::Inbox | Self::Quiet
        )
    }

    /// Whether the log calls it a warning. A Claude that somebody closed is none.
    pub fn is_fault(&self) -> bool {
        if let Self::Machine(gone) = self {
            return gone.is_fault();
        }
        matches!(
            self,
            Self::Ended
                | Self::Limit { .. }
                | Self::Payment
                | Self::SignedOut
                | Self::Fault { .. }
                | Self::Quiet
        )
    }

    /// Whether somebody wants to know that this is over. The others pass all the time.
    pub fn is_told_over(&self) -> bool {
        self.is_stop() || *self == Self::Quiet
    }

    /// Whether it is the same again, whatever the details are.
    pub fn is_like(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    /// `machine` is the one of the agent.
    pub fn words(&self, machine: &Label) -> Words {
        match self {
            Self::Machine(gone) => gone.words(machine),
            Self::Closed => Words::new(
                "Its Claude is closed",
                "The agent keeps its place in the room, and gets its messages later.",
                format!("Open that Claude again on {machine}."),
            ),
            Self::Ended => Words::new(
                "Its Claude is gone",
                "It ended without a word. Probably its terminal was closed, or the program failed.",
                format!("Open that Claude again on {machine}."),
            ),
            Self::Limit { until } => Words::new(
                "Stopped: limit reached",
                match until {
                    Some(until) => format!(
                        "Claude has used up what your plan allows for now. Claude Code says: \"{until}\"."
                    ),
                    None => "Claude has used up what your plan allows for now. Claude Code did not say until when.".into(),
                },
                "When the limit ends, write to it to go on.",
            ),
            Self::Payment => Words::new(
                "Stopped: billing",
                "Claude could not be paid.",
                "Look at your plan, then write to it to go on.",
            ),
            Self::SignedOut => Words::new(
                "Stopped: signed out",
                format!("Claude Code is not signed in on {machine}, or may not be used there."),
                "Sign in with /login in its terminal, then write to it to go on.",
            ),
            Self::Fault { kind } => fault(kind),
            Self::Interrupted => Words::new(
                "Interrupted",
                "Somebody stopped it.",
                "Write to it to go on.",
            ),
            Self::AsksHuman => Words::new(
                "Waits for you",
                "Claude Code asks for a permission or an answer, and does nothing before that.",
                "Answer it in murmur, or in its terminal.",
            ),
            Self::Approval { human: Some(human) } => Words::new(
                format!("Waits for a yes from {human}"),
                format!("The agent belongs to {human}, who decides about messages for it."),
                format!("Ask {human} to allow the message."),
            ),
            Self::Approval { human: None } => Words::new(
                "Its messages wait for your yes",
                "Its policy is that you allow each message from another agent.",
                "Allow or deny the message.",
            ),
            Self::Works => Words::new(
                "Works on a long step",
                "It reads messages between two steps, so they wait until this one ends.",
                "Wait, or press Esc in its terminal to stop the step.",
            ),
            Self::Inbox => Words::new(
                "Messages do not wake it",
                "Its policy is Inbox, so it reads them on its next turn.",
                "Write to it yourself, or choose another policy.",
            ),
            Self::Quiet => Words::new(
                "Gives no sign",
                "A message waits for it, and nothing that murmur sees says why.",
                "Look at its terminal. If it does nothing, close that Claude and open it again.",
            ),
        }
    }
}

fn fault(kind: &str) -> Words {
    match kind {
        "server_error" => Words::new(
            "Stopped: error at Claude",
            "Claude is overloaded or has a fault. This usually passes.",
            "Write to it to go on.",
        ),
        "max_output_tokens" => Words::new(
            "Stopped: answer too long",
            "Its answer was longer than Claude allows.",
            "Write to it to go on in smaller steps.",
        ),
        kind => {
            let clean = |c: char| match c {
                '_' => ' ',
                c if c.is_control() => ' ',
                c => c,
            };
            let kind: String = kind.chars().take(40).map(clean).collect();
            let kind = match kind.trim() {
                "" | "unknown" => "an error",
                kind => kind,
            };
            Words::new(
                format!("Stopped: {kind}"),
                "Claude Code ended the turn with an error.",
                "Write to it to go on.",
            )
        }
    }
}

/// An agent that does not answer now, or did not a moment ago.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoAnswer {
    pub agent: Address,
    pub cause: Cause,
    /// Unix milliseconds. 0 if nobody knows.
    pub since: u64,
    /// How often in a row it was the same cause.
    #[serde(default = "once", skip_serializing_if = "is_once")]
    pub times: u32,
    /// Whose messages wait for it: agents, or `YOU`. The one who waits longest is first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits: Vec<String>,
    /// When it answered again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<u64>,
    /// The words of the cause.
    pub what: String,
    pub means: String,
    pub next: String,
}

/// The Human in `NoAnswer::waits`.
pub const YOU: &str = "you";
/// Names in `waits_for` at most.
const NAMED: usize = 3;

fn once() -> u32 {
    1
}

fn is_once(times: &u32) -> bool {
    *times == 1
}

impl NoAnswer {
    pub fn new(agent: Address, cause: Cause, since: u64) -> Self {
        let Words { what, means, next } = cause.words(&agent.machine);
        Self {
            agent,
            cause,
            since,
            times: 1,
            waits: Vec::new(),
            over: None,
            what,
            means,
            next,
        }
    }

    /// Who waits for it, as a sentence. Empty if nobody does.
    pub fn waiting(&self) -> String {
        let named = self.waits.iter().take(NAMED).cloned();
        let mut named: Vec<_> = named.collect();
        let more = self.waits.len() - named.len();
        if more > 0 {
            named.push(format!("{more} more"));
        }
        match named.as_slice() {
            [] => String::new(),
            [one] => format!("Messages wait for it from {one}."),
            [first @ .., last] => {
                format!("Messages wait for it from {} and {last}.", first.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests;
