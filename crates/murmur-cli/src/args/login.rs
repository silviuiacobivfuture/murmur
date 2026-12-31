//! Logging in, and the one password of murmur.

use clap::{Args, Subcommand};

pub const LOGIN: &str = "\
Examples:
  murmur login                          In each terminal once, until the computer restarts
  murmur login --through 100.64.0.7     On a new machine that finds no other one
  murmur approvals allow 4f --password-stdin < secret.txt    In a script, for one command";

#[derive(Debug, Default, Args)]
pub struct Login {
    /// Make this machine one of yours, through this machine or tailnet address
    #[arg(long, value_name = "MACHINE")]
    pub through: Option<String>,
    /// This machine's name [default: its tailnet name]
    #[arg(long, value_name = "NAME")]
    pub machine: Option<String>,
}

#[derive(Debug, Default, Args)]
pub struct Logout {
    /// Every terminal and window of this machine
    #[arg(long)]
    pub everywhere: bool,
}

#[derive(Debug, Clone, Copy, Subcommand)]
pub enum Password {
    /// Type the current password, and then a new one
    Change,
    /// Choose another one without the current one. It counts after 24 hours
    Forgot,
    /// Stop a new password that waits, on all your machines
    Stop,
}
