//! Sending a message, and what can still be done with one that the Human wrote.

use std::path::PathBuf;

use clap::{Args, Subcommand};

use super::Aside;

pub const MESSAGES: &str = "\
IDs are in `murmur history`. The ID of one message to a group means the message to all of its agents.

Examples:
  murmur messages edit 3f9c2a-7 \"Use the new price list\"
  murmur messages take-back 3f9c2a-7
  murmur messages again 3f9c2a-7";

#[derive(Debug, Subcommand)]
pub enum Messages {
    /// Send other words in place of a message that no agent has yet
    Edit {
        #[arg(value_name = "ID")]
        message: String,
        /// The new text; `-` reads standard input
        text: Option<String>,
    },
    /// Stop a message that no agent has yet
    TakeBack {
        #[arg(value_name = "ID")]
        message: String,
    },
    /// Send a message that did not arrive again, with the same files
    Again {
        #[arg(value_name = "ID")]
        message: String,
    },
}

#[derive(Debug, Args)]
pub struct Send {
    /// agent@machine, @all, or @project for those of one project, such as @shop
    pub to: String,
    /// The message; leave it out to read standard input
    pub text: Option<String>,
    /// Attach a file; can be repeated
    #[arg(long = "file", short, value_name = "PATH")]
    pub files: Vec<PathBuf>,
    /// Send as this agent on this machine instead of as yourself
    #[arg(long = "as", value_name = "AGENT")]
    pub sender: Option<String>,
    /// Answer an earlier message
    #[arg(long, value_name = "ID")]
    pub reply_to: Option<String>,
    /// Approve each message that agents write to each other because of this
    /// one. Otherwise they may work together on it without asking you
    #[arg(long, conflicts_with = "sender")]
    pub ask_each: bool,
    /// With --as: why the message is needed, shown to whoever approves it
    #[arg(long, value_name = "TEXT", requires = "sender")]
    pub why: Option<String>,
    #[command(flatten)]
    pub aside: Aside,
}
