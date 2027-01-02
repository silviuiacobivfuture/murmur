//! What there was.

use clap::Args;

#[derive(Debug, Args)]
pub struct Inbox {
    /// Only messages for this agent
    pub agent: Option<String>,
    /// Include messages that were already delivered, rejected or expired
    #[arg(long, short)]
    pub all: bool,
    #[command(flatten)]
    pub limit: Limit,
}

#[derive(Debug, Args)]
pub struct Limit {
    /// Show at most this many
    #[arg(long, short = 'n', default_value_t = 20, value_name = "COUNT",
          value_parser = clap::value_parser!(u16).range(1..=1000))]
    pub limit: u16,
}

#[derive(Debug, Args)]
pub struct History {
    #[command(flatten)]
    pub limit: Limit,
    /// Continue from an earlier page, as printed at its end
    #[arg(long, value_name = "POSITION")]
    pub before: Option<String>,
    /// Show long texts in full
    #[arg(long)]
    pub full: bool,
    /// Show only tasks, messages, texts and files with all of these words
    #[arg(long, value_name = "WORDS")]
    pub find: Option<String>,
    /// Show who did what to tasks, by day. With an agent, only what that one did
    #[arg(long, value_name = "AGENT", num_args = 0..=1, conflicts_with_all = ["find", "full"])]
    pub tasks: Option<Option<String>>,
}
