//! The order in which this machine shows entries.
//!
//! Each entry has a time of its own here, so a page can end anywhere and the
//! next one continues exactly after it. It is the signed time unless that is
//! taken, in which case it is the next free one, or impossibly late.

use murmur_core::{Clock, Timestamp};
use redb::{ReadableTable, Table, TableDefinition, WriteTransaction};

use crate::{StoreError, store::LogKey};

type TimeKey = (u64, u32);

pub(crate) const TIMELINE: TableDefinition<TimeKey, LogKey> = TableDefinition::new("timeline");
/// The times of entries that are not shown at their signed time.
pub(crate) const MOVED: TableDefinition<LogKey, TimeKey> = TableDefinition::new("moved");
/// Free times are searched one by one this far, which keeps entries of one
/// machine in order. Only a hostile machine gives so many the same time.
const SEARCH: usize = 1024;

pub(crate) struct Timeline<'t> {
    times: Table<'t, TimeKey, LogKey>,
    moved: Table<'t, LogKey, TimeKey>,
}

impl<'t> Timeline<'t> {
    pub(crate) fn open(transaction: &'t WriteTransaction) -> Result<Self, StoreError> {
        Ok(Self {
            times: transaction.open_table(TIMELINE)?,
            moved: transaction.open_table(MOVED)?,
        })
    }

    /// Places an entry at its signed time or soon after. One that is too far
    /// ahead of `present` is placed there.
    pub(crate) fn place(
        &mut self,
        key: LogKey,
        signed: Timestamp,
        present: u64,
    ) -> Result<(), StoreError> {
        let wanted = if signed.millis > latest_from(present) {
            (present, 0)
        } else {
            (signed.millis, signed.counter)
        };
        let time = self.free_from(wanted)?;
        self.times.insert(time, key)?;
        if time != (signed.millis, signed.counter) {
            self.moved.insert(key, time)?;
        }
        Ok(())
    }

    /// Takes an entry out of the history.
    pub(crate) fn remove(&mut self, key: LogKey, signed: Timestamp) -> Result<(), StoreError> {
        let time = match self.moved.remove(key)? {
            Some(time) => time.value(),
            None => (signed.millis, signed.counter),
        };
        let is_there = self
            .times
            .get(time)?
            .is_some_and(|held| held.value() == key);
        if is_there {
            self.times.remove(time)?;
        }
        Ok(())
    }

    /// Moves entries that are too far ahead back to `present`, in the same
    /// order. They were stored while this machine's own clock was ahead.
    pub(crate) fn pull_back(&mut self, present: u64) -> Result<(), StoreError> {
        let late: Vec<(TimeKey, LogKey)> = self
            .times
            .range((present, u32::MAX)..)?
            .map(|row| row.map(|(time, key)| (time.value(), key.value())))
            .collect::<Result<_, _>>()?;
        if late
            .last()
            .is_none_or(|(time, _)| time.0 <= latest_from(present))
        {
            return Ok(());
        }
        let mut next = match self.times.range(..(present, u32::MAX))?.next_back() {
            Some(row) => after(row?.0.value()).max((present, 0)),
            None => (present, 0),
        };
        for (time, key) in late {
            self.times.remove(time)?;
            self.times.insert(next, key)?;
            self.moved.insert(key, next)?;
            next = after(next);
        }
        Ok(())
    }

    fn free_from(&self, wanted: TimeKey) -> Result<TimeKey, StoreError> {
        let mut free = wanted;
        for row in self.times.range(wanted..)?.take(SEARCH) {
            if row?.0.value() != free {
                return Ok(free);
            }
            free = after(free);
        }
        // Either past everything, or in a crowd that is skipped as a whole.
        while self.times.get(free)?.is_some() {
            free = match self.times.range(free..=(free.0, u32::MAX))?.next_back() {
                Some(row) => after(row?.0.value()),
                None => free,
            };
        }
        Ok(free)
    }
}

fn latest_from(present: u64) -> u64 {
    present.saturating_add(Clock::MAX_SKEW_MILLIS)
}

fn after((millis, counter): TimeKey) -> TimeKey {
    match counter.checked_add(1) {
        Some(counter) => (millis, counter),
        None => (millis.saturating_add(1), 0),
    }
}

pub(crate) fn shown_at(
    moved: &impl ReadableTable<LogKey, TimeKey>,
    key: LogKey,
    signed: Timestamp,
) -> Result<Timestamp, StoreError> {
    let time = moved.get(key)?.map(|time| time.value());
    Ok(time.map_or(signed, |(millis, counter)| Timestamp { millis, counter }))
}
