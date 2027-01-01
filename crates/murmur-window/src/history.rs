//! The part of the shared history that is loaded, kept in order and complete
//! from the newest item down to the oldest loaded one.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use murmur_core::Timestamp;
use murmur_proto::{EntryId, Failure, Item};

use crate::link::PAGE;

/// Bounds memory use.
const MAX_ITEMS: usize = 20_000;
/// Pages read again to update messages that are still on their way.
const REFRESH_PAGES: u8 = 4;

type Position = (Timestamp, EntryId);

#[derive(Default)]
pub struct History {
    items: BTreeMap<Position, Arc<Item>>,
    positions: HashMap<EntryId, Timestamp>,
    /// Changes with every update, so that lists know when to rebuild.
    pub version: u64,
    /// The first page has arrived.
    pub loaded: bool,
    /// There is nothing older.
    pub complete: bool,
    pub loading: bool,
    pub failure: Option<Failure>,
    /// The newest item before the update, down to which pages are still missing.
    gap: Option<Timestamp>,
    /// The oldest message whose state may still change.
    unsettled: Option<Timestamp>,
    refreshes: u8,
    /// Added or replaced, and not yet taken over by the lists.
    changed: Vec<Position>,
}

impl History {
    /// Adds a page. Returns where the next page must start if there would
    /// otherwise be a gap.
    pub fn absorb(&mut self, before: Option<Timestamp>, page: Vec<Item>) -> Option<Timestamp> {
        if before.is_none() {
            self.gap = self.items.keys().next_back().map(|(time, _)| *time);
            self.unsettled = self
                .items
                .iter()
                .find(|(_, item)| item.state.is_some_and(|state| !state.is_final()))
                .map(|((time, _), _)| *time);
            self.refreshes = REFRESH_PAGES;
        }
        self.loaded = true;
        self.loading = false;
        self.failure = None;
        let full = page.len() >= usize::from(PAGE);
        let oldest = page.iter().map(|item| item.timestamp).min();
        for item in page {
            self.insert(item);
        }
        if !full {
            self.complete = true;
            return None;
        }
        let oldest = oldest?;
        let missing = self.gap.is_some_and(|gap| oldest > gap);
        let refresh = self.refreshes > 0 && self.unsettled.is_some_and(|time| oldest > time);
        if refresh && !missing {
            self.refreshes -= 1;
        }
        // The same start again would never end.
        (before != Some(oldest) && (missing || refresh)).then_some(oldest)
    }

    fn insert(&mut self, item: Item) {
        let position = (item.timestamp, item.id);
        if self
            .items
            .get(&position)
            .is_some_and(|known| **known == item)
        {
            return;
        }
        self.positions.insert(item.id, item.timestamp);
        self.changed.push(position);
        self.items.insert(position, Arc::new(item));
        self.version += 1;
    }

    /// What was added or replaced since this was asked last.
    pub fn take_changed(&mut self) -> Vec<Arc<Item>> {
        let changed = std::mem::take(&mut self.changed);
        let items = changed.iter().filter_map(|place| self.items.get(place));
        items.cloned().collect()
    }

    pub fn get(&self, id: EntryId) -> Option<&Arc<Item>> {
        self.items.get(&(*self.positions.get(&id)?, id))
    }

    pub fn oldest(&self) -> Option<Timestamp> {
        self.items.keys().next().map(|(time, _)| *time)
    }

    pub fn oldest_first(&self) -> impl DoubleEndedIterator<Item = &Arc<Item>> {
        self.items.values()
    }

    pub fn is_full(&self) -> bool {
        self.items.len() >= MAX_ITEMS
    }

    pub fn has_older(&self) -> bool {
        self.loaded && !self.complete && !self.is_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::MachineId;
    use murmur_proto::{Delivery, Event};

    fn item(n: u64, state: Option<Delivery>) -> Item {
        Item {
            id: EntryId {
                author: MachineId([1; 32]),
                sequence: n,
            },
            machine: "desk".parse().unwrap(),
            timestamp: at(n),
            event: Event::ClipText(n.to_string()),
            state,
            reason: None,
            other_human: None,
            by_murmur: false,
            taken_back: false,
            by_guest: None,
        }
    }

    fn at(n: u64) -> Timestamp {
        Timestamp {
            millis: n,
            counter: 0,
        }
    }

    fn page(newest: u64) -> Vec<Item> {
        let first = newest.saturating_sub(u64::from(PAGE)) + 1;
        (first..=newest).rev().map(|n| item(n, None)).collect()
    }

    #[test]
    fn missed_pages_are_loaded_until_the_known_part_is_reached() {
        let mut history = History::default();
        assert_eq!(history.absorb(None, page(1000)), None);
        // 450 items arrived while disconnected.
        assert_eq!(history.absorb(None, page(1450)), Some(at(1251)));
        assert_eq!(history.absorb(Some(at(1251)), page(1250)), Some(at(1051)));
        assert_eq!(history.absorb(Some(at(1051)), page(1050)), None);
        let sequences: Vec<_> = history.oldest_first().map(|i| i.id.sequence).collect();
        assert_eq!(sequences, (801..=1450).collect::<Vec<_>>());
        assert!(history.has_older());
    }

    #[test]
    fn older_messages_in_transit_are_refreshed_within_a_limit() {
        let mut history = History::default();
        let mut first = page(5000);
        first[199].state = Some(Delivery::Queued);
        history.absorb(None, first);
        history.absorb(None, page(5100));
        let mut next = history.absorb(None, page(5100));
        let mut requests = 0;
        while let Some(time) = next {
            requests += 1;
            next = history.absorb(Some(time), page(time.millis - 1));
        }
        assert_eq!(requests, 1);
        assert_eq!(
            history
                .oldest_first()
                .find(|i| i.id.sequence == 4801)
                .unwrap()
                .state,
            None
        );
    }

    #[test]
    fn a_short_page_is_the_end_and_repeats_change_nothing() {
        let mut history = History::default();
        history.absorb(None, page(20));
        let version = history.version;
        assert!(history.complete && !history.has_older());
        history.absorb(None, page(20));
        assert_eq!(history.version, version);
    }

    #[test]
    fn endless_pages_with_one_timestamp_stop() {
        let mut history = History::default();
        history.absorb(None, page(200));
        let same: Vec<_> = (1000..1200)
            .map(|n| Item {
                timestamp: at(900),
                ..item(n, None)
            })
            .collect();
        assert_eq!(history.absorb(None, same.clone()), Some(at(900)));
        assert_eq!(history.absorb(Some(at(900)), same), None);
    }
}
