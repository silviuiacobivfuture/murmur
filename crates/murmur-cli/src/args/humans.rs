//! Other Humans, and how they come in.

use clap::{Args, Subcommand};

use super::{On, Yes};

#[derive(Debug, Args)]
pub struct Invite {
    /// What to call them; leave it out for another machine of your own in a
    /// room that you were invited to
    pub human: Option<String>,
    /// What they should call you
    #[arg(long = "as", value_name = "NAME", requires = "human")]
    pub own: Option<String>,
    /// Make an invitation useless that nobody has used yet
    #[arg(long)]
    pub cancel: bool,
    /// Read your murmur password from the first line of standard input
    #[arg(long)]
    pub password_stdin: bool,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Args)]
pub struct Accept {
    /// The invitation; leave it out to be asked for it
    pub code: Option<String>,
    /// This machine's name in the room [default: its tailnet name]
    #[arg(long, value_name = "NAME")]
    pub machine: Option<String>,
    #[command(flatten)]
    pub yes: Yes,
    #[command(flatten)]
    pub on: On,
}

#[derive(Debug, Subcommand)]
pub enum Humans {
    /// Show who is in the room, and with which machines
    List,
    /// Choose what the others call you
    Name { name: String },
    /// Remove an invited Human and all of their machines
    Remove {
        human: String,
        #[command(flatten)]
        yes: Yes,
    },
}
