//! Sounds for what other people do: they write to this Human, or something waits at the
//! agents of somebody who gave access.

use murmur_proto::{NewsKind, SharedState};

use super::calls::{Open, key};
use crate::hub::{Active, Hub, lock, now};

pub(super) fn of(hub: &Hub, active: &Active) -> Vec<Open> {
    let mut open = Vec::new();
    for (who, share) in active.engine.shares_got() {
        let who = who.map_or([0; 32], |human| human.0.0);
        let until = share.until.unwrap_or(0).to_le_bytes();
        let level = [share.level as u8];
        // Another level or another end is news as well.
        let key = key(&[b"access", &who, &level, &until]);
        open.push(Open::new(NewsKind::Access, key, 0));
    }
    for (who, chat) in active.engine.person_chats(now()) {
        if let Some(at) = chat.wrote_at {
            let who = who.map_or([0; 32], |human| human.0.0);
            let key = key(&[b"wrote", &who, &at.to_le_bytes()]);
            open.push(Open::new(NewsKind::PersonWrote, key, at));
        }
        if let Some(at) = chat.answered_at {
            let who = who.map_or([0; 32], |human| human.0.0);
            let key = key(&[b"wish answered", &who, &at.to_le_bytes()]);
            open.push(Open::new(NewsKind::WishAnswer, key, at));
        }
    }
    for view in lock(&hub.borrowed).views.values() {
        let SharedState::Open(view) = &view.state else {
            continue;
        };
        let lists = [
            (NewsKind::SharedMessage, &view.approvals),
            (NewsKind::SharedQuestion, &view.questions),
            (NewsKind::SharedPermission, &view.dialogs),
        ];
        for (news, items) in lists {
            let of = |item: &murmur_proto::Item| Open::entry(news, &item.id, item.timestamp.millis);
            open.extend(items.iter().map(of));
        }
    }
    open
}
