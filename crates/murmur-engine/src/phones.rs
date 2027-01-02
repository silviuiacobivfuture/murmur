//! The devices that are signed in on the page of this Human, which all of their machines
//! have to know.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{Event, PhoneId};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Phones {
    /// The latest name of each phone, also of those that were removed.
    names: BTreeMap<PhoneId, (Moment, Label)>,
    removed: BTreeSet<PhoneId>,
    /// By the hash of the code.
    passes: BTreeMap<[u8; 32], Pass>,
}

#[derive(Debug)]
struct Pass {
    at: Moment,
    machine: MachineId,
    known: KnownPass,
}

/// A pass that this machine may redeem. Whether it did already is known only
/// here, and kept by the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownPass {
    pub phone: PhoneId,
    /// It was to pair a new phone, before 0.9. Nobody makes such a one any more.
    pub pairs: bool,
    /// When it arrived here, for its own clock.
    pub since: u64,
    /// The machine that gave it, and when.
    pub by: MachineId,
    pub at: Timestamp,
}

impl Phones {
    /// Notes an entry that counts. Removing a phone is final: a name for it has
    /// no effect any more, whichever of the two came first, and its passes are
    /// worth nothing.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, received: u64) {
        if !is_own {
            return;
        }
        match event {
            Event::Phone { phone, name: None } => {
                self.removed.insert(*phone);
            }
            Event::Phone {
                phone,
                name: Some(name),
            } => {
                if self.names.get(phone).is_none_or(|(held, _)| *held < at) {
                    self.names.insert(*phone, (at, name.clone()));
                }
            }
            Event::PhonePass {
                phone,
                machine,
                hash,
                pairs,
            } => {
                let pass = Pass {
                    at,
                    machine: *machine,
                    known: KnownPass {
                        phone: *phone,
                        pairs: *pairs,
                        since: received,
                        by: at.1,
                        at: at.0,
                    },
                };
                // Codes are random. If somebody repeats a hash that they saw in
                // the log, all machines take the same one of the two.
                if self.passes.get(hash).is_none_or(|held| at < held.at) {
                    self.passes.insert(*hash, pass);
                }
            }
            _ => {}
        }
    }
}

impl Engine {
    /// Whether the machine that named a phone is still there. If it was removed, the phone
    /// is in the list only once another machine, where it is signed in too, names it again.
    /// Else one that a thief let in stays in the list for ever.
    fn has_namer(&self, (_, by, _): &Moment) -> bool {
        !self.members.is_removed(*by)
    }

    /// Phones that are paired, by name.
    pub fn phones(&self) -> Vec<(PhoneId, Label)> {
        let named = self.phones.names.iter();
        let mut phones: Vec<_> = named
            .filter(|(phone, (at, _))| !self.is_phone_removed(**phone) && self.has_namer(at))
            .map(|(phone, (_, name))| (*phone, name.clone()))
            .collect();
        phones.sort_by(|(a, a_name), (b, b_name)| (a_name, a).cmp(&(b_name, b)));
        phones
    }

    /// The same with the time when each got its name.
    pub fn phones_since(&self) -> Vec<(PhoneId, Label, u64)> {
        let phones = self.phones().into_iter();
        let since = |(id, name)| {
            let ((at, ..), _) = self.phones.names.get(&id)?;
            Some((id, name, at.millis))
        };
        phones.filter_map(since).collect()
    }

    pub fn is_phone_removed(&self, phone: PhoneId) -> bool {
        self.phones.removed.contains(&phone)
    }

    /// Names a phone, or removes it with `None`. Fails if a removed one should
    /// get a name.
    pub fn set_phone(
        &mut self,
        phone: PhoneId,
        name: Option<Label>,
        now: u64,
    ) -> Result<(), EngineError> {
        let is_removed = self.is_phone_removed(phone);
        let known = self.phones.names.get(&phone);
        match &name {
            Some(_) if is_removed => return Err(EngineError::PhoneRemoved),
            None if is_removed => return Ok(()),
            Some(name) if known.is_some_and(|(at, n)| n == name && self.has_namer(at)) => {
                return Ok(());
            }
            _ => {}
        }
        let replaced = known.map(|((at, ..), _)| *at);
        self.record_over(replaced, Event::Phone { phone, name }, now)?;
        Ok(())
    }

    /// Records the hash of a code that lets a phone in on `machine`.
    pub fn give_pass(
        &mut self,
        phone: PhoneId,
        machine: MachineId,
        hash: [u8; 32],
        now: u64,
    ) -> Result<(), EngineError> {
        if self.is_phone_removed(phone) {
            return Err(EngineError::PhoneRemoved);
        }
        self.require_own_member(machine)?;
        let event = Event::PhonePass {
            phone,
            machine,
            hash,
            pairs: false,
        };
        self.record(event, now)?;
        Ok(())
    }

    /// Whether nobody replaced this pass. Each machine that gives passes to a
    /// phone means only the last one for the same place.
    pub fn is_newest_pass(&self, hash: &[u8; 32]) -> bool {
        let Some(pass) = self.phones.passes.get(hash) else {
            return false;
        };
        let place = |pass: &Pass| {
            let (_, giver, _) = pass.at;
            (giver, pass.machine, pass.known.phone)
        };
        let mut all = self.phones.passes.values();
        !all.any(|other| place(other) == place(pass) && other.at > pass.at)
    }

    /// The hash of a pass that begins like this, which is as good as a name.
    pub fn pass_like(&self, beginning: [u8; 16]) -> Option<[u8; 32]> {
        let mut first = [0; 32];
        first[..16].copy_from_slice(&beginning);
        let (hash, _) = self.phones.passes.range(first..).next()?;
        (hash[..16] == beginning).then_some(*hash)
    }

    /// Whether a pass that this machine gave is still good on `machine`, as far
    /// as can be seen from here, and since when.
    pub fn given_pass(&self, hash: &[u8; 32], phone: PhoneId, machine: MachineId) -> Option<u64> {
        let pass = self.phones.passes.get(hash)?;
        let (_, giver, _) = pass.at;
        let is_good = giver == self.id()
            && pass.machine == machine
            && pass.known.phone == phone
            && !self.is_phone_removed(phone)
            && !self.is_doubtful(phone, pass.known.at)
            && self.is_newest_pass(hash);
        is_good.then_some(pass.known.since)
    }

    /// The pass for this machine with this hash, unless its phone was removed.
    /// Nor does it count once the machine that gave it was removed: whoever stole
    /// that one could have made some for later.
    pub fn find_pass(&self, hash: &[u8; 32]) -> Option<KnownPass> {
        let pass = self.phones.passes.get(hash)?;
        let (_, giver, _) = pass.at;
        let counts = pass.machine == self.id()
            && self.is_own_member(self.id())
            && self.is_own_member(giver)
            && !self.is_phone_removed(pass.known.phone)
            && !self.is_doubtful(pass.known.phone, pass.known.at);
        counts.then(|| pass.known.clone())
    }

    /// Whether what a phone was given at this time could go back to a machine that
    /// was removed. A phone that got into one page with a pass of that machine gets
    /// passes for the others there, from machines that suspect nothing.
    pub fn is_doubtful(&self, phone: PhoneId, at: Timestamp) -> bool {
        let mut passes = self.phones.passes.values().map(|pass| &pass.known);
        passes.any(|pass| {
            let removed = self.members.removed_at(pass.by);
            pass.phone == phone && removed.is_some_and(|removed| at <= removed)
        })
    }

    /// Whether this machine named a phone that a machine let in which was removed. No other
    /// one can take that name out of the list.
    pub fn named_doubtful(&self, phone: PhoneId) -> bool {
        let named = self.phones.names.get(&phone);
        let mut passes = self.phones.passes.values().map(|pass| &pass.known);
        named.is_some_and(|((_, by, _), _)| *by == self.id())
            && passes.any(|pass| pass.phone == phone && self.members.removed_at(pass.by).is_some())
    }

    /// Whether this machine gave the phone a pass after a machine was removed that
    /// had let it in, before it heard of that.
    pub fn gave_unaware(&self, phone: PhoneId) -> bool {
        let own = self.id();
        let mut passes = self.phones.passes.values().map(|pass| &pass.known);
        passes
            .any(|pass| pass.phone == phone && pass.by == own && !self.is_doubtful(phone, pass.at))
    }
}
