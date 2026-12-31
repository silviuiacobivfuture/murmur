//! Whether a message from another agent reaches one without asking the Human, and
//! what decides that.

use murmur_core::{Address, Line, Policy, Verdict};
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
    let Verdict { policy, because } = app.model.reach(address, agent);
    let why = match because {
        Line::Agent => "Set for this agent.".into(),
        Line::Room => "Set for the room.".into(),
        Line::Machine => format!("Set for {}.", machine.name),
        Line::Default | Line::Kept => "Nothing is set, and murmur then asks you.".into(),
    };
    (policy, why)
}

pub fn sentence(policy: Policy) -> &'static str {
    match policy {
        Policy::Auto => "Other agents reach it at once, without asking you.",
        Policy::Inbox => "Other agents reach it on its next turn, without asking you.",
        Policy::Ask => "murmur asks you before a message reaches it.",
        Policy::Block => "No agent reaches it.",
    }
}
