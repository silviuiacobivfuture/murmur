//! Writing to other people in the room.

use std::path::PathBuf;

use clap::Subcommand;

use super::{ShareTime, ShareWord, TrustWord, Yes, share::time};

pub const PERSON: &str = "\
Examples:
  murmur person write ann \"Lunch at one?\"
  murmur person write ann --file plan.pdf
  murmur person read ann                      What you both wrote
  murmur person block ann                     Get nothing from them
  murmur person ask-agent ann --why \"Check my plan\" --for 2h
  murmur person requests                      What you asked each other for
  murmur person lend 3f9a2c api --level full  Your yes to such a request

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
    /// Ask a person for one of their agents; they decide
    AskAgent {
        person: String,
        /// What you need the agent for; they read it before they decide
        #[arg(long, value_name = "TEXT")]
        why: String,
        /// How long you need it, such as 30m, 8h or 7d, or `until-ended`
        #[arg(long = "for", value_name = "TIME", value_parser = time, default_value = "until-ended")]
        time: ShareTime,
    },
    /// List the requests for agents between you and others, and the agents that are lent
    Requests,
    /// Say yes to a request: lend one of your agents
    Lend {
        /// The ID of the request, from `murmur person requests`
        id: String,
        /// Your agent, such as api or api@desk
        agent: String,
        /// What they can do with this agent
        #[arg(long, value_enum, default_value_t = ShareWord::View)]
        level: ShareWord,
        /// How long, such as 30m, 8h or 7d, or `until-ended` [default: what they asked for]
        #[arg(long = "for", value_name = "TIME", value_parser = time)]
        time: Option<ShareTime>,
        /// With full access: what they may do without asking you
        #[arg(long, value_enum, value_name = "WHAT", value_delimiter = ',')]
        trust: Vec<TrustWord>,
        #[command(flatten)]
        yes: Yes,
    },
    /// Say no to a request for an agent
    Refuse {
        id: String,
        /// Why not; they can read it
        #[arg(long, value_name = "TEXT", default_value = "")]
        why: String,
    },
    /// End the use of a lent agent, or take your request back; both of you can
    End { id: String },
    /// See an agent that was lent to you, or write to it
    Agent {
        id: String,
        /// The text for the agent; leave it out to see what it does
        text: Option<String>,
    },
}
