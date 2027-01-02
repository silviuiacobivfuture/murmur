//! What can still be done with a message that the Human wrote.

use clap::Subcommand;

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
