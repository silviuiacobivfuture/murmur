//! Counts what is in use at once, in total and for each user of it.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex},
};

use crate::hub::lock;

pub(crate) struct Slots<K> {
    used: Mutex<HashMap<K, usize>>,
    /// At most this many for one key, and for all together.
    each: usize,
    total: usize,
}

/// One place, given back when dropped.
pub(crate) struct Slot<K: Eq + Hash> {
    slots: Arc<Slots<K>>,
    key: K,
}

impl<K: Eq + Hash + Copy> Slots<K> {
    pub(crate) fn new(each: usize, total: usize) -> Arc<Self> {
        Arc::new(Self {
            used: Mutex::default(),
            each,
            total,
        })
    }

    pub(crate) fn take(self: &Arc<Self>, key: K) -> Option<Slot<K>> {
        let mut used = lock(&self.used);
        let here = used.get(&key).copied().unwrap_or(0);
        if here >= self.each || used.values().sum::<usize>() >= self.total {
            return None;
        }
        used.insert(key, here + 1);
        let slots = self.clone();
        Some(Slot { slots, key })
    }

    pub(crate) fn in_use(&self) -> usize {
        lock(&self.used).values().sum()
    }
}

impl<K: Eq + Hash> Drop for Slot<K> {
    fn drop(&mut self) {
        let mut used = lock(&self.slots.used);
        if let Some(count) = used.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                used.remove(&self.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_limited_and_given_back() {
        let slots = Slots::new(2, 3);
        let mut taken: Vec<_> = (0..5).filter_map(|_| slots.take('a')).collect();
        assert_eq!(taken.len(), 2);
        taken.extend((0..5).filter_map(|_| slots.take('b')));
        assert_eq!((taken.len(), slots.in_use()), (3, 3));
        taken.clear();
        assert!(lock(&slots.used).is_empty());
        assert!(slots.take('b').is_some());
    }
}
