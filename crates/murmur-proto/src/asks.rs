//! Requests that are new in 0.4.0, in groups. As JSON they look like
//! `{"request":"team","ask":"change",...}`. A daemon of 0.3 refuses a group that
//! it does not know, as it does any other request.

use murmur_core::{Address, Label, Recipient};
use serde::{Deserialize, Serialize};

use crate::{
    EntryId, NamedAct, NamedChange, PlanePerson, Secret, Sender, TeamPatch, TemplateFrom,
    UpdateAnswer,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum TeamAsk {
    /// Changes the free fields of a team, and creates it if there is none with
    /// this name. If agents could then write to each other in another way, it
    /// waits for the Human, as `ChangeAsk::Ask`. `Reply::Done` or
    /// `Reply::ChangeWaits`.
    Change {
        from: Sender,
        team: Label,
        patch: TeamPatch<Address>,
        #[serde(default)]
        why: String,
    },
    /// Which setting decides about a message between two agents. `Reply::Why`.
    Why {
        from: Address,
        to: Address,
    },
    /// Creates a team with a template's texts. Its wishes become one request to
    /// the Human. Replies as `Change`.
    FromTemplate {
        from: Sender,
        team: Label,
        template: Label,
    },
    /// `Reply::Templates`.
    Templates,
    SaveTemplate {
        from: TemplateFrom,
        /// Instead of the one with this name.
        #[serde(default)]
        replace: bool,
    },
    DeleteTemplate {
        name: Label,
    },
}

/// What only the Human can allow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum ChangeAsk {
    /// Answered at once with `Reply::ChangeWaits`. Nothing has changed yet.
    Ask {
        from: Sender,
        change: NamedChange,
        #[serde(default)]
        why: String,
    },
    /// What a change would do, without asking for it. `Reply::Outcome`.
    Preview { change: NamedChange },
    /// By the Human. A yes names the outcome that was shown, see `Outcome::seen`.
    Answer {
        id: EntryId,
        allow: bool,
        #[serde(default)]
        seen: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum TaskAsk {
    /// `Reply::Tasks`.
    List {
        /// `None` for all teams.
        team: Option<Label>,
        /// Also those that are done or cancelled.
        #[serde(default)]
        closed: bool,
    },
    /// `Reply::Task`.
    Show {
        /// As in `TaskInfo::key`.
        task: String,
    },
    /// `Reply::Task`.
    Act {
        from: Sender,
        act: NamedAct,
        /// Repeats what was refused once because of its form.
        #[serde(default)]
        sure: bool,
    },
    /// Asks Plane now.
    Refresh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum PlaneAsk {
    /// Looks at a Plane with a key, and keeps neither. `Reply::PlaneCheck`.
    Check {
        address: String,
        key: Secret,
        /// Plane does not tell which there are. `None` checks only the rest.
        workspace: Option<String>,
    },
    /// Only over a connection that showed the PIN, or by the page. Also gives a
    /// new key for the same Plane.
    Connect {
        address: String,
        workspace: String,
        key: Secret,
        you: Option<PlanePerson>,
        /// The Human saw that this is their own account, and goes on.
        #[serde(default)]
        own_account: bool,
    },
    /// Deletes the key everywhere. Tasks stay in Plane.
    Disconnect,
    /// What the kept key opens. `Reply::PlaneProjects`.
    Projects,
}

/// Names, and order in the lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum ArrangeAsk {
    /// Only by the Human who owns the room.
    RenameRoom { name: Label },
    /// On any of the Human's machines. One that is away does it when it is back.
    RenameAgent {
        agent: Address,
        /// `None`: use the Claude's name again.
        name: Option<Label>,
    },
    /// Leaves a conversation out of all lists, until it has a newer message.
    RemoveConversation {
        with: Recipient,
        /// `true` shows it again.
        #[serde(default)]
        undo: bool,
    },
    /// Which Claudes of this machine could join the room. `Reply::Claudes`.
    FindClaudes,
}

/// About new versions. `Request::Update` installs one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum UpdateAsk {
    /// Later, or not at all. For all of the Human's machines.
    Answer {
        version: String,
        answer: UpdateAnswer,
    },
    /// Looks for a new version now. `Reply::Release`.
    Check,
    /// Whether this machine looks for new versions by itself.
    Look { enabled: bool },
}
