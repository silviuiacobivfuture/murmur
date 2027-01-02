//! Messages that went to an agent without the router: `route::find` chose the agent, or the
//! Human did, and the client sent the words itself. They stand in the chat of the router as
//! well, so that all that was written without an address is in one place.
//!
//! No client says so. The daemon remembers for some minutes what it was asked to find an
//! agent for, and knows the message again when it goes out. So nobody can put words there
//! that the Human did not send.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use murmur_core::Address;
use murmur_engine::EngineError;
use murmur_proto::{Quick, Routed, Sent};

use crate::{
    house::{House, hex},
    hub::{Hub, lock, now},
};

/// The Human may look at the places for a while before they choose one.
const WHILE: Duration = Duration::from_secs(30 * 60);
const MOST: usize = 20;
/// The whole text is in the room.
const MAX_TEXT: usize = 4 * 1024;

/// In `State`. The newest one is last.
#[derive(Default)]
pub(crate) struct Found(Mutex<Vec<One>>);

struct One {
    at: Instant,
    text: String,
    places: Vec<(String, Address)>,
}

impl Found {
    fn note(&self, text: &str, places: Vec<(String, Address)>) {
        let mut all = lock(&self.0);
        all.retain(|one| one.at.elapsed() < WHILE && one.text != text.trim_end());
        let surplus = (all.len() + 1).saturating_sub(MOST);
        all.drain(..surplus);
        all.push(One {
            at: Instant::now(),
            text: text.trim_end().to_owned(),
            places,
        });
    }

    /// Whether this is such a message. Each counts once. The Human can also choose an agent
    /// that was not among the places, but files without words are only known by the place.
    fn take(&self, text: &str, room: &str, to: &Address) -> bool {
        let mut all = lock(&self.0);
        all.retain(|one| one.at.elapsed() < WHILE);
        let is_it = |one: &One| {
            let is_it = |(id, agent): &(String, Address)| id == room && agent == to;
            let is_place = || one.places.iter().any(is_it);
            one.text == text.trim_end() && (!one.text.is_empty() || is_place())
        };
        match all.iter().position(is_it) {
            Some(index) => {
                all.remove(index);
                true
            }
            None => false,
        }
    }
}

fn short(text: &str) -> String {
    let text = text.trim_end();
    match text.len() > MAX_TEXT {
        true => format!("{}…", &text[..text.floor_char_boundary(MAX_TEXT)]),
        false => text.to_owned(),
    }
}

/// The Human asked who gets this.
pub(crate) fn found(house: &House, text: &str, routed: &Routed) {
    let places = routed.places.iter();
    let places = places.map(|place| (place.room.clone(), place.to.clone()));
    let state = &house.first().hub.fleet.router;
    state.found.note(text, places.collect());
}

/// The Human wrote to an agent in the room of `hub`. Nothing fails here, since the message
/// is on its way already.
pub(crate) fn went(house: &House, hub: &Hub, (text, files): (&str, usize), sent: &[Sent]) {
    // One without an address goes to one agent.
    let [Sent { id, to, .. }] = sent else {
        return;
    };
    let Some((room, room_name)) = hub.room() else {
        return;
    };
    let room = hex(&room);
    if !hub.fleet.router.found.take(text, &room, to) {
        return;
    }
    let Some(group) = house.group() else { return };
    let noted = group.hub.update(|engine| {
        if !engine.is_router_on() {
            return Ok::<_, EngineError>(());
        }
        let quick = Quick {
            text: short(text),
            files,
            room,
            room_name,
            to: to.clone(),
            entry: *id,
        };
        engine.note_quick(quick, now())
    });
    if let Err(error) = noted {
        group.hub.problem(&error);
    }
    // `told` sees it then, and tells the screens.
    group.hub.changed();
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_known_again_once_and_files_only_by_their_place() {
        let api: Address = "api@desk".parse().unwrap();
        let docs: Address = "docs@desk".parse().unwrap();
        let found = Found::default();
        found.note("Fix the search\n", vec![("07".into(), api.clone())]);
        assert!(!found.take("Fix the login", "07", &api));
        // The Human chose another one.
        assert!(found.take("Fix the search", "08", &docs));
        assert!(!found.take("Fix the search", "07", &api));

        found.note("", vec![("07".into(), api.clone())]);
        assert!(!found.take("", "07", &docs) && !found.take("", "08", &api));
        assert!(found.take("", "07", &api));
    }

    #[test]
    fn few_are_remembered_and_a_long_text_is_cut_at_a_letter() {
        let api: Address = "api@desk".parse().unwrap();
        let found = Found::default();
        for number in 0..=MOST {
            found.note(&format!("text {number}"), Vec::new());
        }
        assert!(!found.take("text 0", "07", &api));
        assert!(found.take("text 1", "07", &api));
        let text = short(&"ă".repeat(MAX_TEXT));
        assert!(text.ends_with("ă…") && text.len() <= MAX_TEXT + "…".len());
    }
}
