//! Arguments of `murmur machines`.

use clap::{Args, Subcommand};

use super::{Switch, Yes};

const ALLOW_CONTROL: &str = "\
Examples:
  murmur machines allow-control on                Say yes for this machine
  murmur machines allow-control on --on desk      Say yes for another one
  murmur config set notifications off --on desk   Change a setting of it

These commands take --on: config, hotkeys, storage, defaults, router, net, room list,
room new, room rename, join, leave, doctor and service restart.";

#[derive(Debug, Subcommand)]
pub enum Machines {
    /// Show the machines in the room
    List,
    /// Show what a machine is and how busy it is
    Show {
        /// Leave it out for this machine
        machine: Option<String>,
        /// Show it again and again, until you press Ctrl+C
        #[arg(long)]
        live: bool,
    },
    /// Show what fills a disk. It deletes nothing
    Disk(DiskArgs),
    /// Show or change when a machine warns you
    Warnings(WarningArgs),
    /// Whether a machine takes its settings from your other machines too
    #[command(after_help = ALLOW_CONTROL)]
    AllowControl(AllowControl),
    /// Show the changes that wait for a machine that is off
    Waiting {
        /// Forget the change with this ID
        #[arg(long, value_name = "ID")]
        take_back: Option<String>,
    },
    /// Give a machine another name
    Rename { machine: String, name: String },
    /// Remove a machine from the room for good
    Remove {
        machine: String,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Args)]
pub struct AllowControl {
    /// Leave it out to see if the machine allows it
    pub allowed: Option<Switch>,
    /// The machine that allows it [default: this one]
    #[arg(long, value_name = "MACHINE")]
    pub on: Option<String>,
}

#[derive(Debug, Args)]
pub struct DiskArgs {
    /// Leave it out for this machine
    pub machine: Option<String>,
    /// A disk or a folder there, with its full path. Else the disk with your files
    pub folder: Option<String>,
    /// Scan again, also if there is a result
    #[arg(long)]
    pub again: bool,
    /// Stop the scan that runs
    #[arg(long, conflicts_with_all = ["again", "folder"])]
    pub stop: bool,
}

#[derive(Debug, Args)]
pub struct WarningArgs {
    /// Leave it out for this machine
    pub machine: Option<String>,
    /// Warn if less than this share of a disk is free, such as 10%, or `off`
    #[arg(long, value_name = "SHARE", value_parser = share)]
    pub disk: Option<u16>,
    /// Warn if less than this share of the memory is free, such as 5%, or `off`
    #[arg(long, value_name = "SHARE", value_parser = share)]
    pub memory: Option<u16>,
    /// Warn if a part is as hot as it may be
    #[arg(long, value_name = "ON|OFF", value_parser = switch)]
    pub heat: Option<bool>,
}

/// In tenths of a percent. 0 is off.
fn share(text: &str) -> Result<u16, String> {
    let number = text.trim_end_matches('%').parse::<u16>();
    match number {
        _ if text == "off" => Ok(0),
        Ok(percent @ 1..=90) => Ok(percent * 10),
        _ => Err("use a share from 1% to 90%, or `off`".into()),
    }
}

fn switch(text: &str) -> Result<bool, String> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("use `on` or `off`".into()),
    }
}
