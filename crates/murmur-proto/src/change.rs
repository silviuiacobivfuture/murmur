//! Changes that only the Human can allow. Whoever wants one asks for it, and
//! nothing changes before the yes. A change that the Human makes is asked for and
//! answered at once, so there is one way for all.

use murmur_core::{Address, Label, MachineId, Policy};
use serde::{Deserialize, Serialize};

use crate::{
    AgentRef, Author, EntryId, Failure, Finisher, PlaneId, PlanePerson, Request, Scope, TeamPatch,
};

/// Open requests of one agent, and in a room.
pub const MAX_OPEN_CHANGES: usize = 3;
pub const MAX_ROOM_CHANGES: usize = 20;
/// After a no, the same request is refused for this long.
pub const REFUSED_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Of the reason, in characters.
pub const MAX_WHY: usize = 500;

/// Whose approval setting. Rule 2.2 in ARCHITECTURE.md says which one counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ApprovalOf<A = AgentRef, M = MachineId> {
    Machine(M),
    Agent(A),
    Team(Label),
    Member { team: Label, agent: A },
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
    /// Only waits if somebody could then write to somebody without asking.
    Member {
        team: Label,
        agent: A,
        member: bool,
        /// The approval settings that the Human saw with it, by their requests. The
        /// engine writes them: a setting that was made elsewhere at the same time
        /// does not count for this member.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        settings: Vec<EntryId>,
    },
    /// As `Member`: a rename or the end of a team.
    Team {
        team: Label,
        patch: TeamPatch<A>,
    },
    Tasks {
        team: Label,
        on: bool,
    },
    Project {
        team: Label,
        project: PlaneId,
        /// For display, by whoever asks.
        key: String,
        /// `false` takes it from the team.
        on: bool,
        /// Which state is Review. `None` marks it with a label.
        review: Option<PlaneId>,
    },
    Finisher {
        team: Label,
        finisher: Finisher,
    },
    /// Whether the lead may begin tasks that others wrote, without asking.
    LeadBegins {
        team: Label,
        allowed: bool,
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
    /// Whether this has to wait for a yes at all.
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
            Self::SetTeam {
                team,
                agent,
                member,
            } => Change::Member {
                team,
                agent,
                member,
                settings: Vec::new(),
            },
            Self::SetLead { agent } => Change::Lead { agent },
            Self::StartLead { machine, folder } => Change::StartLead { machine, folder },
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
            Self::Team(team) => ApprovalOf::Team(team),
            Self::Member { team, agent: one } => ApprovalOf::Member {
                team,
                agent: agent(one)?,
            },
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
            Self::Member {
                team,
                agent: one,
                member,
                settings,
            } => Change::Member {
                team,
                agent: agent(one)?,
                member,
                settings,
            },
            Self::Team { team, patch } => Change::Team {
                team,
                patch: patch.map(agent)?,
            },
            Self::Tasks { team, on } => Change::Tasks { team, on },
            Self::Project {
                team,
                project,
                key,
                on,
                review,
            } => Change::Project {
                team,
                project,
                key,
                on,
                review,
            },
            Self::Finisher { team, finisher } => Change::Finisher { team, finisher },
            Self::LeadBegins { team, allowed } => Change::LeadBegins { team, allowed },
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
        })
    }

    /// Whether it always needs a yes, whatever its outcome is. The others need
    /// one only if the outcome differs for a pair of agents.
    pub fn is_always_guarded(&self) -> bool {
        match self {
            Self::Member { .. } | Self::Team { .. } => false,
            Self::Approval { .. }
            | Self::Lead { .. }
            | Self::StartLead { .. }
            | Self::Tasks { .. }
            | Self::Project { .. }
            | Self::Finisher { .. }
            | Self::LeadBegins { .. }
            | Self::Plane { .. }
            | Self::You { .. }
            | Self::MoveAgent { .. }
            | Self::RenameRoom { .. }
            | Self::Leave { .. }
            | Self::PlaneKey { .. } => true,
        }
    }
}
