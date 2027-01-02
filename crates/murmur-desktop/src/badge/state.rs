//! What the badge has to say, combined from everything that is going on.

use std::{
    collections::{BTreeSet, HashMap},
    time::{Duration, Instant},
};

use murmur_core::Label;
use murmur_proto::{Direction, Moving, Transfer};

/// How long a result stays visible.
pub(super) const LINGER: Duration = Duration::from_millis(1100);
/// Updates about unfinished transfers come much more often than this. Without
/// one, the transfer has stalled or the news about its end was lost.
const STALLED: Duration = Duration::from_secs(10);
/// Bounds memory. More simultaneous transfers are not counted.
const MAX_ITEMS: usize = 256;

/// Something worth a badge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadgeEvent {
    Moved(Transfer),
    /// A message from this machine waits for the Human's approval.
    ApprovalNeeded(Label),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Mark {
    Active,
    Done,
    Approval,
    Failed,
}

/// Everything visible on the badge. It has no field for a file name, message
/// or clipboard contents, so those cannot be shown by mistake.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct View {
    pub mark: Mark,
    pub sending: bool,
    pub receiving: bool,
    pub title: String,
    pub detail: String,
    /// From 0 to 1, for files.
    pub progress: Option<f32>,
}

struct Item {
    machine: Label,
    mark: Mark,
    direction: Option<Direction>,
    is_file: bool,
    done: u64,
    total: u64,
    /// When it leaves the badge if nothing more happens.
    until: Instant,
}

#[derive(PartialEq, Eq, Hash)]
enum Key {
    /// Whether it is being sent, and its number.
    Transfer(bool, u64),
    Approval(Label),
}

#[derive(Default)]
pub(super) struct State {
    items: HashMap<Key, Item>,
}

impl State {
    pub fn apply(&mut self, event: &BadgeEvent, now: Instant) {
        self.expire(now);
        let (key, item) = match event {
            BadgeEvent::Moved(transfer) => {
                let mark = if transfer.failed {
                    Mark::Failed
                } else if transfer.done >= transfer.total {
                    Mark::Done
                } else {
                    Mark::Active
                };
                let stays = if mark == Mark::Active {
                    STALLED
                } else {
                    LINGER
                };
                let item = Item {
                    machine: transfer.machine.clone(),
                    mark,
                    direction: Some(transfer.direction),
                    is_file: transfer.what == Moving::File,
                    done: transfer.done.min(transfer.total),
                    total: transfer.total,
                    until: now + stays,
                };
                let sending = transfer.direction == Direction::Sending;
                (Key::Transfer(sending, transfer.id), item)
            }
            BadgeEvent::ApprovalNeeded(machine) => {
                let item = Item {
                    machine: machine.clone(),
                    mark: Mark::Approval,
                    direction: None,
                    is_file: false,
                    done: 0,
                    total: 0,
                    until: now + LINGER,
                };
                (Key::Approval(machine.clone()), item)
            }
        };
        if self.items.len() < MAX_ITEMS || self.items.contains_key(&key) {
            self.items.insert(key, item);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    fn expire(&mut self, now: Instant) {
        self.items.retain(|_, item| item.until > now);
    }

    /// What to show now, or `None` once everything is over.
    pub fn view(&mut self, now: Instant) -> Option<View> {
        self.expire(now);
        let mark = self.items.values().map(|item| item.mark).max()?;
        // A result only takes over once nothing is moving, except for the ones
        // that need attention.
        let moving = self.items.values().any(|item| item.mark == Mark::Active);
        let mark = if mark == Mark::Done && moving {
            Mark::Active
        } else {
            mark
        };

        // A mark that needs attention belongs to its own machines.
        let attention = matches!(mark, Mark::Failed | Mark::Approval);
        let shown = || {
            self.items
                .values()
                .filter(move |item| !attention || item.mark == mark)
        };
        let goes = |direction| shown().any(|item| item.direction == Some(direction));
        let machines: BTreeSet<_> = shown().map(|item| item.machine.as_str()).collect();
        let title = match (machines.len(), machines.first()) {
            (1, Some(machine)) => (*machine).to_owned(),
            (count, _) => format!("{count} machines"),
        };

        let files = || shown().filter(|item| item.is_file && item.mark != Mark::Failed);
        let total: u128 = files().map(|item| u128::from(item.total)).sum();
        let done: u128 = files().map(|item| u128::from(item.done)).sum();
        let progress = (mark == Mark::Active && total > 0).then_some(done as f32 / total as f32);

        let (sending, receiving) = (goes(Direction::Sending), goes(Direction::Receiving));
        let count = shown().count();
        let detail = match (mark, progress) {
            // Never claims to be complete before it is.
            (Mark::Active, Some(part)) => format!("{}%", ((part * 100.0) as u32).min(99)),
            (Mark::Active, None) if count > 1 => format!("{count} items"),
            (Mark::Active, None) => String::new(),
            (Mark::Done, _) => match (sending, receiving) {
                (true, false) => "sent".into(),
                (false, true) => "received".into(),
                _ => "done".into(),
            },
            (Mark::Approval, _) => "asks you".into(),
            (Mark::Failed, _) => "failed".into(),
        };
        Some(View {
            mark,
            sending,
            receiving,
            title,
            detail,
            progress,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(id: u64, what: Moving, done: u64, total: u64) -> Transfer {
        Transfer {
            picture: None,
            set: None,
            cancelled: false,
            why: None,
            id,
            direction: Direction::Sending,
            what,
            machine: "laptop".parse().unwrap(),
            name: "secret plans.pdf".into(),
            done,
            total,
            failed: false,
        }
    }

    fn show(state: &mut State, transfer: Transfer, now: Instant) -> View {
        state.apply(&BadgeEvent::Moved(transfer), now);
        state.view(now).unwrap()
    }

    #[test]
    fn a_file_shows_progress_then_a_result_then_nothing() {
        let (mut state, start) = (State::default(), Instant::now());
        let view = show(&mut state, moved(1, Moving::File, 999, 1000), start);
        assert_eq!((view.mark, &*view.detail), (Mark::Active, "99%"));
        let view = show(&mut state, moved(1, Moving::File, 1000, 1000), start);
        assert_eq!((view.mark, &*view.detail), (Mark::Done, "sent"));
        assert!(!format!("{view:?}").contains("secret"));
        assert!(state.view(start + Duration::from_secs(1)).is_some());
        assert_eq!(state.view(start + LINGER), None);
    }

    #[test]
    fn empty_and_overfull_transfers_are_complete() {
        for (done, total) in [(0, 0), (9, 5)] {
            let mut state = State::default();
            let view = show(
                &mut state,
                moved(1, Moving::Clip, done, total),
                Instant::now(),
            );
            assert_eq!(view.mark, Mark::Done);
        }
    }

    #[test]
    fn simultaneous_events_become_one() {
        let (mut state, now) = (State::default(), Instant::now());
        show(&mut state, moved(1, Moving::File, 50, 100), now);
        // The same number in the other direction is a different transfer.
        let mut other = moved(1, Moving::File, 100, 300);
        other.direction = Direction::Receiving;
        other.machine = "build-box".parse().unwrap();
        let view = show(&mut state, other, now);
        assert!(view.sending && view.receiving);
        assert_eq!((&*view.title, &*view.detail), ("2 machines", "37%"));
        // One finishing does not end the other.
        let view = show(&mut state, moved(1, Moving::File, 100, 100), now);
        assert_eq!((view.mark, &*view.detail), (Mark::Active, "50%"));
    }

    #[test]
    fn a_failure_is_not_hidden_by_other_activity() {
        let (mut state, now) = (State::default(), Instant::now());
        let mut failed = moved(1, Moving::Clip, 0, 10);
        failed.failed = true;
        failed.machine = "nas".parse().unwrap();
        show(&mut state, failed, now);
        let view = show(&mut state, moved(2, Moving::File, 5, 10), now);
        assert_eq!((view.mark, &*view.title), (Mark::Failed, "nas"));
        let view = state.view(now + LINGER).unwrap();
        assert_eq!((view.mark, &*view.title), (Mark::Active, "laptop"));
    }

    #[test]
    fn stalled_transfers_do_not_stay_forever() {
        let (mut state, now) = (State::default(), Instant::now());
        show(&mut state, moved(1, Moving::File, 1, 10), now);
        assert!(state.view(now + STALLED / 2).is_some());
        assert_eq!(state.view(now + STALLED), None);
    }

    #[test]
    fn memory_is_bounded() {
        let (mut state, now) = (State::default(), Instant::now());
        for id in 0..10_000 {
            state.apply(&BadgeEvent::Moved(moved(id, Moving::Message, 0, 1)), now);
        }
        assert_eq!(state.items.len(), MAX_ITEMS);
    }
}
