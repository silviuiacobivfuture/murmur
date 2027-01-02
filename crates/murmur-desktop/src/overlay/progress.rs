//! The files on their way: each of them, the whole set, how fast they are and how long it
//! still takes. Without drawing and without a clock of its own.

mod state;

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use murmur_proto::{Direction, Moving, Transfer, TransferSet};

pub(crate) use state::State;

use super::{
    numbers::{amount, size, time},
    press::FileId,
};
use crate::text::one_line;

/// What ends within this time shows no card.
pub(super) const PATIENCE: Duration = Duration::from_millis(700);
/// How long a good end stays.
pub(super) const LINGER: Duration = Duration::from_secs(3);
/// Without any news for this long, its end was lost. The daemon gives up before that.
const LOST: Duration = Duration::from_secs(150);
/// Speed is what arrived in this time.
const SPEED_OVER: Duration = Duration::from_secs(5);
/// Bounds memory and the height of the card.
const MAX_FILES: usize = 200;
const MAX_NAME: usize = 120;

#[derive(Debug, Clone)]
pub(crate) struct File {
    pub key: FileId,
    pub name: String,
    pub machine: String,
    pub sending: bool,
    pub done: u64,
    pub total: u64,
    pub state: State,
    set: Option<TransferSet>,
    changed: Instant,
}

impl File {
    pub fn part(&self) -> f32 {
        match self.total {
            0 => 1.0,
            total => self.done as f32 / total as f32,
        }
    }
}

/// The line over all files.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Whole {
    pub state: State,
    /// Such as "Receiving from laptop".
    pub title: String,
    /// Such as "4 of 12 files, 1.2 of 3.4 GB, 48 MB/s, 1 min left".
    pub detail: String,
    pub part: f32,
    /// Files of the set that did not begin yet.
    pub waiting: u32,
}

#[derive(Default)]
pub(crate) struct Progress {
    files: Vec<File>,
    /// Since when files move without a pause.
    begun: Option<Instant>,
    /// When the last one ended.
    ended: Option<Instant>,
    is_open: bool,
    /// How many bytes moved, and when.
    moved: VecDeque<(Instant, u64)>,
    /// Sets that the Human stopped. What comes next of them stops too.
    stopped: HashMap<(String, bool, u64), Instant>,
}

/// One set, or one file alone.
struct Group {
    done: u64,
    total: u64,
    files_done: u32,
    files: u32,
    waiting: u32,
}

impl Progress {
    /// Returns a file that has to stop, since the Human stopped its set. `quiet`: a fault
    /// opens no card.
    pub fn apply(
        &mut self,
        room: &str,
        transfer: &Transfer,
        quiet: bool,
        now: Instant,
    ) -> Option<FileId> {
        if transfer.what != Moving::File {
            return None;
        }
        self.expire(now);
        let key = FileId {
            room: room.to_owned(),
            id: transfer.id,
        };
        let sending = transfer.direction == Direction::Sending;
        let done = transfer.done.min(transfer.total);
        let state = state::of(transfer);
        let known = self.files.iter_mut().find(|file| file.key == key);
        let before = known.as_ref().map_or(done, |file| file.done);
        if done > before {
            self.moved.push_back((now, done - before));
        }
        let is_moving = state == State::Moving;
        let fails = matches!(state, State::Failed { .. });
        let file = File {
            key: key.clone(),
            name: one_line(&transfer.name, MAX_NAME),
            machine: transfer.machine.to_string(),
            sending,
            done,
            total: transfer.total,
            state,
            set: transfer.set.as_deref().copied(),
            changed: now,
        };
        match known {
            Some(known) => *known = file,
            // The rest of one that failed comes as a new transfer.
            None => {
                let is_same = |old: &File| {
                    old.state != State::Moving
                        && (&old.name, &old.machine, old.sending, old.total)
                            == (&file.name, &file.machine, file.sending, file.total)
                };
                self.files.retain(|old| !is_same(old));
                if self.files.len() < MAX_FILES || is_moving {
                    self.files.push(file);
                }
            }
        }
        if is_moving {
            self.begun.get_or_insert(now);
            self.ended = None;
        } else if !self.is_moving() {
            self.ended = Some(now);
        }
        self.is_open |= fails && !quiet;
        let set = transfer.set.as_ref()?;
        let stopped = self.stopped.get_mut(&(room.to_owned(), sending, set.id))?;
        *stopped = now;
        is_moving.then_some(key)
    }

    pub fn is_moving(&self) -> bool {
        self.files.iter().any(|file| file.state == State::Moving)
    }

    /// Files that move now. What waits behind them stops too.
    pub fn stop_all(&mut self, now: Instant) -> Vec<FileId> {
        let moving = self.files.iter().filter(|one| one.state == State::Moving);
        let mut keys = Vec::new();
        for file in moving {
            if let Some(set) = file.set {
                let set = (file.key.room.clone(), file.sending, set.id);
                self.stopped.insert(set, now);
            }
            keys.push(file.key.clone());
        }
        keys
    }

    /// The Human saw it.
    pub fn seen(&mut self) {
        self.files.retain(|file| file.state == State::Moving);
        self.is_open = false;
        // What goes on shows itself again only if it takes as long as at the beginning.
        self.begun = None;
    }

    /// A fault that was told in another way.
    pub fn end(&mut self, room: &str, id: u64) {
        let room = room.to_owned();
        self.forget(&FileId { room, id });
    }

    /// Title and numbers, for where there is no card.
    pub fn words(&self, now: Instant) -> (String, String) {
        let whole = self.whole(now);
        (whole.title, whole.detail)
    }

    /// A file that is fetched again is no fault any more.
    pub fn forget(&mut self, key: &FileId) {
        self.files.retain(|file| file.key != *key);
        self.is_open &= !self.files.is_empty();
    }

    /// The daemon ended, so nobody tells how they end.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn expire(&mut self, now: Instant) {
        let since = |at: Instant| now.duration_since(at);
        self.stopped.retain(|_, at| since(*at) < SPEED_OVER);
        while self
            .moved
            .front()
            .is_some_and(|(at, _)| since(*at) > SPEED_OVER)
        {
            self.moved.pop_front();
        }
        self.files
            .retain(|file| file.state != State::Moving || since(file.changed) < LOST);
        if self.is_moving() {
            return;
        }
        if self.ended.is_none_or(|ended| since(ended) >= LINGER) {
            // A fault stays until it is seen.
            self.files
                .retain(|file| self.is_open && matches!(file.state, State::Failed { .. }));
            self.begun = None;
            self.moved.clear();
            self.is_open &= !self.files.is_empty();
        }
    }

    /// Whether there is a card now.
    pub fn is_shown(&mut self, now: Instant) -> bool {
        self.expire(now);
        let takes_long = self
            .begun
            .is_some_and(|begun| now.duration_since(begun) >= PATIENCE);
        self.is_open |= takes_long && self.is_moving();
        self.is_open && !self.files.is_empty()
    }

    /// When to look again, if something can change without news.
    pub fn is_busy(&self) -> bool {
        self.begun.is_some()
    }

    /// Faults first, then what moves, then what ended, the newest first.
    pub fn lines(&self) -> Vec<&File> {
        let rank = |file: &File| match file.state {
            State::Failed { .. } => 0,
            State::Moving => 1,
            _ => 2,
        };
        let mut all: Vec<_> = self.files.iter().rev().collect();
        all.sort_by_key(|file| rank(file));
        all
    }

    fn groups(&self) -> Vec<Group> {
        let mut sets: HashMap<(&str, bool, u64), Vec<&File>> = HashMap::new();
        let mut groups = Vec::new();
        for file in &self.files {
            match &file.set {
                Some(set) => {
                    let set = (file.key.room.as_str(), file.sending, set.id);
                    sets.entry(set).or_default().push(file);
                }
                None => groups.push(Group {
                    done: file.done,
                    total: file.total,
                    files_done: u32::from(file.state == State::Done),
                    files: 1,
                    waiting: 0,
                }),
            }
        }
        for files in sets.values() {
            // They travel in their order, so the last one tells about those before it.
            let last = files
                .iter()
                .filter_map(|file| Some((file.set?, file)))
                .max_by_key(|(set, _)| set.at);
            let Some((set, last)) = last else { continue };
            groups.push(Group {
                done: set.before.saturating_add(last.done).min(set.total),
                total: set.total,
                files_done: match last.state {
                    State::Done => set.at,
                    _ => set.at.saturating_sub(1),
                },
                files: set.of,
                waiting: set.of.saturating_sub(set.at),
            });
        }
        groups
    }

    /// Bytes in a second.
    fn speed(&self, now: Instant) -> Option<u64> {
        let first = self.moved.front()?.0;
        let over = now.duration_since(first).as_secs_f64();
        let moved: u64 = self.moved.iter().map(|(_, bytes)| bytes).sum();
        // The first moment says too little.
        (over >= 0.5).then_some((moved as f64 / over) as u64)
    }

    pub fn whole(&self, now: Instant) -> Whole {
        let groups = self.groups();
        let sum = |of: fn(&Group) -> u64| -> u64 { groups.iter().map(of).sum() };
        let (done, total) = (sum(|one| one.done), sum(|one| one.total));
        let (files_done, files) = (
            sum(|one| one.files_done.into()),
            sum(|one| one.files.into()),
        );
        let is_moving = self.is_moving();
        let fault = self.files.iter().rev().find_map(|file| match &file.state {
            State::Failed { .. } => Some(file.state.clone()),
            _ => None,
        });
        let state = match fault {
            _ if is_moving => State::Moving,
            Some(fault) => fault,
            None if self.files.iter().any(|one| one.state == State::Stopped) => State::Stopped,
            None => State::Done,
        };
        let mut detail = Vec::new();
        if files > 1 {
            detail.push(format!("{files_done} of {files} files"));
        }
        detail.push(amount(done, total));
        if is_moving && let Some(speed) = self.speed(now).filter(|speed| *speed > 0) {
            detail.push(format!("{}/s", size(speed)));
            detail.push(format!("{} left", time(total.saturating_sub(done) / speed)));
        }
        Whole {
            title: self.title(&state),
            detail: detail.join(", "),
            part: match total {
                0 => 1.0,
                total => done as f32 / total as f32,
            },
            waiting: match is_moving {
                true => groups.iter().map(|one| one.waiting).sum(),
                false => 0,
            },
            state,
        }
    }

    fn title(&self, state: &State) -> String {
        let about: Vec<_> = match state {
            State::Moving => {
                let moving = self.files.iter();
                moving.filter(|one| one.state == State::Moving).collect()
            }
            _ => self.files.iter().collect(),
        };
        let machines: std::collections::BTreeSet<_> =
            about.iter().map(|file| file.machine.as_str()).collect();
        let machine = match (machines.len(), machines.first()) {
            (1, Some(machine)) => (*machine).to_owned(),
            (count, _) => format!("{count} machines"),
        };
        let up = about.iter().any(|file| file.sending);
        let down = about.iter().any(|file| !file.sending);
        let (word, way) = match (up, down) {
            (true, true) => ("Files move", "between here and"),
            (true, false) => ("Sending", "to"),
            _ => ("Receiving", "from"),
        };
        match state {
            State::Moving => format!("{word} {way} {machine}"),
            State::Done if up && down => format!("Files moved between here and {machine}"),
            State::Done if up => format!("Sent to {machine}"),
            State::Done => format!("Received from {machine}"),
            State::Stopped => format!("Stopped, {way} {machine}"),
            State::Failed { .. } if up && !down => format!("Could not send to {machine}"),
            State::Failed { .. } => format!("Could not receive from {machine}"),
        }
    }
}

#[cfg(test)]
mod tests;
