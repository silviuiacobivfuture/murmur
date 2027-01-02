//! Things the Human asked for, and how their results are described.

mod net;
mod sent;
mod words;

use murmur_core::{Address, Label, Popups, Recipient};
use murmur_proto::{DialogReply, EntryId, LimitAsk, NetChange, PageAsk, UpdateAnswer};

use crate::{
    driving::Doing, manage::Manage, moving::request::Moved, outbox::Change, own::Own,
    persons::Meeting, router::Routing, setup::Tied, share::Sharing, sounds::Sounding,
    starting::Starting, text, texts::Telling, ways::Way,
};

pub use net::show_path;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Send(Recipient),
    /// A message that no agent has yet.
    TakeBack(EntryId),
    /// The same words once more.
    Again(EntryId),
    /// Other words in place of a message.
    Reword(Recipient),
    /// To this agent, which passes it on to a subagent.
    Through(EntryId, Address),
    /// A file on its way: whether it is fetched again. Else it stops.
    Transfer {
        name: String,
        again: bool,
    },
    /// With what the Human said.
    Answer(EntryId, Address, String),
    /// Of this machine, or of all.
    Update(Option<Label>),
    Restart(Address),
    /// Who leads the work of the room.
    Lead(Address),
    /// Something another machine may have to carry out.
    Change(Change),
    RenameMachine {
        from: Label,
        to: Label,
    },
    /// Holds the name for display only.
    Save(String),
    ShareFiles(u64),
    ContinuePaste,
    ForgetPaste,
    Web(bool),
    Popups(Popups),
    FastSending(bool),
    Sounds(Sounding),
    /// Of what this machine keeps.
    Limits,
    /// What the Human does to a task. `None` for a new one.
    Task {
        key: Option<String>,
        said: &'static str,
    },
    /// What murmur checks in a project, and what is said afterwards.
    Level {
        key: String,
        said: String,
    },
    /// A new one, which this agent gets next.
    NewTask {
        to: Address,
    },
    /// The second half of that.
    GiveNew {
        key: String,
        to: Address,
    },
    RefreshTasks,
    Plane(Tied),
    Backup(crate::backup::Backing),
    Nets(crate::net_list::Netting),
    AnswerUpdate {
        version: String,
        answer: UpdateAnswer,
        is_new: bool,
    },
    LookForUpdates(bool),
    CheckUpdates,
    AgentsReadLog(bool),
    /// Whether new agents get a window, on all machines.
    StartWindows(bool),
    Net(NetChange),
    Revoke(Label),
    /// Which machine serves the page, and which devices are signed in there.
    Page(PageAsk),
    RemoveMachine(Label),
    /// Of another Human, or of a machine of this one.
    Invite(Option<Label>),
    CancelInvitation(Option<Label>),
    /// Of somebody else, to their room.
    Accept,
    NameHuman(Label),
    RemoveHuman(Label),
    Unlock,
    LogIn,
    /// The password and the machines of the Human.
    Own(Own),
    SetPin(PinChange),
    /// What Claude Code asked for this agent.
    Dialog {
        dialog: EntryId,
        agent: String,
        reply: DialogReply,
    },
    /// For the lead to come back.
    Wait,
    /// Whether a Claude may be started on this machine.
    AllowStart(Label, bool),
    /// When this machine warns.
    Warnings(Label),
    /// A machine changes something of its own, asked from here.
    Afar {
        machine: Label,
        done: &'static str,
        /// To ask for once more, if the machine says first what happens.
        again: Option<Box<crate::machines::afar::Change>>,
    },
    /// Opens a terminal, in a window on this machine.
    SshWindow(Label),
    /// The offer to open this machine is not made again.
    NotNow,
    /// Starts stay allowed, now that murmur also starts leads.
    KeepStarts,
    /// What is open on the machines of the Human.
    Permits,
    /// One yes for what the other machines may do on one, or its end.
    Permit {
        machine: Label,
        allowed: bool,
    },
    /// Rooms, names and what waits for a yes.
    Manage(Box<Manage>),
    /// A message for which murmur finds the agent.
    Router(Routing),
    /// Agents that start or stop, and words for a subagent.
    Starting(Starting),
    /// About a text for agents.
    Telling(Box<Telling>),
    /// An agent that goes to another room.
    Move(Moved),
    /// What is set or run in an agent.
    Driving(Box<Doing>),
    /// A limit, or a rule that ends, and what is said afterwards.
    Limiting {
        ask: LimitAsk,
        done: String,
        failed: String,
    },
    /// A room that two people control.
    Share(Sharing),
    Meet(Meeting),
    /// A text for the clipboard, or an agent that goes on.
    Way(Way),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinChange {
    Set,
    Change,
    Remove,
    /// A new one, with the murmur password in place of the old one.
    Forgot,
}
