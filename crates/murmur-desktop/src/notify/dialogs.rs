//! Tells the Human what Claude Code asks them, once it has waited a while. At
//! first they may be sitting in front of it.
//!
//! It goes by `Status::dialogs`. A new `Activity` would end the connection of
//! programs that do not know it.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_core::{Address, Popups};
use murmur_proto::{Ask, DIALOG_MILLIS, EntryId, Event, Item, NewsKind, Status};

use super::{Notice, Notifier, Subject, Titles, notice::MAX_PREVIEW};
use crate::text::one_line;

const DELAY: Duration = Duration::from_millis(DIALOG_MILLIS);

/// Open dialogs of all rooms.
#[derive(Default)]
pub(super) struct Dialogs(HashMap<EntryId, Open>);

struct Open {
    room: String,
    /// Not told yet, and when it is to be.
    waits: Option<(Instant, Notice, Popups)>,
}

impl Dialogs {
    /// Notes which are open in a room now. Returns those that are not open any
    /// more, but that the Human was told about.
    fn note(&mut self, room: &str, status: Option<&Status>, now: Instant) -> Vec<EntryId> {
        let items = status.map_or(&[][..], |status| &status.dialogs);
        let mut over = Vec::new();
        self.0.retain(|id, open| {
            let stays = open.room != room || items.iter().any(|item| item.id == *id);
            if !stays && open.waits.is_none() {
                over.push(*id);
            }
            stays
        });
        for (status, item) in items.iter().filter_map(|item| Some((status?, item))) {
            self.0.entry(item.id).or_insert_with(|| {
                let titles = Titles::new(status);
                let notice = notice(item, &titles).map(|notice| titles.place(notice));
                Open {
                    room: room.to_owned(),
                    waits: notice.map(|notice| (now + DELAY, notice, status.popups)),
                }
            });
        }
        over
    }

    /// Takes those that have waited long enough.
    fn take_due(&mut self, now: Instant) -> Vec<(Notice, Popups)> {
        let waiting = self.0.values_mut();
        let due = waiting.filter_map(|open| {
            let waits = open.waits.take_if(|(at, ..)| *at <= now)?;
            Some((waits.1, waits.2))
        });
        due.collect()
    }

    fn next(&self) -> Option<Instant> {
        let waiting = self.0.values();
        waiting
            .filter_map(|open| Some(open.waits.as_ref()?.0))
            .min()
    }
}

/// `None` if the item is not a dialog.
fn notice(item: &Item, titles: &Titles) -> Option<Notice> {
    let Event::Dialog(dialog) = &item.event else {
        return None;
    };
    let from = Address {
        agent: dialog.from.clone(),
        machine: item.machine.clone(),
    };
    let (asks, body) = match &dialog.ask {
        Ask::Questions(all) => {
            let first = all.first().map_or("", |choice| &choice.text);
            let mut body = one_line(first, MAX_PREVIEW);
            if all.len() > 1 {
                body.push_str(&format!("\nand {} more", all.len() - 1));
            }
            ("asks you", body)
        }
        Ask::Permission(permission) => {
            let body = format!("{}: {}", permission.tool, permission.detail);
            ("asks to use a tool", one_line(&body, MAX_PREVIEW))
        }
    };
    Some(Notice {
        news: Some(super::notice::of(item, NewsKind::Permission)),
        title: format!("{} {asks}", titles.of(&from)),
        body,
        approval: Some(Subject::Dialog(item.id)),
        asks: true,
    })
}

impl Notifier {
    /// Learns what Claude Code asks in a room, and withdraws what is over.
    /// Call it whenever the status of that room changed, with `None` if this
    /// machine left it.
    pub fn set_dialogs(&mut self, room: &str, status: Option<&Status>) {
        self.set_dialogs_at(room, status, Instant::now());
    }

    pub(super) fn set_dialogs_at(&mut self, room: &str, status: Option<&Status>, now: Instant) {
        if let Some(status) = status {
            self.hidden.clone_from(&status.hidden);
        }
        for id in self.dialogs.note(room, status, now) {
            self.answered(Subject::Dialog(id));
        }
    }

    /// Tells about dialogs that have waited long enough. Returns how long until
    /// it has to be called again, if there are others.
    pub fn tell_dialogs(&mut self) -> Option<Duration> {
        self.tell_dialogs_at(Instant::now())
    }

    pub(super) fn tell_dialogs_at(&mut self, now: Instant) -> Option<Duration> {
        for (notice, popups) in self.dialogs.take_due(now) {
            self.popups = popups;
            // It falls back by itself; what is left is for `murmur doctor`.
            if !self.is_hidden(&notice) && self.pop_up(&notice).is_none() {
                let _ = self.leave(&notice);
            }
        }
        let next = self.dialogs.next()?;
        Some(next.saturating_duration_since(now))
    }
}
