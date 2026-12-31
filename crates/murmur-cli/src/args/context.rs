//! The texts that tell agents how to work.

use std::{convert::Infallible, path::PathBuf, str::FromStr};

use clap::{Args, Subcommand};
use murmur_core::Address;
use murmur_proto::ContextOf;

use super::{Switch, Writer};
use crate::CliError;

pub const CONTEXT: &str = "\
Examples:
  murmur context                              All texts, and who wrote them
  murmur context edit global                  For all of your agents, in all rooms
  murmur context edit room                    For the agents of this room
  murmur context edit api@desk                For one agent
  murmur context help-me api@desk \"It reviews Rust code and never pushes\"
  murmur context show api@desk --as-read      Exactly what this agent gets
  murmur context back room                    Put back the text before this one
  murmur context propose web@laptop \"Answer in English\" --why \"I read no French\"

An agent gets the global text, then the text of the room, then its own text. If two
of them disagree, the later one wins. A text never gives an agent a right.";

/// `global`, `room`, or an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Which(String);

impl FromStr for Which {
    type Err = Infallible;

    fn from_str(typed: &str) -> Result<Self, Infallible> {
        Ok(Self(typed.trim().into()))
    }
}

impl Which {
    pub fn of(&self) -> Result<ContextOf, CliError> {
        Ok(match self.0.to_lowercase().as_str() {
            "global" => ContextOf::Global,
            "room" => ContextOf::Room,
            word if !word.contains('@') => {
                return Err(CliError::Usage {
                    message: format!("{word:?} has no text"),
                    fix: "name `global`, `room`, or an agent such as api@desk".into(),
                });
            }
            _ => ContextOf::Agent(self.0.parse::<Address>()?),
        })
    }
}

/// Where a new text comes from.
#[derive(Debug, Args)]
pub struct Text {
    /// The text; leave it out to read standard input
    #[arg(conflicts_with = "file")]
    pub text: Option<String>,
    /// Read the text from this file
    #[arg(long, value_name = "PATH")]
    pub file: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum Context {
    /// Show one text, or all of them
    Show {
        /// global, room, or AGENT@MACHINE
        #[arg(value_name = "WHAT")]
        of: Option<Which>,
        /// Show the last 20 versions too
        #[arg(long, requires = "of")]
        versions: bool,
        /// Show exactly what this agent gets
        #[arg(long, requires = "of", conflicts_with = "versions")]
        as_read: bool,
    },
    /// Write a text in your editor, which $VISUAL or $EDITOR names
    Edit {
        /// global, room, or AGENT@MACHINE
        #[arg(value_name = "WHAT")]
        of: Which,
    },
    /// Replace a text. An empty text "" removes it
    Set {
        /// global, room, or AGENT@MACHINE
        #[arg(value_name = "WHAT")]
        of: Which,
        #[command(flatten)]
        text: Text,
        #[command(flatten)]
        writer: Writer,
    },
    /// Put back an older version of a text
    Back {
        /// global, room, or AGENT@MACHINE
        #[arg(value_name = "WHAT")]
        of: Which,
        /// The version, see `show --versions` [default: the one before this one]
        #[arg(long, value_name = "ID")]
        to: Option<String>,
    },
    /// Let Claude write a text with you. You decide what is saved
    HelpMe {
        /// global, room, or AGENT@MACHINE
        #[arg(value_name = "WHAT")]
        of: Which,
        /// What you want, in your own words
        wish: Option<String>,
        /// Tell Claude about the room, its agents, their roles and projects
        #[arg(long)]
        facts: bool,
        /// Let Claude read the folder of the agent. It changes nothing there
        #[arg(long)]
        folder: bool,
    },
    /// Ask for a change of a text, also for an agent of another Human
    Propose {
        /// global, room, or AGENT@MACHINE
        #[arg(value_name = "WHAT")]
        of: Which,
        #[command(flatten)]
        text: Text,
        /// Replace the whole text, instead of adding to it
        #[arg(long)]
        instead: bool,
        /// Why, for the Human who decides
        #[arg(long, value_name = "TEXT")]
        why: Option<String>,
        #[command(flatten)]
        writer: Writer,
    },
    /// Choose if the other Humans of the room can read the text of your agent
    Share {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        switch: Switch,
    },
    /// Choose if subagents get the texts too, which costs tokens each time
    Subagents { switch: Switch },
}
