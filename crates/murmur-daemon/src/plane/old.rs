//! Until 0.8 each room had a key of its own, on some of its machines. Each machine
//! brings what it has to the accounts of the Human, and then deletes it in the room.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_pair::PairError;
use murmur_proto::{PlaneAccount, PlaneKey, SharedAccounts};
use serde::{Deserialize, Serialize};

use super::kept::{Kept, id_of};
use crate::{
    DaemonError,
    house::{House, hex},
    hub::Hub,
    own, shared,
};

/// The setting of a room.
pub(super) const OLD: &str = "plane";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum OldWhat {
    #[default]
    Nothing,
    Elsewhere,
    Here(PlaneKey),
    Off,
}

/// Without what it knew about who may have the key: now all machines of the Human.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct OldKept {
    pub(super) what: OldWhat,
    /// By their keys in the room.
    #[serde(default)]
    pub(super) holders: Vec<(MachineId, String)>,
}

/// What one room had.
pub(super) struct Found {
    hub: Arc<Hub>,
    room: String,
    stamp: u64,
    kept: OldKept,
    members: BTreeSet<MachineId>,
}

fn read(engine: &Engine) -> Result<Option<(u64, OldKept)>, DaemonError> {
    let Some((stamp, text)) = shared::load::<String>(engine, OLD)? else {
        return Ok(None);
    };
    // The text itself must not get into the error.
    let kept = serde_json::from_str(&text).map_err(|_| PairError::Internal)?;
    Ok(Some((stamp, kept)))
}

pub(super) fn write(engine: &Engine, stamp: u64, kept: &OldKept) -> Result<(), DaemonError> {
    let text = serde_json::to_string(kept).map_err(|_| PairError::Internal)?;
    shared::save(engine, OLD, &(stamp, text))
}

pub(super) fn gather(house: &House) -> Result<Vec<Found>, DaemonError> {
    let mut all = Vec::new();
    for room in house
        .rooms()
        .into_iter()
        .filter(|room| room.hub.is_in_room())
    {
        let hub = room.hub.clone();
        let found = hub.with(|active| {
            let engine = &active.engine;
            // A room that is being left, or of somebody else, has nothing of the Human.
            if !engine.is_member(engine.id()) || !engine.is_owners() {
                return Ok(None);
            }
            let kept = read(engine)?
                .filter(|(_, kept)| matches!(kept.what, OldWhat::Here(_) | OldWhat::Off));
            let machines = engine.machines().into_iter().map(|(id, _)| id);
            Ok::<_, DaemonError>(kept.map(|(stamp, kept)| Found {
                hub: hub.clone(),
                room: hex(&engine.room().id),
                stamp,
                kept,
                members: machines.collect(),
            }))
        })?;
        all.extend(found);
    }
    Ok(all)
}

/// Every account needs a name. That of the workspace says most.
pub(super) fn usual_name(workspace: &str) -> Result<Label, DaemonError> {
    let plain = workspace.to_ascii_lowercase().replace('_', "-");
    let plain: String = plain.chars().take(60).collect();
    let name = plain.trim_matches('-').parse();
    Ok(name
        .or_else(|_| "plane".parse())
        .map_err(|_| PairError::Internal)?)
}

impl Found {
    /// As another machine would tell it. `group` is the engine of the own machines.
    pub(super) fn as_shared(&self, group: &Engine) -> Result<SharedAccounts, DaemonError> {
        let at = BTreeMap::from([(self.room.clone(), self.stamp)]);
        let key = match &self.kept.what {
            OldWhat::Here(key) => PlaneKey {
                you: None,
                ..key.clone()
            },
            OldWhat::Off => {
                return Ok(SharedAccounts {
                    off: at,
                    ..SharedAccounts::default()
                });
            }
            OldWhat::Nothing | OldWhat::Elsewhere => return Ok(SharedAccounts::default()),
        };
        let places = own::by_room_key(group)?;
        let holders = self.kept.holders.iter().filter_map(|(id, name)| {
            match places.get(id) {
                Some(own) => Some((*own, name.clone())),
                // It says so itself once it is among the own ones.
                None if self.members.contains(id) => None,
                // Removed before this version, and it still may have the key.
                None => Some((*id, name.clone())),
            }
        });
        let account = PlaneAccount {
            id: id_of(&key),
            name: usual_name(&key.workspace)?,
            named: 0,
            changed: self.stamp,
            holders: holders.collect(),
            key: Some(key),
            rooms: at,
            typed: false,
        };
        Ok(SharedAccounts {
            accounts: vec![account],
            ..SharedAccounts::default()
        })
    }

    /// Deletes it in the room, if it is among the accounts now.
    pub(super) fn clean(&self, kept: &Kept) -> Result<(), DaemonError> {
        let has = |at: Option<&u64>| at.is_some_and(|at| *at >= self.stamp);
        let is_kept = match &self.kept.what {
            OldWhat::Off => has(kept.off.get(&self.room)),
            OldWhat::Here(key) => kept
                .find(&id_of(key))
                .is_some_and(|one| has(one.rooms.get(&self.room))),
            OldWhat::Nothing | OldWhat::Elsewhere => false,
        };
        if !is_kept {
            return Ok(());
        }
        self.hub
            .with(|active| write(&active.engine, self.stamp, &OldKept::default()))
    }
}
