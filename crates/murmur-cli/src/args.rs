//! The command line. To add a command: add a variant to `Command`, a function
//! in `commands`, its line in `commands::run` and its name in `help::GROUPS`.

mod groups;
mod plane;
mod roles;
mod tasks;
mod teams;
mod templates;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

pub use groups::*;
pub use plane::*;
pub use roles::*;
pub use tasks::*;
pub use teams::*;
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
    #[arg(
        long = "room",
        alias = "session",
        id = "in_room",
        global = true,
        value_name = "NAME"
    )]
    pub in_room: Option<String>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Set up this machine: create a room or join one
    Setup(Setup),
    /// Join a room that another machine created
    Join(Join),
    /// Leave the room and delete its data from this machine
    Leave(Yes),
    /// List your rooms, create or rename one, or change a password
    // The old name stays for good, for scripts and for habits. So do the others.
    #[command(alias = "session")]
    Room {
        #[command(subcommand)]
        command: Option<Room>,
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
    /// Send a message to an agent or a team
    Send(Send),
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
    /// Group agents, and choose what a team is for and how it works
    Teams {
        #[command(subcommand)]
        command: Option<Teams>,
    },
    /// See the tasks of your teams, and decide about them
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
    /// List, rename or remove machines
    Machines {
        #[command(subcommand)]
        command: Option<Machines>,
    },
    /// See which machine serves the page, move that, or choose who stands in
    Main(Main),
    /// Choose the networks this room may use, and switch between them
    Net {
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
        #[command(subcommand)]
        command: Option<Storage>,
    },
    /// Run murmur in the background and start it at login
    Service {
        #[command(subcommand)]
        command: Option<Service>,
    },
    /// Repair murmur on this computer step by step, and say what is left to do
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

#[derive(Debug, Default, Args)]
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
    /// Read the room password from the first line of standard input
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
    /// Do not offer to set a PIN
    #[arg(long)]
    pub no_pin: bool,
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
    #[command(flatten)]
    pub entry: Entry,
}

#[derive(Debug, Args)]
pub struct Invite {
    /// What to call them; leave it out for another machine of your own in a
    /// room that you were invited to
    pub human: Option<String>,
    /// What they should call you
    #[arg(long = "as", value_name = "NAME", requires = "human")]
    pub own: Option<String>,
    /// Make an invitation useless that nobody has used yet
    #[arg(long)]
    pub cancel: bool,
    /// Read the room password from the first line of standard input
    #[arg(long)]
    pub password_stdin: bool,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Args)]
pub struct Accept {
    /// The invitation; leave it out to be asked for it
    pub code: Option<String>,
    /// This machine's name in the room [default: its tailnet name]
    #[arg(long, value_name = "NAME")]
    pub machine: Option<String>,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Subcommand)]
pub enum Humans {
    /// Show who is in the room, and with which machines
    List,
    /// Choose what the others call you
    Name { name: String },
    /// Remove an invited Human and all of their machines
    Remove {
        human: String,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Subcommand)]
pub enum Room {
    /// Show the rooms of this machine
    List,
    /// Create one more room on this machine
    New {
        name: String,
        #[command(flatten)]
        entry: Entry,
    },
    /// Choose which Claude sessions of this machine are agents of the room, and who leads
    Agents,
    /// Give a room another name. Everything in it stays
    Rename {
        room: String,
        name: String,
        #[command(flatten)]
        asker: Asker,
    },
    /// The old name of `murmur lead --on`
    #[command(hide = true)]
    Home { machine: Option<String> },
    /// Change the password that new machines need
    Password {
        /// Read the new password from the first line of standard input
        #[arg(long)]
        password_stdin: bool,
    },
}

#[derive(Debug, Args)]
pub struct Send {
    /// agent@machine, or @team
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
}

#[derive(Debug, Args)]
pub struct Inbox {
    /// Only messages for this agent
    pub agent: Option<String>,
    /// Include messages that were already delivered, rejected or expired
    #[arg(long, short)]
    pub all: bool,
    #[command(flatten)]
    pub limit: Limit,
}

#[derive(Debug, Args)]
pub struct Limit {
    /// Show at most this many
    #[arg(long, short = 'n', default_value_t = 20, value_name = "COUNT",
          value_parser = clap::value_parser!(u16).range(1..=1000))]
    pub limit: u16,
}

#[derive(Debug, Args)]
pub struct History {
    #[command(flatten)]
    pub limit: Limit,
    /// Continue from an earlier page, as printed at its end
    #[arg(long, value_name = "POSITION")]
    pub before: Option<String>,
    /// Show long texts in full
    #[arg(long)]
    pub full: bool,
}
