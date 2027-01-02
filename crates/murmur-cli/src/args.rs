//! The command line. To add a command: add a variant to `Command`, a function
//! in `commands`, its line in `commands::run` and its name in `help::GROUPS`.

mod aside;
mod backup;
mod context;
mod groups;
mod history;
mod humans;
mod levels;
mod login;
mod logs;
mod machines;
mod on;
mod on_screen;
mod plane;
mod roles;
mod room;
mod share;
mod sounds;
mod ssh;
mod starting;
mod tasks;
mod templates;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

pub use aside::*;
pub use backup::*;
pub use context::{CONTEXT, Context, Text as ContextText, Which};
pub use groups::*;
pub use history::*;
pub use humans::*;
pub use levels::{CheckWord, GateWord, LevelWord, PaceWords, PhaseWord, TaskGate};
pub use login::*;
pub use logs::*;
pub use machines::*;
pub use on::On;
pub use on_screen::OnScreen;
pub use plane::*;
pub use roles::*;
pub use room::*;
pub use share::*;
pub use sounds::*;
pub use ssh::*;
pub use starting::*;
pub use tasks::*;
pub use templates::*;

#[derive(Debug, Parser)]
#[command(
    name = "murmur",
    version,
    about = "Messages, files and clipboard between your machines and their Claude agents.",
    arg_required_else_help = true,
    subcommand_required = true,
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Print the result as JSON and never ask questions
    #[arg(long, global = true)]
    pub json: bool,
    /// Use this room, if this machine is in several
    #[arg(long = "room", id = "in_room", global = true, value_name = "NAME")]
    pub in_room: Option<String>,
    /// For scripts: read your murmur password from the first line of standard input, and
    /// the PIN of the room from the second one if it has a PIN
    #[arg(long, global = true, hide_short_help = true)]
    pub password_stdin: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Set up this machine: create a room or join one
    Setup(Setup),
    /// Log in: once in each terminal, after the computer starts
    #[command(after_help = LOGIN)]
    Login(Login),
    /// Log out, here or everywhere on this machine
    Logout(Logout),
    /// Change your murmur password, or choose another one if you forgot it
    Password {
        #[command(subcommand)]
        command: Option<Password>,
    },
    /// Bring this machine into a room of your other machines
    Join(Join),
    /// Leave the room and delete its data from this machine
    Leave(Leave),
    /// See all about a room, choose how it works, or create one more
    #[command(after_help = ROOM)]
    Room {
        #[command(subcommand)]
        command: Option<Room>,
    },
    /// Tell your agents how to work: all of them, those of a room, or one
    #[command(after_help = CONTEXT)]
    Context {
        #[command(subcommand)]
        command: Option<Context>,
    },
    /// Keep a PIN that new rooms on this machine can take
    Defaults {
        #[command(flatten)]
        on: On,
        #[command(subcommand)]
        command: Option<Defaults>,
    },
    /// Invite another Human into a room of yours
    Invite(Invite),
    /// Join the room of another Human, with their invitation
    Accept(Accept),
    /// List the Humans in the room, change your name, or remove somebody
    Humans {
        #[command(subcommand)]
        command: Option<Humans>,
    },
    /// Show the room, its machines and what needs your attention
    Status {
        /// Keep it on the screen, move through it and answer what waits
        #[arg(long)]
        live: bool,
    },
    /// Show what is what in murmur, with your own names
    Concepts,
    /// List agents and what they are working on, rename or remove one
    Agents {
        #[command(subcommand)]
        command: Option<Agents>,
    },
    /// See who leads the other agents, choose another one, or start a new one
    Lead(Lead),
    /// Send a message to an agent, or to several
    Send(Send),
    /// Write without an address: murmur finds the room and the agent for it
    Tell(Tell),
    /// Choose if murmur shows who gets a message of `murmur tell` first
    Router {
        #[arg(value_enum)]
        when: Option<AskFirst>,
        #[command(flatten)]
        on: On,
    },
    /// Show messages for agents on this machine
    Inbox(Inbox),
    /// Show recent messages, clips and changes in the room
    History(History),
    /// Share text and files through the clipboard history
    Clip {
        #[command(subcommand)]
        command: Option<Clip>,
    },
    /// List and save files that were sent or shared
    Files {
        #[command(subcommand)]
        command: Option<Files>,
    },
    /// Make an encrypted copy of all that murmur knows here
    #[command(args_conflicts_with_subcommands = true, after_help = BACKUP)]
    Backup(Backup),
    /// Bring a backup back, on this computer or on a new one
    #[command(after_help = RESTORE)]
    Restore(Restore),
    /// See what murmur did and what failed, on all your machines
    #[command(after_help = LOGS)]
    Logs(Logs),
    /// See how your machines are, and which of them reach each other
    Reach,
    /// See why one of your machines is gone
    Why { machine: String },
    /// Show data moving between machines
    Transfers,
    /// Answer messages that need your approval
    Approvals {
        #[command(subcommand)]
        command: Option<Approvals>,
    },
    /// Answer what your agents ask you
    Questions {
        #[command(subcommand)]
        command: Option<Questions>,
    },
    /// Answer what needs your yes: changes, tasks, and roles that move
    #[command(after_help = REQUESTS)]
    Requests {
        #[command(subcommand)]
        command: Option<Requests>,
    },
    /// Choose what happens when messages arrive for an agent
    #[command(after_help = POLICIES)]
    Policy {
        #[command(subcommand)]
        command: Option<Policy>,
    },
    /// See the tasks of your agents, and decide about them
    #[command(after_help = TASKS)]
    Tasks {
        #[command(subcommand)]
        command: Option<Tasks>,
    },
    /// Connect this room to Plane, where the tasks are kept
    Plane {
        #[command(subcommand)]
        command: Option<Plane>,
    },
    /// See how your machines are, rename or remove them
    Machines {
        #[command(subcommand)]
        command: Option<Machines>,
    },
    /// Open a terminal on another machine of yours, or run a command there
    #[command(after_help = SSH)]
    Ssh(Ssh),
    /// See which machine serves the page, move that, or choose who stands in
    Main(Main),
    /// Choose the networks this room may use, and switch between them
    Net {
        #[command(flatten)]
        on: On,
        #[command(subcommand)]
        command: Option<Net>,
    },
    /// Protect your own actions with a PIN
    #[command(subcommand)]
    Pin(Pin),
    /// Use murmur from your phone, and find out why it cannot connect
    Web {
        #[command(subcommand)]
        command: Option<Web>,
    },
    /// Follow the room live, the same as `status --live`
    Watch,
    /// Show how much this machine stores, or change how much it keeps
    Storage {
        #[command(flatten)]
        on: On,
        #[command(subcommand)]
        command: Option<Storage>,
    },
    /// Hear when an agent needs you, on the one machine that you use
    #[command(after_help = SOUNDS)]
    Sounds {
        #[command(flatten)]
        on: On,
        #[command(subcommand)]
        command: Option<Sounds>,
    },
    /// See every type of notification, turn pop-ups on or off, and choose their place
    #[command(after_help = NOTIFICATIONS, args_conflicts_with_subcommands = true)]
    Notifications {
        #[command(subcommand)]
        on_screen: Option<OnScreen>,
        #[arg(value_name = "TYPE", value_parser = whats(), requires = "popup")]
        what: Option<What>,
        #[arg(value_enum, value_name = "on|off")]
        popup: Option<Switch>,
    },
    /// Run murmur in the background and start it at login
    Service {
        #[command(subcommand)]
        command: Option<Service>,
    },
    /// Repair murmur on this machine step by step, and say what is left to do
    Fix(Yes),
    /// Find problems and how to fix them
    Doctor(Doctor),
    /// Read the guide, with examples
    Docs {
        /// A page or any word, such as start or phone; leave it out to list the
        /// pages
        topic: Option<String>,
    },
    /// Explain an error code
    Explain {
        /// A code such as tailnet.shields_up; leave it out to list all codes
        code: Option<String>,
    },
}

pub const POLICIES: &str = "\
Policies:
  ask    Notify you, and deliver after you approve (default)
  auto   Deliver and wake the agent immediately
  inbox  Deliver on the agent's next turn, without waking it
  block  Reject, and tell the sender";

#[derive(Debug, Clone, Default, Args)]
pub struct Yes {
    /// Do not ask for confirmation
    #[arg(long, short)]
    pub yes: bool,
}

#[derive(Debug, Default, Args)]
pub struct Entry {
    /// This machine's name in the room [default: its tailnet name]
    #[arg(long, value_name = "NAME")]
    pub machine: Option<String>,
    /// Read your murmur password from the first line of standard input
    #[arg(long)]
    pub password_stdin: bool,
}

#[derive(Debug, Default, Args)]
pub struct Setup {
    /// Create a room with this name
    #[arg(long, value_name = "ROOM", conflicts_with = "join")]
    pub create: Option<String>,
    /// Join the room with this name
    #[arg(long, value_name = "ROOM")]
    pub join: Option<String>,
    /// Join through this machine, or this tailnet address
    #[arg(long, value_name = "MACHINE", conflicts_with = "create")]
    pub through: Option<String>,
    #[command(flatten)]
    pub entry: Entry,
    /// Log in to the network of this Headscale server, or to Tailscale's own
    /// with https://controlplane.tailscale.com
    #[arg(long, value_name = "URL")]
    pub login_server: Option<String>,
    /// Do not start murmur at login
    #[arg(long)]
    pub no_autostart: bool,
    #[command(flatten)]
    pub protection: Protection,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Args)]
pub struct Join {
    /// The room's name; not needed if there is only one
    pub room: Option<String>,
    /// Join through this machine, or this tailnet address
    #[arg(long, value_name = "MACHINE")]
    pub through: Option<String>,
    /// Do not ask whether to join one more, if this machine is in a room
    #[arg(long)]
    pub another: bool,
    /// Bring this machine of yours into a room that the one here is in
    #[arg(long, value_name = "MACHINE", requires = "room", conflicts_with_all = ["through", "another"])]
    pub on: Option<String>,
    #[command(flatten)]
    pub entry: Entry,
}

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

#[derive(Debug, Args)]
pub struct Tell {
    /// The message; leave it out to read standard input
    pub text: Option<String>,
    /// Attach a file; can be repeated
    #[arg(long = "file", short, value_name = "PATH")]
    pub files: Vec<PathBuf>,
    /// As in `murmur send`
    #[arg(long)]
    pub ask_each: bool,
    /// Only say who would get it, and send nothing
    #[arg(long)]
    pub dry_run: bool,
}

/// When the Human sees who gets a message before it is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AskFirst {
    /// Before every message
    Always,
    /// Only if murmur is not sure
    Unsure,
}
