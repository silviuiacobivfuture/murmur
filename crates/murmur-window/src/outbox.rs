//! Changes that were accepted but have not taken effect yet, because the
//! machine they are for is unreachable. They are shown as waiting, not as done.

use murmur_core::{Label, MachineId, Policy, PolicySource};
use murmur_proto::{AgentInfo, EntryId, Status};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Change {
    Decide {
        message: EntryId,
        machine: MachineId,
        allow: bool,
        /// Who wrote the message, for display.
        from: String,
    },
    Policy {
        machine: MachineId,
        /// `None` for all agents of the machine without their own policy.
        agent: Option<Label>,
        policy: Option<Policy>,
        /// Whose policy it is, for display.
        whose: String,
    },
    Dismiss {
        machine: MachineId,
        agent: Label,
    },
}

impl Change {
    pub fn machine(&self) -> MachineId {
        match self {
            Self::Decide { machine, .. }
            | Self::Policy { machine, .. }
            | Self::Dismiss { machine, .. } => *machine,
        }
    }

    fn replaces(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Decide { message: a, .. }, Self::Decide { message: b, .. }) => a == b,
            (
                Self::Policy {
                    machine: a,
                    agent: x,
                    ..
                },
                Self::Policy {
                    machine: b,
                    agent: y,
                    ..
                },
            ) => (a, x) == (b, y),
            _ => self == other,
        }
    }

    fn is_waiting(&self, status: &Status) -> bool {
        let absent = status
            .machines
            .iter()
            .find(|machine| machine.id == self.machine() && !machine.online);
        let find = |name: &Label| -> Option<&AgentInfo> {
            absent.and_then(|machine| machine.agents.iter().find(|agent| agent.name == *name))
        };
        match self {
            // Answered on this screen, so it must not be asked again.
            Self::Decide { message, .. } => status.approvals.iter().any(|item| item.id == *message),
            Self::Policy { agent: None, .. } => absent.is_some(),
            Self::Policy {
                agent: Some(name),
                policy,
                ..
            } => find(name).is_some_and(|agent| {
                let own = agent.policy.source == PolicySource::Agent;
                own.then_some(agent.policy.policy) != *policy
            }),
            Self::Dismiss { agent, .. } => find(agent).is_some(),
        }
    }
}

#[derive(Default)]
pub struct Outbox(Vec<Change>);

impl Outbox {
    pub fn add(&mut self, change: Change) {
        self.0.retain(|known| !change.replaces(known));
        self.0.push(change);
    }

    /// Drops everything that has taken effect.
    pub fn update(&mut self, status: &Status) {
        self.0.retain(|change| change.is_waiting(status));
    }

    pub fn answer(&self, id: EntryId) -> Option<bool> {
        self.0.iter().find_map(|change| match change {
            Change::Decide { message, allow, .. } if *message == id => Some(*allow),
            _ => None,
        })
    }

    pub fn policy(&self, id: MachineId, name: Option<&Label>) -> Option<Option<Policy>> {
        self.0.iter().find_map(|change| match change {
            Change::Policy {
                machine,
                agent,
                policy,
                ..
            } if *machine == id && agent.as_ref() == name => Some(*policy),
            _ => None,
        })
    }

    pub fn is_leaving(&self, id: MachineId, name: &Label) -> bool {
        self.0.iter().any(|change| {
            matches!(change, Change::Dismiss { machine, agent } if *machine == id && agent == name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_proto::{AgentStatus, MachineInfo};

    const LAPTOP: MachineId = MachineId([2; 32]);

    fn status(online: bool, own: Option<Policy>) -> Status {
        Status {
            version: String::new(),
            room: None,
            machines: vec![MachineInfo {
                id: LAPTOP,
                name: "laptop".parse().unwrap(),
                is_this: false,
                online,
                round_trip_micros: None,
                queued: 0,
                agents: vec![AgentInfo {
                    name: "a".parse().unwrap(),
                    title: String::new(),
                    status: AgentStatus::Idle,
                    policy: Policy::resolve(own, None),
                    folder: String::new(),
                    activity: String::new(),
                    since: 0,
                    joined: 0,
                    hue: None,
                }],
                facts: None,
                human: None,
                is_foreign: false,
            }],
            teams: [],
            approvals: vec![],
            transfers: vec![],
            web: None,
            phones: vec![],
            devices: vec![],
            pin_set: false,
            problems: vec![],
            lead: None,
            questions: vec![],
            popups: Default::default(),
            fast_sending: false,
            net: None,
            visits: Vec::new(),
            rooms: Vec::new(),
            humans: vec![],
            invitations: vec![],
            paste: None,
            roles: murmur_proto::Roles::default(),
            dialogs: Vec::new(),
            ..Status::default()
        }
    }

    #[test]
    fn a_change_waits_until_the_machine_returns() {
        let name: Label = "a".parse().unwrap();
        let mut outbox = Outbox::default();
        for policy in [Policy::Auto, Policy::Block] {
            outbox.add(Change::Policy {
                machine: LAPTOP,
                agent: Some(name.clone()),
                policy: Some(policy),
                whose: "a".into(),
            });
        }
        outbox.update(&status(false, None));
        assert_eq!(
            outbox.policy(LAPTOP, Some(&name)),
            Some(Some(Policy::Block))
        );
        outbox.update(&status(false, Some(Policy::Block)));
        assert_eq!(outbox.policy(LAPTOP, Some(&name)), None);

        outbox.add(Change::Dismiss {
            machine: LAPTOP,
            agent: name.clone(),
        });
        outbox.update(&status(false, None));
        assert!(outbox.is_leaving(LAPTOP, &name));
        outbox.update(&status(true, None));
        assert!(!outbox.is_leaving(LAPTOP, &name));
    }
}
