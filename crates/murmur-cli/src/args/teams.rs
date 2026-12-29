//! What a team is for, who does what in it, and its tasks.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use murmur_core::Label;
use murmur_proto::{Language, Sender, TeamRole};

use super::{Switch, Yes};
use crate::CliError;

const SET: &str = "\
Examples:
  murmur teams set shop purpose \"Everything that customers see\"
  murmur teams set shop rules --file rules.md
  murmur teams set shop language ro
  murmur teams set shop rules --back        Put back the text before this one

Languages: ro, en, de, fr, es, it. An empty text \"\" removes what is there.";

const ROLE: &str = "\
Examples:
  murmur teams role shop api@desk worker reviewer
  murmur teams role shop web@laptop none

Nobody reviews their own work, whatever their roles are.";

const PROJECT: &str = "\
Examples:
  murmur teams project shop add SHOP
  murmur teams project shop remove SHOP

`murmur plane look` lists the projects that murmur can reach.";

/// What a change in the name of an agent needs.
#[derive(Debug, Default, Args)]
pub struct Asker {
    /// Ask as this agent on this machine, instead of as yourself
    #[arg(long = "as", value_name = "AGENT")]
    pub by: Option<String>,
    /// Why, for the Human who decides
    #[arg(long, value_name = "TEXT")]
    pub why: Option<String>,
}

impl Asker {
    pub fn sender(&self) -> Result<Sender, CliError> {
        let agent = self.by.as_ref();
        let agent = agent.map(|name| name.parse::<Label>()).transpose()?;
        Ok(agent.map_or(Sender::User, Sender::Agent))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TeamText {
    /// What the team is there for
    Purpose,
    /// How a member knows that work is finished
    Done,
    /// What every member keeps to
    Rules,
    /// In which the members write tasks
    Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RoleWord {
    /// Does tasks
    Worker,
    /// Checks the tasks of others
    Reviewer,
    /// Gets no tasks
    None,
}

impl RoleWord {
    pub fn role(self) -> Option<TeamRole> {
        match self {
            Self::Worker => Some(TeamRole::Worker),
            Self::Reviewer => Some(TeamRole::Reviewer),
            Self::None => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FinisherWord {
    /// Done once a reviewer accepts it
    Reviewer,
    /// Each finished task waits for you
    Me,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Others {
    /// You are asked before one begins
    Ask,
    /// The lead begins them
    Begin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AddRemove {
    Add,
    Remove,
}

/// Those of `murmur teams` that change what a team has. What lets more pass
/// without the Human is shown first, and waits for their yes.
#[derive(Debug, Subcommand)]
pub enum TeamWork {
    /// Show all about a team: texts, members, roles, approvals and tasks
    Show { team: String },
    /// Write what a team is for, what done means, its rules, or its language
    #[command(after_help = SET)]
    Set {
        team: String,
        what: TeamText,
        /// The text; leave it out to read standard input
        #[arg(conflicts_with_all = ["file", "back"])]
        text: Option<String>,
        /// Read the text from this file
        #[arg(long, value_name = "PATH", conflicts_with = "back")]
        file: Option<PathBuf>,
        /// Put back the text before this one
        #[arg(long)]
        back: bool,
        #[command(flatten)]
        asker: Asker,
    },
    /// Choose what a member does with tasks. Several roles are possible
    #[command(after_help = ROLE)]
    Role {
        team: String,
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// All of its roles from now on
        #[arg(required = true)]
        roles: Vec<RoleWord>,
        #[command(flatten)]
        asker: Asker,
    },
    /// Give a team another name. Messages and settings stay with it
    Rename {
        team: String,
        name: String,
        #[command(flatten)]
        asker: Asker,
    },
    /// Delete a team with its texts, roles and settings. Its agents stay
    Delete {
        team: String,
        #[command(flatten)]
        yes: Yes,
        #[command(flatten)]
        asker: Asker,
    },
    /// Turn tasks from Plane on or off for a team
    Tasks {
        team: String,
        switch: Switch,
        #[command(flatten)]
        asker: Asker,
    },
    /// Give a team a project of Plane, or take one away
    #[command(after_help = PROJECT)]
    Project {
        team: String,
        what: AddRemove,
        /// Its key, such as SHOP
        project: String,
        /// The state in Plane that means Review, or `none` to mark that with a
        /// label [default: what murmur finds]
        #[arg(long, value_name = "STATE")]
        review: Option<String>,
        #[command(flatten)]
        asker: Asker,
    },
    /// Choose who marks a task as done
    Finisher {
        team: String,
        who: FinisherWord,
        #[command(flatten)]
        asker: Asker,
    },
    /// Choose whether the lead may begin tasks that others wrote in Plane
    Others {
        team: String,
        what: Others,
        #[command(flatten)]
        asker: Asker,
    },
}

/// By its code, or by its own name for itself.
pub fn language(typed: &str) -> Option<Language> {
    let typed = typed.trim().to_lowercase();
    let mut all = Language::ALL.into_iter();
    all.find(|one| one.code() == typed || one.name().to_lowercase() == typed)
}
