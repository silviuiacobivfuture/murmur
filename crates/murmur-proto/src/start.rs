//! Starting agents on any of the Human's machines, and what screens need for it.
//! A lead is one kind of agent, so there is one way for both.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{Effort, Failure, ProjectRef, Secret, Sender, Tune, WorkRole, facts, room::is_false};

/// The longest name of a model.
pub const MAX_MODEL: usize = 100;
/// Folders that one answer to `StartAsk::Browse` lists at most.
pub const MAX_FOLDERS: usize = 500;

/// Which agent to start. The room is the one that the connection is with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewAgent {
    /// On the machine where it starts, in full or with `~` for the home folder there.
    /// `None` is murmur's own folder, which belongs to no project.
    pub folder: Option<String>,
    /// Makes the folder. The one that it is in has to be there.
    #[serde(skip_serializing_if = "is_false")]
    pub create: bool,
    /// `None`: the name of the folder.
    pub name: Option<Label>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<WorkRole>,
    pub project: Option<ProjectRef>,
    /// As Claude Code calls it. `None` is the usual one.
    pub model: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "facts::readable"
    )]
    pub effort: Option<Effort>,
    /// In a terminal window on that machine, or in the background. `None` is what the
    /// Human chose for the machine, see `StartWindows`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<bool>,
    /// It takes over as lead. Its name and roles are then given.
    #[serde(skip_serializing_if = "is_false")]
    pub lead: bool,
}

impl Default for NewAgent {
    fn default() -> Self {
        Self {
            folder: None,
            create: false,
            name: None,
            roles: Vec::new(),
            project: None,
            model: None,
            effort: None,
            window: None,
            lead: false,
        }
    }
}

impl NewAgent {
    /// What was chosen for it alone.
    pub fn tune(&self) -> Tune {
        Tune {
            model: self.model.clone(),
            effort: self.effort,
        }
    }
}

/// Where agents may be started, besides folders in which agents of the machine
/// worked already and murmur's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartFolders {
    /// With everything in them.
    pub list: Vec<String>,
    /// Any folder of the machine.
    pub any: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum StartAsk {
    /// What there is to choose on a machine, and what is missing there.
    /// `StartReply::Place`.
    Look { machine: Label },
    /// The folders in one, only at and below the home folder. `None` is the home
    /// folder. `StartReply::Folders`.
    Browse {
        machine: Label,
        folder: Option<String>,
    },
    /// The yes for a machine, or its end, which needs no PIN.
    Allow {
        machine: Label,
        allowed: bool,
        /// `None` keeps those that there are.
        folders: Option<StartFolders>,
        #[serde(default)]
        pin: Secret,
        /// As in `SshAsk::Allow`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Secret>,
        /// As in `SshAsk::Allow`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// The Human read that the yes for this machine also starts a lead, and keeps it. See
    /// `Roles::tells_starts`.
    Keep,
    /// `StartReply::Begun`. How it goes is in `Facts::starts` of that machine.
    New { machine: Label, agent: NewAgent },
    /// Opens one that is offline, in its old conversation and folder.
    /// `StartReply::Begun`.
    Again {
        agent: Address,
        /// As in `NewAgent`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<bool>,
    },
    /// Shows one that runs in the background in a window on its machine.
    /// `StartReply::Begun`.
    Show { agent: Address },
    /// Ends the Claude of an agent that murmur started.
    Stop { agent: Address },
    /// Asks the owner of a machine for an agent. Nothing starts without their yes.
    Wish {
        machine: Label,
        from: Sender,
        name: Option<Label>,
        why: String,
    },
    /// The owner's answer to a wish. A yes says what to start. `StartReply::Begun`.
    Answer {
        machine: Label,
        id: String,
        agent: Option<NewAgent>,
    },
    /// By the desktop part, which then waits for `StartReply::Open`.
    Desktop {
        /// The terminal it would open. `None` if it found none.
        terminal: Option<String>,
    },
    /// By the desktop part: whether there is a window now.
    Opened {
        id: String,
        /// The screen is locked, so the window is behind the lock.
        #[serde(default)]
        locked: bool,
        failure: Option<Failure>,
    },
    /// By the program in that window. Works once. `StartReply::Run`.
    Take { id: String },
    /// By the program in that window: Claude runs, or why not.
    Ran {
        id: String,
        failure: Option<Failure>,
    },
}

impl StartAsk {
    /// The machine that has to do it. `None` for this one.
    pub fn machine(&self) -> Option<&Label> {
        match self {
            Self::Look { machine }
            | Self::Browse { machine, .. }
            | Self::Allow { machine, .. }
            | Self::New { machine, .. }
            | Self::Wish { machine, .. }
            | Self::Answer { machine, .. } => Some(machine),
            Self::Again { agent, .. } | Self::Show { agent } | Self::Stop { agent } => {
                Some(&agent.machine)
            }
            Self::Keep
            | Self::Desktop { .. }
            | Self::Opened { .. }
            | Self::Take { .. }
            | Self::Ran { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "start", rename_all = "snake_case")]
pub enum StartReply {
    Done,
    Place(Box<StartPlace>),
    Folders(StartList),
    /// It began, or the wish waits. `StartInfo::id`.
    Begun {
        id: String,
    },
    /// To the desktop part: open a window that runs `murmur started ID`.
    Open {
        id: String,
    },
    /// To the program in that window.
    Run(StartRun),
    /// To a `murmur claude`: end its Claude, and then yourself.
    End,
}

/// All about starting agents on one machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartPlace {
    /// The Human said yes there.
    pub allowed: bool,
    /// The PIN of the room is not the one of that yes, so it does not count now.
    #[serde(skip_serializing_if = "is_false")]
    pub is_paused: bool,
    pub folders: StartFolders,
    /// What a yes to a list of folders allows, one sentence each, and one to any
    /// folder. To be shown before the PIN.
    pub terms: Vec<String>,
    pub terms_any: Vec<String>,
    /// Which terminal a window would have. `None` if none can open now.
    pub terminal: Option<String>,
    /// Why none can.
    pub no_window: Option<Failure>,
    /// Whether an agent can run without a window there.
    pub background: bool,
    /// Whether a new agent there has a window if nobody says more. `None` from an older
    /// version, which opens one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usual_window: Option<bool>,
    /// What is missing, so that nothing can start at all.
    pub missing: Option<Failure>,
    /// Its home folder.
    pub home: String,
    /// Where somebody worked with Claude Code, the last one first.
    pub recent: Vec<StartFolder>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartFolder {
    pub path: String,
    pub name: String,
    /// Claude Code does not ask whether you trust it.
    pub trusted: bool,
    /// Agents may be started in it.
    pub allowed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartList {
    pub path: String,
    /// The folder that it is in. `None` for the home folder.
    pub parent: Option<String>,
    pub folders: Vec<StartFolder>,
    /// There are more than fit.
    pub more: bool,
}

/// What the program in a new window has to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRun {
    pub program: String,
    pub arguments: Vec<String>,
    pub folder: String,
    /// See `START_KEY`. Empty if it needs none.
    pub key: Secret,
    /// Folders for the front of the PATH.
    pub path: Vec<String>,
    /// It is a Claude of its own, which murmur can restart and end. Otherwise it only
    /// shows one that runs in the background.
    pub own: bool,
    /// See `CONTEXT_MARKS`. Empty if its system prompt has no texts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub marks: String,
}

/// What a machine tells the Human's other ones about starts, for one room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Starts {
    /// Those under way, those that ended in the last minutes, and wishes.
    #[serde(deserialize_with = "facts::readable_items")]
    pub now: Vec<StartInfo>,
    /// Agents there that murmur started.
    pub agents: Vec<StartedAgent>,
    /// What the one who reads this asked for here, and what the owner said. It is all
    /// that another Human learns about starts.
    #[serde(
        deserialize_with = "facts::readable_items",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub asked_for: Vec<AskedFor>,
}

/// A wish, for the Human who has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskedFor {
    pub id: String,
    pub name: Option<Label>,
    /// In Unix milliseconds.
    pub since: u64,
    /// `None` until the owner answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<WishAnswer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WishAnswer {
    Yes,
    No,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartedAgent {
    pub agent: Label,
    /// It has a window. Otherwise it runs in the background.
    pub window: bool,
}

/// How far a start has come. Each step is behind the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartStep {
    /// Somebody wants one, and the owner has to say yes.
    Wished,
    Asked,
    /// The window is open. A start in the background goes past this one.
    Opened,
    /// Claude runs.
    Running,
    /// It is an agent of the room.
    Joined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartInfo {
    pub id: String,
    /// The name it is to have, or has.
    pub name: Option<Label>,
    #[serde(default)]
    pub lead: bool,
    pub window: bool,
    pub folder: String,
    pub step: StartStep,
    /// In Unix milliseconds.
    pub since: u64,
    /// Why it stays at this step for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// What the Human should know or do meanwhile, such as a question in the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<Failure>,
    /// Who wished for it, and why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wish: Option<StartWish>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartWish {
    pub by: String,
    pub why: String,
}

/// What a yes for a machine allows, for the Human to read before the PIN.
pub fn start_terms(machine: &str, folders: &StartFolders) -> Vec<String> {
    let place = match (folders.any, folders.list.as_slice()) {
        (true, _) => "Agents can start in every folder of this computer.".into(),
        (false, []) => "Agents can start only in folders where your agents worked before.".into(),
        (false, list) => format!(
            "Agents can start in these folders and in everything inside them: {}.",
            list.join(", ")
        ),
    };
    vec![
        format!("Your other machines and your phone can start Claude on {machine}."),
        place,
        format!("If a room has no lead, murmur starts one on {machine} by itself."),
        "A started Claude has your rights on that computer. Each start by you needs the PIN."
            .into(),
        "Claude Code still asks before it uses a tool, as your own settings say.".into(),
        "Each start uses your Claude account.".into(),
        "Other people in the room can only ask you for an agent.".into(),
    ]
}
