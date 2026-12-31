//! Every message murmur stores, sends to peers or accepts from clients.
//!
//! - `event`: contents of the replicated log.
//! - `wire`: machine to machine, encoded with postcard.
//! - `request`, `reply`: CLI, MCP server, hooks and window to the daemon, encoded as JSON.

mod asked;
mod asks;
mod change;
mod claudes;
mod codes;
mod context;
mod dialog;
mod event;
mod facts;
mod help;
mod holds;
mod inbox;
mod invitation;
mod net;
mod old;
mod packed;
mod paste;
mod people;
mod plane;
mod refused;
mod reply;
mod request;
mod roles;
mod room;
mod route;
mod rules;
mod scope;
mod storage;
mod talk;
mod task;
mod template;
mod transfer;
mod turn;
mod updates;
mod versions;
mod wire;
mod work;

pub use asked::{Asked, READS};
pub use asks::{
    ArrangeAsk, ChangeAsk, DefaultsAsk, FirstPin, PlaneAsk, RoomAsk, TaskAsk, UpdateAsk,
};
pub use change::{
    ApprovalOf, Change, ChangeInfo, Flow, MAX_OPEN_CHANGES, MAX_ROOM_CHANGES, MAX_WHY, NamedChange,
    Outcome, REFUSED_MILLIS,
};
pub use claudes::{ElsewhereAgent, FoundClaude};
pub use codes::Codes;
pub use context::{
    CONTEXT_BUDGET, CONTEXT_TOLD_MILLIS, CONTEXT_WISHES_PER_DAY, ContextAnswer, ContextAsk,
    ContextEnd, ContextEntry, ContextEvent, ContextInfo, ContextOf, ContextPart, ContextProposal,
    ContextRead, ContextRefused, ContextReply, ContextTexts, ContextVersion, ContextWay,
    ContextWish, KEPT_CONTEXTS, MAX_CONTEXT, MAX_CONTEXT_NOTE, check_context, context_gone,
    room_texts,
};
pub use dialog::{
    Ask, Choice, Closed, Dialog, DialogReply, MAX_CHOICES, MAX_DETAIL, MAX_DIALOG, MAX_OFFERS,
    MAX_PICK, Offer, Permission, Pick,
};
pub use event::{
    Answer, Attachment, Delivery, EntryId, Event, HumanId, MAX_HOPS, Message, Order, Question,
    Reason, Sender,
};
pub use facts::{ChosenAgent, Facts, LastTurn, Subagent, Update};
pub use help::{
    HELP_SECONDS, HelpAsk, HelpText, HelpTurn, MAX_HELP_TURNS, MAX_HELP_WISH, PeerHelp,
};
pub use holds::Hold;
pub use inbox::{INBOX_ITEMS, InboxItem, MAX_READ, Waiting};
pub use invitation::{InvalidInvitation, Invitation};
pub use net::{FoundNet, NetChange, NetId, NetInfo, Nets};
pub use old::{MemberRoles, OldApprovalOf, OldChange, TeamPatch};
pub use packed::{NotUnderstood, Packed};
pub use paste::{PasteInfo, PasteState, Pasted};
pub use people::{HumanInfo, InvitationInfo, RoomInfo};
pub use plane::{
    PlaneCheck, PlaneId, PlaneInfo, PlaneKey, PlaneLack, PlanePerson, PlaneProject, PlaneState,
    SharedSecret, SharedTasks,
};
pub use refused::Refused;
pub use reply::{
    Activity, AgentInfo, AgentStatus, Failure, FoundRoom, Item, MachineInfo, Reply, Sent, Status,
};
pub use request::Request;
pub use roles::{
    CONTEXT_MARKS, Holder, Holding, Leading, MAX_HANDOVER, OWN_PROMPT, Pass, PhoneId,
    ROLE_REQUEST_MILLIS, Role, RoleEnd, RoleFacts, RoleRequest, Roles, START_KEY, Start,
};
pub use room::{
    AgentRef, AgentRoles, Author, Finisher, Lack, Language, MAX_DONE, MAX_PROJECTS, MAX_PURPOSE,
    MAX_RULES, ProjectInfo, ProjectRef, RoomPatch, RoomSettings, Work, WorkRole, Written, group_of,
};
pub use route::{MAX_PLACES, RouteAsk, RoutePlace, Routed};
pub use rules::{Needs, Rule};
pub use scope::{Scope, Secret};
pub use storage::{FileLimits, Limits, Picture, Storage};
pub use talk::{RemovedTalk, Talk};
pub use task::{
    MAX_TASK_NOTE, MAX_TASK_TEXT, MAX_TASKS, MAX_TITLE, MIN_TITLE, Mark, NamedAct, REVIEW_ROUNDS,
    TASKS_PER_HOUR, Task, TaskAct, TaskDraft, TaskEntry, TaskId, TaskInfo, TaskList, TaskPart,
    TaskState, TaskStep, TaskWish,
};
pub use template::{
    MAX_TEMPLATE, MAX_TEMPLATES, Place, Template, TemplateFrom, TemplateInfo, Wishes,
};
pub use transfer::{Device, Direction, Moving, Transfer, Visit};
pub use turn::TurnEnd;
pub use updates::{
    MAX_RELEASE_NOTES, Release, UPDATE_CHECK_MILLIS, UPDATE_LATER_MILLIS, UpdateAnswer,
    UpdateNotice,
};
pub use versions::{MachineVersion, Passage, Versions, is_same_version};
pub use wire::{
    FACTS_PROTOCOL, FileAnswer, FileRequest, GUESTS_PROTOCOL, Greeting, HostMessage, JoinerMessage,
    OLDEST_PROTOCOL, Outdated, PROTOCOL, PeerAsk, PeerMessage, TASKS_PROTOCOL, WORK_PROTOCOL,
    WireEntry, WireError, WorkAnswer, WorkRefusal, decode, encode, signing_bytes,
};

pub use work::{
    Actor, At, BLOCK_BYTES, BlockAsk, BlockText, Cursor, PeerWork, PeerWorkReply, WORK_BYTES,
    WORK_ENTRIES, WORK_TEXT, WORK_WAIT_MILLIS, WorkAsk, WorkEntry, WorkKind, WorkPage, WorkState,
};

/// What `Request::SetFastSending` does, for every interface that offers it.
pub const FAST_SENDING: &str = "Files leave this machine much faster over Wi-Fi or mobile networks \
     that lose packets. It can slow down other traffic on the same connection, and the method is \
     not proven yet. Connections open again when you change it.";
