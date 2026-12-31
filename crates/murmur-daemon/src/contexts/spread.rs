//! Carries the text for all agents from room to room. The log of each room has all of
//! its versions, so machines that share only one room agree as well. This machine also
//! keeps them itself, for the next room that it enters.

use std::sync::Arc;

use murmur_proto::ContextEntry;
use tokio::task::block_in_place;

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, now},
    profile::CONTEXTS,
};

pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        if let Err(error) = block_in_place(|| spread(&house)) {
            house.first().hub.problem(&error);
        }
        if changes.changed().await.is_err() {
            return;
        }
    }
}

fn known(hub: &Hub) -> Vec<ContextEntry> {
    let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.global_context()));
    // There is no room, or it is damaged.
    known.unwrap_or_default()
}

fn spread(house: &House) -> Result<(), DaemonError> {
    let profile = house.profile()?;
    // One that a newer version wrote is as good as none, since the rooms have them too.
    let kept: Option<Vec<ContextEntry>> = profile.load(CONTEXTS).ok().flatten();
    let kept = kept.unwrap_or_default();
    let mut rooms = house.rooms();
    rooms.retain(|room| room.hub.is_in_room() && !room.hub.is_removed());
    let mut all = kept.clone();
    for room in &rooms {
        for entry in known(&room.hub) {
            if !all.contains(&entry) {
                all.push(entry);
            }
        }
    }
    if all.is_empty() {
        return Ok(());
    }
    for room in &rooms {
        let hub = &room.hub;
        // Only what is new, since `update` wakes everybody, also this task.
        let is_new =
            hub.with(|active| Ok::<_, DaemonError>(active.engine.lacks_global_context(&all)));
        if is_new.unwrap_or(false) {
            hub.update(|engine| engine.take_global_context(&all, now()))?;
        }
    }
    // What the rooms kept of them. Without a room, nothing is new.
    let now = rooms.first().map(|room| known(&room.hub));
    match now.filter(|now| *now != kept) {
        Some(now) => profile.save(CONTEXTS, &now),
        None => Ok(()),
    }
}
