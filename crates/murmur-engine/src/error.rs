mod dialog;

use std::fmt;

use murmur_core::{Address, Diagnostic, Label, NameError};
use murmur_net::NetError;
use murmur_proto::{ContextRefused, NamedSubagent, Refused};
use murmur_store::StoreError;

pub use self::dialog::DialogError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    Store(StoreError),
    Net(NetError),
    Dialog(DialogError),
    Name(NameError),
    Refused(Refused),
    Context(ContextRefused),
    UnknownMachine(Label),
    UnknownAgent(Address),
    UnknownSubagent(String),
    SubagentEnded(NamedSubagent),
    /// So much would be too long for the hook that brings it.
    SubagentText(usize),
    /// With the address that it has now.
    AgentRenamed(Address, Address),
    UnknownGroup(Label),
    UnknownNet(Label),
    NetInUse(Label),
    TooManyNets,
    NotEnabled,
    TextTooLong(usize),
    TooManyFiles(usize),
    /// An entry would not fit into what machines send each other.
    EventTooLarge(usize),
    /// The setting to change claims to be from the end of time.
    Overruled,
    AlreadyDecided,
    /// Nothing of a message is left to take back or to write again.
    Arrived,
    /// A message that nobody can write again.
    MessageGone,
    TooManyQuestions,
    LastMachine,
    /// Another Human decides about this machine.
    NotYours(Label),
    /// Only the Human who owns the room may do this.
    OwnerOnly,
    TooManyHumans,
    /// Access is for somebody else who is in the room.
    NoSuchGuest,
    UnknownHuman(Label),
    /// A message to oneself.
    OwnHuman,
    /// This Human takes nothing from them, so they cannot talk.
    PersonBlocked(Label),
    /// Why an agent is wanted is missing or too long.
    WishReason,
    /// Too many wishes to this person.
    TooManyWishes(Label),
    /// Answered, taken back or expired.
    WishOver,
    /// The same for a request from the net.
    KnockOver,
    /// Too many of these, or they are not wanted.
    KnockBusy,
    /// A request to move a role that is not open, or not any more.
    RequestEnded,
    /// Neither side of that request is this machine.
    NotInRequest,
    /// The machine that should get a role has it.
    RoleHeld(Label),
    PhoneRemoved,
    Internal,
}

impl From<StoreError> for EngineError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<NetError> for EngineError {
    fn from(error: NetError) -> Self {
        Self::Net(error)
    }
}

impl From<DialogError> for EngineError {
    fn from(error: DialogError) -> Self {
        Self::Dialog(error)
    }
}

impl From<NameError> for EngineError {
    fn from(error: NameError) -> Self {
        Self::Name(error)
    }
}

impl From<ContextRefused> for EngineError {
    fn from(error: ContextRefused) -> Self {
        Self::Context(error)
    }
}

impl From<Refused> for EngineError {
    fn from(error: Refused) -> Self {
        Self::Refused(error)
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => error.fmt(f),
            Self::Net(error) => error.fmt(f),
            Self::Dialog(error) => error.fmt(f),
            Self::Name(error) => error.fmt(f),
            Self::Refused(error) => error.fmt(f),
            Self::Context(error) => error.fmt(f),
            Self::UnknownMachine(name) => write!(f, "there is no machine named {name}"),
            Self::UnknownAgent(address) => write!(f, "there is no agent {address}"),
            Self::UnknownSubagent(id) => write!(f, "there is no subagent {}", id.escape_debug()),
            Self::SubagentEnded(it) => write!(f, "the subagent {} ended", it.title()),
            Self::SubagentText(size) => {
                write!(f, "a text of {size} bytes is too long for a subagent")
            }
            Self::AgentRenamed(old, new) => write!(f, "{old} was renamed to {new}"),
            Self::UnknownGroup(name) => write!(f, "there is no one to reach as @{name}"),
            Self::UnknownNet(name) => write!(f, "there is no trusted net named {name}"),
            Self::NetInUse(name) => write!(f, "the room is on the net {name}"),
            Self::TooManyNets => f.write_str("there are too many trusted nets"),
            Self::NotEnabled => f.write_str("this Claude instance is not in the murmur room"),
            Self::TextTooLong(size) => write!(f, "a text of {size} bytes is too long"),
            Self::TooManyFiles(count) => write!(f, "{count} files at once are too many"),
            Self::EventTooLarge(size) => write!(f, "a message of {size} bytes is too large"),
            Self::Overruled => f.write_str("the present value cannot be replaced"),
            Self::AlreadyDecided => f.write_str("this message is not waiting for approval"),
            Self::Arrived => f.write_str("the agent has this message already"),
            Self::MessageGone => f.write_str("this message of yours is not here"),
            Self::TooManyQuestions => f.write_str("this agent has too many open questions"),
            Self::LastMachine => f.write_str("a machine cannot remove itself"),
            Self::NotYours(name) => write!(f, "{name} belongs to another Human"),
            Self::OwnerOnly => f.write_str("this room belongs to another Human"),
            Self::UnknownHuman(name) => write!(f, "nobody called {name} was invited here"),
            Self::OwnHuman => f.write_str("this person is you"),
            Self::PersonBlocked(name) => write!(f, "you blocked {name}"),
            Self::WishReason => f.write_str("the reason is missing or too long"),
            Self::TooManyWishes(name) => write!(f, "you asked {name} too often"),
            Self::WishOver | Self::KnockOver => f.write_str("this request is over"),
            Self::KnockBusy => f.write_str("no more requests are taken now"),
            Self::NoSuchGuest => {
                f.write_str("only another person in this room can get access to it")
            }
            Self::TooManyHumans => f.write_str("there are too many Humans in this room"),
            Self::RequestEnded => f.write_str("this request is not open any more"),
            Self::NotInRequest => f.write_str("this machine has no part in this request"),
            Self::RoleHeld(name) => write!(f, "{name} already has this role"),
            Self::PhoneRemoved => f.write_str("this phone was removed"),
            Self::Internal => f.write_str("murmur could not encode an event"),
        }
    }
}

impl std::error::Error for EngineError {}

impl Diagnostic for EngineError {
    fn code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.code(),
            Self::Net(error) => error.code(),
            Self::Dialog(error) => error.code(),
            Self::Name(error) => error.code(),
            Self::Refused(error) => error.code(),
            Self::Context(error) => error.code(),
            Self::UnknownMachine(_) => "machine.unknown",
            Self::UnknownAgent(_) => "agent.unknown",
            Self::UnknownSubagent(_) => "subagent.unknown",
            Self::SubagentEnded(_) => "subagent.ended",
            Self::SubagentText(_) => "subagent.too_long",
            Self::AgentRenamed(..) => "agent.renamed",
            Self::UnknownGroup(_) => "group.unknown",
            Self::UnknownNet(_) => "net.unknown",
            Self::NetInUse(_) => "net.in_use",
            Self::TooManyNets => "net.too_many",
            Self::NotEnabled => "agent.not_enabled",
            Self::TextTooLong(_) => "message.too_long",
            Self::TooManyFiles(_) => "message.too_many_files",
            Self::EventTooLarge(_) => "message.too_large",
            Self::Overruled => "engine.overruled",
            Self::AlreadyDecided => "approval.already_decided",
            Self::Arrived => "message.arrived",
            Self::MessageGone => "message.gone",
            Self::TooManyQuestions => "question.too_many",
            Self::LastMachine => "machine.is_this",
            Self::NotYours(_) => "human.not_yours",
            Self::OwnerOnly => "human.owner_only",
            Self::NoSuchGuest => "share.no_such_guest",
            Self::TooManyHumans => "human.too_many",
            Self::UnknownHuman(_) => "human.unknown",
            Self::OwnHuman => "person.is_you",
            Self::PersonBlocked(_) => "person.you_blocked",
            Self::WishReason => "wish.reason",
            Self::TooManyWishes(_) => "wish.too_many",
            Self::WishOver => "wish.over",
            Self::KnockOver => "around.over",
            Self::KnockBusy => "around.busy",
            Self::RequestEnded => "role.unknown",
            Self::NotInRequest => "role.not_here",
            Self::RoleHeld(_) => "role.held",
            Self::PhoneRemoved => "phone.removed",
            Self::Internal => "engine.internal",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Store(error) => return error.why(),
            Self::Net(error) => return error.why(),
            Self::Dialog(error) => return error.why(),
            Self::Name(error) => return error.why(),
            Self::Refused(error) => return error.why(),
            Self::Context(error) => return error.why(),
            Self::UnknownMachine(_) => "it never joined this room, or it was removed",
            Self::UnknownAgent(_) => "no Claude instance on that machine enabled that name",
            Self::UnknownSubagent(_) => "this agent has none with that ID, or it ended long ago",
            Self::SubagentEnded(_) => "a subagent gets messages only while it works",
            Self::SubagentText(_) => "the limit is 7000 bytes, with 2 more for each line",
            Self::AgentRenamed(..) => "it got another name, and nobody else has the old one",
            Self::UnknownGroup(_) => "it has no members other than the sender",
            Self::UnknownNet(_) => "it was never added, or it was removed or renamed",
            Self::NetInUse(_) => "this would cut the room off",
            Self::TooManyNets => "a room can have 32",
            Self::NotEnabled => "agents take part only after they are enabled",
            Self::TextTooLong(_) => "the limit is 512 KiB",
            Self::TooManyFiles(_) => "the limit is 256 files in one message or clip",
            Self::EventTooLarge(_) => "its text and file names exceed what machines can exchange",
            Self::Overruled => "a machine with a wrong clock set it, with a date far in the future",
            Self::AlreadyDecided => "it was already answered, possibly on another screen",
            Self::Arrived => "it arrived a moment ago, so it cannot change any more",
            Self::MessageGone => "murmur deleted it because it was old, or somebody else wrote it",
            Self::TooManyQuestions => "the Human has not answered the earlier ones yet",
            Self::LastMachine => "removal must come from another machine",
            Self::NotYours(_) => "each Human decides about their own machines and agents",
            Self::OwnerOnly => "only the Human who owns it can change this",
            Self::NoSuchGuest => "your own machines have full access already",
            Self::TooManyHumans => "the limit is 64",
            Self::UnknownHuman(_) => "they never joined, or have another name by now",
            Self::OwnHuman => "this is for other people in the room",
            Self::PersonBlocked(_) => "while it is so, you get nothing from them, also no answer",
            Self::WishReason => "the other person decides by it; it can have 500 characters",
            Self::TooManyWishes(_) => "3 requests can wait for one person, and 10 in a day",
            Self::WishOver | Self::KnockOver => {
                "it was answered, taken back or nobody answered in time"
            }
            Self::KnockBusy => "too many wait, or the other person wants none",
            Self::RequestEnded => "it was answered, withdrawn or replaced",
            Self::NotInRequest => {
                "only the machine that has the role and the one that gets it can accept"
            }
            Self::RoleHeld(_) => "there is nothing to move",
            Self::PhoneRemoved => "removing a phone is final",
            Self::Internal => "this is a bug in murmur",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Store(error) => return error.fix(),
            Self::Net(error) => return error.fix(),
            Self::Dialog(error) => return error.fix(),
            Self::Name(error) => return error.fix(),
            Self::Refused(error) => return error.fix(),
            Self::Context(error) => return error.fix(),
            Self::UnknownMachine(_) => "run `murmur status` to list machines",
            Self::UnknownAgent(_) => {
                "run `murmur agents` to list agents; a missing one joins with /murmur in its \
                 Claude session"
            }
            Self::UnknownSubagent(_) => "run `murmur agents` to list the subagents",
            Self::SubagentEnded(_) => "send it with `--through-agent`; the agent can wake it",
            Self::SubagentText(_) => "send a shorter text, or send it to the agent",
            Self::AgentRenamed(_, new) => return format!("use {new}"),
            Self::UnknownGroup(_) => "write to @all, or to the agents of a project, such as @shop",
            Self::UnknownNet(_) => "run `murmur net` to list them",
            Self::NetInUse(_) => "move the room to another net first",
            Self::TooManyNets => "remove one that you no longer use",
            Self::NotEnabled => "run /murmur in that Claude instance",
            Self::TextTooLong(_) => "send it as a file attachment",
            Self::TooManyFiles(_) => "send fewer files at once, or an archive of them",
            Self::EventTooLarge(_) => "send a shorter text, or fewer files at once",
            Self::Overruled => "remove the machine that set it from the room, then try again",
            Self::AlreadyDecided => "run `murmur history` to see the outcome",
            Self::Arrived => "write another message that says what is different",
            Self::MessageGone => "write it as a new message",
            Self::TooManyQuestions => "wait for the answers, which arrive as messages",
            Self::LastMachine => "run `murmur leave` to leave the room",
            Self::NotYours(_) | Self::OwnerOnly => "ask them to do it",
            Self::UnknownHuman(_) => "run `murmur humans` to see who is in the room",
            Self::NoSuchGuest => "invite them first: `murmur invite NAME`",
            Self::TooManyHumans => "create another room for the others",
            Self::OwnHuman => "run `murmur humans` to see the others",
            Self::PersonBlocked(name) => return format!("run `murmur person unblock {name}`"),
            Self::WishReason => "say in one or two sentences what the agent is for",
            Self::TooManyWishes(_) => "wait for an answer, or write to them",
            Self::WishOver => "run `murmur person requests` to see what is open",
            Self::KnockOver => "run `murmur around requests` to see what is open",
            Self::KnockBusy => "try again tomorrow, or ask the person in another way",
            Self::RequestEnded => "if the role still has to move, ask again",
            Self::NotInRequest => "answer it there, or on the page or phone",
            Self::RoleHeld(_) => "choose another machine",
            Self::PhoneRemoved => "pair it again with a new code",
            Self::Internal => "please report it with the output of `murmur doctor`",
        }
        .into()
    }
}
