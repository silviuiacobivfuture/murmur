//! What can go wrong between people on the net who share no room.

use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AroundError {
    /// There is no such request of this Human.
    Unknown,
    /// They did not say yes.
    NoAnswer,
    AlreadyIn,
    AskedAlready,
    NameTaken,
    /// The room or the person is not shown any more.
    Gone,
    TooMany,
}

impl AroundError {
    /// Code, message, reason and fix.
    fn parts(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Unknown => (
                "around.unknown",
                "you have no such request",
                "it was taken back, or it is over",
                "run `murmur around requests` to see all",
            ),
            Self::NoAnswer => (
                "around.no_answer",
                "nobody said yes to this request yet",
                "you can enter the room only after its owner says yes",
                "wait for the answer; `murmur around requests` shows it",
            ),
            Self::AlreadyIn => (
                "around.already_in",
                "this machine is in that room already",
                "you can enter a room only once",
                "open the room",
            ),
            Self::AskedAlready => (
                "around.asked",
                "you asked already",
                "the request still waits for an answer",
                "wait, or take the request back with `murmur around take-back`",
            ),
            Self::NameTaken => (
                "around.name_taken",
                "somebody in that room has this name",
                "each person in a room needs a name of their own",
                "ask again with another name",
            ),
            Self::Gone => (
                "around.gone",
                "they do not show this any more",
                "the owner turned it off, or another machine has this address now",
                "look again with `murmur around`",
            ),
            Self::TooMany => (
                "around.too_many",
                "you have too many requests",
                "30 can be in the list at once",
                "take some back with `murmur around take-back`",
            ),
        }
    }
}

impl fmt::Display for AroundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.parts().1)
    }
}

impl std::error::Error for AroundError {}

impl Diagnostic for AroundError {
    fn code(&self) -> &'static str {
        self.parts().0
    }

    fn why(&self) -> String {
        self.parts().2.into()
    }

    fn fix(&self) -> String {
        self.parts().3.into()
    }
}
