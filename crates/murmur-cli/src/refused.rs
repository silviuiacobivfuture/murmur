//! What only the Human may do, and where they can do it instead.

use std::fmt;

use murmur_core::Diagnostic;

use crate::CliError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A script, or a program inside Claude Code, asked for it.
    ByHand,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ByHand => f.write_str("only you can do this, by hand in a terminal"),
        }
    }
}

impl std::error::Error for Refused {}

impl From<Refused> for CliError {
    fn from(error: Refused) -> Self {
        Self::Refused(error)
    }
}

impl Diagnostic for Refused {
    fn code(&self) -> &'static str {
        match self {
            Self::ByHand => "cli.by_hand",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::ByHand => "agents and scripts can run this command too, and must not decide it",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::ByHand => "run it yourself in a terminal, outside Claude Code and without \
                             --json, or use the window or the page"
                .into(),
        }
    }
}
