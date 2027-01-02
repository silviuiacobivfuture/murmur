//! Commands that have commands of their own.

use std::path::PathBuf;

use clap::{ArgGroup, Args, Subcommand};

use super::{
    ALLOW_START, AllowStart, Asker, Clear, Compact, End, Limit, Model, On, POLICIES, Places,
    Resume, Run, Start, Stop, Yes,
};

/// A PIN is always typed on a terminal, so none of these takes one.
#[derive(Debug, Clone, Copy, Subcommand)]
pub enum Pin {
    /// Set a PIN for the whole room
    Set,
    /// Replace the PIN
    Change,
    /// Remove the PIN
    Remove,
    /// Replace or remove a forgotten PIN, with your murmur password
    Reset,
}

#[derive(Debug, Subcommand)]
pub enum Clip {
    /// Show recent clips
    List(Limit),
    /// Share text or files
    Copy {
        /// The text; leave it out to read standard input
        #[arg(conflicts_with = "files")]
        text: Option<String>,
        /// Share a file instead; can be repeated
        #[arg(long = "file", short, value_name = "PATH")]
        files: Vec<PathBuf>,
    },
    /// Print the full text of a clip, or the parts of what you copied last
    Show {
        /// Leave it out for what you copied last
        id: Option<String>,
    },
    /// Take one part out of what you copied last
    Remove {
        /// Its number in `murmur clip show`
        part: usize,
    },
    /// Empty the shared clipboard; the history stays
    Clear,
    /// Save the files of a clip
    Save {
        id: String,
        #[command(flatten)]
        folder: Folder,
    },
}

#[derive(Debug, Args)]
pub struct Folder {
    /// Save into this folder; existing files are never replaced
    #[arg(long = "to", value_name = "FOLDER", default_value = ".")]
    pub to: PathBuf,
}

#[derive(Debug, Subcommand)]
pub enum Files {
    /// Show recent files
    List(Limit),
    /// Save files
    Save {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        #[command(flatten)]
        folder: Folder,
    },
}

#[derive(Debug, Subcommand)]
pub enum Approvals {
    /// Show messages waiting for your answer
    List,
    /// Deliver messages
    Allow {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        /// Tell the agent that gets it something as well
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Reject messages and tell the sender
    Deny {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        /// Tell the sender why, or what to do instead
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum Questions {
    /// Show questions waiting for your answer, with those that Claude asks itself
    List,
    /// Answer a question
    Answer {
        id: String,
        /// Your answer, or the number of one that is offered. If Claude asks
        /// several questions, give one answer for each, and "1,3" for more than
        /// one choice. Leave it out to read standard input, or to choose on the
        /// terminal what Claude asks itself
        answers: Vec<String>,
        /// Adds a note for the agent to an answer to Claude. If Claude asks
        /// several questions, begin with the number of one, such as
        /// "2=only on weekdays". Can be given once for each question
        #[arg(long = "note", value_name = "TEXT")]
        notes: Vec<String>,
    },
}

#[derive(Debug, Args)]
pub struct Target {
    /// A machine, one agent as agent@machine, or @all for messages between
    /// all agents of the room [default: this machine]
    pub target: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Agents {
    /// Show agents and what they are working on
    List,
    /// Start a new agent on any of your machines, in a window there
    Start(Start),
    /// End the Claude of an agent that murmur started
    Stop(Stop),
    /// Start an agent that is offline again, in its old conversation
    Resume(Resume),
    /// Show an agent that runs in the background in a window on its machine
    Window {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
    },
    /// Show where agents can start on a machine, and what is missing there
    Folders(Places),
    /// Whether agents may be started on a machine, and in which folders
    #[command(after_help = ALLOW_START)]
    AllowStart(AllowStart),
    /// Start an agent's Claude again, in the same conversation
    ///
    /// Works for agents that were started with `murmur claude`. A turn in
    /// progress is interrupted.
    Restart {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        #[command(flatten)]
        yes: Yes,
    },
    /// Show or set the model and the effort of an agent
    Model(Model),
    /// List the / commands that an agent has, and which ones run from murmur
    Commands {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// Only those with this in them
        part: Option<String>,
    },
    /// Run a / command in an agent, as if you typed it in its terminal
    Run(Run),
    /// Make the context of an agent smaller, with a summary of its conversation
    Compact(Compact),
    /// Begin a new conversation in an agent, which stays the same agent
    Clear(Clear),
    /// Show how full the context of an agent is, and the use of your plan
    Usage {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
    },
    /// Show the model, folder, account and MCP servers of an agent
    Status {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
    },
    /// Give an agent on any of your machines another name
    Rename {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        name: String,
    },
    /// Move an agent to another room of its machine
    ///
    /// Its project and settings in the old room end. If the machine is off, the move waits.
    Move {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// The other room, by name or beginning of ID
        room: String,
    },
    /// Remove an agent on any machine from the room
    Remove {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// Who leads next if it is the lead: an agent, `new` or `nobody`
        #[arg(long, value_name = "AGENT@MACHINE")]
        next: Option<String>,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Subcommand)]
pub enum Policy {
    /// Show the policy of each agent, and that of the room
    List,
    /// Set the policy
    #[command(after_help = POLICIES)]
    Set {
        /// ask, auto, inbox or block
        policy: String,
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        end: End,
        #[command(flatten)]
        asker: Asker,
    },
    /// Return to what counts otherwise: the room's, the machine's or the default
    Clear {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        asker: Asker,
    },
    /// Let the policy of the room count for an agent that came later
    Include {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        #[command(flatten)]
        asker: Asker,
    },
    /// Show which setting decides about messages to an agent
    Why {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        /// The agent that writes
        #[arg(long, value_name = "AGENT@MACHINE")]
        from: String,
    },
}

/// The murmur password is always typed on a terminal, so none of these takes
/// it.
#[derive(Debug, Subcommand)]
pub enum Net {
    /// Show your nets, and each of your machines on each net
    List,
    /// Trust the network this machine is on now, or one that murmur found
    Add {
        /// What to call it
        name: String,
        /// A new net that `murmur net` shows, also of another machine
        #[arg(long, value_name = "NETWORK")]
        found: Option<String>,
    },
    /// Do not offer a new net again; you can still add it later
    Ignore {
        /// Its name in `murmur net`
        network: String,
    },
    /// Give a net another name
    Rename { net: String, name: String },
    /// Stop trusting a net
    Remove { net: String },
    /// Let a machine work on a net
    Allow { net: String, machine: String },
    /// Take a machine off a net
    Deny { net: String, machine: String },
    /// Move the room and its machines to another net. It shows first what happens
    Move {
        net: String,
        /// A machine that stays on its net. Can be repeated
        #[arg(long, value_name = "MACHINE")]
        stay: Vec<String>,
        #[command(flatten)]
        yes: Yes,
    },
    /// Take back the last move of a room that began on this machine
    Back {
        #[command(flatten)]
        yes: Yes,
    },
    /// Switch this machine to a net
    Use {
        net: String,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum Service {
    /// Show whether murmur runs, and whether it starts at login
    Status,
    /// Start murmur now and at every login
    Enable,
    /// Stop starting murmur at login; it keeps running until you stop it
    Disable,
    /// Start murmur now
    Start,
    /// Stop murmur until the next start or login
    Stop,
    /// Restart murmur
    Restart {
        #[command(flatten)]
        on: On,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Subcommand)]
pub enum Storage {
    /// Show what is stored, and the limits
    Show,
    /// Change how much history and how many files this machine keeps; the oldest go first
    Keep(Keep),
}

#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("limits").required(true).multiple(true).args(["messages", "clips", "files", "largest"])
))]
pub struct Keep {
    /// Messages for each agent, or `all`
    #[arg(long, value_name = "COUNT", value_parser = maximum)]
    pub messages: Option<Maximum>,
    /// Clips, or `all`
    #[arg(long, value_name = "COUNT", value_parser = maximum)]
    pub clips: Option<Maximum>,
    /// Space for files from other machines, such as 20GB
    #[arg(long, value_name = "SIZE", value_parser = size)]
    pub files: Option<u64>,
    /// Largest file that comes by itself, such as 500MB. 0 means only when you ask
    #[arg(long, value_name = "SIZE", value_parser = size)]
    pub largest: Option<u64>,
    #[command(flatten)]
    pub yes: Yes,
}

/// Inside is `None` for no limit. Clap treats a plain `Option` differently.
#[derive(Debug, Clone, Copy)]
pub struct Maximum(pub Option<u32>);

fn maximum(text: &str) -> Result<Maximum, String> {
    match text.parse() {
        _ if text == "all" => Ok(Maximum(None)),
        Ok(count) if count > 0 => Ok(Maximum(Some(count))),
        _ => Err("use a number above 0, or `all`".into()),
    }
}

/// Units count in thousands, as murmur shows them.
fn size(text: &str) -> Result<u64, String> {
    let wrong = || "use a size such as 500MB or 2.5GB".to_owned();
    let text = text.trim().to_lowercase();
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit: u64 = match &text[digits.len()..] {
        "b" => 1,
        "" if digits == "0" => 1,
        "kb" | "k" => 1_000,
        "mb" | "m" => 1_000_000,
        "gb" | "g" => 1_000_000_000,
        "tb" | "t" => 1_000_000_000_000,
        _ => return Err(wrong()),
    };
    let (whole, part) = digits
        .trim_end()
        .split_once('.')
        .unwrap_or((digits.trim_end(), "0"));
    let whole: u64 = whole.parse().map_err(|_| wrong())?;
    if part.is_empty() || part.len() > 9 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(wrong());
    }
    let places = 10_u64.pow(u32::try_from(part.len()).map_err(|_| wrong())?);
    let part: u64 = part.parse().map_err(|_| wrong())?;
    let part = u128::from(part) * u128::from(unit) / u128::from(places);
    whole
        .checked_mul(unit)
        .and_then(|bytes| bytes.checked_add(u64::try_from(part).ok()?))
        .ok_or_else(wrong)
}

#[derive(Debug, Args)]
pub struct Doctor {
    /// Offer to fix what can be fixed, asking before each change
    #[arg(long)]
    pub fix: bool,
    /// With --fix, make every change without asking
    #[arg(long, short, requires = "fix")]
    pub yes: bool,
    #[command(flatten)]
    pub on: On,
}
