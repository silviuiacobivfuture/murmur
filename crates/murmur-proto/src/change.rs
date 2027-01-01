//! Changes that only the Human can allow. Whoever wants one asks for it, and
//! nothing changes before the yes. A change that the Human makes is asked for and
//! answered at once, so there is one way for all.

use murmur_core::{Address, Label, MachineId, Policy};
use serde::{Deserialize, Serialize};

use crate::{
    AgentRef, Author, EntryId, Failure, Finisher, HumanId, Level, PlaneId, PlanePerson, ProjectRef,
    Request, Scope, StartAsk, TYPED_MILLIS, room::is_false,
};

/// Open requests of one agent, and in a room.
pub const MAX_OPEN_CHANGES: usize = 3;
pub const MAX_ROOM_CHANGES: usize = 20;
/// After a no, the same request is refused for this long.
pub const REFUSED_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Of the reason, in characters.
pub const MAX_WHY: usize = 500;
/// Of the command that checks a project, in characters.
pub const MAX_PROGRAM: usize = 200;

/// Whose approval setting. Rule 2.2 in ARCHITECTURE.md says which one counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ApprovalOf<A = AgentRef, M = MachineId> {
    Machine(M),
    Agent(A),
    /// Between all agents of the room.
    Room,
}

/// One change, in full. A version that does not know a kind or a field refuses
/// the whole, since the Human could not see what they allow. `A` and `M` are
/// [`AgentRef`] and [`MachineId`] in entries, and names in requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change<A = AgentRef, M = MachineId> {
    /// `None` returns to the next line that is set.
    Approval {
        of: ApprovalOf<A, M>,
        policy: Option<Policy>,
    },
    Lead {
        agent: A,
    },
    StartLead {
        machine: M,
        /// See `Order::Start`.
        folder: Option<String>,
    },
    /// Whether the room's approval settings count for an agent that came later. The
    /// engine names them, by their requests: one that was made elsewhere at the same
    /// time does not count for it.
    Include {
        agent: A,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        settings: Vec<EntryId>,
    },
    /// Which project an agent works in. It has one at most, so this ends the one before.
    Work {
        agent: A,
        project: Option<ProjectRef>,
    },
    RoomTasks {
        on: bool,
    },
    RoomFinisher {
        finisher: Finisher,
    },
    /// Whether the lead may begin tasks that others wrote, without asking.
    RoomLeadBegins {
        allowed: bool,
    },
    /// How strictly murmur checks the work in one project.
    Level {
        project: PlaneId,
        /// Such as SHOP. For display.
        key: String,
        level: Level,
        /// By murmur, for a project that is new here. It counts only as long as
        /// nobody set anything for it.
        #[serde(default, skip_serializing_if = "is_false")]
        first: bool,
    },
    /// The command that agents run before they finish a task of a project. They run it
    /// with their own permissions, and murmur only looks whether it ended well.
    Program {
        project: PlaneId,
        /// Such as SHOP. For display.
        key: String,
        /// `None`: there is nothing to run.
        #[serde(default)]
        command: Option<String>,
    },
    /// Which Plane. The key never is in an entry.
    Plane {
        address: String,
        workspace: String,
    },
    /// Who counts as the Human in Plane.
    You {
        person: Option<PlanePerson>,
    },
    /// Takes an agent to another room of its machine, named by its ID.
    MoveAgent {
        agent: A,
        room: String,
    },
    RenameRoom {
        name: Label,
    },
    /// A machine leaves the room and deletes what it has of it.
    Leave {
        machine: M,
    },
    /// Lets a machine have the key of Plane. Only the daemon that has the key asks
    /// this, on its own screens. In an entry it counts for nothing, since the machine
    /// that wants the key could write that itself.
    PlaneKey {
        machine: M,
    },
    /// Runs one command on a machine, once. The daemon there does it, when it sees
    /// the yes and was shown the PIN.
    Run {
        machine: M,
        /// Exactly this goes to the shell of that user.
        command: String,
        /// `None` is the home folder.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        /// Who runs murmur there. The daemon fills it in.
        #[serde(default)]
        user: String,
    },
    /// A command that somebody typed after `/murmur` in a Claude, on the machine that
    /// wrote this entry. That one runs it, once. See `Request::command`.
    Typed {
        machine: M,
        /// What the Human sees. It is made from `request`.
        command: String,
        /// The request itself, as JSON.
        request: String,
    },
    /// What a guest with full access wants and may not do alone, see `Danger`. Only a
    /// question of the agent's own machine counts, and only while the access lasts.
    ForGuest {
        agent: A,
        who: Option<HumanId>,
        /// For display.
        name: String,
        wish: GuestWish,
        /// The session of that Claude. Another one can get the name meanwhile.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        claude: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum GuestWish {
    /// Starts one that ended, the way it ran before.
    Start,
    Policy(Policy),
    Remove,
}

impl GuestWish {
    /// What happens to the agent, and what that means.
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Start => (
                "starts again",
                "It starts the way it ran before, with the same rights.",
            ),
            Self::Policy(Policy::Auto) => (
                "gets messages at once",
                "Messages then reach it without a question to you.",
            ),
            Self::Policy(_) => (
                "asks you less",
                "Messages then reach it with fewer questions to you.",
            ),
            Self::Remove => (
                "leaves the room",
                "Its place, roles and settings here end. Its files stay.",
            ),
        }
    }
}

/// As clients write and show it.
pub type NamedChange = Change<Address, Label>;

/// Who may write to whom without asking the Human, before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    pub from: Vec<Address>,
    pub to: Address,
    pub before: Policy,
    pub after: Policy,
}

/// What a change does, worked out by the daemon from how things are now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// Every pair of agents for whom something differs.
    pub flows: Vec<Flow>,
    /// For whom a yes counts.
    #[serde(default)]
    pub members: Vec<Address>,
    /// Something passes without the Human that did not before. Needs a PIN in
    /// this room, even if it has none yet.
    pub loosens: bool,
    /// What else follows, one sentence each, such as a machine that is too old.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Always true. Programs of 0.4 cannot read this without it, and they still run
    /// while a machine updates.
    pub guarded: bool,
    /// Stands for all of the above. A yes names it.
    pub seen: String,
}

/// A change that waits for the Human.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeInfo {
    pub id: EntryId,
    pub by: Author,
    /// Where it was asked for.
    pub machine: Label,
    /// In Unix milliseconds.
    pub at: u64,
    /// By whoever asks, so perhaps not true.
    pub why: String,
    /// `None` if this version cannot read it. It can then only be refused here.
    pub change: Option<NamedChange>,
    pub outcome: Option<Outcome>,
    /// Why a yes is not possible now, such as a missing PIN.
    #[serde(default)]
    pub blocked: Option<Failure>,
}

impl ChangeInfo {
    /// Whether it is something typed, too long ago for a yes.
    pub fn is_over(&self, now: u64) -> bool {
        matches!(self.change, Some(Change::Typed { .. }))
            && now >= self.at.saturating_add(TYPED_MILLIS)
    }
}

impl Request {
    /// The change that one of the requests of 0.3 asks for. As a `ChangeAsk::Ask` it
    /// can wait for the Human.
    pub fn change(&self) -> Option<NamedChange> {
        Some(match self.clone() {
            Self::SetPolicy { scope, policy } => Change::Approval {
                of: match scope {
                    Scope::Machine(machine) => ApprovalOf::Machine(machine),
                    Scope::Agent(agent) => ApprovalOf::Agent(agent),
                },
                policy,
            },
            Self::SetLead { agent } => Change::Lead { agent },
            Self::StartLead { machine, folder } => Change::StartLead { machine, folder },
            Self::Start(StartAsk::New { machine, agent }) if agent.lead => Change::StartLead {
                machine,
                folder: agent.folder,
            },
            _ => return None,
        })
    }
}

impl<A, M> ApprovalOf<A, M> {
    fn map<B, N, E>(
        self,
        agent: &mut impl FnMut(A) -> Result<B, E>,
        machine: &mut impl FnMut(M) -> Result<N, E>,
    ) -> Result<ApprovalOf<B, N>, E> {
        Ok(match self {
            Self::Machine(one) => ApprovalOf::Machine(machine(one)?),
            Self::Agent(one) => ApprovalOf::Agent(agent(one)?),
            Self::Room => ApprovalOf::Room,
        })
    }
}

impl<A, M> Change<A, M> {
    /// The same change with agents and machines named in another way.
    pub fn map<B, N, E>(
        self,
        mut agent: impl FnMut(A) -> Result<B, E>,
        mut machine: impl FnMut(M) -> Result<N, E>,
    ) -> Result<Change<B, N>, E> {
        Ok(match self {
            Self::Approval { of, policy } => Change::Approval {
                of: of.map(&mut agent, &mut machine)?,
                policy,
            },
            Self::Lead { agent: one } => Change::Lead { agent: agent(one)? },
            Self::StartLead {
                machine: one,
                folder,
            } => Change::StartLead {
                machine: machine(one)?,
                folder,
            },
            Self::Include {
                agent: one,
                settings,
            } => Change::Include {
                agent: agent(one)?,
                settings,
            },
            Self::Work {
                agent: one,
                project,
            } => Change::Work {
                agent: agent(one)?,
                project,
            },
            Self::RoomTasks { on } => Change::RoomTasks { on },
            Self::RoomFinisher { finisher } => Change::RoomFinisher { finisher },
            Self::RoomLeadBegins { allowed } => Change::RoomLeadBegins { allowed },
            Self::Level {
                project,
                key,
                level,
                first,
            } => Change::Level {
                project,
                key,
                level,
                first,
            },
            Self::Program {
                project,
                key,
                command,
            } => Change::Program {
                project,
                key,
                command,
            },
            Self::Plane { address, workspace } => Change::Plane { address, workspace },
            Self::You { person } => Change::You { person },
            Self::MoveAgent { agent: one, room } => Change::MoveAgent {
                agent: agent(one)?,
                room,
            },
            Self::RenameRoom { name } => Change::RenameRoom { name },
            Self::Leave { machine: one } => Change::Leave {
                machine: machine(one)?,
            },
            Self::PlaneKey { machine: one } => Change::PlaneKey {
                machine: machine(one)?,
            },
            Self::Run {
                machine: one,
                command,
                folder,
                user,
            } => Change::Run {
                machine: machine(one)?,
                command,
                folder,
                user,
            },
            Self::ForGuest {
                agent: one,
                who,
                name,
                wish,
                claude,
            } => Change::ForGuest {
                agent: agent(one)?,
                who,
                name,
                wish,
                claude,
            },
            Self::Typed {
                machine: one,
                command,
                request,
            } => Change::Typed {
                machine: machine(one)?,
                command,
                request,
            },
        })
    }
}
