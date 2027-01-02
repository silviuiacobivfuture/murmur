//! What `murmur send` takes.

use std::path::PathBuf;

use clap::Args;

use super::Aside;

#[derive(Debug, Args)]
pub struct Send {
    /// agent@machine, @all, or @project for those of one project, such as @shop
    pub to: String,
    /// The message; leave it out to read standard input
    pub text: Option<String>,
    /// Attach a file; can be repeated
    #[arg(long = "file", short, value_name = "PATH")]
    pub files: Vec<PathBuf>,
    /// Send as this agent on this machine instead of as yourself
    #[arg(long = "as", value_name = "AGENT")]
    pub sender: Option<String>,
    /// Answer an earlier message
    #[arg(long, value_name = "ID")]
    pub reply_to: Option<String>,
    /// Approve each message that agents write to each other because of this
    /// one. Otherwise they may work together on it without asking you
    #[arg(long, conflicts_with = "sender")]
    pub ask_each: bool,
    /// With --as: why the message is needed, shown to whoever approves it
    #[arg(long, value_name = "TEXT", requires = "sender")]
    pub why: Option<String>,
    #[command(flatten)]
    pub aside: Aside,
}
