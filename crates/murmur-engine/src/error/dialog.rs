//! What can go wrong with a question or permission of Claude Code.

use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogError {
    Closed,
    Invalid,
    TooLarge,
    Expired,
}

impl DialogError {
    /// Code, message, reason and fix.
    fn parts(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Closed => (
                "dialog.closed",
                "this was answered already",
                "the first answer counts, here or in the terminal",
                "nothing",
            ),
            Self::Invalid => (
                "dialog.invalid",
                "this answer does not fit the question",
                "every question needs an answer that it offers, or one of your own",
                "answer all of them and send it again",
            ),
            Self::TooLarge => (
                "dialog.too_large",
                "this question is too large for murmur",
                "it is never shortened, since you would not see all of it",
                "answer it in the terminal",
            ),
            Self::Expired => (
                "dialog.expired",
                "nobody allowed this in time",
                "a tool waits for 10 minutes, and is then denied",
                "tell the orchestrator to try again",
            ),
        }
    }
}

impl fmt::Display for DialogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.parts().1)
    }
}

impl std::error::Error for DialogError {}

impl Diagnostic for DialogError {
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
