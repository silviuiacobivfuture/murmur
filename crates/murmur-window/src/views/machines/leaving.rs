//! The question before a machine leaves the room.

use murmur_proto::{MachineInfo, Request};

use crate::{action::Action, overlays::confirm::Confirm};

pub(super) fn joins_again(machine: &MachineInfo) -> &'static str {
    match machine.is_foreign {
        true => "It can join again with an invitation.",
        false => "It can join again with your murmur password.",
    }
}

pub(super) fn remove_machine(machine: &MachineInfo) -> Confirm {
    Confirm::act(
        format!("Remove {} from the room?", machine.name),
        format!(
            "This cannot be undone. {} It keeps what it already received, but gets nothing new.",
            joins_again(machine)
        ),
        "Remove machine",
        Action::RemoveMachine(machine.name.clone()),
        Request::RemoveMachine {
            machine: machine.name.clone(),
        },
    )
}
