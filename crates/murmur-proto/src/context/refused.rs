//! Why murmur does not change a text for agents.

use std::fmt;

use murmur_core::Diagnostic;

use super::{CONTEXT_WISHES_PER_DAY, KEPT_CONTEXTS, MAX_CONTEXT, MAX_CONTEXT_NOTE};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextRefused {
    /// It has so many characters.
    TooLong(usize),
    /// A reason or a note is too long.
    Note,
    /// A proposal adds nothing.
    Empty,
    /// It would change nothing.
    Same,
    /// It is not the text any more that the writer saw.
    Changed,
    /// The Human wrote it, and whoever writes now did not show the PIN.
    Unproven,
    NoVersion,
    /// The agent belongs to this other Human.
    NotYours(String),
    NoProposal,
    Answered,
    /// The same was refused less than a day ago.
    Repeated,
    /// So many proposals went to other Humans today.
    TooMany,
    /// Only Humans propose something for the agents of others.
    OnlyHumans,
}

impl fmt::Display for ContextRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong(count) => write!(
                f,
                "the text has {count} characters, not {MAX_CONTEXT} at most"
            ),
            Self::Note => write!(f, "the reason has more than {MAX_CONTEXT_NOTE} characters"),
            Self::Empty => f.write_str("there is nothing to add"),
            Self::Same => f.write_str("that is the text already"),
            Self::Changed => f.write_str("the text is not the one you saw"),
            Self::Unproven => f.write_str("the text for all agents was written with a PIN"),
            Self::NoVersion => f.write_str("there is no such version of the text"),
            Self::NotYours(human) => write!(f, "this agent belongs to {human}"),
            Self::NoProposal => f.write_str("there is no such proposal"),
            Self::Answered => f.write_str("this proposal was answered already"),
            Self::Repeated => f.write_str("the same proposal was refused today"),
            Self::TooMany => write!(
                f,
                "you made {CONTEXT_WISHES_PER_DAY} proposals to others today"
            ),
            Self::OnlyHumans => f.write_str("an agent cannot propose this"),
        }
    }
}

impl std::error::Error for ContextRefused {}

impl Diagnostic for ContextRefused {
    fn code(&self) -> &'static str {
        match self {
            Self::TooLong(_) => "context.too_long",
            Self::Note => "context.note_too_long",
            Self::Empty => "context.empty",
            Self::Same => "context.same",
            Self::Changed => "context.changed",
            Self::Unproven => "context.unproven",
            Self::NoVersion => "context.no_version",
            Self::NotYours(_) => "context.not_yours",
            Self::NoProposal => "context.no_proposal",
            Self::Answered => "context.answered",
            Self::Repeated => "context.repeated",
            Self::TooMany => "context.too_many",
            Self::OnlyHumans => "context.only_humans",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::TooLong(_) => "agents read it each time they start",
            Self::Note => "the Human reads it before they decide",
            Self::Empty => "the proposal has no text",
            Self::Same => "nothing would change",
            Self::Changed => "somebody wrote another one since, perhaps on another machine",
            Self::Unproven => "this room has no PIN, so murmur cannot tell that it is you",
            Self::NoVersion => {
                return format!("murmur keeps the last {KEPT_CONTEXTS} versions of each text");
            }
            Self::NotYours(_) => "each Human writes the texts of their own agents",
            Self::NoProposal => "it was withdrawn, or its agent or machine left the room",
            Self::Answered => "the first answer counts, on whichever machine it was given",
            Self::Repeated => "a no counts for a day",
            Self::TooMany => "nobody should be flooded with proposals",
            Self::OnlyHumans => "the agent belongs to another Human",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::TooLong(_) | Self::Note => "make it shorter",
            Self::Empty => "write what the agent has to know",
            Self::Same => "nothing to do",
            Self::Changed => "look at the present text, then write yours again",
            Self::Unproven => {
                "do it in a room with a PIN: `murmur --room NAME context edit global`"
            }
            Self::NoVersion => "run `murmur context show WHAT --versions`",
            Self::NotYours(_) => "propose a change: `murmur context propose AGENT@MACHINE`",
            Self::NoProposal | Self::Answered => "run `murmur requests` for those that wait",
            Self::Repeated | Self::TooMany => "talk to the other one, or try again tomorrow",
            Self::OnlyHumans => "ask your Human to propose it",
        }
        .into()
    }
}
