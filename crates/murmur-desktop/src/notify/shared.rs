//! Tells a guest what waits at the agents of somebody who gave them access. They answer
//! in murmur, where it is plain whose agent asks, so there are no buttons.

use std::{
    collections::{HashMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

use murmur_core::Label;
use murmur_proto::{
    Ask, EntryId, Event, Item, NewsKind, ShareInfo, ShareLevel, SharedState, SharedView,
};

use super::{Notice, Notifier, notice::MAX_PREVIEW};
use crate::text::one_line;

/// What was told of one room.
#[derive(Default)]
struct Room {
    /// By person: the level and the end.
    access: HashMap<Option<Label>, (ShareLevel, Option<u64>)>,
    items: HashSet<EntryId>,
}

/// By the ID of the room. What is there at the first look is no news.
#[derive(Default)]
pub(super) struct Shared(HashMap<String, Room>);

fn name(human: Option<&Label>) -> &str {
    human.map_or("Another person", Label::as_str)
}

impl Shared {
    fn note(
        &mut self,
        room: &str,
        got: &[ShareInfo],
        views: &[SharedView],
        now: u64,
    ) -> Vec<(NewsKind, String, String)> {
        let is_first = !self.0.contains_key(room);
        let held = self.0.entry(room.to_owned()).or_default();
        let mut told = Vec::new();
        let counts = |info: &&ShareInfo| info.until.is_none_or(|until| until > now);
        let access: HashMap<_, _> = got
            .iter()
            .filter(counts)
            .map(|info| (info.human.clone(), (info.level, info.until)))
            .collect();
        for (human, is_given) in &access {
            if held.access.get(human) != Some(is_given) {
                let may = match is_given.0 {
                    ShareLevel::View => "You can look at them.",
                    ShareLevel::Answer => "You can look at them and answer what waits.",
                    ShareLevel::Full => "You have full access to them.",
                };
                let title = format!("{} shares agents with you", name(human.as_ref()));
                told.push((NewsKind::Access, title, may.into()));
            }
        }
        for human in held
            .access
            .keys()
            .filter(|human| !access.contains_key(human))
        {
            let title = format!("Access to the agents of {} ended", name(human.as_ref()));
            told.push((NewsKind::Access, title, String::new()));
        }
        held.access = access;
        // One that is away for a moment comes back with the same.
        let is_away = |view: &SharedView| view.state == SharedState::Away;
        let mut items = match views.iter().any(is_away) {
            true => held.items.clone(),
            false => HashSet::new(),
        };
        for view in views {
            let SharedState::Open(open) = &view.state else {
                continue;
            };
            let whose = name(view.human.as_ref());
            let all = open
                .approvals
                .iter()
                .chain(&open.questions)
                .chain(&open.dialogs);
            for item in all {
                items.insert(item.id);
                if !held.items.contains(&item.id) {
                    told.extend(words(item, whose));
                }
            }
        }
        held.items = items;
        match is_first {
            true => Vec::new(),
            false => told,
        }
    }
}

fn words(item: &Item, whose: &str) -> Option<(NewsKind, String, String)> {
    let (news, title, body) = match &item.event {
        Event::Message(message) => (
            NewsKind::SharedMessage,
            format!("For {whose}: a message to {} waits", message.to),
            message.text.as_str(),
        ),
        Event::Question(question) => (
            NewsKind::SharedQuestion,
            format!("For {whose}: {}@{} asks", question.from, item.machine),
            question.text.as_str(),
        ),
        Event::Dialog(dialog) => (
            NewsKind::SharedPermission,
            format!("For {whose}: Claude asks, {}@{}", dialog.from, item.machine),
            match &dialog.ask {
                Ask::Questions(all) => all.first().map_or("", |choice| choice.text.as_str()),
                Ask::Permission(permission) => permission.detail.as_str(),
            },
        ),
        _ => return None,
    };
    Some((news, title, one_line(body, MAX_PREVIEW)))
}

impl Notifier {
    /// Learns what other people share with this Human in a room. Call it whenever that
    /// changed, and `forget_shared` if this machine left the room.
    pub fn set_shared(&mut self, room: &str, got: &[ShareInfo], views: &[SharedView]) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0));
        for (news, title, body) in self.shared.note(room, got, views, now) {
            // It falls back by itself; what is left is for `murmur doctor`.
            let _ = self.fall_back(&Notice {
                news: Some(news),
                title,
                body,
                approval: None,
                asks: false,
            });
        }
    }

    pub fn forget_shared(&mut self, room: &str) {
        self.shared.0.remove(room);
    }
}

#[cfg(test)]
mod tests;
