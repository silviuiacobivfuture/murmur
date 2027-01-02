//! Messages without an address, and the agent that finds who gets them.

use std::path::PathBuf;

use clap::{Args, Subcommand};

use super::{On, Wanted};

const ROUTER: &str = "\
Examples:
  murmur router on                          From now on it takes what you write without an address
  murmur tell \"The search is slow\"         Write to it
  murmur router chat                        What you and the router wrote, and who got what
  murmur router --model haiku               Another model
  murmur router move 3f9c2a-7 api@desk      Send this message to another agent

The router is a Claude in no room. It starts when you write the first time, and it uses
your plan. It hands on your words and cannot decide anything for you.";

#[derive(Debug, Args)]
pub struct Tell {
    /// The message; leave it out to read standard input
    pub text: Option<String>,
    /// Attach a file; can be repeated
    #[arg(long = "file", short, value_name = "PATH")]
    pub files: Vec<PathBuf>,
    /// As in `murmur send`
    #[arg(long)]
    pub ask_each: bool,
    /// Only say who would get it, and send nothing
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
#[command(after_help = ROUTER)]
pub struct Router {
    #[command(subcommand)]
    pub command: Option<RouterCommand>,
    /// The model with which it finds the agent
    #[arg(long, value_name = "MODEL", conflicts_with = "usual")]
    pub model: Option<String>,
    #[command(flatten)]
    pub wanted: Wanted,
    #[command(flatten)]
    pub on: On,
}

#[derive(Debug, Subcommand)]
pub enum RouterCommand {
    /// Turn it on; if it could not start, this starts it again
    On,
    /// Turn it off, and close its Claude
    Off,
    /// Show you who gets a message of `murmur tell` before every message
    Always,
    /// Show you who gets it only if murmur is not sure
    Unsure,
    /// Show what you and the router wrote, and which agent got each message
    Chat {
        /// How many entries
        #[arg(long, short = 'n', default_value_t = 20, value_name = "COUNT")]
        limit: u16,
        /// Show whole texts
        #[arg(long)]
        full: bool,
    },
    /// List all agents that can get a message, in all rooms
    Agents,
    /// Send a message that you wrote to the router to another agent
    Move {
        /// Its ID, from `murmur router chat`
        message: String,
        /// Who gets it, such as api@desk
        agent: String,
        /// The room of that agent, if it is in several
        room: Option<String>,
    },
}
