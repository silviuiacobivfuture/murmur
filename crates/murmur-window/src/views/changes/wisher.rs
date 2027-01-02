//! Who asks for a change.

use murmur_core::Address;
use murmur_proto::{Author, ChangeInfo};

use super::{run, typed};
use crate::app::App;

/// The agent that asks, if one does.
pub fn wisher_of(info: &ChangeInfo) -> Option<Address> {
    match &info.by {
        Author::Agent(agent) => Some(Address {
            agent: agent.clone(),
            machine: info.machine.clone(),
        }),
        _ => None,
    }
}

/// Such as "api on desk asks for a change".
pub fn wisher_in(app: &App, room: &str, info: &ChangeInfo) -> String {
    match (wisher_of(info), &info.by) {
        (Some(who), _) if typed::is_typed(info) => format!("Typed in {}", app.words_in(room, &who)),
        _ if typed::is_typed(info) => format!("Typed in a Claude on {}", info.machine),
        (Some(who), _) => format!("{} {}", app.words_in(room, &who), run::wish(info)),
        (_, Author::Human) => "You asked for a change".into(),
        _ => format!("Somebody on {} asks for a change", info.machine),
    }
}
