//! The connection to Plane, where tasks are kept.

use std::path::PathBuf;

use clap::Subcommand;

use super::On;

const CONNECT: &str = "\
Examples:
  murmur plane connect
  murmur plane connect https://plane.example.com/shop --key-file ~/plane-key

murmur leads you through it in five steps. The key is typed without being shown, or
read from the first line of a file. It cannot be given on the command line, where
other programs could read it.";

#[derive(Debug, Subcommand)]
pub enum Plane {
    /// Show the connection, and whether Plane answers
    Status,
    /// Connect this room to Plane, step by step, or give it another key
    #[command(after_help = CONNECT)]
    Connect {
        /// The address of any page of your projects in Plane
        address: Option<String>,
        /// Read the key from the first line of this file
        #[arg(long, value_name = "PATH")]
        key_file: Option<PathBuf>,
        #[command(flatten)]
        on: On,
    },
    /// Look again what the key opens
    Look,
    /// Disconnect Plane and delete its key everywhere. Tasks stay in Plane
    Disconnect,
}
