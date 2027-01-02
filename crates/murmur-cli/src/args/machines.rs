//! Arguments of `murmur machines`.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};

use super::{Switch, Yes};

const ALLOW: &str = "\
Examples:
  murmur machines allow                         Show what is open on each machine
  murmur machines allow on                      Open this machine
  murmur machines allow on --on-all             Open all of your machines
  murmur machines allow on --without ssh        Leave a part out
  murmur machines allow off --on desk           Close another machine

It opens three parts: control (settings and rooms), starts (new agents) and ssh (a
terminal). Each part also has a command of its own: `murmur machines allow-control`,
`murmur agents allow-start` and `murmur ssh <machine> --allow`.";

const ALLOW_CONTROL: &str = "\
Examples:
  murmur machines allow-control on                Say yes for this machine
  murmur machines allow-control on --on desk      Say yes for another one
  murmur config set notifications off --on desk   Change a setting of it

These commands take --on: config, hotkeys, storage, defaults, router, net, room list,
room new, room rename, room agents, join, accept, leave, plane connect, doctor,
service restart and update --rollback.";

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
    /// What your other machines may do on a machine: one yes for all of it
    #[command(after_help = ALLOW)]
    Allow(Allow),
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
    /// A machine is lost or stolen: take it out of everything in one step
    Lost {
        machine: String,
        #[command(flatten)]
        yes: Yes,
    },
    /// Remove a machine from the room for good, or from all of murmur
    Remove {
        machine: String,
        /// Out of every room, and it is not one of your machines any more
        #[arg(long)]
        everywhere: bool,
        /// Somebody else may have it: also change your password now
        #[arg(long, requires = "everywhere")]
        stolen: bool,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Args)]
pub struct Allow {
    /// Leave it out to see what is open on each machine
    pub allowed: Option<Switch>,
    /// The machine [default: this one]
    #[arg(long, value_name = "MACHINE", requires = "allowed")]
    pub on: Option<String>,
    /// All of your machines, one after the other
    #[arg(long, requires = "allowed", conflicts_with = "on")]
    pub on_all: bool,
    /// Leave this part as it is; can be repeated
    #[arg(long, value_enum, value_name = "PART", requires = "allowed")]
    pub without: Vec<Part>,
    /// Agents can start in this folder and everything in it; can be repeated
    #[arg(long = "folder", value_name = "FOLDER", requires = "allowed")]
    pub folders: Vec<PathBuf>,
    /// Agents can start in every folder
    #[arg(long, requires = "allowed", conflicts_with = "folders")]
    pub any_folder: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Part {
    /// Settings, rooms and network
    Control,
    /// New agents
    Starts,
    /// A terminal
    Ssh,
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
