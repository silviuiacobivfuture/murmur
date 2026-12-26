//! Every message murmur stores, sends to peers or accepts from clients.
//!
//! - `event`: contents of the replicated log.
//! - `wire`: machine to machine, encoded with postcard.
//! - `request`, `reply`: CLI, MCP server, hooks and window to the daemon, encoded as JSON.

mod event;
mod invitation;
mod net;
mod paste;
mod people;
mod reply;
mod request;
mod storage;
mod transfer;
mod wire;

pub use event::{
    Answer, Attachment, Delivery, EntryId, Event, HumanId, MAX_HOPS, Message, Order, Question,
    Reason, Sender,
};
pub use invitation::{InvalidInvitation, Invitation};
pub use net::{FoundNet, NetChange, NetId, NetInfo, Nets};
pub use paste::{PasteInfo, PasteState, Pasted};
pub use people::{HumanInfo, InvitationInfo, SessionInfo};
pub use reply::{
    Activity, AgentInfo, AgentStatus, Facts, Failure, FoundSession, Item, MachineInfo, Reply, Sent,
    Status, Subagent, TeamInfo, Update,
};
pub use request::{Request, Scope, Secret};
pub use storage::{FileLimits, Limits, Picture, Storage};
pub use transfer::{Direction, Moving, Transfer, Visit};
pub use wire::{
    FACTS_PROTOCOL, FileAnswer, FileRequest, GUESTS_PROTOCOL, Greeting, HostMessage, JoinerMessage,
    OLDEST_PROTOCOL, Outdated, PROTOCOL, PeerMessage, WireEntry, WireError, decode, encode,
    signing_bytes,
};

/// What `Request::SetFastSending` does, for every interface that offers it.
pub const FAST_SENDING: &str = "Files leave this machine much faster over Wi-Fi or mobile networks \
     that lose packets. It can slow down other traffic on the same connection, and the method is \
     not proven yet. Connections open again when you change it.";
