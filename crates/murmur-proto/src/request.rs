//! Requests to the local daemon. The CLI, MCP server, hooks and window all use
//! these, with the same names and fields.

use std::{collections::BTreeMap, net::SocketAddr, path::PathBuf};

use murmur_core::{Address, Label, Policy, Popups, Recipient, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{
    Ask, BlockAsk, DialogReply, EntryId, Failure, FileLimits, Limits, NetChange, PhoneId, Role,
    Scope, Secret, Sender, WorkAsk,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Which session this connection is about from now on: its name, or the
    /// beginning of its ID. Without this it is the first one, or the one that
    /// the Claude instance in a request is in.
    Select {
        session: String,
    },
    /// Keeps the connection open and sends `Reply::Activity` as things happen.
    Subscribe,
    /// Creates a session with this machine as its first member.
    CreateSession {
        session: Label,
        machine: Label,
        password: Secret,
        /// Although this machine is in one already. The connection is about the
        /// new one afterwards.
        #[serde(default)]
        another: bool,
    },
    /// The trusted nets, and the networks this machine could use.
    Nets,
    /// Always needs the session password, whatever the connection has shown.
    ChangeNets {
        change: NetChange,
        password: Secret,
    },
    /// Looks for sessions on this user's other machines.
    FindSessions,
    /// Joins through an enrolled machine, as listed by `FindSessions`.
    Join {
        through: SocketAddr,
        machine: Label,
        password: Secret,
        /// Which of the sessions there. `None` is the first.
        #[serde(default)]
        session: Option<[u8; 16]>,
        /// As in `CreateSession`.
        #[serde(default)]
        another: bool,
    },
    /// Makes a code with which another Human joins, or another machine of one who
    /// was invited. Answered by `Reply::Invited`.
    Invite {
        /// What to call the Human. `None` is for a machine of the same one.
        human: Option<Label>,
        /// What the owner of the session is called, if that is to change. Needed
        /// the first time.
        owner: Option<Label>,
        /// The session password. Only the owner has it, and only they can
        /// invite another Human.
        password: Option<Secret>,
    },
    /// Makes the open invitation for a Human useless.
    CancelInvitation {
        human: Option<Label>,
    },
    /// Joins the session of another Human.
    AcceptInvitation {
        code: Secret,
        machine: Label,
        /// As in `CreateSession`.
        another: bool,
        /// The Human knows that the invitation makes this a machine of whoever
        /// made it. One that does so is refused without this.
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
    },
    /// Sets, changes or removes the PIN that protects the Human's own actions,
    /// for the whole session. Needs the current one, if there is one.
    SetPin {
        current: Option<Secret>,
        new: Option<Secret>,
    },
    /// Replaces or removes a forgotten PIN. The session password shows that
    /// the Human asks.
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
    /// Removes an agent on any machine from the session.
    DismissAgent {
        agent: Address,
    },
    /// Leaves the session and deletes its data from this machine.
    Leave,
    /// Opts a Claude instance in. Repeating it for the same instance is safe.
    EnableAgent {
        claude_session: String,
        /// Overrides the name taken from `title`, until the title changes.
        name: Option<Label>,
        /// The Claude session's own name, if it has one.
        title: Option<String>,
        folder: PathBuf,
        /// Takes it out of the session it is in, for the one selected.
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
        /// Why an agent sends it, and what happens then. Shown to the Human
        /// when they decide about it.
        #[serde(default)]
        why: String,
        #[serde(default)]
        next: String,
        /// In a message from the Human: agents may write to each other about it
        /// without asking.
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
    SetOrchestrator {
        agent: Address,
    },
    /// Reported by hooks when a turn starts or ends.
    Turn {
        claude_session: String,
        working: bool,
        /// True if a Human started the turn, rather than a message.
        by_user: bool,
        /// `None` keeps the current one.
        activity: Option<String>,
        /// The Claude session's name. A new one renames the agent.
        title: Option<String>,
        /// What the agent said last, when a turn ends. The Human gets it if
        /// they wrote the message that the agent worked on.
        #[serde(default)]
        answer: Option<String>,
    },
    /// Reported by hooks when an agent starts a subagent, or it ends.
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
    /// Reported by an update that a daemon started, unless a new version
    /// answers instead.
    UpdateEnded {
        failure: Option<Failure>,
    },
    /// Starts an agent's Claude again. Needs `murmur claude`.
    RestartAgent {
        agent: Address,
    },
    /// From `murmur claude`: answers with `Reply::Restart` when its Claude
    /// has to start again.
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
    /// As `Receive`, but waits until there is one. A newer wait for the same
    /// agent replaces it.
    Wait {
        claude_session: String,
    },
    /// Confirms that the messages just handed out were read. Has no reply.
    Received,
    /// Answers an approval request, on any machine. The first answer wins.
    Decide {
        message: EntryId,
        allow: bool,
        /// Told to the sender if denied, else to the agent that gets it.
        #[serde(default)]
        note: String,
    },
    /// `None` returns to the inherited policy.
    SetPolicy {
        scope: Scope,
        policy: Option<Policy>,
    },
    /// Adds an agent to a team or takes it out. A team exists while it has members.
    SetTeam {
        team: Label,
        agent: Address,
        member: bool,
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
    /// Fetches what was copied last on any of the Human's machines, or continues
    /// the paste that was interrupted. The client puts it on the clipboard.
    Paste {
        resume: bool,
    },
    /// Has this machine's desktop continue the interrupted paste, for screens
    /// that cannot reach its clipboard.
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
    /// A small copy of a picture, fetched first if it is not large. Screens
    /// show this instead of opening what another machine sent.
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
    /// Older messages and clips on this machine are deleted beyond these.
    SetLimits {
        limits: Limits,
    },
    /// Older files from other machines are deleted beyond the new space.
    SetFileLimits {
        limits: FileLimits,
    },
    /// Experimental: whether this machine sends without slowing down for lost
    /// packets. Connections are opened again.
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
    /// The Human's answer. The daemon knows from the connection whether it comes
    /// from the page, and so for which side it counts.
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
    /// Starts a new Claude that takes over as orchestrator.
    StartOrchestrator {
        machine: Label,
        /// See `Order::Start`.
        folder: Option<String>,
    },
    /// Asks no more about the orchestrator until it was back.
    WaitForOrchestrator,
    /// Whether other machines may make this one start a Claude.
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
    /// By the page only: lets a phone in on the machines that may stand in.
    PhonePasses {
        phone: PhoneId,
        /// The marks of the passes that the phone has, which it can keep.
        #[serde(default)]
        held: Vec<String>,
    },
    /// By a hook: Claude Code asks its user something. Keeps the connection
    /// open until that is over. Whoever ends it early withdraws the dialog.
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
    /// What waits in all sessions of this machine.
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
}
