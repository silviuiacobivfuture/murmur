//! The records of all own machines in one list, newest first. It is put together from
//! pages of each machine, and never shows a time for which a part is still missing.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_proto::{Failure, LogRecord, MachineLog};

/// Of each machine for one page.
pub const PAGE: usize = 100;

/// The machine and the number of the record there. An old record has no number, so its time
/// is a part of it.
pub type Key = (Label, u64, u64);

#[derive(Debug, Clone)]
pub struct Entry {
    pub key: Key,
    pub machine: Label,
    pub record: LogRecord,
    /// By the clock here.
    pub at: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    First,
    Older,
}

#[derive(Default)]
pub struct List {
    known: BTreeMap<Key, Entry>,
    /// Those that came while somebody reads.
    held: BTreeMap<Key, Entry>,
    /// What is shown, newest first.
    shown: Vec<Entry>,
    /// Each machine that was asked, and why it did not answer.
    pub machines: Vec<(Label, Option<Failure>)>,
    /// Before it, something can be missing.
    pub horizon: u64,
    pub is_end: bool,
    pub is_loaded: bool,
    pub busy: Option<Kind>,
    pub failure: Option<Failure>,
    /// More is new than one page.
    pub is_behind: bool,
    /// The one that is open.
    pub chosen: Option<Key>,
}

/// What to do after new records came.
#[derive(Debug, PartialEq, Eq)]
pub enum News {
    Taken,
    /// Too much is new, or a machine is here again: all has to be read again.
    Again,
}

fn entries(answer: Vec<MachineLog>) -> impl Iterator<Item = Entry> {
    answer.into_iter().flat_map(|one| {
        let MachineLog {
            machine,
            records,
            ahead,
            ..
        } = one;
        records.into_iter().map(move |record| {
            let old = if record.number == 0 { record.at } else { 0 };
            Entry {
                key: (machine.clone(), record.number, old),
                machine: machine.clone(),
                at: record.at.saturating_add_signed(-ahead),
                record,
            }
        })
    })
}

/// A machine that gave a full page has more before its oldest record.
fn horizon(answer: &[MachineLog]) -> u64 {
    let full = answer.iter().filter(|one| one.records.len() >= PAGE);
    let oldest = full.filter_map(|one| {
        let first = one.records.first()?;
        Some(first.at.saturating_add_signed(-one.ahead))
    });
    oldest.max().unwrap_or(0)
}

fn states(answer: &[MachineLog]) -> Vec<(Label, Option<Failure>)> {
    let state = |one: &MachineLog| (one.machine.clone(), one.why.clone());
    answer.iter().map(state).collect()
}

impl List {
    pub fn shown(&self) -> &[Entry] {
        &self.shown
    }

    pub fn held(&self) -> usize {
        self.held.len()
    }

    /// One page, which ends at `until` if it is an older one.
    pub fn take(&mut self, answer: Vec<MachineLog>, until: Option<u64>) {
        let new = horizon(&answer);
        self.machines = states(&answer);
        self.horizon = match until {
            // Very many in one moment: go on before it, or this would never end.
            Some(until) if new >= until && new > 0 => until.saturating_sub(1),
            _ => new,
        };
        self.is_end = new == 0;
        self.is_loaded = true;
        self.known
            .extend(entries(answer).map(|one| (one.key.clone(), one)));
        self.sort();
    }

    /// What is new since the last look. While somebody reads, nothing moves.
    pub fn follow(&mut self, answer: Vec<MachineLog>, is_reading: bool) -> News {
        let was_away = |name: &Label| {
            let mut all = self.machines.iter();
            all.any(|(known, why)| known == name && why.is_some())
        };
        let is_back = answer
            .iter()
            .any(|one| one.why.is_none() && was_away(&one.machine));
        let is_more = horizon(&answer) > 0;
        if (is_back || is_more) && !is_reading {
            return News::Again;
        }
        if !is_back {
            self.machines = states(&answer);
        }
        if is_more {
            self.is_behind = true;
            return News::Taken;
        }
        for one in entries(answer) {
            match is_reading && !self.known.contains_key(&one.key) {
                true => self.held.insert(one.key.clone(), one),
                false => self.known.insert(one.key.clone(), one),
            };
        }
        self.sort();
        News::Taken
    }

    pub fn show_held(&mut self) {
        self.known.append(&mut self.held);
        self.chosen = None;
        self.sort();
    }

    fn sort(&mut self) {
        let seen = self.known.values().filter(|one| one.at >= self.horizon);
        self.shown = seen.cloned().collect();
        self.shown.sort_by(|one, other| {
            let by_time = other.at.cmp(&one.at);
            by_time
                .then_with(|| one.machine.cmp(&other.machine))
                .then_with(|| other.record.number.cmp(&one.record.number))
        });
    }
}

#[cfg(test)]
mod tests;
