//! Contents of the log. Variants and fields may only be appended, for older entries.

use murmur_core::{Address, Label, MachineId, Policy};
use serde::{Deserialize, Serialize};

mod order;

pub use order::Order;

use crate::{
    AgentRef, Altered, Author, Change, Closed, ContextEvent, Dialog, DialogReply, GuestAct,
    NamedSubagent, NetId, Packed, PhoneId, Role, RoleEnd, RoomPatch, Settled, Share, Talk,
    TaskEntry, TeamPatch, Template, UpdateAnswer,
};

/// After this many messages between agents without a Human, one must approve.
pub const MAX_HOPS: u8 = 16;

/// A log position. It is unique in the room, so it also identifies a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntryId {
    pub author: MachineId,
    pub sequence: u64,
}

/// A Human who was invited into a room, by the key of the first machine they
/// joined with. So nobody can add a machine in someone else's name. The one who
/// owns the room has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HumanId(pub MachineId);

/// Who wrote a message. The machine is always the log entry's author, so it is
/// not repeated here where it could disagree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sender {
    User,
    Agent(Label),
}

/// A file, identified by the BLAKE3 hash of its contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub hash: [u8; 32],
    pub size: u64,
    /// A display name chosen by the sender. Never use it as a path.
    pub name: String,
    pub media_type: String,
}

impl Attachment {
    /// The type of a folder, whose contents are a tar archive.
    pub const FOLDER: &str = "application/x-murmur-folder";

    pub fn is_folder(&self) -> bool {
        self.media_type == Self::FOLDER
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub from: Sender,
    /// The receiving agent, by the names known when it was sent.
    pub to: Address,
    /// The receiving machine. Decides delivery, whatever it is called now.
    pub machine: MachineId,
    /// The group that it was sent to, if it was one. Until 0.4 that was a team.
    #[serde(rename = "team")]
    pub group: Option<Label>,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply_to: Option<EntryId>,
    /// Messages between agents since a Human was last involved.
    pub hops: u8,
}

/// What an agent said at the end of a turn that the Human started with a message.
/// It is for the Human, so it needs no delivery and no approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// An agent on the machine that wrote the entry.
    pub from: Label,
    /// The Human's message.
    pub to: EntryId,
    /// The group that this message went to, if it was one.
    #[serde(rename = "team")]
    pub group: Option<Label>,
    pub text: String,
}

/// What the Human should know before deciding about a message. Written just
/// before the message, so that it is there when the message arrives.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    /// Why it is needed. Empty if the sender did not say.
    pub why: String,
    /// What happens once it is delivered.
    pub next: String,
    /// The Human's message that the sending agent works on.
    pub task: Option<EntryId>,
    /// In a message from the Human: agents may write to each other about this
    /// task without asking.
    pub together: bool,
}

/// Something only the Human can answer. A message from the Human that replies to
/// it is the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// An agent on the machine that wrote the entry.
    pub from: Label,
    pub text: String,
    /// Why it asks, and what depends on the answer.
    pub why: String,
    /// Answers to choose from. The Human may always write another one.
    pub options: Vec<String>,
}

/// Where a message is on its way to the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Waiting on the sender for the other machine.
    Queued,
    /// On the other machine, held for the agent's next turn.
    Received,
    /// Cleared to wake the agent now.
    Ready,
    AwaitingApproval,
    Delivered,
    Rejected,
    Expired,
}

impl Delivery {
    pub fn is_final(self) -> bool {
        matches!(self, Self::Delivered | Self::Rejected | Self::Expired)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Message(Message),
    /// Written by the receiving machine.
    Progress {
        message: EntryId,
        state: Delivery,
    },
    /// Text put on the shared clipboard.
    ClipText(String),
    /// Files or images put on the shared clipboard.
    ClipFiles(Vec<Attachment>),
    MachineJoined {
        machine: MachineId,
        name: Label,
    },
    /// Final: it must join again with a new key. What it wrote after `last` counts nowhere.
    MachineRemoved {
        machine: MachineId,
        last: u64,
    },
    /// Until 0.4: added an agent to a team or took it out. See `old`.
    TeamChanged {
        team: Label,
        machine: MachineId,
        agent: Label,
        member: bool,
    },
    /// The latest name wins.
    MachineRenamed {
        machine: MachineId,
        name: Label,
    },
    /// An answer given on another machine. The receiving machine uses the first
    /// one that reaches it.
    Decision {
        message: EntryId,
        allow: bool,
    },
    /// A receive policy set from another machine, for one agent or for all.
    PolicySet {
        machine: MachineId,
        agent: Option<Label>,
        policy: Option<Policy>,
    },
    /// An agent removed from the room from another machine.
    AgentDismissed {
        machine: MachineId,
        agent: Label,
    },
    /// Machines with murmur 0.1.0 keep and pass it on, but do not show it.
    /// The same goes for everything below.
    Answer(Answer),
    /// Only counts if the author also wrote the message.
    Reason {
        message: EntryId,
        reason: Reason,
    },
    Question(Question),
    /// The one agent that coordinates the others. The latest choice wins.
    #[serde(rename = "orchestrator")]
    Lead {
        machine: MachineId,
        agent: Label,
    },
    /// Something the Human wants another machine to do once.
    Order {
        machine: MachineId,
        order: Order,
    },
    /// Trusts a net under a name, or no longer. The latest change wins.
    NetNamed {
        net: NetId,
        name: Option<Label>,
    },
    /// Whether a machine may work on a net.
    NetAllowed {
        net: NetId,
        machine: MachineId,
        allowed: bool,
    },
    /// The net that the room belongs to from now on.
    #[serde(rename = "session_moved")]
    RoomMoved {
        net: NetId,
    },
    /// By one of the owner's machines: the one it admits next is the first of
    /// an invited Human. Written before `MachineJoined`, so that nobody takes it
    /// for one of the owner's. By the machine itself: whom it belongs to, if
    /// that Human admitted it.
    MachineOf {
        machine: MachineId,
        human: HumanId,
    },
    /// What a Human is called. `None` is the owner of the room. The latest name wins.
    HumanNamed {
        human: Option<HumanId>,
        name: Label,
    },
    /// Machines with murmur 0.2.1 keep and pass on this and everything below,
    /// without effect. None of it is for other Humans.
    ///
    /// Which machine serves the page. The latest choice of each Human wins.
    Main {
        /// `false`: no machine serves one.
        page: bool,
        main: MachineId,
        /// Who stands in, first choice first. All others follow by key.
        order: Vec<MachineId>,
    },
    /// The machine on which new leads of this room start. The latest choice wins.
    #[serde(rename = "session_home")]
    LeadPlace {
        machine: MachineId,
    },
    /// Wants to move a role. Nothing moves before the Human accepted it on both
    /// sides.
    RoleAsked {
        role: Role,
        /// Who had it then, or stood in.
        holder: MachineId,
        to: MachineId,
    },
    /// By the holder or the receiver, for its own side. A refusal by either ends
    /// the request.
    RoleAnswered {
        request: EntryId,
        allow: bool,
        /// Given on the page or a phone, so it counts for both sides. The holder
        /// believes this only from the machine that serves the page.
        page: bool,
    },
    /// By the holder, or by the machine that asked if it withdraws.
    RoleClosed {
        request: EntryId,
        how: RoleEnd,
    },
    /// The Human wants to wait until the lead of this choice is back.
    #[serde(rename = "orchestrator_wait")]
    LeadWait {
        chosen: EntryId,
    },
    /// A paired phone. `None` removes it for good, whatever else arrives.
    Phone {
        phone: PhoneId,
        name: Option<Label>,
    },
    /// Lets a phone in once, on one machine.
    PhonePass {
        phone: PhoneId,
        machine: MachineId,
        /// Of the code, which only the phone has.
        hash: [u8; 32],
        /// It pairs a new phone, and is valid for 5 minutes after it arrived.
        pairs: bool,
    },
    Dialog(Dialog),
    /// The machine that asked uses the first valid one that it gets, and names it
    /// in `DialogClosed`.
    DialogAnswer {
        dialog: EntryId,
        reply: DialogReply,
    },
    /// By the machine that asked.
    DialogClosed {
        dialog: EntryId,
        how: Closed,
    },
    /// Machines with murmur 0.3 keep and pass on this and everything below,
    /// without effect. Bodies that later versions may add to are `Packed`.
    ///
    /// Until 0.4: changed the free fields of a team. See `old`.
    TeamSet {
        team: Label,
        by: Author,
        patch: Packed<TeamPatch>,
    },
    /// By the agent's own machine, which is the author. All that is about it follows.
    AgentRenamed {
        from: Label,
        to: Label,
        /// The Human chose it, so it stays when the title changes.
        chosen: bool,
    },
    /// Wants something that only the Human can allow. Nothing changes yet.
    ChangeAsked {
        by: Author,
        why: String,
        change: Packed<Change>,
    },
    /// The Human's answer. The first one counts.
    ChangeAnswered {
        request: EntryId,
        allow: bool,
        /// For whom it counts, in a change about approvals.
        members: Vec<AgentRef>,
    },
    /// A template for rooms. `None` deletes it. The latest one of a name wins.
    Template {
        name: Label,
        body: Option<Packed<Template>>,
    },
    /// What somebody did to a task. Kept as long as the task is open.
    Task(Packed<TaskEntry>),
    /// By the Human who owns the room. The latest name wins. IDs, folders, keys
    /// and the password stay as they are.
    RoomRenamed {
        name: Label,
    },
    /// The lists of this Human leave a conversation out until it has a newer
    /// message. `false` takes that back.
    ConversationRemoved {
        with: Talk,
        removed: bool,
    },
    /// What the Human said about a new version, for all of their machines.
    UpdateAnswered {
        version: String,
        answer: UpdateAnswer,
    },
    /// Asks the agent's machine to rename it. `None`: use the Claude's name again.
    AgentNamed {
        machine: MachineId,
        agent: Label,
        name: Option<Label>,
    },
    /// An encoded event that only counts for machines with this version or a
    /// later one, as if it was in place of this one. So a message can wait for a
    /// machine that has to be updated first. Never one inside of another.
    Later {
        since: String,
        event: Vec<u8>,
    },
    /// Changes the free fields of the room. The latest change of each field wins.
    RoomSet {
        by: Author,
        patch: Packed<RoomPatch>,
    },
    /// Machines with murmur 0.6 keep and pass on this, without effect.
    ///
    /// From the Human to one subagent of the agent that the message names, which
    /// does not get it. It expires if the subagent ends first.
    ToSubagent {
        message: Message,
        subagent: Packed<NamedSubagent>,
    },
    /// About texts for agents, as above.
    Context(ContextEvent),
    /// An answer of the Human, as above.
    Settled(Settled),
    Altered(Altered),
    /// By the Human who wrote it, as above. Nothing happens if its agent already has it.
    TakenBack {
        message: EntryId,
    },
    /// What another person may do with the agents of the Human who wrote it. The latest
    /// one of each person counts, and `None` ends it. So does one that cannot be read.
    Shared {
        /// `None` is the owner of the room, as everywhere.
        with: Option<HumanId>,
        share: Option<Packed<Share>>,
    },
    /// Something that a guest had done by the machine that writes this.
    GuestDid {
        who: Option<HumanId>,
        act: Packed<GuestAct>,
        /// The entry that came of it, if it was one.
        entry: Option<EntryId>,
    },
}

#[cfg(test)]
mod tests;
