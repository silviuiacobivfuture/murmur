//! Rooms, names, and changes that need the Human's yes: what is asked of
//! the daemon, and how that is told.

mod acts;

use std::collections::{HashMap, VecDeque};

use murmur_core::{Address, Label, Recipient, Verdict};
use murmur_proto::{Change, ChangeInfo, EntryId, Failure, NamedChange, Reply, Request, Template};

use crate::{
    action::{Action, PinChange},
    kit::Undo,
    moving::request::Back,
};

/// Something the Human asked for on these screens.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Manage {
    /// Reads what a change of the Human would do.
    Preview(NamedChange),
    /// Asks for a change whose outcome the Human has just seen.
    Ask {
        change: NamedChange,
        seen: String,
    },
    Answer {
        info: Box<ChangeInfo>,
        /// The ID of its room.
        room: String,
        allow: bool,
    },
    /// Reads again what waits, to show it. `is_other` if it differs from what
    /// the Human said yes to.
    Look {
        id: EntryId,
        room: String,
        is_other: bool,
    },
    /// Why this message waits.
    Why(EntryId),
    Find,
    /// Looks for Claude sessions of this machine that could join the room.
    Claudes(Label),
    AddClaude(String),
    Create(Label),
    Join,
    Password,
    Leave(String),
    Rename {
        from: String,
        to: String,
        /// The machine that does it once it is back.
        late: Option<Label>,
    },
    /// What the shown room is for, and its language.
    Texts,
    Roles(Address),
    /// The texts and roles of this template, for the shown room.
    UseTemplate(Label),
    /// What new rooms of this machine can begin with.
    Default(Kept, PinChange),
    SaveTemplate(Label),
    DeleteTemplate(Label),
    Conversation {
        with: Recipient,
        undo: bool,
    },
    /// What the list of steps shows.
    Guide,
}

impl Manage {
    /// The agent whose project this is about.
    fn works(&self) -> Option<&Address> {
        let change = match self {
            Self::Preview(change) | Self::Ask { change, .. } => change,
            Self::Answer { info, .. } => info.change.as_ref()?,
            _ => return None,
        };
        match change {
            Change::Work { agent, .. } => Some(agent),
            _ => None,
        }
    }

    pub fn failed(&self) -> String {
        match self {
            Self::Preview(_)
            | Self::Ask { .. }
            | Self::Look { .. }
            | Self::Answer { allow: true, .. } => "Nothing was changed".into(),
            Self::Answer { .. } => "Your no did not arrive".into(),
            Self::Why(_) => "Why it waits is not known".into(),
            Self::Find => "The rooms were not found".into(),
            Self::Claudes(_) => "The Claude sessions were not found".into(),
            Self::AddClaude(name) => format!("{name} was not added"),
            Self::Create(room) => format!("The room {room} was not created"),
            Self::Join => "This machine did not join the room".into(),
            Self::Password => "The password is unchanged".into(),
            Self::Leave(room) => format!("This machine did not leave {room}"),
            Self::Rename { from, .. } => format!("{from} was not renamed"),
            Self::Texts | Self::UseTemplate(_) => "The room was not changed".into(),
            Self::Roles(agent) => format!("The roles of {agent} are unchanged"),
            Self::Default(kept, _) => format!("The default {} is unchanged", kept.word()),
            Self::SaveTemplate(name) | Self::DeleteTemplate(name) => {
                format!("The template {name} is unchanged")
            }
            Self::Conversation { with, .. } => {
                format!("The chat with {with} is unchanged")
            }
            Self::Guide => "The list is unchanged".into(),
        }
    }

    pub fn succeeded(&self, reply: &Reply) -> String {
        match self {
            Self::Answer { info, allow, .. } if crate::views::changes::run::is_run(info) => {
                match allow {
                    true => "Allowed. It runs once".into(),
                    false => "Denied. Nothing ran".into(),
                }
            }
            Self::Answer { allow: false, .. } => "Refused. Nothing changed".into(),
            Self::Answer { .. } | Self::Ask { .. } => "Changed".into(),
            Self::Preview(_) | Self::Look { .. } | Self::Why(_) | Self::Find | Self::Claudes(_) => {
                String::new()
            }
            Self::AddClaude(name) => format!("Added {name}"),
            Self::Create(room) => {
                format!("The room {room} is there. Your other machines join it with `murmur join`")
            }
            Self::Join => match reply {
                Reply::Status(murmur_proto::Status {
                    room: Some(name), ..
                }) => format!("This machine is in the room {name} now"),
                _ => "This machine joined the room".into(),
            },
            Self::Password => "Your murmur password is changed, for all your machines".into(),
            Self::Leave(room) => format!("This machine left {room}"),
            Self::Rename { from, to, late } => match late {
                Some(machine) => {
                    format!("{from} will be renamed when {machine} is back")
                }
                None => format!("Renamed {from} to {to}"),
            },
            Self::Texts => "Changed the room".into(),
            Self::Roles(agent) => format!("Changed the roles of {agent}"),
            Self::UseTemplate(name) => format!("The room has the texts of {name} now"),
            Self::Default(kept, change) => {
                let done = match change {
                    PinChange::Set => "set",
                    PinChange::Change | PinChange::Forgot => "changed",
                    PinChange::Remove => "removed",
                };
                format!("The default {} is {done}", kept.word())
            }
            Self::SaveTemplate(name) => format!("Saved the template {name}"),
            Self::DeleteTemplate(name) => format!("Deleted the template {name}"),
            Self::Guide => "Changed the list".into(),
            Self::Conversation { with, undo } => {
                let done = if *undo { "Put back" } else { "Removed" };
                format!("{done} the chat with {with}")
            }
        }
    }
}

/// What this machine keeps for new rooms. Nobody can read it, only use it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kept {
    Password,
    Pin,
}

impl Kept {
    pub fn word(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Pin => "PIN",
        }
    }

    /// What it is good for, wherever one is chosen.
    pub fn about(self) -> &'static str {
        match self {
            Self::Password => "It counts for nothing now. Your murmur password took its place.",
            Self::Pin => "It proves that it is you who decides, and not an agent.",
        }
    }
}

impl From<Manage> for Action {
    fn from(manage: Manage) -> Self {
        Self::Manage(Box::new(manage))
    }
}

/// What can be taken back.
pub enum Taken {
    /// The chat with somebody.
    Talk(Recipient),
    /// An agent, which is in another room now.
    Agent(Back),
}

/// What is open on these screens.
#[derive(Default)]
pub struct Managing {
    /// The page of the shown room is open. `true` if that was not from the list.
    opened: Option<bool>,
    /// The Human left the shown room, so another one has to be shown.
    left: Option<String>,
    /// A room was just created, so its agents are to be chosen.
    pub(crate) is_new: bool,
    /// A new agent is wanted in the shown room, as soon as its machines are known.
    pub(crate) starts: bool,
    /// What the room that is being created begins with.
    pub(crate) begins: Option<Template>,
    /// Claudes that join next, by name.
    pub(crate) adding: VecDeque<(String, Request)>,
    pub undo: Option<(Undo, Taken)>,
    /// Why messages wait, once the Human asked.
    pub verdicts: HashMap<EntryId, Verdict>,
    /// Why the project of this agent was not changed.
    pub refusal: Option<(Address, Failure)>,
}

impl Managing {
    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    /// What another pane of herdr shows later again.
    pub(crate) fn opened(&self) -> Option<bool> {
        self.opened
    }

    pub(crate) fn reopen(&mut self, opened: Option<bool>) {
        self.opened = opened;
    }

    /// Goes back to the list. Says whether the page was not opened from there.
    pub fn close(&mut self) -> Option<bool> {
        self.opened.take()
    }
}
