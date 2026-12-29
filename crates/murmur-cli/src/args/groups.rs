//! Commands that have commands of their own.

use std::path::PathBuf;

use clap::{ArgGroup, Args, Subcommand};

use super::{ALLOW_START, Asker, Lead, Limit, POLICIES, Switch, TeamWork, Yes};

/// A PIN is always typed on a terminal, so none of these takes one.
#[derive(Debug, Clone, Copy, Subcommand)]
pub enum Pin {
    /// Set a PIN for the whole room
    Set,
    /// Replace the PIN
    Change,
    /// Remove the PIN
    Remove,
    /// Replace or remove a forgotten PIN, with the room password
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
    /// Print the full text of a clip
    Show { id: String },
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
    /// Show questions waiting for your answer
    List,
    /// Answer a question
    Answer {
        id: String,
        /// Your answer, or the number of one that is offered; leave it out to
        /// read standard input
        text: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct Target {
    /// A machine, one agent as agent@machine, or the members of a @team
    /// among each other [default: this machine]
    pub target: Option<String>,
    /// Only for this agent as a member of this team
    #[arg(long = "in", value_name = "TEAM", requires = "target")]
    pub team: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Agents {
    /// Show agents and what they are working on
    List,
    /// The old name of `murmur lead`
    #[command(name = "orchestrator", hide = true)]
    Lead(Lead),
    /// Whether your other machines may start a Claude on this one
    #[command(after_help = ALLOW_START)]
    AllowStart {
        /// Leave it out to see which machines allow it
        allowed: Option<Switch>,
    },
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
    /// Give an agent on any of your machines another name
    Rename {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        #[arg(required_unless_present = "claude")]
        name: Option<String>,
        /// Use the name of its Claude again, and follow that
        #[arg(long, conflicts_with = "name")]
        claude: bool,
    },
    /// Remove an agent on any machine from the room
    Remove {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Subcommand)]
pub enum Policy {
    /// Show the policy of each agent, and those of teams
    List,
    /// Set the policy
    #[command(after_help = POLICIES)]
    Set {
        /// ask, auto, inbox or block
        policy: String,
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        asker: Asker,
    },
    /// Return to what counts otherwise: the team's, the machine's or the default
    Clear {
        #[command(flatten)]
        target: Target,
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

#[derive(Debug, Subcommand)]
pub enum Teams {
    /// Show teams and their members
    List,
    /// Create a team, also with the texts of a template
    New {
        team: String,
        #[arg(long, value_name = "NAME")]
        template: Option<String>,
    },
    /// Texts for new teams: use them, keep your own, share them
    Template {
        #[command(subcommand)]
        command: Option<super::Templates>,
    },
    /// Add agents to a team, which creates it if needed
    Add {
        team: String,
        #[arg(required = true, value_name = "AGENT@MACHINE")]
        agents: Vec<String>,
    },
    /// Take agents out of a team
    Remove {
        team: String,
        #[arg(required = true, value_name = "AGENT@MACHINE")]
        agents: Vec<String>,
    },
    #[command(flatten)]
    Work(TeamWork),
}

#[derive(Debug, Subcommand)]
pub enum Machines {
    /// Show the machines in the room
    List,
    /// Give a machine another name
    Rename { machine: String, name: String },
    /// Remove a machine from the room for good
    Remove {
        machine: String,
        #[command(flatten)]
        yes: Yes,
    },
}

/// The room password is always typed on a terminal, so none of these takes
/// it.
#[derive(Debug, Subcommand)]
pub enum Net {
    /// Show the trusted nets, their machines and where this machine is
    List,
    /// Trust the network this machine is on now
    Add {
        /// What to call it
        name: String,
    },
    /// Give a net another name
    Rename { net: String, name: String },
    /// Stop trusting a net
    Remove { net: String },
    /// Let a machine work on a net
    Allow { net: String, machine: String },
    /// Take a machine off a net
    Deny { net: String, machine: String },
    /// Move the whole room to another net
    Move {
        net: String,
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

#[derive(Debug, Subcommand)]
pub enum Web {
    /// Show whether the web page is on, and why a phone cannot open it
    Status,
    /// Turn the web page on
    Enable,
    /// Turn the web page off
    Disable,
    /// Pair a phone with a QR code
    Pair,
    /// List paired devices
    Devices,
    /// Remove a device's access
    Revoke {
        #[arg(value_name = "DEVICE")]
        phone: String,
        #[command(flatten)]
        yes: Yes,
    },
}

#[derive(Debug, Clone, Copy, Subcommand)]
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
    Restart,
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
}
