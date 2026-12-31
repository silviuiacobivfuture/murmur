//! Requests to the local daemon, the same for all of its clients.

use std::{collections::BTreeMap, net::SocketAddr, path::PathBuf};

use murmur_core::{Address, Label, Policy, Popups, Recipient, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{
    ArrangeAsk, Ask, BlockAsk, ChangeAsk, DefaultsAsk, DialogReply, EntryId, Failure, FileLimits,
    FirstPin, Limits, MachineAsk, NetChange, PhoneId, PlaneAsk, Role, RoomAsk, RouteAsk, Scope,
    Secret, Sender, TaskAsk, TurnEnd, UpdateAsk, WorkAsk,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Which room this connection is about: its name, or the beginning of its ID.
    /// Else it is the first one, or that of the Claude instance in a request.
    Select {
        #[serde(rename = "session")]
        room: String,
    },
    /// Keeps the connection open and sends `Reply::Activity` as things happen.
    Subscribe,
    /// Creates a room with this machine as its first member.
    #[serde(rename = "create_session")]
    CreateRoom {
        #[serde(rename = "session")]
        room: Label,
        machine: Label,
        /// `None` takes the default one of this machine.
        password: Option<Secret>,
        /// Also if it is in one already. The connection is then about the new one.
        #[serde(default)]
        another: bool,
        #[serde(default, skip_serializing_if = "FirstPin::is_none")]
        pin: FirstPin,
    },
    /// The trusted nets, and the networks this machine could use.
    Nets,
    /// Always needs the room password, whatever the connection has shown.
    ChangeNets {
        change: NetChange,
        password: Secret,
    },
    /// Looks for rooms on this user's other machines.
    #[serde(rename = "find_sessions")]
    FindRooms,
    /// Joins through an enrolled machine, as listed by `FindRooms`.
    Join {
        through: SocketAddr,
        machine: Label,
        password: Secret,
        /// Which of the rooms there. `None` is the first.
        #[serde(default, rename = "session")]
        room: Option<[u8; 16]>,
        /// As in `CreateRoom`.
        #[serde(default)]
        another: bool,
    },
    /// Makes a code for another Human, or for one more machine of an invited one.
    Invite {
        /// What to call the Human. `None` is for a machine of the same one.
        human: Option<Label>,
        /// What to call the owner of the room, the first time or to change it.
        owner: Option<Label>,
        /// Only the owner has it, and so only they can invite another Human.
        password: Option<Secret>,
    },
    /// Makes the open invitation for a Human useless.
    CancelInvitation {
        human: Option<Label>,
    },
    /// Joins the room of another Human.
    AcceptInvitation {
        code: Secret,
        machine: Label,
        /// As in `CreateRoom`.
        another: bool,
        /// The Human knows that this makes it a machine of whoever invited it.
        #[serde(default)]
        own: bool,
    },
    /// What the others call the Human of this machine.
    NameHuman {
        name: Label,
    },
    /// Removes an invited Human with all of their machines.
    RemoveHuman {
        human: Label,
    },
    /// Changes the password for future joins.
    ChangePassword {
        password: Secret,
        /// Without it, or a PIN, nothing shows that the Human asks.
        #[serde(default)]
        current: Option<Secret>,
    },
    /// Sets, changes or removes the room's PIN, with the current one if any.
    SetPin {
        current: Option<Secret>,
        new: Option<Secret>,
        /// Needed for the first PIN. An invited Human has none.
        #[serde(default)]
        password: Option<Secret>,
    },
    /// Replaces or removes a forgotten PIN.
    ResetPin {
        password: Secret,
        new: Option<Secret>,
    },
    /// Allows protected actions on this connection, until the PIN changes.
    Unlock {
        pin: Secret,
    },
    RemoveMachine {
        machine: Label,
    },
    RenameMachine {
        machine: Label,
        name: Label,
    },
    /// Removes an agent on any machine from the room.
    DismissAgent {
        agent: Address,
    },
    /// Leaves the room and deletes its data from this machine.
    Leave,
    /// Opts a Claude instance in. Repeating it is safe.
    EnableAgent {
        claude_session: String,
        /// Overrides the name taken from `title`, until the title changes.
        name: Option<Label>,
        /// The Claude session's own name, if it has one.
        title: Option<String>,
        folder: PathBuf,
        /// Takes it out of the room it is in, for the one selected.
        #[serde(default)]
        switch: bool,
    },
    DisableAgent {
        claude_session: String,
    },
    /// Asks for an instance's address, without changing anything.
    FindAgent {
        claude_session: String,
    },
    /// Reported by hooks when a Claude instance ends.
    AgentOffline {
        claude_session: String,
    },
    Send {
        from: Sender,
        to: Recipient,
        text: String,
        files: Vec<PathBuf>,
        reply_to: Option<EntryId>,
        /// Why, and what happens then. Shown to the Human who decides about it.
        #[serde(default)]
        why: String,
        #[serde(default)]
        next: String,
        /// From the Human: agents may write to each other about it without asking.
        #[serde(default)]
        together: bool,
    },
    /// Asks the Human something for an agent. The answer comes as a message.
    AskUser {
        claude_session: String,
        text: String,
        why: String,
        options: Vec<String>,
    },
    /// Makes an agent on any machine the one that coordinates the others.
    #[serde(rename = "set_orchestrator")]
    SetLead {
        agent: Address,
    },
    /// Reported by hooks when a turn starts or ends. No `activity` keeps the current one.
    Turn {
        claude_session: String,
        working: bool,
        /// True if a Human started the turn, rather than a message.
        by_user: bool,
        activity: Option<String>,
        /// The Claude session's name. A new one renames the agent.
        title: Option<String>,
        /// What it said last, when a turn ends. For the Human, if they started it.
        #[serde(default)]
        answer: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<TurnEnd>,
    },
    /// By hooks, when an agent starts a subagent, or it ends.
    Subagent {
        claude_session: String,
        id: String,
        kind: String,
        running: bool,
    },
    /// Installs the newest release on these machines, or on all if empty.
    Update {
        machines: Vec<Label>,
    },
    /// By an update that a daemon started, unless a new version answers instead.
    UpdateEnded {
        failure: Option<Failure>,
    },
    /// Needs `murmur claude`.
    RestartAgent {
        agent: Address,
    },
    /// From `murmur claude`. Answered when its Claude has to start again.
    Launch {
        launcher: String,
    },
    /// Reported by a hook of a Claude that `murmur claude` started.
    Launched {
        claude_session: String,
        launcher: String,
    },
    /// Takes the messages that are ready for an agent.
    Receive {
        claude_session: String,
    },
    /// As `Receive`, but waits for one. A newer wait of the agent replaces it.
    Wait {
        claude_session: String,
    },
    /// The messages just handed out were read. Has no reply.
    Received,
    /// Answers an approval request. The first answer wins.
    Decide {
        message: EntryId,
        allow: bool,
        /// Told to the sender if denied, else to the receiver.
        #[serde(default)]
        note: String,
    },
    /// `None` returns to the inherited one.
    SetPolicy {
        scope: Scope,
        policy: Option<Policy>,
    },
    CopyText {
        text: String,
    },
    CopyFiles {
        files: Vec<PathBuf>,
    },
    /// Adds files to those copied last, instead of replacing them.
    AddFiles {
        files: Vec<PathBuf>,
    },
    /// Fetches what was copied last, or continues the interrupted paste.
    Paste {
        resume: bool,
    },
    /// Has the desktop here continue it.
    ContinuePaste,
    /// Gives up the interrupted paste.
    ForgetPaste,
    /// Writes a received file or folder into a folder, without replacing anything.
    SaveFile {
        hash: [u8; 32],
        folder: PathBuf,
        /// Leave a folder as one tar archive, for places that take only files.
        #[serde(default)]
        packed: bool,
    },
    /// A small copy of a picture, for screens. Fetched first if it is not large.
    Preview {
        hash: [u8; 32],
        /// At most this many pixels for the longer side.
        side: u16,
    },
    /// Turns the web page on or off.
    SetWeb {
        enabled: bool,
    },
    /// Creates a single-use code that pairs one phone.
    PairPhone,
    RevokePhone {
        phone: Label,
    },
    /// How much this machine stores, and its limits.
    Storage,
    /// Older messages and clips here are deleted beyond these.
    SetLimits {
        limits: Limits,
    },
    /// Older files from other machines are deleted beyond the new space.
    SetFileLimits {
        limits: FileLimits,
    },
    /// Experimental, see `FAST_SENDING`. Connections are opened again.
    SetFastSending {
        enabled: bool,
    },
    /// How this machine's desktop notifies the Human.
    SetPopups {
        popups: Popups,
    },
    /// Newest first.
    History {
        before: Option<Timestamp>,
        limit: u16,
        /// Only what this agent and the Human or another agent said to each other.
        #[serde(default)]
        with: Option<Address>,
    },
    /// Asks the Human to move a role, on the holder and on the receiver.
    AskRole {
        role: Role,
        to: Label,
    },
    /// The Human's answer. Whether the page gives it says for which side it counts.
    AnswerRole {
        id: EntryId,
        allow: bool,
    },
    CancelRole {
        id: EntryId,
    },
    /// Who stands in for the main machine, first choice first.
    SetMainOrder {
        order: Vec<Label>,
    },
    /// Starts a new Claude that takes over as lead.
    #[serde(rename = "start_orchestrator")]
    StartLead {
        machine: Label,
        /// See `Order::Start`.
        folder: Option<String>,
    },
    /// Asks no more about the lead until it was back.
    #[serde(rename = "wait_for_orchestrator")]
    WaitForLead,
    /// Whether other machines may start a Claude on this one.
    AllowStart {
        allowed: bool,
    },
    /// By the hook of a Claude that starts: what it has to know to lead.
    Handover {
        claude_session: String,
        /// What murmur gave to the Claude that it started, see `START_KEY`.
        #[serde(default)]
        key: String,
    },
    /// By the page only: lets a phone in where the page may move.
    PhonePasses {
        phone: PhoneId,
        /// The marks of the passes that the phone has, which it can keep.
        #[serde(default)]
        held: Vec<String>,
    },
    /// By a hook: a dialog of Claude Code. Whoever hangs up early withdraws it.
    OpenDialog {
        claude_session: String,
        /// Random. After the daemon restarted, the hook comes back with it.
        key: String,
        ask: Ask,
    },
    /// By a hook: a dialog was answered, here or in the terminal.
    DialogDone {
        claude_session: String,
        ask: Ask,
        /// By question. Only compared with the answer from murmur, never kept.
        answers: BTreeMap<String, String>,
    },
    AnswerDialog {
        dialog: EntryId,
        reply: DialogReply,
    },
    /// What waits in all rooms of this machine.
    Inbox,
    /// The Human read these answers.
    MarkRead {
        answers: Vec<EntryId>,
    },
    /// By a hook: where Claude Code keeps the transcript of this instance.
    Transcript {
        claude_session: String,
        path: PathBuf,
    },
    /// What an agent on any of the Human's machines did.
    Work(WorkAsk),
    Block(BlockAsk),
    // New in 0.4.0, and `Route` in 0.6.0. `rules` says who may ask for what.
    Room(RoomAsk),
    Change(ChangeAsk),
    Task(TaskAsk),
    Plane(PlaneAsk),
    Arrange(ArrangeAsk),
    Updates(UpdateAsk),
    Defaults(DefaultsAsk),
    Route(RouteAsk),
    Machine(MachineAsk),
}
