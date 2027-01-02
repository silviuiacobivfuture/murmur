//! The two properties that every kind of entry has. A new kind belongs into
//! both, and into `Engine::sight` and `Engine::keep`.

use murmur_proto::Event;

/// Whether an event shapes the room for good. The body of any other is
/// deleted when it is old. This can never change for a kind, since machines
/// refuse an entry that says something else about itself.
pub(crate) fn is_lasting(event: &Event) -> bool {
    match event {
        Event::Settled(settled) => is_lasting(&settled.plain()),
        Event::MachineJoined { .. }
        | Event::MachineRemoved { .. }
        | Event::MachineRenamed { .. }
        | Event::TeamChanged { .. }
        | Event::PolicySet { .. }
        | Event::AgentDismissed { .. }
        | Event::NetNamed { .. }
        | Event::NetAllowed { .. }
        | Event::RoomMoved { .. }
        | Event::MachineOf { .. }
        | Event::HumanNamed { .. }
        | Event::Lead { .. }
        | Event::Main { .. }
        | Event::LeadPlace { .. }
        | Event::RoleAsked { .. }
        | Event::RoleAnswered { .. }
        | Event::RoleClosed { .. }
        | Event::LeadWait { .. }
        | Event::LeadStep(_)
        | Event::RouterSet(_)
        | Event::Phone { .. }
        | Event::PhonePass { .. }
        | Event::TeamSet { .. }
        | Event::RoomSet { .. }
        | Event::Context(_)
        | Event::Altered(_)
        | Event::Shared { .. }
        | Event::Bond { .. }
        | Event::AgentRenamed { .. }
        | Event::ChangeAsked { .. }
        | Event::ChangeAnswered { .. }
        | Event::Template { .. }
        | Event::RoomRenamed { .. }
        | Event::ConversationRemoved { .. }
        | Event::UpdateAnswered { .. }
        | Event::AgentNamed { .. } => true,
        Event::Message(_)
        | Event::ToSubagent { .. }
        | Event::Progress { .. }
        | Event::TakenBack { .. }
        | Event::Decision { .. }
        | Event::ClipText(_)
        | Event::ClipFiles(_)
        | Event::Answer(_)
        | Event::Reason { .. }
        | Event::Question(_)
        | Event::Order { .. }
        | Event::Dialog(_)
        | Event::DialogAnswer { .. }
        | Event::DialogClosed { .. }
        | Event::Task(_)
        // `Leads::is_needed` says for how long.
        | Event::LeadNotes(_)
        | Event::Routed(_)
        | Event::GuestDid { .. }
        | Event::Personal { .. }
        // So only what is not lasting itself can be in it.
        | Event::Later { .. } => false,
    }
}

/// Whether an event asks one machine to do something.
pub(crate) fn is_request(event: &Event) -> bool {
    matches!(
        event,
        Event::PolicySet { .. }
            | Event::AgentDismissed { .. }
            | Event::Order { .. }
            | Event::AgentNamed { .. }
    )
}
