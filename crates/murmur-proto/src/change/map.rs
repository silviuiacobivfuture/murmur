//! The same change with agents and machines named in another way.

use super::{ApprovalOf, Change};

impl<A, M> ApprovalOf<A, M> {
    pub fn map<B, N, E>(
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
            Self::Timed {
                of,
                policy,
                ends,
                before,
            } => Change::Timed {
                of: of.map(&mut agent, &mut machine)?,
                policy,
                ends,
                before,
            },
            Self::TimedOver { rule } => Change::TimedOver { rule },
            Self::TimedSeen { rule } => Change::TimedSeen { rule },
            Self::FirstLevel { level } => Change::FirstLevel { level },
            Self::StartModel { tune } => Change::StartModel { tune },
            Self::Limit { of, limits, at } => Change::Limit {
                of: of.map(&mut agent)?,
                limits,
                at,
            },
            Self::GoOn {
                agent: one,
                limit,
                since,
            } => Change::GoOn {
                agent: agent(one)?,
                limit,
                since,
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
            Self::Plane {
                address,
                workspace,
                account,
            } => Change::Plane {
                address,
                workspace,
                account,
            },
            Self::Projects { projects } => Change::Projects { projects },
            Self::Pace {
                project,
                key,
                phase,
                rule,
                murmur,
            } => Change::Pace {
                project,
                key,
                phase,
                rule,
                murmur,
            },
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
