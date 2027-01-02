//! The clipboard that the Human's own machines share. It belongs to the Human
//! and not to a room: what is copied reaches all of their machines, and a
//! paste gets the newest from any room.

mod collect;
mod error;
mod paste;
mod pasted;
mod share;

use std::sync::Arc;

use murmur_proto::{Event, Item};

pub(crate) use collect::{New, add, answer};
pub use error::ClipboardError;
pub(crate) use paste::{Pastes, ask_to_continue, forget, info, paste};
pub(crate) use share::{copy_files, copy_text};

use crate::{
    DaemonError,
    house::{House, Room},
};

const PAGE: usize = 200;

/// What was copied last on any of the Human's machines, and in which room.
fn newest(house: &House) -> Result<Option<(Arc<Room>, Item)>, DaemonError> {
    let mut newest: Option<(Arc<Room>, Item)> = None;
    for room in house.rooms() {
        if !room.hub.is_in_room() {
            continue;
        }
        if let Some(item) = newest_in(&room)?
            && newest
                .as_ref()
                .is_none_or(|(_, known)| known.timestamp < item.timestamp)
        {
            newest = Some((room, item));
        }
    }
    Ok(newest)
}

fn newest_in(room: &Room) -> Result<Option<Item>, DaemonError> {
    let is_clip = |item: &Item| {
        let is_clip = matches!(item.event, Event::ClipText(_) | Event::ClipFiles(_));
        is_clip && item.other_human.is_none()
    };
    let mut before = None;
    loop {
        let items = room
            .hub
            .with(|active| active.engine.history(before, PAGE))?;
        let Some(last) = items.last() else {
            return Ok(None);
        };
        before = Some(last.timestamp);
        if let Some(clip) = items.into_iter().find(is_clip) {
            return Ok(Some(clip));
        }
    }
}
