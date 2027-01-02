//! Commands about who leads, and about what waits for a yes.

use clap::{Args, Subcommand, ValueEnum};

pub const REQUESTS: &str = "\
Examples:
  murmur requests                      What waits, and what a yes would do
  murmur requests accept 3f9c2a-7      Shows it once more, and asks you
  murmur requests deny SHOP-12 \"Not this month\"

Only you can answer, by hand in a terminal, in the window, or on the page or your
phone. After a no to a change, agents cannot ask for the same for a day.";

const LEAD: &str = "\
Each room always has one lead. murmur chooses it and its machine by itself, by how reliable
your machines are. If the lead is gone, murmur gives the room another one.

Examples:
  murmur lead            Who leads, where, and why
  murmur lead --notes    What leads wrote down for the next one";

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
#[command(after_help = LEAD)]
pub struct Lead {
    /// Show what leads wrote down for the next one
    #[arg(long)]
    pub notes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}
