//! Rooms, teams, names, and changes that need the Human's yes: what is asked of
//! the daemon, and how that is told.

mod acts;

use std::collections::HashMap;

use murmur_core::{Address, Label, Recipient, Verdict};
use murmur_proto::{ChangeInfo, EntryId, NamedChange, Reply};

use crate::{action::Action, kit::Undo};

/// Something the Human asked for on these screens.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Manage {
    /// Reads what a change of the Human would do.
    Preview(NamedChange),
    /// Asks for a change whose outcome the Human has just seen.
    Ask {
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
    Claudes,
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
    /// The free fields of a team.
    Texts(Label),
    NameTeam {
        from: Label,
        to: Label,
    },
    Begin {
        team: Label,
        /// Those that are added afterwards.
        agents: Vec<Address>,
    },
    SaveTemplate(Label),
    DeleteTemplate(Label),
    Conversation {
        with: Recipient,
        undo: bool,
    },
}

impl Manage {
    pub fn failed(&self) -> String {
        match self {
            Self::Preview(_)
            | Self::Ask { .. }
            | Self::Look { .. }
            | Self::Answer { allow: true, .. } => "Nothing was changed".into(),
            Self::Answer { .. } => "Your no did not arrive".into(),
            Self::Why(_) => "Why it waits is not known".into(),
            Self::Find => "The rooms were not found".into(),
            Self::Claudes => "The Claude sessions were not found".into(),
            Self::AddClaude(name) => format!("{name} was not added"),
            Self::Create(room) => format!("The room {room} was not created"),
            Self::Join => "This machine did not join the room".into(),
            Self::Password => "The password is unchanged".into(),
            Self::Leave(room) => format!("This machine did not leave {room}"),
            Self::Rename { from, .. } => format!("{from} was not renamed"),
            Self::Texts(team) | Self::NameTeam { from: team, .. } => {
                format!("Team @{team} was not changed")
            }
            Self::Begin { team, .. } => format!("Team @{team} was not created"),
            Self::SaveTemplate(name) | Self::DeleteTemplate(name) => {
                format!("The template {name} is unchanged")
            }
            Self::Conversation { with, .. } => {
                format!("The conversation with {with} is unchanged")
            }
        }
    }

    pub fn succeeded(&self, reply: &Reply) -> String {
        match self {
            Self::Answer { allow: false, .. } => "Refused. Nothing changed".into(),
            Self::Answer { .. } | Self::Ask { .. } => "Changed".into(),
            Self::Preview(_) | Self::Look { .. } | Self::Why(_) | Self::Find | Self::Claudes => {
                String::new()
            }
            Self::AddClaude(name) => format!("Added {name}"),
            Self::Create(room) => {
                format!("The room {room} is there. Other machines join it with its password")
            }
            Self::Join => match reply {
                Reply::Status(murmur_proto::Status {
                    room: Some(name), ..
                }) => format!("This machine is in the room {name} now"),
                _ => "This machine joined the room".into(),
            },
            Self::Password => "The password is changed. Machines in the room stay in it".into(),
            Self::Leave(room) => format!("This machine left {room}"),
            Self::Rename { from, to, late } => match late {
                Some(machine) => {
                    format!("{from} will be renamed when {machine} is back")
                }
                None => format!("Renamed {from} to {to}"),
            },
            Self::Texts(team) => format!("Changed @{team}"),
            Self::NameTeam { from, to } => format!("Renamed @{from} to @{to}"),
            Self::Begin { team, .. } => format!("Created @{team}"),
            Self::SaveTemplate(name) => format!("Saved the template {name}"),
            Self::DeleteTemplate(name) => format!("Deleted the template {name}"),
            Self::Conversation { with, undo } => {
                let done = if *undo { "Put back" } else { "Removed" };
                format!("{done} the conversation with {with}")
            }
        }
    }
}

impl From<Manage> for Action {
    fn from(manage: Manage) -> Self {
        Self::Manage(Box::new(manage))
    }
}

/// What is open on these screens.
#[derive(Default)]
pub struct Managing {
    opened: Option<Opened>,
    /// The Human left the shown room, so another one has to be shown.
    left: Option<String>,
    /// A room was just created, so its agents are to be chosen.
    pub(crate) is_new: bool,
    pub undo: Option<(Undo, Recipient)>,
    /// Why messages wait, once the Human asked.
    pub verdicts: HashMap<EntryId, Verdict>,
}

struct Opened {
    /// `None` for the room that is shown.
    team: Option<Label>,
    /// It was opened from somewhere else than its list.
    is_direct: bool,
}

impl Managing {
    pub fn team(&self) -> Option<&Label> {
        self.opened.as_ref()?.team.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    /// Goes back to the list. Says whether the page was not opened from there.
    pub fn close(&mut self) -> Option<bool> {
        self.opened.take().map(|opened| opened.is_direct)
    }

    /// Stays with a team that has a new name.
    fn renamed(&mut self, from: &Label, to: &Label) {
        if let Some(opened) = &mut self.opened
            && opened.team.as_ref() == Some(from)
        {
            opened.team = Some(to.clone());
        }
    }
}
