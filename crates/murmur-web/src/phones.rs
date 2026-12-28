//! Paired phones. Each holds a random token; only its hash is kept here.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use murmur_core::Label;
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, watch};

use crate::{
    WebError,
    codes::{hash, random_hex, unix_millis},
};

const MAX_PHONES: usize = 16;
/// A phone that loses its connection leaves a stream behind for a while, so
/// the oldest one gives way instead of a new one being refused.
const MAX_STREAMS: usize = 4;

/// What is stored about a paired phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    pub name: Label,
    pub token_hash: [u8; 32],
    /// Unix milliseconds.
    pub paired: u64,
}

/// Keeps the list of phones across restarts. The daemon implements it. Calls
/// may block, and errors are shown to the Human as the reason.
pub trait PhoneStore: Send + Sync {
    fn load(&self) -> Result<Vec<Phone>, String>;
    /// Replaces the whole list.
    fn save(&self, phones: &[Phone]) -> Result<(), String>;
    /// A device got to the page that was not seen since it was turned on.
    fn visited(&self) {}
}

struct Entry {
    phone: Phone,
    /// Dropping this ends everything the phone has open.
    alive: watch::Sender<()>,
    streams: VecDeque<oneshot::Sender<()>>,
}

/// A request from a paired phone. `revoked` closes when the phone is revoked.
pub(crate) struct Paired {
    pub name: Label,
    pub revoked: watch::Receiver<()>,
}

/// The paired phones. It works whether or not the page is turned on.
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
        let phones = store.load().map_err(WebError::Store)?;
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
        let _saving = lock(&self.saving);
        {
            let mut entries = self.entries();
            let before = entries.len();
            entries.retain(|entry| entry.phone.name != *name);
            if entries.len() == before {
                return Err(WebError::UnknownPhone(name.clone()));
            }
        }
        self.store.save(&self.list()).map_err(WebError::Store)
    }

    /// Adds a phone and returns its token. The name gets a number if it is
    /// already taken. Blocks while saving.
    pub(crate) fn add(&self, wanted: &Label) -> Result<(Label, String), WebError> {
        let _saving = lock(&self.saving);
        let mut phones = self.list();
        if phones.len() >= MAX_PHONES {
            return Err(WebError::TooManyPhones);
        }
        let name = free_name(wanted, &phones)?;
        let token = random_hex::<32>()?;
        let phone = Phone {
            name: name.clone(),
            token_hash: *hash(&token).as_bytes(),
            paired: unix_millis(SystemTime::now()),
        };
        phones.push(phone.clone());
        self.store.save(&phones).map_err(WebError::Store)?;
        self.entries().push(Entry::new(phone));
        Ok((name, token))
    }

    /// Takes over phones that were paired with this machine in another session.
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
            phone.name = free_name(&phone.name, &phones)?;
            phones.push(phone.clone());
            new.push(Entry::new(phone));
        }
        self.store.save(&phones).map_err(WebError::Store)?;
        self.entries().extend(new);
        Ok(())
    }

    /// Compares against every phone in constant time.
    pub(crate) fn authenticate(&self, token: &str) -> Option<Paired> {
        let given = hash(token);
        let mut found = None;
        for entry in self.entries().iter() {
            if given == blake3::Hash::from_bytes(entry.phone.token_hash) {
                found = Some(Paired {
                    name: entry.phone.name.clone(),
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
            alive: watch::Sender::new(()),
            streams: VecDeque::new(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn free_name(wanted: &Label, phones: &[Phone]) -> Result<Label, WebError> {
    let taken = |name: &Label| phones.iter().any(|phone| phone.name == *name);
    if !taken(wanted) {
        return Ok(wanted.clone());
    }
    // Leaves room for the number within a label's 63 characters.
    let stem: String = wanted.as_str().chars().take(59).collect();
    (2..=MAX_PHONES + 1)
        .filter_map(|n| format!("{}-{n}", stem.trim_end_matches('-')).parse().ok())
        .find(|name| !taken(name))
        .ok_or(WebError::TooManyPhones)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Memory {
        saved: Arc<Mutex<Vec<Phone>>>,
        broken: bool,
    }

    impl PhoneStore for Memory {
        fn load(&self) -> Result<Vec<Phone>, String> {
            Ok(lock(&self.saved).clone())
        }
        fn save(&self, phones: &[Phone]) -> Result<(), String> {
            if self.broken {
                return Err("the disk is full".into());
            }
            *lock(&self.saved) = phones.to_vec();
            Ok(())
        }
    }

    fn label(text: &str) -> Label {
        text.parse().unwrap()
    }

    #[test]
    fn tokens_survive_a_restart_but_are_stored_only_as_hashes() {
        let saved = Arc::new(Mutex::new(Vec::new()));
        let store = || {
            Box::new(Memory {
                saved: saved.clone(),
                broken: false,
            })
        };
        let (_, token) = Phones::open(store()).unwrap().add(&label("pixel")).unwrap();
        assert!(
            !serde_json::to_string(&*lock(&saved))
                .unwrap()
                .contains(&token)
        );

        let phones = Phones::open(store()).unwrap();
        let paired = phones.authenticate(&token).unwrap();
        assert_eq!(paired.name, label("pixel"));
        phones.revoke(&label("pixel")).unwrap();
        assert!(paired.revoked.has_changed().is_err());
        assert!(phones.authenticate(&token).is_none());
        assert!(lock(&saved).is_empty());
        assert!(phones.revoke(&label("pixel")).is_err());
    }

    #[test]
    fn phones_of_another_session_keep_their_cookies() {
        let [old, new] = [(); 2].map(|()| Phones::open(Box::<Memory>::default()).unwrap());
        let (_, first) = old.add(&label("pixel")).unwrap();
        let (_, second) = new.add(&label("pixel")).unwrap();
        for _ in 0..2 {
            new.adopt(old.list()).unwrap();
            let named = |token: &str| new.authenticate(token).unwrap().name;
            assert_eq!(named(&first), label("pixel-2"));
            assert_eq!(named(&second), label("pixel"));
            assert_eq!(new.list().len(), 2);
        }
    }

    #[test]
    fn names_stay_unique_and_the_number_of_phones_is_limited() {
        let phones = Phones::open(Box::<Memory>::default()).unwrap();
        let long = label(&"a".repeat(63));
        for _ in 0..MAX_PHONES {
            phones.add(&long).unwrap();
        }
        let mut names: Vec<_> = phones.list().into_iter().map(|p| p.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), MAX_PHONES);
        assert_eq!(phones.add(&long), Err(WebError::TooManyPhones));
    }

    #[test]
    fn a_phone_that_cannot_be_saved_is_not_paired() {
        let phones = Phones::open(Box::new(Memory {
            broken: true,
            ..Memory::default()
        }))
        .unwrap();
        assert!(matches!(
            phones.add(&label("pixel")),
            Err(WebError::Store(_))
        ));
        assert!(phones.list().is_empty());
    }

    #[test]
    fn the_oldest_stream_gives_way() {
        let phones = Phones::open(Box::<Memory>::default()).unwrap();
        let (name, _) = phones.add(&label("pixel")).unwrap();
        let mut open: Vec<_> = (0..=MAX_STREAMS)
            .map(|_| phones.open_stream(&name).unwrap())
            .collect();
        use tokio::sync::oneshot::error::TryRecvError::{Closed, Empty};
        assert_eq!(open[0].try_recv(), Err(Closed));
        assert_eq!(open[1].try_recv(), Err(Empty));
    }
}
