//! How the accounts of all machines become the same, and which one a room has.
//!
//! - The latest change wins. A key and a name have a stamp each.
//! - The ID follows from what the key opens, so a machine cannot pass a key off as
//!   another account, nor have one sent to another address.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{AccountId, MAX_OWN_MACHINES, PlaneAccount, PlaneKey, SharedAccounts};
use serde::{Deserialize, Serialize};

use crate::{house::hex, shared::MAX_AHEAD};

/// Far more than anybody has.
const MAX_ACCOUNTS: usize = 32;
const MAX_ROOMS: usize = 1_000;

/// How a room is connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Link {
    /// The Human chose no account, or disconnected it.
    Nothing,
    /// It has one, and its key is not here yet.
    Away,
    Here(Box<PlaneAccount>, PlaneKey),
}

pub(super) fn id_of(key: &PlaneKey) -> AccountId {
    let person = key.account.as_ref().map_or("", |one| one.id.0.as_str());
    let text = format!("{}\n{}\n{person}", key.address, key.workspace);
    AccountId(hex(&blake3::hash(text.as_bytes()).as_bytes()[..8]))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Kept {
    pub(super) accounts: Vec<PlaneAccount>,
    /// See `SharedAccounts::off`.
    #[serde(default)]
    pub(super) off: BTreeMap<String, u64>,
}

impl Kept {
    pub(super) fn find(&self, id: &AccountId) -> Option<&PlaneAccount> {
        self.accounts.iter().find(|one| one.id == *id)
    }

    /// Those that are not disconnected.
    pub(super) fn present(&self) -> impl Iterator<Item = (&PlaneAccount, &PlaneKey)> {
        let all = self.accounts.iter();
        all.filter_map(|one| Some((one, one.key.as_ref()?)))
    }

    /// The account of a room. Its log names the address too, and both have to agree.
    pub(super) fn of(&self, engine: &Engine) -> Link {
        let Some((address, workspace)) = engine.allowed_plane() else {
            return Link::Nothing;
        };
        let fits = |key: &PlaneKey| key.address == address && key.workspace == workspace;
        let here = |(one, key): (&PlaneAccount, &PlaneKey)| {
            let key = PlaneKey {
                you: engine.you_in_plane().cloned(),
                ..key.clone()
            };
            Link::Here(Box::new(one.clone()), key)
        };
        if let Some(id) = engine.plane_account() {
            return match self.find(id) {
                Some(one) if one.key.is_none() => Link::Nothing,
                _ => {
                    let mut all = self.present();
                    let found = all.find(|(one, key)| one.id == *id && fits(key));
                    found.map_or(Link::Away, here)
                }
            };
        }
        // From before 0.9: the account that this very room had.
        let room = hex(&engine.room().id);
        let off = self.off.get(&room).copied();
        let had = self.present().filter(|(_, key)| fits(key));
        let had = had.filter_map(|one| Some((*one.0.rooms.get(&room)?, one)));
        let last = had.max_by_key(|(at, _)| *at);
        match last.filter(|(at, _)| Some(*at) > off) {
            Some((_, one)) => here(one),
            None if off.is_some() => Link::Nothing,
            None => Link::Away,
        }
    }

    /// Takes what another machine said, or what a room had.
    pub(super) fn merge(&mut self, said: &SharedAccounts, now: u64) {
        let limit = now.saturating_add(MAX_AHEAD);
        for (room, at) in said.off.iter().filter(|(_, at)| **at <= limit) {
            if self.off.len() < MAX_ROOMS || self.off.contains_key(room) {
                let known = self.off.entry(room.clone()).or_default();
                *known = (*known).max(*at);
            }
        }
        for one in said.accounts.iter().filter(|one| is_sound(one, limit)) {
            let is_full = self.accounts.len() >= MAX_ACCOUNTS;
            match self.accounts.iter_mut().find(|known| known.id == one.id) {
                Some(known) => join(known, one, limit),
                None if is_full => {}
                None => self.accounts.push(one.clone()),
            }
        }
        self.end_old();
        self.accounts.sort_by(|a, b| a.id.cmp(&b.id));
    }

    /// A machine that was off still had the key of a room that was disconnected until
    /// 0.8. It must not bring that back.
    fn end_old(&mut self) {
        for one in &mut self.accounts {
            let ends = one.rooms.iter().map(|(room, at)| {
                let off = self.off.get(room).copied();
                off.filter(|off| off >= at)
            });
            let ends: Option<Vec<_>> = ends.collect();
            if let Some(last) = ends.and_then(|all| all.into_iter().max())
                && one.key.is_some()
                && !one.typed
            {
                one.changed = last.max(one.changed);
                one.key = None;
                one.holders.clear();
            }
        }
    }

    /// Notes that a machine has every key that is here.
    pub(super) fn hold(&mut self, machine: MachineId, name: &Label) {
        for one in self.accounts.iter_mut().filter(|one| one.key.is_some()) {
            if one.holders.iter().all(|(id, _)| *id != machine) {
                one.holders.push((machine, name.to_string()));
                one.holders.sort();
            }
        }
    }
}

/// Whether a key is for what it is said to be for.
fn is_sound(one: &PlaneAccount, limit: u64) -> bool {
    let is_right = one.key.as_ref().is_none_or(|key| {
        let address = murmur_plane::Address::parse(&key.address);
        one.id == id_of(key) && address.is_ok_and(|address| address.to_string() == key.address)
    });
    is_right
        && one.changed <= limit
        && one.named <= limit
        && one.id.0.len() == 16
        && one.holders.len() <= 2 * MAX_OWN_MACHINES
        && one
            .holders
            .iter()
            .all(|(_, name)| name.parse::<Label>().is_ok())
        && one.rooms.len() <= MAX_ROOMS
}

fn join(known: &mut PlaneAccount, said: &PlaneAccount, limit: u64) {
    if (said.named, &said.name) > (known.named, &known.name) || known.named > limit {
        known.name.clone_from(&said.name);
        known.named = said.named;
    }
    for (room, at) in &said.rooms {
        let held = known.rooms.entry(room.clone()).or_default();
        *held = (*held).max(*at);
    }
    // The key itself decides between two of the same moment, so that all machines choose
    // the same one. Deleted wins.
    let rank = |one: &PlaneAccount| {
        let key = one.key.as_ref().map(|key| key.key.0.clone());
        (one.changed, key.is_none(), key)
    };
    // An impossible stamp here must not block all later changes.
    if rank(said) > rank(known) || known.changed > limit {
        known.changed = said.changed;
        known.key.clone_from(&said.key);
        known.holders.clone_from(&said.holders);
        known.typed = said.typed;
    } else if rank(said) == rank(known) {
        known.typed |= said.typed;
        for one in &said.holders {
            let is_new = known.holders.iter().all(|(id, _)| *id != one.0);
            if is_new && known.holders.len() < 2 * MAX_OWN_MACHINES {
                known.holders.push(one.clone());
            }
        }
        known.holders.sort();
    }
}
