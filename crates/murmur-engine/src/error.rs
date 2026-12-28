mod dialog;

use std::fmt;

use murmur_core::{Address, Diagnostic, Label};
use murmur_net::NetError;
use murmur_store::StoreError;

pub use self::dialog::DialogError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    Store(StoreError),
    Net(NetError),
    Dialog(DialogError),
    UnknownMachine(Label),
    UnknownAgent(Address),
    UnknownTeam(Label),
    UnknownNet(Label),
    NetNameTaken(Label),
    NetInUse(Label),
    TooManyNets,
    NotEnabled,
    NameTaken(Label),
    MachineNameTaken(Label),
    TextTooLong(usize),
    TooManyFiles(usize),
    /// An entry would not fit into what machines send each other.
    EventTooLarge(usize),
    /// The setting to change claims to be from the end of time.
    Overruled,
    AlreadyDecided,
    TooManyQuestions,
    LastMachine,
    /// Another Human decides about this machine.
    NotYours(Label),
    /// Only the Human who owns the session may do this.
    OwnerOnly,
    /// A guest cannot put their agent into a team of the others.
    SharedTeam(Label, Address),
    HumanNameTaken(Label),
    TooManyHumans,
    UnknownHuman(Label),
    /// A request to move a role that is not open, or not any more.
    RequestEnded,
    /// Neither side of that request is this machine.
    NotInRequest,
    /// The machine that should get a role has it.
    RoleHeld(Label),
    PhoneRemoved,
    /// This version knows of it, but cannot do it yet.
    Unfinished,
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

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => error.fmt(f),
            Self::Net(error) => error.fmt(f),
            Self::Dialog(error) => error.fmt(f),
            Self::UnknownMachine(name) => write!(f, "there is no machine named {name}"),
            Self::UnknownAgent(address) => write!(f, "there is no agent {address}"),
            Self::UnknownTeam(name) => write!(f, "there is no one to reach in team {name}"),
            Self::UnknownNet(name) => write!(f, "there is no trusted net named {name}"),
            Self::NetNameTaken(name) => write!(f, "another net is already called {name}"),
            Self::NetInUse(name) => write!(f, "the session is on the net {name}"),
            Self::TooManyNets => f.write_str("there are too many trusted nets"),
            Self::NotEnabled => f.write_str("this Claude instance is not in the murmur session"),
            Self::NameTaken(name) => write!(f, "another agent here is named {name}"),
            Self::MachineNameTaken(name) => write!(f, "another machine is named {name}"),
            Self::TextTooLong(size) => write!(f, "a text of {size} bytes is too long"),
            Self::TooManyFiles(count) => write!(f, "{count} files at once are too many"),
            Self::EventTooLarge(size) => write!(f, "a message of {size} bytes is too large"),
            Self::Overruled => f.write_str("the present value cannot be replaced"),
            Self::AlreadyDecided => f.write_str("this message is not waiting for approval"),
            Self::TooManyQuestions => f.write_str("this agent has too many open questions"),
            Self::LastMachine => f.write_str("a machine cannot remove itself"),
            Self::NotYours(name) => write!(f, "{name} belongs to another Human"),
            Self::OwnerOnly => f.write_str("this session belongs to another Human"),
            Self::SharedTeam(team, _) => write!(f, "@{team} has agents of other Humans"),
            Self::HumanNameTaken(name) => {
                write!(f, "another Human in this session is called {name}")
            }
            Self::UnknownHuman(name) => write!(f, "nobody called {name} was invited here"),
            Self::TooManyHumans => f.write_str("there are too many Humans in this session"),
            Self::RequestEnded => f.write_str("this request is not open any more"),
            Self::NotInRequest => f.write_str("this machine has no part in this request"),
            Self::RoleHeld(name) => write!(f, "{name} already has this role"),
            Self::PhoneRemoved => f.write_str("this phone was removed"),
            Self::Unfinished => f.write_str("this version of murmur cannot do that yet"),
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
            Self::UnknownMachine(_) => "machine.unknown",
            Self::UnknownAgent(_) => "agent.unknown",
            Self::UnknownTeam(_) => "team.unknown",
            Self::UnknownNet(_) => "net.unknown",
            Self::NetNameTaken(_) => "net.name_taken",
            Self::NetInUse(_) => "net.in_use",
            Self::TooManyNets => "net.too_many",
            Self::NotEnabled => "agent.not_enabled",
            Self::NameTaken(_) => "agent.name_taken",
            Self::MachineNameTaken(_) => "machine.name_taken",
            Self::TextTooLong(_) => "message.too_long",
            Self::TooManyFiles(_) => "message.too_many_files",
            Self::EventTooLarge(_) => "message.too_large",
            Self::Overruled => "engine.overruled",
            Self::AlreadyDecided => "approval.already_decided",
            Self::TooManyQuestions => "question.too_many",
            Self::LastMachine => "machine.is_this",
            Self::NotYours(_) => "human.not_yours",
            Self::OwnerOnly => "human.owner_only",
            Self::SharedTeam(..) => "team.shared",
            Self::HumanNameTaken(_) => "human.name_taken",
            Self::TooManyHumans => "human.too_many",
            Self::UnknownHuman(_) => "human.unknown",
            Self::RequestEnded => "role.unknown",
            Self::NotInRequest => "role.not_here",
            Self::RoleHeld(_) => "role.held",
            Self::PhoneRemoved => "phone.removed",
            Self::Unfinished => "murmur.unfinished",
            Self::Internal => "engine.internal",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Store(error) => return error.why(),
            Self::Net(error) => return error.why(),
            Self::Dialog(error) => return error.why(),
            Self::UnknownMachine(_) => "it never joined this session, or it was removed",
            Self::UnknownAgent(_) => "no Claude instance on that machine enabled that name",
            Self::UnknownTeam(_) => "it has no members other than the sender",
            Self::UnknownNet(_) => "it was never added, or it was removed or renamed",
            Self::NetNameTaken(_) => "names must differ within a session",
            Self::NetInUse(_) => "this would cut the session off",
            Self::TooManyNets => "a session can have 32",
            Self::NotEnabled => "agents take part only after they are enabled",
            Self::NameTaken(_) => "agent names are unique on each machine",
            Self::MachineNameTaken(_) => "machine names are unique in a session",
            Self::TextTooLong(_) => "the limit is 512 KiB",
            Self::TooManyFiles(_) => "the limit is 256 files in one message or clip",
            Self::EventTooLarge(_) => "its text and file names exceed what machines can exchange",
            Self::Overruled => "a machine set it with a clock at the end of time",
            Self::AlreadyDecided => "it was already answered, possibly on another screen",
            Self::TooManyQuestions => "the Human has not answered the earlier ones yet",
            Self::LastMachine => "removal must come from another machine",
            Self::NotYours(_) => "each Human decides about their own machines and agents",
            Self::OwnerOnly => "only the Human who owns it can change this",
            Self::SharedTeam(..) => {
                "your agent would get what they write to it, so the owner of the session decides"
            }
            Self::HumanNameTaken(_) => "names must differ, so that you can tell people apart",
            Self::TooManyHumans => "the limit is 64",
            Self::UnknownHuman(_) => "they never joined, or have another name by now",
            Self::RequestEnded => "it was answered, withdrawn or replaced",
            Self::NotInRequest => {
                "only the machine that has the role and the one that gets it can accept"
            }
            Self::RoleHeld(_) => "there is nothing to move",
            Self::PhoneRemoved => "removing a phone is final",
            Self::Unfinished => "it is being built",
            Self::Internal => "this is a bug in murmur",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Store(error) => return error.fix(),
            Self::Net(error) => return error.fix(),
            Self::Dialog(error) => return error.fix(),
            Self::UnknownMachine(_) => "run `murmur status` to list machines",
            Self::UnknownAgent(_) => {
                "run `murmur agents` to list agents; a missing one joins with /murmur in its \
                 Claude session"
            }
            Self::UnknownTeam(_) => "run `murmur teams` to list teams, or add an agent to it",
            Self::UnknownNet(_) => "run `murmur net` to list them",
            Self::NetNameTaken(_) => "choose another name",
            Self::NetInUse(_) => "move the session to another net first",
            Self::TooManyNets => "remove one that you no longer use",
            Self::NotEnabled => "run /murmur in that Claude instance",
            Self::NameTaken(_) | Self::MachineNameTaken(_) => "choose another name",
            Self::TextTooLong(_) => "send it as a file attachment",
            Self::TooManyFiles(_) => "send fewer files at once, or an archive of them",
            Self::EventTooLarge(_) => "send a shorter text, or fewer files at once",
            Self::Overruled => "remove the machine that set it from the session, then try again",
            Self::AlreadyDecided => "run `murmur history` to see the outcome",
            Self::TooManyQuestions => "wait for the answers, which arrive as messages",
            Self::LastMachine => "run `murmur leave` to leave the session",
            Self::NotYours(_) | Self::OwnerOnly => "ask them to do it",
            Self::SharedTeam(team, agent) => {
                return format!("ask the owner to run `murmur teams add {team} {agent}`");
            }
            Self::HumanNameTaken(_) => "choose another name",
            Self::UnknownHuman(_) => "run `murmur humans` to see who is in the session",
            Self::TooManyHumans => "create another session for the others",
            Self::RequestEnded => "ask again if the role still has to move",
            Self::NotInRequest => "answer it there, or on the page or phone",
            Self::RoleHeld(_) => "choose another machine",
            Self::PhoneRemoved => "pair it again with a new code",
            Self::Unfinished => "run `murmur update`",
            Self::Internal => "please report it with the output of `murmur doctor`",
        }
        .into()
    }
}
