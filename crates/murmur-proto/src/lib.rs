//! Every message murmur stores, sends to peers or accepts from clients.
//!
//! - `event`: contents of the replicated log.
//! - `wire`: machine to machine, encoded with postcard.
//! - `request`, `reply`: CLI, MCP server, hooks and window to the daemon, encoded as JSON.

mod event;
mod reply;
mod request;
mod wire;

pub use event::{
    Answer, Attachment, Delivery, EntryId, Event, MAX_HOPS, Message, Order, Question, Reason,
    Sender,
};
pub use reply::{
    Activity, AgentInfo, AgentStatus, Direction, Facts, Failure, FileLimits, FoundSession, Item,
    Limits, MachineInfo, Moving, Picture, Reply, Sent, Status, Storage, Subagent, TeamInfo,
    Transfer, Update, Visit,
};
pub use request::{Request, Scope, Secret};
pub use wire::{
    FACTS_PROTOCOL, FileAnswer, FileRequest, Greeting, HostMessage, JoinerMessage, OLDEST_PROTOCOL,
    Outdated, PROTOCOL, PeerMessage, WireEntry, WireError, decode, encode, signing_bytes,
};
