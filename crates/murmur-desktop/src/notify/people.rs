//! Tells the Human that another person wrote to them. Not what: a screen can be seen by
//! others, and the words are only for the chat.

use std::collections::HashMap;

use murmur_core::Label;
use murmur_proto::{NewsKind, Status};

use super::{Notice, Notifier};

/// By room, and there by person: when they wrote the newest message that is not read.
/// What is there at the first look is no news.
#[derive(Default)]
pub(super) struct Told(HashMap<String, HashMap<Option<Label>, u64>>);

impl Told {
    fn note(&mut self, room: &str, status: &Status) -> Vec<(String, String)> {
        let held = self.0.get(room);
        let mut news = Vec::new();
        let mut now = HashMap::new();
        for human in &status.humans {
            let Some(chat) = &human.chat else { continue };
            // What was told stays, or reading it here and there would tell it again.
            let before = held.and_then(|held| held.get(&human.name)).copied();
            let wrote = chat.wrote_at.unwrap_or(0).max(before.unwrap_or(0));
            now.insert(human.name.clone(), wrote);
            if held.is_some() && wrote > before.unwrap_or(0) {
                let who = human.name.as_ref().map_or("A person", Label::as_str);
                let body = match chat.unread {
                    0 | 1 => "Read it in murmur, in Chats.".to_owned(),
                    many => format!("{many} new messages. Read them in murmur, in Chats."),
                };
                news.push((format!("{who} wrote to you"), body));
            }
        }
        self.0.insert(room.to_owned(), now);
        news
    }
}

impl Notifier {
    /// Call it whenever the status of a room changed, and with `None` if this machine left.
    pub fn set_people(&mut self, room: &str, status: Option<&Status>) {
        let Some(status) = status else {
            self.people.0.remove(room);
            return;
        };
        let news = self.people.note(room, status);
        if news.is_empty() {
            return;
        }
        self.set_status(status);
        for (title, body) in news {
            let notice = self.titles.place(Notice {
                news: Some(NewsKind::PersonWrote),
                title,
                body,
                approval: None,
                asks: false,
            });
            // It falls back by itself; what is left is for `murmur doctor`.
            let _ = self.fall_back(&notice);
        }
    }
}

#[cfg(test)]
mod tests {
    use murmur_proto::{HumanInfo, PersonChat};

    use super::*;

    fn with(wrote_at: Option<u64>, unread: usize) -> Status {
        Status {
            humans: vec![HumanInfo {
                name: Some("ann".parse().unwrap()),
                is_owner: true,
                is_you: false,
                machines: Vec::new(),
                chat: Some(PersonChat {
                    unread,
                    wrote_at,
                    ..PersonChat::default()
                }),
            }],
            ..Status::default()
        }
    }

    #[test]
    fn each_new_message_is_told_once_and_the_first_look_is_no_news() {
        let mut told = Told::default();
        assert!(told.note("shop", &with(Some(5), 1)).is_empty());
        assert!(told.note("shop", &with(Some(5), 1)).is_empty());
        let news = told.note("shop", &with(Some(7), 2));
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].0, "ann wrote to you");
        // They read it, and nothing is new.
        assert!(told.note("shop", &with(None, 0)).is_empty());
        assert!(told.note("shop", &with(Some(7), 1)).is_empty());
        assert_eq!(told.note("shop", &with(Some(9), 1)).len(), 1);
    }
}
