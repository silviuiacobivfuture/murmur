//! What an agent did, read from Claude Code's own transcript on the machine
//! where it runs. Nothing of it is kept anywhere else.
//!
//! Between machines these travel as JSON, so that later versions can add to them.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

use crate::{Failure, HelpText, MachineReply, MachineTopic, PeerHelp, PeerSsh, PeerSshReply};

/// Entries on one page.
pub const WORK_ENTRIES: usize = 100;
/// Bytes of one page as JSON. A frame between machines allows 1 MiB.
pub const WORK_BYTES: usize = 256 * 1024;
/// Text of one entry on a page. `Request::Block` gives the rest.
pub const WORK_TEXT: usize = 4 * 1024;
/// Text in one answer to `Request::Block`, as JSON.
pub const BLOCK_BYTES: usize = 256 * 1024;
/// The longest that `WorkAsk::wait_ms` may ask for.
pub const WORK_WAIT_MILLIS: u32 = 20_000;

/// A place in a transcript: which file it is, and where a line begins. Only the
/// machine that made it can read it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Cursor(pub String);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    #[default]
    Newest,
    Before(Cursor),
    After(Cursor),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkAsk {
    pub agent: Address,
    /// The ID of one of its subagents, to read that one instead.
    #[serde(default)]
    pub subagent: Option<String>,
    #[serde(default)]
    pub at: At,
    /// With `At::After`: waits up to this long until there is something.
    #[serde(default)]
    pub wait_ms: u32,
}

/// Asks for more of one text than a page holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockAsk {
    pub agent: Address,
    #[serde(default)]
    pub subagent: Option<String>,
    pub cursor: Cursor,
    /// As in `WorkEntry`.
    pub block: u16,
    /// How many bytes of the text are there already.
    pub offset: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkState {
    #[default]
    Ok,
    /// The transcript was replaced, so everything has to be read again.
    Changed,
    /// There is none, for example for a subagent in an unknown layout.
    Missing,
}

/// Oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkPage {
    pub entries: Vec<WorkEntry>,
    /// Where to go on for what came before. `None` at the beginning.
    pub older: Option<Cursor>,
    /// Where to wait for more.
    pub newer: Option<Cursor>,
    pub state: WorkState,
    /// Records of a kind this version does not know. They are never shown.
    pub skipped: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    /// The Human, in the terminal or through murmur.
    Human,
    Agent,
    /// Another agent, through murmur.
    Teammate,
    /// Claude Code itself.
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    Text,
    Thinking,
    /// A tool is used. The text is its input.
    Tool,
    /// What a tool gave back.
    Result,
    Notice,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkEntry {
    /// The line it is in, which can hold several.
    pub cursor: Cursor,
    pub block: u16,
    /// In Unix milliseconds, if the transcript says so.
    pub at: Option<u64>,
    pub actor: Actor,
    pub kind: WorkKind,
    /// The tool, or the address of a teammate.
    pub name: String,
    /// Untrusted. At most `WORK_TEXT` bytes.
    pub text: String,
    /// Bytes of the whole text, or of a picture, which is not shown.
    pub size: u64,
    pub is_cut: bool,
    pub failed: bool,
    /// Something in it looks like a password or token, so screens hide the text
    /// until the Human opens it.
    pub sensitive: bool,
    /// Ties a result to the use of its tool.
    pub call: Option<String>,
    /// The subagent that this use of a tool started.
    pub subagent: Option<String>,
}

/// Answers `Request::Block`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockText {
    pub text: String,
    /// Where the next part begins. `None` at the end.
    pub next: Option<u64>,
    #[serde(default)]
    pub state: WorkState,
}

/// What one machine asks another, inside `PeerAsk::Work`: about an agent, or itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerWork {
    Work(WorkAsk),
    Block(BlockAsk),
    /// Runs Claude there, see `HelpAsk`.
    Help(PeerHelp),
    StopHelp(String),
    Machine(MachineTopic),
    Ssh(PeerSsh),
}

impl PeerWork {
    /// Whether the answer shows what an agent did or has, or opens the machine. That needs a PIN in the room.
    pub fn reads(&self) -> bool {
        match self {
            Self::Work(_) | Self::Block(_) | Self::Ssh(_) => true,
            Self::Help(help) => help.ask.folder,
            Self::StopHelp(_) | Self::Machine(_) => false,
        }
    }
}

/// The answer to it, inside `WorkAnswer::Given`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerWorkReply {
    Work(WorkPage),
    Block(BlockText),
    Help(HelpText),
    /// It could not be done there, and why.
    Failed(Failure),
    Stopped,
    Machine(Box<MachineReply>),
    Ssh(PeerSshReply),
}
