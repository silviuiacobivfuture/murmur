//! Commands that start, stop and show the Claude of an agent.

use std::path::PathBuf;

use clap::Args;

use super::{Asker, EffortWord, RoleWord, Switch, Yes};

pub const START: &str = "\
Examples:
  murmur agents start --folder ~/code/shop --name api
  murmur agents start --on laptop --folder ~/code/shop --name api --role worker
  murmur agents start --on laptop --no-window
  murmur agents start --on nadia-mac --why \"Your half of the shop\"

Claude opens in a terminal window on that machine and joins the room by itself.
The machine must allow starts: see `murmur agents allow-start`. On a machine of
another person this only asks them. Answer such a request with --wish.";

pub const ALLOW_START: &str = "\
Examples:
  murmur agents allow-start                              Which machines allow it
  murmur agents allow-start on                           This machine
  murmur agents allow-start on --on laptop --folder ~/code
  murmur agents allow-start on --on laptop --any-folder
  murmur agents allow-start off --on laptop

Without a folder, agents start only where your agents worked before. Each start
needs the PIN of the room, and uses your Claude plan.";

#[derive(Debug, Args)]
#[command(after_help = START)]
pub struct Start {
    /// The machine where Claude starts [default: this one]
    #[arg(long, value_name = "MACHINE")]
    pub on: Option<String>,
    /// The folder it works in [default: murmur's own]
    #[arg(long, value_name = "FOLDER")]
    pub folder: Option<PathBuf>,
    /// Make the folder if it is not there
    #[arg(long, requires = "folder")]
    pub create: bool,
    /// The name of the agent [default: that of the folder]
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
    /// What it does in the room; can be repeated
    #[arg(long, value_enum, value_name = "ROLE")]
    pub role: Vec<RoleWord>,
    /// The project it works in, by its key, such as SHOP
    #[arg(long, value_name = "KEY")]
    pub project: Option<String>,
    /// The model it uses [default: that of the room]
    #[arg(long, value_name = "MODEL")]
    pub model: Option<String>,
    /// How hard it thinks [default: that of the room]
    #[arg(long, value_enum, value_name = "EFFORT")]
    pub effort: Option<EffortWord>,
    /// Open a window for it, whatever `murmur config` says
    #[arg(long, conflicts_with = "no_window")]
    pub window: bool,
    /// Run it in the background, whatever `murmur config` says
    #[arg(long)]
    pub no_window: bool,
    /// Say yes to an agent that somebody asked for
    #[arg(long, value_name = "ID")]
    pub wish: Option<String>,
    /// Say no to it
    #[arg(long, value_name = "ID", conflicts_with_all = ["wish", "folder", "name", "role", "project", "model"])]
    pub refuse: Option<String>,
    #[command(flatten)]
    pub asker: Asker,
}

#[derive(Debug, Args)]
pub struct AllowStart {
    /// Leave it out to see which machines allow it
    pub allowed: Option<Switch>,
    /// The machine that allows it [default: this one]
    #[arg(long, value_name = "MACHINE", requires = "allowed")]
    pub on: Option<String>,
    /// Allow starts in this folder and everything in it; can be repeated
    #[arg(long = "folder", value_name = "FOLDER", requires = "allowed")]
    pub folders: Vec<PathBuf>,
    /// Allow starts in every folder of the machine
    #[arg(long, requires = "allowed", conflicts_with = "folders")]
    pub any_folder: bool,
}

#[derive(Debug, Args)]
pub struct Stop {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Args)]
pub struct Resume {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// Open a window for it, whatever `murmur config` says
    #[arg(long, conflicts_with = "no_window")]
    pub window: bool,
    /// Run it in the background, whatever `murmur config` says
    #[arg(long)]
    pub no_window: bool,
}

#[derive(Debug, Args)]
pub struct Places {
    /// Look into this folder [default: the home folder and recent folders]
    pub folder: Option<PathBuf>,
    /// The machine [default: this one]
    #[arg(long, value_name = "MACHINE")]
    pub on: Option<String>,
}
