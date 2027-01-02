//! `murmur agents memory` and `murmur agents skills`.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use murmur_proto::MemoryFile;

pub const MEMORY: &str = "\
Examples:
  murmur agents memory api@laptop                    Which files it has
  murmur agents memory api@laptop project            What one of them says
  murmur agents memory api@laptop project --edit     Change it in your editor
  murmur agents memory api@laptop all --file ~/CLAUDE.md

To change one needs your murmur password, since it tells the agent what to do. It counts
from the next start of the agent.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FileWord {
    /// CLAUDE.md for all folders of that machine
    All,
    /// CLAUDE.md in the folder of the agent
    Project,
    /// .claude/CLAUDE.md in that folder
    Inside,
    /// CLAUDE.local.md in that folder, only for you
    Local,
}

impl FileWord {
    pub fn file(self) -> MemoryFile {
        match self {
            Self::All => MemoryFile::All,
            Self::Project => MemoryFile::Project,
            Self::Inside => MemoryFile::Inside,
            Self::Local => MemoryFile::Local,
        }
    }
}

#[derive(Debug, Args)]
#[command(after_help = MEMORY)]
pub struct Memory {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// Which file
    #[arg(value_enum, value_name = "FILE")]
    pub which: Option<FileWord>,
    /// Change it in your editor, which $VISUAL or $EDITOR names
    #[arg(long, requires = "which", conflicts_with = "file")]
    pub edit: bool,
    /// Put the text of this file of your machine into it
    #[arg(long, requires = "which", value_name = "PATH")]
    pub file: Option<PathBuf>,
    /// Save it without a question. The password is still necessary
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
pub struct Skills {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// Only those with this in them
    pub part: Option<String>,
}
