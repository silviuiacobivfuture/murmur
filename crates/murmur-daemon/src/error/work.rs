//! What can go wrong when somebody reads what an agent did.

use std::fmt;

use murmur_core::{Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkError {
    PinNeeded,
    Outdated(Label),
    Missing,
    Busy,
    Away(Label),
}

impl WorkError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, &'static str, &'static str) {
        match self {
            Self::PinNeeded => (
                "work.pin_needed",
                "reading this from another machine needs a PIN".into(),
                "it can hold passwords and files, and only a PIN shows that it is you",
                "run `murmur pin set`",
            ),
            Self::Outdated(name) => (
                "work.outdated",
                format!("murmur on {name} is too old for this"),
                "it cannot show what its agents do",
                "run `murmur update --everywhere`",
            ),
            Self::Missing => (
                "work.missing",
                "there is nothing to show for this agent".into(),
                "it did nothing yet, or its Claude Code keeps no transcript",
                "wait until it has worked, or start it again",
            ),
            Self::Busy => (
                "work.busy",
                "too many are reading at once".into(),
                "a machine shows this to 8 at a time, and to 2 of each other machine",
                "close another view, or try again",
            ),
            Self::Away(name) => (
                "work.away",
                format!("{name} cannot be reached"),
                "what an agent did stays on its machine",
                "switch it on, then try again",
            ),
        }
    }
}

impl fmt::Display for WorkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().1)
    }
}

impl std::error::Error for WorkError {}

impl Diagnostic for WorkError {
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
