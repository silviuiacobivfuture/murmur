//! `murmur agents mcp`.

use clap::{Args, Subcommand, ValueEnum};
use murmur_proto::ClaudeScope;

pub const MCP: &str = "\
Examples:
  murmur agents mcp api@laptop                       Which ones it has
  murmur agents mcp api@laptop add db --env DB_KEY -- npx -y db-mcp
  murmur agents mcp api@laptop add prices --url https://shop.example/mcp --header Authorization
  murmur agents mcp api@laptop paste                 A line or JSON from a guide
  murmur agents mcp api@laptop edit db --env DB_KEY  A new key
  murmur agents mcp api@laptop off db
  murmur agents mcp api@laptop remove db

murmur asks for a value that you leave out, and does not show it. A new server needs your
murmur password, since it is a program that runs on that machine or a service that gets
what the agent sends. It counts from the next start of the agent.";

#[derive(Debug, Args)]
#[command(after_help = MCP)]
pub struct Mcp {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    #[command(subcommand)]
    pub act: Option<McpAct>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PlaceWord {
    /// For you, in the folder of this agent
    Folder,
    /// For everybody who has the project, in a file of it
    Project,
    /// For you, in all folders of that machine
    All,
}

impl PlaceWord {
    pub fn scope(self) -> ClaudeScope {
        match self {
            Self::Folder => ClaudeScope::Folder,
            Self::Project => ClaudeScope::Project,
            Self::All => ClaudeScope::All,
        }
    }
}

#[derive(Debug, Args)]
pub struct ServerParts {
    /// A variable for the program. murmur asks for a value that you leave out
    #[arg(long, value_name = "NAME[=VALUE]")]
    pub env: Vec<String>,
    /// A header for the service. murmur asks for a value that you leave out
    #[arg(long, value_name = "NAME[=VALUE]")]
    pub header: Vec<String>,
    /// The address of a service, in place of a command
    #[arg(long, conflicts_with = "command")]
    pub url: Option<String>,
    /// The service uses SSE, the old way
    #[arg(long, requires = "url")]
    pub sse: bool,
    /// The program and its arguments, after --
    #[arg(last = true)]
    pub command: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum McpAct {
    /// Add a server
    Add {
        name: String,
        /// For whom it counts [default: folder]
        #[arg(long = "for", value_enum, value_name = "PLACE")]
        place: Option<PlaceWord>,
        #[command(flatten)]
        parts: ServerParts,
        /// Add it without a question. The password is still necessary
        #[arg(short, long)]
        yes: bool,
    },
    /// Add a server from a `claude mcp add` line or from JSON, which you paste
    Paste {
        /// Its name, if the text has none
        #[arg(long)]
        name: Option<String>,
        /// For whom it counts [default: what the text says, or folder]
        #[arg(long = "for", value_enum, value_name = "PLACE")]
        place: Option<PlaceWord>,
        /// Add it without a question. The password is still necessary
        #[arg(short, long)]
        yes: bool,
    },
    /// Change a server. What you leave out stays
    Edit {
        name: String,
        /// Which one, if two have this name
        #[arg(long = "for", value_enum, value_name = "PLACE")]
        place: Option<PlaceWord>,
        #[command(flatten)]
        parts: ServerParts,
        /// Take out a variable or a header
        #[arg(long, value_name = "NAME")]
        without: Vec<String>,
        /// Change it without a question. The password is still necessary
        #[arg(short, long)]
        yes: bool,
    },
    /// Turn a server on
    On { name: String },
    /// Turn a server off. It stays in the list
    Off { name: String },
    /// Connect a server again, to test it
    Connect { name: String },
    /// Show what to type on that machine to log in to a server with a browser
    Login { name: String },
    /// Remove a server and its keys from Claude Code
    Remove {
        name: String,
        /// Which one, if two have this name
        #[arg(long = "for", value_enum, value_name = "PLACE")]
        place: Option<PlaceWord>,
        /// Remove it without a question
        #[arg(short, long)]
        yes: bool,
    },
}
