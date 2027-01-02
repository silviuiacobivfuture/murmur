//! What a room is for, who does what in it, and its tasks.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use murmur_core::Label;
use murmur_proto::{Language, Sender, WorkRole};

use super::{
    CheckWord, Entry, GateWord, LevelWord, On, PaceWords, PhaseWord, RoomModel, Share, Switch,
    Templates, Yes, levels, share,
};
use crate::CliError;

pub const ROOM: &str = "\
Examples:
  murmur room                                All about the room, and what it lacks
  murmur room set purpose \"Everything that customers see\"
  murmur room role web@laptop reviewer
  murmur room project api@desk SHOP
  murmur room tasks on
  murmur room template use build

`murmur policy set <policy> @all` chooses what happens with messages between all
agents of the room.";

const SET: &str = "\
Examples:
  murmur room set purpose \"Everything that customers see\"
  murmur room set rules --file rules.md
  murmur room set language ro
  murmur room set rules --back        Put back the text before this one

Languages: ro, en, de, fr, es, it. An empty text \"\" removes what is there.";

const ROLE: &str = "\
Examples:
  murmur room role api@desk worker reviewer
  murmur room role web@laptop none

Nobody reviews their own work, whatever their roles are.";

const PROJECT: &str = "\
Examples:
  murmur room project api@desk          Choose from the projects in Plane
  murmur room project api@desk SHOP
  murmur room project api@desk none

An agent works in one project. The lead needs none, since it covers all of them.";

/// In whose name something is written.
#[derive(Debug, Default, Args)]
pub struct Writer {
    /// Write as this agent on this machine, instead of as yourself
    #[arg(long = "as", value_name = "AGENT")]
    pub by: Option<String>,
}

impl Writer {
    pub fn sender(&self) -> Result<Sender, CliError> {
        sender(self.by.as_ref())
    }
}

fn sender(agent: Option<&String>) -> Result<Sender, CliError> {
    let agent = agent.map(|name| name.parse::<Label>()).transpose()?;
    Ok(agent.map_or(Sender::User, Sender::Agent))
}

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
        sender(self.by.as_ref())
    }
}

/// How a new room is protected. What is left out is asked for.
#[derive(Debug, Clone, Copy, Default, Args)]
pub struct Protection {
    /// Until 0.6 a room had its own password. Your murmur password counts now
    #[arg(long, hide = true, conflicts_with = "password_stdin")]
    pub default_password: bool,
    /// Give a new room your default PIN, see `murmur defaults`
    #[arg(long, conflicts_with = "no_pin")]
    pub default_pin: bool,
    /// Do not offer to set a PIN
    #[arg(long)]
    pub no_pin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RoomText {
    /// What the room is there for
    Purpose,
    /// How an agent knows that work is finished
    Done,
    /// What every agent keeps to
    Rules,
    /// In which the agents write tasks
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
    pub fn role(self) -> Option<WorkRole> {
        match self {
            Self::Worker => Some(WorkRole::Worker),
            Self::Reviewer => Some(WorkRole::Reviewer),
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

#[derive(Debug, Subcommand)]
pub enum Room {
    /// Show all about this room: who is in it, what it is for, and what it lacks
    Show,
    /// List the rooms of this machine
    List {
        #[command(flatten)]
        on: On,
    },
    /// Create one more room on this machine
    New {
        name: String,
        /// Begin with the texts, roles and settings of this template, see
        /// `murmur room template`
        #[arg(long, value_name = "TEMPLATE", conflicts_with = "on_machine")]
        template: Option<String>,
        #[command(flatten)]
        entry: Entry,
        #[command(flatten)]
        protection: Protection,
        #[command(flatten)]
        on: On,
    },
    /// Choose which Claude sessions of a machine are agents of the room, and who leads
    Agents {
        #[command(flatten)]
        on: On,
    },
    /// Write what the room is for, what done means, its rules, or its language
    #[command(after_help = SET)]
    Set {
        what: RoomText,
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
        writer: Writer,
    },
    /// Choose what an agent does with tasks. Several roles are possible
    #[command(after_help = ROLE)]
    Role {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// All of its roles from now on
        #[arg(required = true)]
        roles: Vec<RoleWord>,
        #[command(flatten)]
        writer: Writer,
    },
    /// Choose the project of Plane that an agent works in
    #[command(after_help = PROJECT)]
    Project {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// Its key, such as SHOP, or `none`; leave it out to choose from a list
        #[arg(value_name = "PROJECT")]
        project: Option<String>,
        /// The state in Plane that means Review, or `none` to mark that with a
        /// label [default: what murmur finds]
        #[arg(long, value_name = "STATE")]
        review: Option<String>,
        #[command(flatten)]
        asker: Asker,
    },
    /// Turn tasks from Plane on or off
    Tasks {
        switch: Switch,
        #[command(flatten)]
        asker: Asker,
    },
    /// Choose who marks a task as done
    Finisher {
        who: FinisherWord,
        #[command(flatten)]
        asker: Asker,
    },
    /// Show or set how strictly murmur checks the work in a project
    #[command(after_help = levels::LEVEL)]
    Level {
        /// Its key, such as SHOP; leave it out to see all
        project: Option<String>,
        level: Option<LevelWord>,
    },
    /// Turn one check of a project on or off, or let its open tasks pass it once
    #[command(after_help = levels::CHECK)]
    Check {
        /// Its key, such as SHOP
        project: String,
        check: CheckWord,
        switch: GateWord,
    },
    /// Show or set the command that agents run before they finish a task
    #[command(after_help = levels::PROGRAM)]
    Program {
        /// Its key, such as SHOP
        project: String,
        /// Such as "scripts/check.sh"; leave it out to see what it is
        command: Option<String>,
        /// Take the command away
        #[arg(long, conflicts_with = "command")]
        none: bool,
    },
    /// Show or set when agents write and when they test in a project
    #[command(after_help = levels::PACE)]
    Pace {
        /// Its key, such as SHOP; leave it out to see all
        project: Option<String>,
        phase: Option<PhaseWord>,
        #[command(flatten)]
        words: PaceWords,
    },
    /// Choose whether the lead may begin tasks that others wrote in Plane
    Others {
        what: Others,
        #[command(flatten)]
        asker: Asker,
    },
    /// Texts and roles for a room: use them, keep your own, share them
    Template {
        #[command(subcommand)]
        command: Option<Templates>,
    },
    /// Give a room another name. Everything in it stays
    Rename {
        room: String,
        name: String,
        #[command(flatten)]
        asker: Asker,
        #[command(flatten)]
        on: On,
    },
    /// Give another person access to your agents in this room
    #[command(after_help = share::SHARE)]
    Share(Share),
    /// Show who has access to your agents in this room, and whose you have
    People {
        /// Show what this person had your agents do
        person: Option<String>,
    },
    /// Show or set the model and the effort with which new agents start
    Model(RoomModel),
    /// End the access of a person at once
    Unshare { person: String },
    /// Until 0.6 each room had one. `murmur password` changes the one for all
    #[command(hide = true)]
    Password {
        /// Read the password of now from standard input, and the new one from the line below
        #[arg(long)]
        password_stdin: bool,
    },
}

/// Both are always typed on a terminal, so none of these takes one.
#[derive(Debug, Clone, Copy, Subcommand)]
pub enum Defaults {
    /// Show which of them are set
    Show,
    /// Remove the default password, which counts for nothing since 0.7
    #[command(hide = true)]
    Password {
        /// Remove it instead
        #[arg(long)]
        clear: bool,
    },
    /// Set or change the PIN that new rooms can take
    Pin {
        /// Remove it instead
        #[arg(long)]
        clear: bool,
    },
}

/// By its code, or by its own name for itself.
pub fn language(typed: &str) -> Option<Language> {
    let typed = typed.trim().to_lowercase();
    let mut all = Language::ALL.into_iter();
    all.find(|one| one.code() == typed || one.name().to_lowercase() == typed)
}

#[derive(Debug, Default, Args)]
pub struct Leave {
    #[command(flatten)]
    pub on: On,
    #[command(flatten)]
    pub yes: Yes,
}
