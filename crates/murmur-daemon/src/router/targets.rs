//! All agents of the Human in all rooms of their machines. A machine only knows the rooms
//! that it is in, so it asks the others.

use std::collections::BTreeSet;

use murmur_core::quote;
use murmur_proto::{PeerAnswer, PeerAsked, PeerOwn, PeerOwnAnswer, RouteTarget};

use crate::{
    house::House,
    hub::lock,
    human,
    route::{Candidate, candidates},
};

/// More would be too much for the router to read.
const MOST: usize = 200;
/// Of each text, in characters.
const MAX_TEXT: usize = 200;

/// One line without anything hidden. Whatever it says, it is shown in quotes.
fn short(text: &str) -> String {
    let line = quote::line(text, MAX_TEXT);
    line.trim().to_owned()
}

fn target(one: Candidate) -> RouteTarget {
    RouteTarget {
        room: one.place.room,
        room_name: one.place.room_name,
        to: one.place.to,
        leads: one.place.leads,
        is_open: one.is_open,
        project: one.place.project.map(|name| short(&name)),
        purpose: short(&one.purpose),
        role: one.role,
        title: short(&one.title),
        activity: short(&one.activity),
        since: one.since,
    }
}

/// In the rooms of this machine.
pub(crate) fn here(house: &House) -> Vec<RouteTarget> {
    let all = tokio::task::block_in_place(|| candidates::all(house));
    all.into_iter().map(target).collect()
}

/// On all machines that are there, those of this one first.
pub(super) async fn all(house: &House) -> Vec<RouteTarget> {
    let mut all = here(house);
    let Some(group) = house.group() else {
        return all;
    };
    let mut known: BTreeSet<String> = house
        .rooms()
        .iter()
        .filter_map(|room| room.hub.room_id())
        .map(|id| crate::house::hex(&id))
        .collect();
    let machines: Vec<_> = lock(&group.hub.links).keys().copied().collect();
    for machine in machines {
        let asked = PeerAsked::Own(PeerOwn::Places);
        // One that does not answer hides only its own rooms.
        let Ok(PeerAnswer::Own(PeerOwnAnswer::Places(there))) =
            human::ask(&group.hub, machine, &asked, None).await
        else {
            continue;
        };
        let new: Vec<_> = there
            .into_iter()
            .filter(|one| !known.contains(&one.room))
            .collect();
        known.extend(new.iter().map(|one| one.room.clone()));
        all.extend(new);
    }
    all.truncate(MOST);
    all
}
