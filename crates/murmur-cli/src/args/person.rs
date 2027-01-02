//! Writing to other people in the room.

use std::path::PathBuf;

use clap::Subcommand;

use super::Yes;

pub const PERSON: &str = "\
Examples:
  murmur person write ann \"Lunch at one?\"
  murmur person write ann --file plan.pdf
  murmur person read ann                      What you both wrote
  murmur person block ann                     Get nothing from them

Only you and that person can read it, on your machines and on theirs. No agent gets it.
`murmur humans` shows who is in the room.";

#[derive(Debug, Subcommand)]
pub enum Person {
    /// Write to another person in the room, and not to an agent
    Write {
        person: String,
        /// The text; leave it out or write - to read it from standard input
        text: Option<String>,
        /// Attach a file or a folder; use it again for more
        #[arg(long = "file", short, value_name = "PATH")]
        files: Vec<PathBuf>,
        /// The ID of the message that this answers
        #[arg(long, value_name = "ID")]
        reply_to: Option<String>,
    },
    /// Show what you and a person wrote to each other
    Read {
        person: String,
        /// How many of the newest messages
        #[arg(long, short = 'n', default_value_t = 20, value_parser = clap::value_parser!(u16).range(1..=100))]
        limit: u16,
        /// Do not tell them that you read it
        #[arg(long)]
        peek: bool,
        /// Also save the files of these messages in this folder
        #[arg(long, value_name = "FOLDER")]
        save: Option<PathBuf>,
    },
    /// Get no message from a person any more; they are not told
    Block {
        person: String,
        #[command(flatten)]
        yes: Yes,
    },
    /// Get the messages of a person again, also those that waited
    Unblock { person: String },
}
