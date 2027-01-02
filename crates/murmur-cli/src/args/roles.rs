//! Commands about who leads, and about what waits for a yes.

use std::path::PathBuf;

use clap::{ArgGroup, Args, Subcommand, ValueEnum};

use super::Yes;

pub const REQUESTS: &str = "\
Examples:
  murmur requests                      What waits, and what a yes would do
  murmur requests accept 3f9c2a-7      Shows it once more, and asks you
  murmur requests deny SHOP-12 \"Not this month\"

Only you can answer, by hand in a terminal, in the window, or on the page or your
phone. After a no to a change, agents cannot ask for the same for a day.";

const LEAD: &str = "\
Examples:
  murmur lead                   Who leads
  murmur lead api@desk          This agent leads from now on
  murmur lead --start laptop    Start a new Claude that leads, on laptop

If the lead is gone, murmur starts another one by itself.";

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
        /// What is missing, why not, or what to do instead. The agent that asked gets it
        why: Option<String>,
    },
    /// Put away your proposal for a text, or an answer to it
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
    /// Start a new Claude that leads, on this machine [default: where you
    /// type it]
    #[arg(long, value_name = "MACHINE", num_args = 0..=1, default_missing_value = "")]
    pub start: Option<String>,
    /// With --start: a folder that `murmur agents folders` lists
    /// [default: murmur's own]
    #[arg(long, value_name = "FOLDER", conflicts_with_all = ["agent", "wait", "on"], requires = "start")]
    pub folder: Option<PathBuf>,
    /// With --start: open a window for it, whatever `murmur config` says
    #[arg(long, conflicts_with_all = ["agent", "wait", "on", "no_window"], requires = "start")]
    pub window: bool,
    /// With --start: run it in the background, whatever `murmur config` says
    #[arg(long, conflicts_with_all = ["agent", "wait", "on"], requires = "start")]
    pub no_window: bool,
    /// Ask no more about the one that is gone until it was back
    #[arg(long)]
    pub wait: bool,
    /// Show what leads wrote down for the next one
    #[arg(long, conflicts_with_all = ["agent", "start", "wait", "on"])]
    pub notes: bool,
    /// Before 0.9 you chose a machine for new leads. Now this says what to do instead.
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
