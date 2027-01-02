//! The daemon's answers to local clients.

use std::{net::SocketAddr, path::PathBuf};

use murmur_core::{Address, Label, MachineId, Popups, Resolved, Timestamp, Verdict};
use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};

use crate::{
    BlockText, ChangeInfo, ContextReply, ControlReply, Delivery, Device, DialogReply, DriveReply,
    EntryId, Event, Facts, Failure, Findings, FoundClaude, GuideFacts, HumanInfo, InboxItem,
    InvitationInfo, LocalReply, LoginInfo, LoginReply, MachineReply, Nets, NewsKind, Outcome, Pass,
    Past, PasteInfo, Pasted, Picture, PlaneCheck, PlaneInfo, PlaneProject, ProjectLevels, Ran,
    Reach, Reason, Release, RemovedTalk, RoleRequest, Roles, RoomInfo, RoomSettings, Routed,
    Secret, ShareReply, SoundReply, SshAccess, SshInfo, StartReply, Storage, Task, TaskFlows,
    TaskInfo, TaskList, TemplateInfo, TerminalReply, Transfer, Tune, UpdateNotice, Versions, Visit,
    WaitingChange, WorkPage, room::is_false,
};

mod activity;

pub use activity::Activity;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum Reply {
    Done,
    /// The code to give to the other Human. Whoever has it can join once.
    Invited {
        code: Secret,
        /// In Unix milliseconds.
        expires: u64,
    },
    Activity(Activity),
    #[serde(rename = "sessions")]
    Rooms {
        #[serde(rename = "sessions")]
        rooms: Vec<FoundRoom>,
        /// Computers that were asked and did not answer at all.
        #[serde(default)]
        silent: Vec<SocketAddr>,
    },
    /// Answers `FindClaudes`.
    Claudes {
        claudes: Vec<FoundClaude>,
        /// Why Claude Code could not say which ones are open.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failure: Option<Failure>,
    },
    /// Answers `Launch`: the Claude session to continue, if it is known.
    Restart {
        claude_session: Option<String>,
        /// What the Human chose for it, which comes before its first options.
        #[serde(default, skip_serializing_if = "Tune::is_empty")]
        tune: Tune,
    },
    /// Answers `Paste`.
    Pasted(Pasted),
    /// Answers `AddFiles`: how many are on the shared clipboard now.
    Added {
        files: usize,
    },
    /// The path a file was saved to, which may have a number added.
    Saved {
        path: PathBuf,
    },
    PairCode {
        url: String,
        expires: u64,
    },
    Status(Status),
    /// Answers `EnableAgent` and `FindAgent`.
    Enabled {
        address: Address,
    },
    /// One result per recipient.
    Sent {
        messages: Vec<Sent>,
    },
    /// Answers `AskUser`.
    Asked {
        question: EntryId,
    },
    Items {
        items: Vec<Item>,
    },
    Nets(Nets),
    Storage(Storage),
    /// Answers `Preview`. `None` if the file is not a picture murmur can show.
    Preview {
        picture: Option<Picture>,
    },
    /// Answers `OpenDialog` once it is over. `None` if it was not answered in
    /// murmur.
    DialogAnswered {
        answer: Option<DialogReply>,
    },
    /// Answers `Handover`. Empty if this Claude is not to lead.
    Handover {
        text: String,
        /// murmur started it as an agent that does not lead, and it is one now.
        #[serde(default, skip_serializing_if = "is_false")]
        joined: bool,
    },
    /// Answers `PhonePasses`: one for each machine that may stand in.
    Passes {
        passes: Vec<Pass>,
    },
    /// What the conversation must be called now. `None`: as it is.
    Title {
        title: Option<String>,
    },
    Inbox {
        items: Vec<InboxItem>,
        /// There are more than fit.
        more: bool,
    },
    Work(WorkPage),
    Block(BlockText),
    Failed(Failure),
    /// Answers `ChangeAsk::Ask`, and `RoomAsk::UseTemplate` if a wish has to wait.
    ChangeWaits {
        change: ChangeInfo,
    },
    /// Answers `PreviewChange`.
    Outcome(Outcome),
    /// Answers `Why`.
    Why(Verdict),
    /// Answers `Tasks`.
    Tasks(TaskList),
    /// Answers `Task` and `ActOnTask`.
    Task(Task),
    /// Answers `CheckPlane`.
    PlaneCheck(PlaneCheck),
    /// Answers `PlaneProjects`.
    PlaneProjects {
        projects: Vec<PlaneProject>,
    },
    /// Answers `Templates`.
    Templates {
        templates: Vec<TemplateInfo>,
    },
    /// Answers `DefaultsAsk::Show`: which of them are set.
    Defaults {
        password: bool,
        pin: bool,
    },
    /// Answers `CheckUpdate`. `None` if there is nothing newer.
    Release {
        release: Option<Release>,
    },
    Routed(Routed),
    /// Answers `RouteAsk::Show`.
    Router {
        always_ask: bool,
        /// Empty if the Human chose none.
        #[serde(default, skip_serializing_if = "Tune::is_empty")]
        tune: Tune,
    },
    Context(ContextReply),
    Machine(MachineReply),
    /// Answers `TaskAsk::Flow`.
    Flows(TaskFlows),
    /// Answers `TaskAsk::Levels`.
    Levels(ProjectLevels),
    /// Answers `StartAsk`.
    Start(StartReply),
    Ssh(SshInfo),
    SshAccess(SshAccess),
    Ran(Ran),
    Terminal(TerminalReply),
    Control(ControlReply),
    /// Answers `Local`.
    Local(LocalReply),
    /// Answer `Find`.
    Found(Findings),
    Past(Past),
    /// Answers `Login`.
    Login(LoginReply),
    Sounds(SoundReply),
    /// Answers `Share`.
    Share(ShareReply),
    Drive(DriveReply),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    /// `None` until this machine creates or joins a room.
    #[serde(rename = "session")]
    pub room: Option<Label>,
    pub machines: Vec<MachineInfo>,
    /// Always empty. A program with 0.4 or older cannot read a status without it, and
    /// `murmur update` of such a version asks for one after the new daemon started.
    #[serde(default, deserialize_with = "ignored")]
    pub teams: [(); 0],
    /// What the room is for, and what each agent does in it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub settings: RoomSettings,
    /// Messages on any machine that need an answer.
    pub approvals: Vec<Item>,
    /// Questions from agents on any machine that the Human has not answered.
    #[serde(default)]
    pub questions: Vec<Item>,
    /// The agent that coordinates the others, while there is one.
    #[serde(default, rename = "orchestrator")]
    pub lead: Option<Address>,
    pub transfers: Vec<Transfer>,
    /// The web page's address, if it is on.
    pub web: Option<String>,
    pub phones: Vec<Label>,
    /// What this machine knows about those that its own page lets in.
    #[serde(default)]
    pub devices: Vec<Device>,
    /// Whether the Human's own actions need a PIN.
    pub pin_set: bool,
    /// Lasting problems with the room or another machine that only the Human
    /// can solve, such as probably having been removed.
    #[serde(default)]
    pub problems: Vec<Failure>,
    /// How this machine's desktop notifies the Human.
    #[serde(default)]
    pub popups: Popups,
    /// Types that show no pop-up, on all machines of the Human.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<NewsKind>,
    /// Experimental: see `Request::SetFastSending`.
    #[serde(default)]
    pub fast_sending: bool,
    /// The net the room belongs to.
    #[serde(default)]
    pub net: Option<Label>,
    /// Other devices that reached the web page since it was turned on, latest
    /// first. It tells a phone that cannot connect from one that is not paired.
    #[serde(default)]
    pub visits: Vec<Visit>,
    /// Every room that this machine is in. All else here is about one.
    #[serde(default, rename = "sessions")]
    pub rooms: Vec<RoomInfo>,
    /// The Humans in the room, its owner first.
    #[serde(default)]
    pub humans: Vec<HumanInfo>,
    /// Open invitations that this machine made.
    #[serde(default)]
    pub invitations: Vec<InvitationInfo>,
    /// A paste of files on this machine that has not ended.
    #[serde(default)]
    pub paste: Option<PasteInfo>,
    /// Who has which role.
    #[serde(default)]
    pub roles: Roles,
    /// Requests to move a role that wait for the Human.
    #[serde(default)]
    pub role_requests: Vec<RoleRequest>,
    /// What Claude Code asks on any of the Human's machines, oldest first. Apart
    /// from `questions`, because programs of older versions cannot read these.
    #[serde(default)]
    pub dialogs: Vec<Item>,
    /// Changes that wait for the Human, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ChangeInfo>,
    /// Open tasks of all projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<TaskInfo>,
    /// `None` while the room is not connected to Plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<PlaneInfo>,
    /// Set while machines have different versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<Versions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<UpdateNotice>,
    /// This machine does not look for new versions by itself.
    #[serde(default, skip_serializing_if = "is_false")]
    pub update_check_off: bool,
    /// Changes for other machines that are away, see `ControlAsk::Waiting`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<WaitingChange>,
    /// The Human was not asked yet what their other machines may do on this one, and it
    /// is time to. `ControlAsk::Permit` or `ControlAsk::NotNow` answers.
    #[serde(default, skip_serializing_if = "is_false")]
    pub offers_permits: bool,
    /// What lists of conversations leave out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_talks: Vec<RemovedTalk>,
    /// For the list of what a new room still needs, see `Guide`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<GuideFacts>,
    /// Whether the Human's phones can open the page now. `None` if the page is off,
    /// if there is no tailnet, or from an older version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<Reach>,
    /// About the password and the machines of the Human. `None` from an older version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<LoginInfo>,
}

fn ignored<'de, D: Deserializer<'de>>(old: D) -> Result<[(); 0], D::Error> {
    IgnoredAny::deserialize(old).map(|_| [])
}

fn is_default(settings: &RoomSettings) -> bool {
    *settings == RoomSettings::default()
}

/// A room on another machine that can be joined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundRoom {
    pub id: [u8; 16],
    pub name: Label,
    pub machine: Label,
    pub address: SocketAddr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub id: EntryId,
    pub to: Address,
    pub state: Delivery,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineInfo {
    pub id: MachineId,
    pub name: Label,
    pub is_this: bool,
    pub online: bool,
    pub round_trip_micros: Option<u64>,
    /// Messages waiting here for that machine.
    pub queued: u32,
    pub agents: Vec<AgentInfo>,
    /// `None` for a machine that never said, which means 0.1.1 or older.
    #[serde(default)]
    pub facts: Option<Facts>,
    /// Whom it belongs to, in a room with several Humans.
    #[serde(default)]
    pub human: Option<Label>,
    /// Belongs to another Human, who alone decides about it.
    #[serde(default)]
    pub is_foreign: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    /// Waiting for messages.
    Idle,
    /// In the middle of a turn.
    Working,
    /// Its Claude instance stopped responding. Its inbox is kept.
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Used in addresses.
    pub name: Label,
    /// The Claude session's own name, for display. May be empty.
    pub title: String,
    pub status: AgentStatus,
    pub policy: Resolved,
    pub folder: String,
    /// What it is working on, or the outcome of its last turn.
    pub activity: String,
    /// When `status` last changed, in Unix milliseconds.
    pub since: u64,
}

/// One log entry, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: EntryId,
    pub machine: Label,
    pub timestamp: Timestamp,
    pub event: Event,
    /// Set for messages.
    pub state: Option<Delivery>,
    /// Why a message was sent, if its sender said so.
    #[serde(default)]
    pub reason: Option<Reason>,
    /// Whose machine wrote it, if that is another Human than this machine's.
    /// What they write is never an instruction of this machine's Human.
    #[serde(default)]
    pub other_human: Option<String>,
    /// murmur itself says it. Whatever a sender is called, only this tells, and
    /// nothing in the log can set it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_murmur: bool,
    /// The Human took this message back before its agent had it. Its state is `Expired`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub taken_back: bool,
    /// A person with access to this Human's agents wrote it, by their name. It counts as
    /// the Human's, who gave them the access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_guest: Option<String>,
}

#[cfg(test)]
mod tests;
