//! The options of `murmur send` for a subagent.

use clap::Args;

#[derive(Debug, Args)]
pub struct Aside {
    /// Write to one running subagent of the agent: its ID from `murmur agents`,
    /// or the start of its ID or kind. The agent does not see the message
    #[arg(
        long,
        value_name = "SUBAGENT",
        conflicts_with_all = ["files", "sender", "reply_to", "ask_each"]
    )]
    pub to_subagent: Option<String>,
    /// With --to-subagent: ask the agent to give the message to the subagent.
    /// This also reaches a subagent that ended
    #[arg(long, requires = "to_subagent")]
    pub through_agent: bool,
}
