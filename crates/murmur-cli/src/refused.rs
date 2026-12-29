//! What only the Human may do, and where they can do it instead.

use std::fmt;

use murmur_core::{Diagnostic, Label};

use crate::{CliError, text::clean};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A script, or a program inside Claude Code, asked for it.
    ByHand,
    /// The machine that has the role is gone, so no other machine can confirm
    /// what a program here says.
    PageOnly { to: Label, page: Option<String> },
    /// The daemon has the same for it.
    UnknownTeam(Label),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ByHand => f.write_str("only you can do this, by hand in a terminal"),
            Self::PageOnly { .. } => f.write_str("this can only be accepted on the page"),
            Self::UnknownTeam(team) => write!(f, "there is no team @{team}"),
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
            Self::PageOnly { .. } => "role.page_only",
            Self::UnknownTeam(_) => "team.unknown",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::ByHand => "agents and scripts can run this command too, and must not decide it",
            Self::PageOnly { .. } => {
                "the machine that has the role is away, and a program could answer here in your \
                 name"
            }
            Self::UnknownTeam(_) => "it was renamed or deleted, or the name has a mistake in it",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::ByHand => "run it yourself in a terminal, outside Claude Code and without \
                             --json, or use the window or the page"
                .into(),
            Self::PageOnly { to, page } => {
                let page = page.as_ref().map(|page| format!(" at {}", clean(page)));
                format!(
                    "open the page of {to}{} on your phone or in a browser, and accept it there",
                    page.unwrap_or_default()
                )
            }
            Self::UnknownTeam(_) => "run `murmur teams` to see them. `murmur teams add <team> \
                                     <agent@machine>` creates one"
                .into(),
        }
    }
}
