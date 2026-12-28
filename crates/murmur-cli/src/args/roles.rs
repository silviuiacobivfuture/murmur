//! Commands about what only one machine or agent can be.

use clap::{ArgGroup, Args, Subcommand, ValueEnum};

use super::Yes;

const MAIN: &str = "\
Examples:
  murmur main                       Which machine it is, and who stands in for it
  murmur main laptop                Ask to make laptop the main machine
  murmur main order laptop server   Who takes over first

Asking moves nothing yet. You accept it on both machines with `murmur requests`,
or once on the page or your phone.";

pub const HOME: &str = "\
Examples:
  murmur session home
  murmur session home laptop

Asking moves nothing yet. You accept it on both machines with `murmur requests`,
or once on the page or your phone.";

pub const REQUESTS: &str = "\
Example:
  murmur requests accept 3f9c2a-7

Only you can accept, by hand in a terminal, in the window, or on the page or your
phone. In a terminal it counts for this machine alone. A request ends by itself
after 10 minutes.";

const ORCHESTRATOR: &str = "\
Examples:
  murmur agents orchestrator api@desk
  murmur agents orchestrator --start laptop
  murmur agents orchestrator --wait";

pub const ALLOW_START: &str = "\
Example:
  murmur agents allow-start on

It counts for the machine where you type it. A new Claude uses your Claude plan,
needs a PIN in the session, and starts only when you ask for it.";

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true, after_help = MAIN)]
pub struct Main {
    #[command(subcommand)]
    pub command: Option<MainCommand>,
    /// Ask to make this machine the main one; leave it out to see how things are
    pub machine: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum MainCommand {
    /// Choose which machines take over first when the main one is away
    Order {
        /// The first choice first; leave them out to see the order
        #[arg(value_name = "MACHINE")]
        machines: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum Requests {
    /// Show the requests that wait for you
    List,
    /// Accept that a role moves, for this machine
    #[command(alias = "allow")]
    Accept { id: String },
    /// Refuse it, which ends the request on all machines
    #[command(alias = "refuse")]
    Deny { id: String },
    /// Take back a request that was made here
    #[command(alias = "cancel")]
    Withdraw { id: String },
}

#[derive(Debug, Args)]
#[command(
    after_help = ORCHESTRATOR,
    group(ArgGroup::new("what").required(true).args(["agent", "start", "wait"]))
)]
pub struct Orchestrator {
    /// This agent leads from now on
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: Option<String>,
    /// Start a new Claude that leads, on this machine [default: the session's
    /// home]
    #[arg(long, value_name = "MACHINE", num_args = 0..=1, default_missing_value = "")]
    pub start: Option<String>,
    /// With --start: the full path of a folder that `murmur agents allow-start`
    /// lists [default: murmur's own]
    #[arg(long, value_name = "FOLDER", conflicts_with_all = ["agent", "wait"], requires = "start")]
    pub folder: Option<String>,
    /// Ask no more about the one that is gone until it was back
    #[arg(long)]
    pub wait: bool,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}
