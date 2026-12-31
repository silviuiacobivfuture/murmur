//! Who can get a message, and what tells them apart.

use murmur_core::{Address, Policy};
use murmur_proto::{AgentStatus, Event, Item, READS, RoutePlace, Sender, Status};

use crate::{
    DaemonError,
    house::{House, Room, hex},
    hub::now,
    status::status,
};

/// More would make the question long, and the choice worse.
const MAX_CANDIDATES: usize = 100;
/// How many messages of the Human are shown, and how many entries are read in each
/// room to find them.
const MAX_RECENT: usize = 6;
const READ: usize = 60;

pub(super) struct Candidate {
    pub(super) place: RoutePlace,
    pub(super) purpose: String,
    pub(super) title: String,
    pub(super) folder: String,
    pub(super) activity: String,
    pub(super) is_open: bool,
    since: u64,
}

/// What the Human wrote to somebody a while ago.
pub(super) struct Recent {
    pub(super) room: String,
    pub(super) to: String,
    pub(super) minutes_ago: u64,
    pub(super) text: String,
}

/// The Human's own agents in all rooms here: those that lead first, then the ones
/// that did something last. Agents of other Humans are only written to by address.
pub(super) fn all(house: &House) -> Vec<Candidate> {
    let mut all = Vec::new();
    for room in in_use(house) {
        // One damaged room must not hide the others.
        let Ok(status) = status(house, &room.hub) else {
            continue;
        };
        let Some((id, _)) = room.hub.room() else {
            continue;
        };
        all.extend(of_room(&hex(&id), &status));
    }
    all.sort_by_key(|one| (!one.place.leads, !one.is_open, std::cmp::Reverse(one.since)));
    all.truncate(MAX_CANDIDATES);
    all
}

fn in_use(house: &House) -> Vec<std::sync::Arc<Room>> {
    let mut rooms = house.rooms();
    rooms.retain(|room| room.hub.is_in_room() && !room.hub.is_removed());
    rooms
}

fn of_room(room: &str, status: &Status) -> Vec<Candidate> {
    let Some(room_name) = &status.room else {
        return Vec::new();
    };
    let settings = &status.settings;
    let mut found = Vec::new();
    for machine in status.machines.iter().filter(|machine| !machine.is_foreign) {
        // It would only be rejected there.
        let agents = machine.agents.iter();
        for agent in agents.filter(|agent| agent.policy.policy != Policy::Block) {
            let to = Address {
                agent: agent.name.clone(),
                machine: machine.name.clone(),
            };
            let work = settings.agents.iter().find(|work| work.agent == to);
            let key = work.and_then(|work| work.project.as_ref());
            let project = settings.projects.iter().find(|one| Some(&one.key) == key);
            found.push(Candidate {
                purpose: settings.purpose.text.clone(),
                title: agent.title.clone(),
                folder: agent.folder.clone(),
                activity: agent.activity.clone(),
                is_open: agent.status != AgentStatus::Offline,
                since: agent.since,
                place: RoutePlace {
                    room: room.to_owned(),
                    room_name: room_name.clone(),
                    leads: status.lead.as_ref() == Some(&to),
                    project: project.map(|project| project.name.clone()),
                    to,
                },
            });
        }
    }
    found
}

/// The last messages of the Human in any room, newest first. A new one often goes on
/// with one of them.
pub(super) fn recent(house: &House) -> Vec<Recent> {
    let now = now();
    let mut found = Vec::new();
    for room in in_use(house) {
        let read = room.hub.with(|active| {
            let items = active.engine.history_for(READS, None, None, READ)?;
            Ok::<_, DaemonError>((active.room_name().to_string(), items))
        });
        let Ok((name, items)) = read else {
            continue;
        };
        let own = items.into_iter().filter_map(|item| own_words(&name, item));
        found.extend(own.take(MAX_RECENT));
    }
    found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let recent = found.into_iter().take(MAX_RECENT);
    recent
        .map(|(at, recent)| Recent {
            minutes_ago: now.saturating_sub(at) / 60_000,
            ..recent
        })
        .collect()
}

fn own_words(room: &str, item: Item) -> Option<(u64, Recent)> {
    let is_own = item.other_human.is_none() && !item.by_murmur;
    match item.event {
        Event::Message(message) if is_own && message.from == Sender::User => {
            let recent = Recent {
                room: room.to_owned(),
                to: message.to.to_string(),
                minutes_ago: 0,
                text: message.text,
            };
            Some((item.timestamp.millis, recent))
        }
        _ => None,
    }
}
