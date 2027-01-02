//! The connection to Plane, where tasks are kept.

use std::path::PathBuf;

use clap::Subcommand;
use murmur_core::Label;

use super::{Asker, On};

const CONNECT: &str = "\
Examples:
  murmur plane connect
  murmur plane connect https://plane.example.com/shop --key-file ~/plane-key
  murmur plane connect https://plane.example.com/shop --name shop --switch

murmur leads you through it in three steps. The key is typed without being shown, or
read from the first line of a file. It cannot be given on the command line, where
other programs could read it.

You can connect several accounts, also on different servers. A room uses one of them.";

const PROJECTS: &str = "\
Examples:
  murmur plane projects
  murmur plane projects SHOP API
  murmur plane projects --none

The projects that agents work in always belong to the room too.";

#[derive(Debug, Subcommand)]
pub enum Plane {
    /// Show the connection of this room, and whether Plane answers
    Status,
    /// Show all your accounts in Plane, and which rooms use them
    Accounts,
    /// Connect an account in Plane, step by step
    #[command(after_help = CONNECT)]
    Connect {
        /// The address of any page of your projects in Plane
        address: Option<String>,
        /// What you call this account. Without it, murmur uses the workspace
        #[arg(long)]
        name: Option<Label>,
        /// Use it in this room, also if the room has another account now
        #[arg(long)]
        switch: bool,
        /// Read the key from the first line of this file
        #[arg(long, value_name = "PATH")]
        key_file: Option<PathBuf>,
        #[command(flatten)]
        on: On,
    },
    /// Give an account a new key, on all your machines
    Key {
        /// Its name. Without it, the account of this room
        account: Option<Label>,
        /// Read the key from the first line of this file
        #[arg(long, value_name = "PATH")]
        key_file: Option<PathBuf>,
    },
    /// Give an account another name
    Rename { account: Label, name: Label },
    /// Choose the account of this room
    Use {
        /// Its name
        #[arg(required_unless_present = "none", conflicts_with = "none")]
        account: Option<Label>,
        /// Use no account in this room. The account stays connected
        #[arg(long)]
        none: bool,
    },
    /// Show or choose the projects of this room
    #[command(after_help = PROJECTS)]
    Projects {
        /// Their keys in Plane, such as SHOP. They replace those chosen before
        #[arg(conflicts_with = "none")]
        projects: Vec<String>,
        /// Only those that agents work in
        #[arg(long)]
        none: bool,
        #[command(flatten)]
        asker: Asker,
    },
    /// Look again what the key of this room opens
    Look,
    /// Disconnect an account and delete its key on all your machines. Tasks stay in Plane
    Disconnect {
        /// Its name. Without it, the account of this room
        account: Option<Label>,
    },
}
