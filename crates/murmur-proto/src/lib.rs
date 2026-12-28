//! Every message murmur stores, sends to peers or accepts from clients.
//!
//! - `event`: contents of the replicated log.
//! - `wire`: machine to machine, encoded with postcard.
//! - `request`, `reply`: CLI, MCP server, hooks and window to the daemon, encoded as JSON.

mod asked;
mod codes;
mod dialog;
mod event;
mod facts;
mod holds;
mod inbox;
mod invitation;
mod net;
mod paste;
mod people;
mod reply;
mod request;
mod roles;
mod scope;
mod storage;
mod transfer;
mod wire;
mod work;

pub use asked::{Asked, READS};
pub use codes::Codes;
pub use dialog::{
    Ask, Choice, Closed, Dialog, DialogReply, MAX_CHOICES, MAX_DETAIL, MAX_DIALOG, MAX_OFFERS,
    MAX_PICK, Offer, Permission, Pick,
};
pub use event::{
    Answer, Attachment, Delivery, EntryId, Event, HumanId, MAX_HOPS, Message, Order, Question,
    Reason, Sender,
};
pub use facts::{Facts, Subagent, Update};
pub use holds::Hold;
pub use inbox::{INBOX_ITEMS, InboxItem, MAX_READ, Waiting};
pub use invitation::{InvalidInvitation, Invitation};
pub use net::{FoundNet, NetChange, NetId, NetInfo, Nets};
pub use paste::{PasteInfo, PasteState, Pasted};
pub use people::{HumanInfo, InvitationInfo, RoomInfo};
pub use reply::{
    Activity, AgentInfo, AgentStatus, Failure, FoundRoom, Item, MachineInfo, Reply, Sent, Status,
    TeamInfo,
};
pub use request::Request;
pub use roles::{
    Holder, Holding, Leading, MAX_HANDOVER, OWN_PROMPT, Pass, PhoneId, ROLE_REQUEST_MILLIS, Role,
    RoleEnd, RoleFacts, RoleRequest, Roles, START_KEY, Start,
};
pub use scope::{Scope, Secret};
pub use storage::{FileLimits, Limits, Picture, Storage};
pub use transfer::{Device, Direction, Moving, Transfer, Visit};
pub use wire::{
    FACTS_PROTOCOL, FileAnswer, FileRequest, GUESTS_PROTOCOL, Greeting, HostMessage, JoinerMessage,
    OLDEST_PROTOCOL, Outdated, PROTOCOL, PeerAsk, PeerMessage, WORK_PROTOCOL, WireEntry, WireError,
    WorkAnswer, WorkRefusal, decode, encode, signing_bytes,
};

pub use work::{
    Actor, At, BLOCK_BYTES, BlockAsk, BlockText, Cursor, PeerWork, PeerWorkReply, WORK_BYTES,
    WORK_ENTRIES, WORK_TEXT, WORK_WAIT_MILLIS, WorkAsk, WorkEntry, WorkKind, WorkPage, WorkState,
};

/// What `Request::SetFastSending` does, for every interface that offers it.
pub const FAST_SENDING: &str = "Files leave this machine much faster over Wi-Fi or mobile networks \
     that lose packets. It can slow down other traffic on the same connection, and the method is \
     not proven yet. Connections open again when you change it.";
