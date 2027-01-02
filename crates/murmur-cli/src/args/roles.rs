//! Commands about what only one machine or agent can be.

use std::path::PathBuf;

use clap::{ArgGroup, Args, Subcommand, ValueEnum};

use super::Yes;

const MAIN: &str = "\
Examples:
  murmur main                       Which machine it is, and who stands in for it
  murmur main laptop                Ask to make laptop the main machine
  murmur main order laptop server   Who takes over first

Asking moves nothing yet. You accept it on both machines with `murmur requests`,
or once on the page or your phone.";

pub const REQUESTS: &str = "\
Examples:
  murmur requests                      What waits, and what a yes would do
  murmur requests accept 3f9c2a-7      Shows it once more, and asks you
  murmur requests deny SHOP-12 \"Not this month\"

Only you can answer, by hand in a terminal, in the window, or on the page or your
phone. A request to move a role counts in a terminal for this machine alone, and
ends by itself after 10 minutes. After a no to a change, agents cannot ask for the
same for a day.";

const LEAD: &str = "\
Examples:
  murmur lead                   Who leads, and where a new one starts
  murmur lead api@desk          This agent leads from now on
  murmur lead --start laptop    Start a new Claude that leads, on laptop
  murmur lead --on laptop       Ask that new ones start on laptop from now on

Asking with --on moves nothing yet. You accept it on both machines with `murmur
requests`, or once on the page or your phone.";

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
    /// Say yes, after murmur showed what it does
    Accept {
        id: String,
        /// For a text about how agents work: change it first, in your editor
        #[arg(long)]
        edit: bool,
        /// For such a text: what to tell the one who asked
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Say no, which ends the request on all machines
    Deny {
        id: String,
        /// For a task or a text about how agents work: what is missing, or why not
        why: Option<String>,
    },
    /// Take back your own request to move a role, or your proposal for a text
    Withdraw { id: String },
}

#[derive(Debug, Args)]
#[command(
    after_help = LEAD,
    group(ArgGroup::new("what").args(["agent", "start", "wait", "on"]))
)]
pub struct Lead {
    /// This agent leads from now on
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: Option<String>,
    /// Start a new Claude that leads, on this machine [default: where new
    /// ones start]
    #[arg(long, value_name = "MACHINE", num_args = 0..=1, default_missing_value = "")]
    pub start: Option<String>,
    /// With --start: a folder that `murmur agents folders` lists
    /// [default: murmur's own]
    #[arg(long, value_name = "FOLDER", conflicts_with_all = ["agent", "wait", "on"], requires = "start")]
    pub folder: Option<PathBuf>,
    /// With --start: run it in the background instead of in a window
    #[arg(long, conflicts_with_all = ["agent", "wait", "on"], requires = "start")]
    pub no_window: bool,
    /// Ask no more about the one that is gone until it was back
    #[arg(long)]
    pub wait: bool,
    /// Show what leads wrote down for the next one
    #[arg(long, conflicts_with_all = ["agent", "start", "wait", "on"])]
    pub notes: bool,
    /// Ask that new ones start on this machine if you name no other
    #[arg(long, value_name = "MACHINE", hide = true)]
    pub on: Option<String>,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}
