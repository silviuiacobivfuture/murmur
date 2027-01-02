//! Pages of a few known entries, such as those of one agent, without going through all
//! that lie between them.

use murmur_core::{MachineId, Timestamp};
use redb::{ReadableDatabase, ReadableTable};

use crate::{
    Shown, StoreError,
    store::{LOG, LogKey, Store},
    timeline::MOVED,
};

/// An entry and its place in this machine's history.
pub type Place = (Timestamp, MachineId, u64);

impl Store {
    /// Where entries are in the history, newest first. Each is named by author and
    /// sequence, with the time that it was signed with. Only one without that is read.
    pub fn places(
        &self,
        entries: impl IntoIterator<Item = (MachineId, u64, Option<Timestamp>)>,
    ) -> Result<Vec<Place>, StoreError> {
        self.held.with(|database| {
            let transaction = database.begin_read()?;
            let moved = transaction.open_table(MOVED)?;
            let log = transaction.open_table(LOG)?;
            let mut places = Vec::new();
            for (author, sequence, signed) in entries {
                let key: LogKey = (author.0, sequence);
                let at = match (moved.get(key)?, signed) {
                    (Some(time), _) => {
                        let (millis, counter) = time.value();
                        Timestamp { millis, counter }
                    }
                    (None, Some(signed)) => signed,
                    (None, None) => match log.get(key)? {
                        Some(sealed) => self.read(key, sealed.value())?.entry.timestamp,
                        None => continue,
                    },
                };
                places.push((at, author, sequence));
            }
            places.sort_unstable_by(|one, other| other.cmp(one));
            Ok(places)
        })
    }

    /// Reads the entries at these places, in the same order. Those without a body are
    /// left out.
    pub fn shown_at(&self, places: &[Place]) -> Result<Vec<Shown>, StoreError> {
        self.held.with(|database| {
            let log = database.begin_read()?.open_table(LOG)?;
            let mut shown = Vec::with_capacity(places.len());
            for (at, author, sequence) in places {
                let key = (author.0, *sequence);
                let Some(sealed) = log.get(key)? else {
                    continue;
                };
                let entry = self.read(key, sealed.value())?.entry;
                if !entry.is_short() {
                    shown.push(Shown { entry, at: *at });
                }
            }
            Ok(shown)
        })
    }
}
