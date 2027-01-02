//! Requests that are new in 0.4.0, in groups. As JSON they look like
//! `{"request":"room","ask":"change",...}`. A daemon of 0.3 refuses a group that
//! it does not know, as it does any other request.

use murmur_core::{Address, Label, Recipient};
use serde::{Deserialize, Serialize};

use crate::{
    AccountId, Check, EntryId, GateSet, Level, NamedAct, NamedChange, PaceSet, PlanePerson,
    Planned, RoomPatch, Secret, Sender, Step, TaskPlan, Template, TemplateFrom, UpdateAnswer,
    room::is_false,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum RoomAsk {
    /// Changes the texts of the room and the roles of its agents. `Reply::Done`.
    Change {
        from: Sender,
        patch: RoomPatch<Address>,
    },
    /// What leads wrote down for the next one. With `text`, an agent that leads or led
    /// replaces its own. `Reply::LeadNotes`.
    LeadNotes {
        from: Sender,
        #[serde(default)]
        text: Option<String>,
    },
    /// Which setting decides about a message between two agents. `Reply::Why`.
    Why {
        from: Address,
        to: Address,
    },
    /// Gives the room a template's texts. Its wishes become requests to the Human.
    /// `Reply::Done` or `Reply::ChangeWaits`.
    UseTemplate {
        from: Sender,
        template: Label,
    },
    /// The same for a new room, which does not know the templates of the others. It keeps
    /// this one.
    BeginWith {
        template: Template,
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
    /// By the Human. A yes names the outcome that was shown, see `Outcome::seen`. With a
    /// no, the agent that asked gets the `note`.
    Answer {
        id: EntryId,
        allow: bool,
        #[serde(default)]
        seen: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum TaskAsk {
    /// `Reply::Tasks`.
    List {
        /// The key of a project. `None` for all.
        project: Option<String>,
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
    /// What a new task or one that is there has to do with others, what can go wrong,
    /// and what the Human has to answer first. All of it happens or none. `Reply::Task`.
    Plan {
        from: Sender,
        task: Planned<Address, String>,
        plan: TaskPlan,
        #[serde(default)]
        sure: bool,
    },
    /// Asks Plane now.
    Refresh,
    /// The way of work of each project, for a picture of it. `Reply::Flows`.
    Flow {
        /// The key of a project. `None` for all.
        #[serde(default)]
        project: Option<String>,
    },
    /// How strictly murmur checks the work in each project. `Reply::Levels`, with how
    /// it is afterwards. To check more needs nothing, and to check less the PIN.
    Levels {
        /// The key of a project. `None` for all.
        #[serde(default)]
        project: Option<String>,
        /// Sets this for that one project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<Level>,
        /// Sets the command that agents run before they finish a task there. An empty
        /// one takes it away. Both need the PIN.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        program: Option<String>,
    },
    /// When agents write and when they test, in each project. `Reply::Paces`, with how it
    /// is afterwards.
    Pace {
        /// The key of a project. `None` for all.
        #[serde(default)]
        project: Option<String>,
        /// Changes this for that one project. Only by the Human.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<PaceSet>,
    },
    /// Turns one check on or off for one task, or lets it pass once. For a goal, it counts
    /// for all of its tasks. Only by the Human, and less than before needs the PIN.
    Gate {
        /// The key of a task or of a goal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<String>,
        /// Or the key of a project, for each of its open tasks.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        check: Check,
        /// `None`: as the project says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<GateSet>,
    },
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
    /// Only over a connection that showed the PIN, or by the page. Keeps an account with
    /// its key on all machines of the Human, or a new key for the same account. The room
    /// uses it if it has none yet.
    Connect {
        address: String,
        workspace: String,
        key: Secret,
        you: Option<PlanePerson>,
        /// Until 0.8 the Human had to say that they want to use their own account. Now it
        /// is the usual way, so this changes nothing.
        #[serde(default)]
        own_account: bool,
        /// What to call it. `None` takes the name of the workspace.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<Label>,
        /// The key has to be for this one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<AccountId>,
        /// The room uses it also if it has another one now.
        #[serde(default, skip_serializing_if = "is_false")]
        switch: bool,
    },
    /// Deletes a key everywhere. Tasks stay in Plane.
    Disconnect {
        /// `None`: the one of this room.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<AccountId>,
    },
    /// What a kept key opens. `Reply::PlaneProjects`.
    Projects {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<AccountId>,
    },
    /// All accounts of the Human. `Reply::PlaneAccounts`.
    Accounts,
    Rename {
        account: AccountId,
        name: Label,
    },
    /// Which account this room uses. `None`: it has no tasks.
    Use {
        account: Option<AccountId>,
    },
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
    /// An agent of this machine goes to another room here, by name or beginning of ID.
    /// Its settings end with the move.
    MoveAgent { agent: Label, to: String },
    /// Leaves a conversation out of all lists, until it has a newer message.
    RemoveConversation {
        with: Recipient,
        /// `true` shows it again.
        #[serde(default)]
        undo: bool,
    },
    /// Which Claudes of this machine could join the room. `Reply::Claudes`.
    FindClaudes,
    /// What the Human does not want to see in the guide of this room, on this machine.
    SetGuide { hidden: bool, skipped: Vec<Step> },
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

/// The PIN of a room that is being created.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstPin {
    #[default]
    None,
    /// The default one of this machine.
    Default,
    New(Secret),
}

impl FirstPin {
    pub(crate) fn is_none(&self) -> bool {
        *self == Self::None
    }
}

/// The password and the PIN that new rooms on this machine can take. They are kept so
/// that nobody can read them, and changing them changes no room that is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum DefaultsAsk {
    /// Which of them are set. `Reply::Defaults`.
    Show,
    /// `new: None` removes it. One that is set needs `current`, or a program could
    /// choose what protects the next room.
    Password {
        new: Option<Secret>,
        current: Option<Secret>,
    },
    Pin {
        new: Option<Secret>,
        current: Option<Secret>,
    },
    /// Whether new agents get a terminal window, see `StartWindows`.
    Windows {
        /// `None` is the usual one: a window, and for one machine as for all.
        shown: Option<bool>,
        /// For all machines of the Human. Otherwise only for this one.
        #[serde(default, skip_serializing_if = "is_false")]
        everywhere: bool,
    },
}

/// Murmur as an app on phones, which needs https.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum AppAsk {
    /// On all machines that can serve the page. No screen offers it yet.
    Set { enabled: bool },
}
