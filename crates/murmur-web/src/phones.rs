//! Devices that are signed in. Each holds a random token; only its hash is kept here.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use murmur_core::Label;
use murmur_proto::{PhoneId, SIGNED_IN_MILLIS};
use tokio::sync::{oneshot, watch};

use crate::{
    WebError,
    codes::{hash, random_hex, unix_millis},
    device::{Given, Phone, PhoneStore},
    signature::{PhoneKey, hash_of_body},
};

const MAX_PHONES: usize = 64;
/// When a device was used is not written down more often than this.
const USED_MILLIS: u64 = 60 * 60 * 1000;
/// A phone that loses its connection leaves a stream behind for a while, so
/// the oldest one gives way instead of a new one being refused.
const MAX_STREAMS: usize = 4;

struct Entry {
    phone: Phone,
    /// When it was used is newer here than in what was saved.
    is_new: bool,
    /// Dropping this ends everything the phone has open.
    alive: watch::Sender<()>,
    streams: VecDeque<oneshot::Sender<()>>,
}

/// A request from a signed-in phone. `revoked` closes when the phone is revoked.
pub(crate) struct Paired {
    pub name: Label,
    pub id: Option<PhoneId>,
    pub key: Option<PhoneKey>,
    /// What the phone signed: the hash that the body of its request must have.
    pub body: Option<[u8; 32]>,
    pub revoked: watch::Receiver<()>,
    token_hash: [u8; 32],
}

impl Paired {
    /// Refuses a body that is not the one that the phone signed.
    pub fn vouch(&self, body: &[u8]) -> Result<(), WebError> {
        self.body
            .map_or(Ok(()), |_| self.vouch_hash(&hash_of_body(body)))
    }

    /// As `vouch`, with the SHA-256 of the body.
    pub fn vouch_hash(&self, body: &[u8; 32]) -> Result<(), WebError> {
        match self.body {
            Some(signed) if signed != *body => Err(WebError::Unsigned),
            _ => Ok(()),
        }
    }
}

/// The signed-in phones. It works whether or not the page is turned on.
pub struct Phones {
    store: Box<dyn PhoneStore>,
    entries: Mutex<Vec<Entry>>,
    /// Held while saving, so that lists are written in the order they were made
    /// without making requests wait for the disk.
    saving: Mutex<()>,
}

impl Phones {
    /// Blocks while the list is read.
    pub fn open(store: Box<dyn PhoneStore>) -> Result<Arc<Self>, WebError> {
        let mut phones = store.load().map_err(WebError::Store)?;
        let now = unix_millis(SystemTime::now());
        for phone in phones.iter_mut().filter(|phone| phone.used == 0) {
            phone.used = now;
        }
        Ok(Arc::new(Self {
            store,
            entries: Mutex::new(phones.into_iter().map(Entry::new).collect()),
            saving: Mutex::new(()),
        }))
    }

    pub(crate) fn visited(&self) {
        self.store.visited();
    }

    pub fn list(&self) -> Vec<Phone> {
        self.entries()
            .iter()
            .map(|entry| entry.phone.clone())
            .collect()
    }

    /// Ends the phone's access and its open streams at once, then blocks while
    /// the change is saved. If saving fails the phone stays locked out until
    /// the daemon restarts, so the error must be shown.
    pub fn revoke(&self, name: &Label) -> Result<(), WebError> {
        match self.shut_out(|phone| phone.name == *name)? {
            true => Ok(()),
            false => Err(WebError::UnknownPhone(name.clone())),
        }
    }

    /// As `revoke`, for all phones that `is_out` finds. Returns whether there
    /// were any.
    pub fn shut_out(&self, is_out: impl Fn(&Phone) -> bool) -> Result<bool, WebError> {
        let _saving = lock(&self.saving);
        {
            let mut entries = self.entries();
            let before = entries.len();
            entries.retain(|entry| !is_out(&entry.phone));
            if entries.len() == before {
                return Ok(false);
            }
        }
        self.store.save(&self.list()).map_err(WebError::Store)?;
        Ok(true)
    }

    /// Adds a phone and returns its token. The name gets a number if it is
    /// already taken, here or among `others`. Blocks while saving.
    pub(crate) fn add(
        &self,
        wanted: &Label,
        others: &[Label],
    ) -> Result<(PhoneId, Label, String), WebError> {
        let _saving = lock(&self.saving);
        let phones = self.list();
        let names = phones.iter().map(|phone| &phone.name).chain(others);
        let name = free_name(wanted, &names.collect::<Vec<_>>())?;
        let id = random_id()?;
        let token = self.enter(phones, name.clone(), id, None)?;
        Ok((id, name, token))
    }

    /// Lets in a phone that another machine knows by this name, and returns its
    /// token here. An earlier one ends, since the phone does not have it any more.
    pub(crate) fn let_in(
        &self,
        id: PhoneId,
        name: Label,
        given: Given,
    ) -> Result<String, WebError> {
        let _saving = lock(&self.saving);
        let mut phones = self.list();
        let is_it = |phone: &Phone| phone.id == Some(id);
        // Or whoever got hold of a pass could take the place of a phone that signs.
        if phones
            .iter()
            .any(|phone| is_it(phone) && phone.key.is_some())
        {
            return Err(WebError::Unsigned);
        }
        phones.retain(|phone| !is_it(phone));
        self.enter(phones, name, id, Some(given))
    }

    /// For use while saving. `phones` are those that stay.
    fn enter(
        &self,
        mut phones: Vec<Phone>,
        name: Label,
        id: PhoneId,
        given: Option<Given>,
    ) -> Result<String, WebError> {
        if phones.len() >= MAX_PHONES {
            return Err(WebError::TooManyPhones);
        }
        let token = random_hex::<32>()?;
        let now = unix_millis(SystemTime::now());
        let phone = Phone {
            name,
            token_hash: *hash(&token).as_bytes(),
            paired: now,
            id: Some(id),
            given,
            key: None,
            used: now,
        };
        phones.push(phone.clone());
        self.store.save(&phones).map_err(WebError::Store)?;
        let mut entries = self.entries();
        entries.retain(|entry| entry.phone.id != Some(id));
        entries.push(Entry::new(phone));
        Ok(token)
    }

    /// Gives the phones an ID that have none, or renames those with an ID. Does
    /// nothing if nothing is new. Blocks while saving.
    fn amend(&self, change: impl Fn(&mut Phone) -> Result<(), WebError>) -> Result<(), WebError> {
        let _saving = lock(&self.saving);
        let before = self.list();
        let mut phones = before.clone();
        phones.iter_mut().try_for_each(change)?;
        if phones == before {
            return Ok(());
        }
        self.store.save(&phones).map_err(WebError::Store)?;
        for entry in self.entries().iter_mut() {
            let mut phones = phones.iter();
            let same = phones.find(|phone| phone.token_hash == entry.phone.token_hash);
            let used = entry.phone.used;
            entry.phone = same.unwrap_or(&entry.phone).clone();
            entry.phone.used = used;
        }
        Ok(())
    }

    /// Phones that an older version let in get an ID, and keep their cookie.
    pub fn identify(&self) -> Result<(), WebError> {
        self.amend(|phone| {
            if phone.id.is_none() {
                phone.id = Some(random_id()?);
            }
            Ok(())
        })
    }

    /// Signs out those that were not here for 30 days, and writes down when the others
    /// were. Blocks while saving.
    pub fn tidy(&self) -> Result<(), WebError> {
        let _saving = lock(&self.saving);
        let now = unix_millis(SystemTime::now());
        {
            let mut entries = self.entries();
            let before = entries.len();
            entries.retain(|entry| !is_forgotten(&entry.phone, now));
            if entries.len() == before && !entries.iter().any(|entry| entry.is_new) {
                return Ok(());
            }
            entries.iter_mut().for_each(|entry| entry.is_new = false);
        }
        self.store.save(&self.list()).map_err(WebError::Store)
    }

    pub(crate) fn rename(&self, id: PhoneId, name: &Label) -> Result<(), WebError> {
        self.amend(|phone| {
            if phone.id == Some(id) {
                phone.name = name.clone();
            }
            Ok(())
        })
    }

    /// Ends the live streams that were opened without it. Blocks while saving. Of
    /// two at once, only the first gets its key.
    pub(crate) fn set_key(&self, paired: &Paired, key: PhoneKey) -> Result<(), WebError> {
        self.amend(|phone| {
            if phone.token_hash != paired.token_hash {
                return Ok(());
            }
            match phone.key.replace(key) {
                Some(known) if known != key => Err(WebError::KeyKnown),
                _ => Ok(()),
            }
        })?;
        // Whoever copied the cookie could still be listening.
        for entry in self.entries().iter_mut() {
            if entry.phone.token_hash == paired.token_hash {
                entry.streams.clear();
            }
        }
        Ok(())
    }

    /// Adopts phones that signed in on this machine in another room.
    /// Their cookies keep working. Blocks while saving.
    pub fn adopt(&self, others: Vec<Phone>) -> Result<(), WebError> {
        let _saving = lock(&self.saving);
        let mut phones = self.list();
        let mut new = Vec::new();
        for mut phone in others {
            if phones.iter().any(|p| p.token_hash == phone.token_hash) {
                continue;
            }
            if phones.len() >= MAX_PHONES {
                return Err(WebError::TooManyPhones);
            }
            let names: Vec<_> = phones.iter().map(|phone| &phone.name).collect();
            phone.name = free_name(&phone.name, &names)?;
            phones.push(phone.clone());
            new.push(Entry::new(phone));
        }
        self.store.save(&phones).map_err(WebError::Store)?;
        self.entries().extend(new);
        Ok(())
    }

    /// Whose cookie this is. That is not enough for a phone with a key, see
    /// `Signatures::admit`. Compares against every phone in constant time.
    pub(crate) fn authenticate(&self, token: &str) -> Option<Paired> {
        let given = hash(token);
        let now = unix_millis(SystemTime::now());
        let mut found = None;
        for entry in self.entries().iter_mut() {
            if given == blake3::Hash::from_bytes(entry.phone.token_hash)
                && !is_forgotten(&entry.phone, now)
            {
                if now.saturating_sub(entry.phone.used) >= USED_MILLIS {
                    entry.phone.used = now;
                    entry.is_new = true;
                }
                found = Some(Paired {
                    name: entry.phone.name.clone(),
                    id: entry.phone.id,
                    key: entry.phone.key,
                    body: None,
                    token_hash: entry.phone.token_hash,
                    revoked: entry.alive.subscribe(),
                });
            }
        }
        found
    }

    /// Registers a live stream. The result closes when a newer one replaces it.
    pub(crate) fn open_stream(&self, name: &Label) -> Option<oneshot::Receiver<()>> {
        let mut entries = self.entries();
        let entry = entries.iter_mut().find(|e| e.phone.name == *name)?;
        entry.streams.retain(|stream| !stream.is_closed());
        if entry.streams.len() >= MAX_STREAMS {
            entry.streams.pop_front();
        }
        let (open, replaced) = oneshot::channel();
        entry.streams.push_back(open);
        Some(replaced)
    }

    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        lock(&self.entries)
    }
}

impl Entry {
    fn new(phone: Phone) -> Self {
        Self {
            phone,
            is_new: false,
            alive: watch::Sender::new(()),
            streams: VecDeque::new(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_forgotten(phone: &Phone, now: u64) -> bool {
    now >= phone.used.saturating_add(SIGNED_IN_MILLIS)
}

fn random_id() -> Result<PhoneId, WebError> {
    let mut id = [0; 16];
    getrandom::fill(&mut id).map_err(|error| WebError::Io(error.to_string()))?;
    Ok(PhoneId(id))
}

fn free_name(wanted: &Label, names: &[&Label]) -> Result<Label, WebError> {
    let taken = |name: &Label| names.contains(&name);
    if !taken(wanted) {
        return Ok(wanted.clone());
    }
    // Leaves room for the number within a label's 63 characters.
    let stem: String = wanted.as_str().chars().take(59).collect();
    (2..=names.len() + 2)
        .filter_map(|n| format!("{}-{n}", stem.trim_end_matches('-')).parse().ok())
        .find(|name| !taken(name))
        .ok_or(WebError::TooManyPhones)
}

#[cfg(test)]
#[path = "phones_tests.rs"]
mod tests;
