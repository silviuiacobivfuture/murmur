//! Arguments of `murmur backup` and `murmur restore`.

use std::path::PathBuf;

use clap::{Args, Subcommand};

use super::{Switch, Yes};

pub const BACKUP: &str = "\
Examples:
  murmur backup                                 Into the folder of the backups
  murmur backup /media/stick --files            Onto a stick, with sent and received files
  murmur backup auto on --folder /media/disk    Each day, by itself
  murmur backup auto on --copies on             Also to your other machines
  murmur backup list                            Show the backups and what is wrong with them

Each backup is encrypted with a password of its own. In a script, `--password-stdin` takes the
murmur password from the first line and the password of the backup from the second one.";

pub const RESTORE: &str = "\
Examples:
  murmur restore desk.murmur-backup             Show what is in it, then ask
  murmur restore desk.murmur-backup --through laptop
  murmur restore desk.murmur-backup --lost desk --lost laptop

If one of your machines is left, this one logs in there and gets the rooms from it. If none is
left, the rooms go on from the backup. This computer always gets a new key.";

#[derive(Debug, Args)]
pub struct Backup {
    /// The new file, or a folder for it [default: the folder of the backups]
    pub file: Option<PathBuf>,
    /// Also files that were sent and received. The backup gets larger
    #[arg(long)]
    pub files: bool,
    #[command(subcommand)]
    pub command: Option<Backups>,
}

#[derive(Debug, Subcommand)]
pub enum Backups {
    /// Show the backups on this machine, and if the automatic ones work
    List,
    /// Make a backup each day by itself
    Auto(AutoArgs),
}

#[derive(Debug, Args)]
pub struct AutoArgs {
    /// Leave it out to see what is set
    pub on: Option<Switch>,
    /// Where they go, such as a second disk. `usual` is beside murmur's data
    #[arg(long, value_name = "FOLDER", requires = "on")]
    pub folder: Option<PathBuf>,
    /// Also keep a copy on each of your other machines
    #[arg(long, value_enum, value_name = "ON|OFF", requires = "on")]
    pub copies: Option<Switch>,
    /// Also files that were sent and received
    #[arg(long, value_enum, value_name = "ON|OFF", requires = "on")]
    pub files: Option<Switch>,
    /// Choose another password for the next backups
    #[arg(long, requires = "on")]
    pub new_password: bool,
}

#[derive(Debug, Args)]
pub struct Restore {
    pub file: PathBuf,
    /// Log in through this machine or tailnet address, and get the rooms from there
    #[arg(long, value_name = "MACHINE", conflicts_with = "lost")]
    pub through: Option<String>,
    /// This machine is lost, although it answers; can be repeated
    #[arg(long, value_name = "MACHINE")]
    pub lost: Vec<String>,
    /// This machine's name [default: its tailnet name]
    #[arg(long, value_name = "NAME")]
    pub machine: Option<String>,
    #[command(flatten)]
    pub yes: Yes,
}
