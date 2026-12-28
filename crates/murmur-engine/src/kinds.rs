//! The two properties that every kind of entry has. A new kind belongs into
//! both, and into `Engine::sight` and `Engine::keep`.

use murmur_proto::Event;

/// Whether an event shapes the session for good. The body of any other is
/// deleted when it is old. This can never change for a kind, since machines
/// refuse an entry that says something else about itself.
pub(crate) fn is_lasting(event: &Event) -> bool {
    match event {
        Event::MachineJoined { .. }
        | Event::MachineRemoved { .. }
        | Event::MachineRenamed { .. }
        | Event::TeamChanged { .. }
        | Event::PolicySet { .. }
        | Event::AgentDismissed { .. }
        | Event::NetNamed { .. }
        | Event::NetAllowed { .. }
        | Event::SessionMoved { .. }
        | Event::MachineOf { .. }
        | Event::HumanNamed { .. }
        | Event::Orchestrator { .. }
        | Event::Main { .. }
        | Event::SessionHome { .. }
        | Event::RoleAsked { .. }
        | Event::RoleAnswered { .. }
        | Event::RoleClosed { .. }
        | Event::OrchestratorWait { .. }
        | Event::Phone { .. }
        | Event::PhonePass { .. } => true,
        Event::Message(_)
        | Event::Progress { .. }
        | Event::Decision { .. }
        | Event::ClipText(_)
        | Event::ClipFiles(_)
        | Event::Answer(_)
        | Event::Reason { .. }
        | Event::Question(_)
        | Event::Order { .. }
        | Event::Dialog(_)
        | Event::DialogAnswer { .. }
        | Event::DialogClosed { .. } => false,
    }
}

/// Whether an event asks one machine to do something.
pub(crate) fn is_request(event: &Event) -> bool {
    matches!(
        event,
        Event::PolicySet { .. } | Event::AgentDismissed { .. } | Event::Order { .. }
    )
}
