//! Whether a message from another agent reaches one without asking the Human, and
//! what decides that.

use murmur_core::{Address, Policy, PolicySource};
use murmur_proto::{AgentInfo, MachineInfo};

use crate::app::App;

/// What counts for messages between the agents of this Human, and why. What is
/// set for the agent itself comes before what is set for the room.
pub fn of(
    app: &App,
    machine: &MachineInfo,
    agent: &AgentInfo,
    address: &Address,
) -> (Policy, String) {
    let own = agent.policy;
    if own.source == PolicySource::Agent {
        return (own.policy, "Set for this agent.".into());
    }
    let approval = app.model.settings().and_then(|now| now.approval);
    let counts = app.model.work_of(address).is_some_and(|work| work.counts);
    if let Some(policy) = approval.filter(|_| counts) {
        return (policy, "Set for the room.".into());
    }
    let why = match own.source {
        PolicySource::Machine => format!("Set for {}.", machine.name),
        _ => "Nothing is set, and murmur then asks you.".into(),
    };
    (own.policy, why)
}

pub fn sentence(policy: Policy) -> &'static str {
    match policy {
        Policy::Auto => "Other agents reach it at once, without asking you.",
        Policy::Inbox => "Other agents reach it on its next turn, without asking you.",
        Policy::Ask => "You are asked before a message reaches it.",
        Policy::Block => "No agent reaches it.",
    }
}
