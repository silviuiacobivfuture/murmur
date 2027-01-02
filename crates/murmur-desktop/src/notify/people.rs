//! Tells the Human that another person wrote to them. Not what: a screen can be seen by
//! others, and the words are only for the chat.

use std::collections::HashMap;

use murmur_core::Label;
use murmur_proto::{NewsKind, Status};

use super::{Notice, Notifier};

/// When somebody wrote, asked for an agent, and answered such a wish.
type Times = [u64; 3];

/// By room, and there by person: when the newest of each came. What is there at the first
/// look is no news.
#[derive(Default)]
pub(super) struct Told(HashMap<String, Known>);

#[derive(Default)]
struct Known {
    people: HashMap<Option<Label>, Times>,
    /// When somebody on the net asked, and answered.
    net: [u64; 2],
}

struct News {
    kind: NewsKind,
    title: String,
    body: String,
}

impl Told {
    fn note(&mut self, room: &str, status: &Status) -> Vec<News> {
        let held = self.0.get(room);
        let mut news = Vec::new();
        let mut now = HashMap::new();
        for human in &status.humans {
            let Some(chat) = &human.chat else { continue };
            // What was told stays, or reading it here and there would tell it again.
            let before = held.and_then(|held| held.people.get(&human.name)).copied();
            let before = before.unwrap_or_default();
            let found = [chat.wrote_at, chat.asked_at, chat.answered_at];
            let mut times = before;
            for (time, found) in times.iter_mut().zip(found) {
                *time = (*time).max(found.unwrap_or(0));
            }
            now.insert(human.name.clone(), times);
            if held.is_none() {
                continue;
            }
            let who = human.name.as_ref().map_or("A person", Label::as_str);
            let wrote = match chat.unread {
                0 | 1 => "Read it in murmur, in Chats.".to_owned(),
                many => format!("{many} new messages. Read them in murmur, in Chats."),
            };
            let all = [
                (NewsKind::PersonWrote, format!("{who} wrote to you"), wrote),
                (
                    NewsKind::AgentWish,
                    format!("{who} asks you for an agent"),
                    "Read the reason and answer in murmur, in the Inbox.".to_owned(),
                ),
                (
                    NewsKind::WishAnswer,
                    format!("{who} answered about an agent"),
                    "See it in murmur, in People.".to_owned(),
                ),
            ];
            for (index, (kind, title, body)) in all.into_iter().enumerate() {
                if times[index] > before[index] {
                    news.push(News { kind, title, body });
                }
            }
        }
        let before = held.map(|held| held.net);
        let mut net = before.unwrap_or_default();
        for (time, found) in net
            .iter_mut()
            .zip([status.near.asked, status.near.answered])
        {
            *time = (*time).max(found.unwrap_or(0));
        }
        let all = [
            (NewsKind::RoomWish, "Somebody on your net asks you"),
            (NewsKind::RoomAnswer, "Somebody on your net answered"),
        ];
        for (index, (kind, title)) in all.into_iter().enumerate() {
            if before.is_some_and(|before| net[index] > before[index]) {
                // A name that nobody checked is no title of a pop-up.
                news.push(News {
                    kind,
                    title: title.into(),
                    body: "See it in murmur, in the Inbox.".into(),
                });
            }
        }
        self.0.insert(room.to_owned(), Known { people: now, net });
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
        for News { kind, title, body } in news {
            let notice = self.titles.place(Notice {
                news: Some(kind),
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
        assert_eq!(news[0].title, "ann wrote to you");
        // They read it, and nothing is new.
        assert!(told.note("shop", &with(None, 0)).is_empty());
        assert!(told.note("shop", &with(Some(7), 1)).is_empty());
        assert_eq!(told.note("shop", &with(Some(9), 1)).len(), 1);
    }
    #[test]
    fn a_wish_and_its_answer_are_told_apart_and_say_no_reason() {
        let chat = |asked_at, answered_at| {
            let mut status = with(None, 0);
            status.humans[0].chat = Some(PersonChat {
                asked_at,
                answered_at,
                ..PersonChat::default()
            });
            status
        };
        let mut told = Told::default();
        assert!(told.note("shop", &chat(None, None)).is_empty());
        let news = told.note("shop", &chat(Some(5), None));
        assert!(matches!(
            news[..],
            [News {
                kind: NewsKind::AgentWish,
                ..
            }]
        ));
        let news = told.note("shop", &chat(Some(5), Some(6)));
        assert!(matches!(
            news[..],
            [News {
                kind: NewsKind::WishAnswer,
                ..
            }]
        ));
        assert!(told.note("shop", &chat(None, Some(6))).is_empty());
    }

    #[test]
    fn what_comes_over_the_net_is_told_once_and_without_a_name() {
        let mut told = Told::default();
        let mut status = Status::default();
        assert!(told.note("shop", &status).is_empty());
        status.near.asked = Some(5);
        let news = told.note("shop", &status);
        assert!(matches!(
            news[..],
            [News {
                kind: NewsKind::RoomWish,
                ..
            }]
        ));
        assert_eq!(news[0].title, "Somebody on your net asks you");
        assert!(told.note("shop", &status).is_empty());
        status.near.answered = Some(6);
        let news = told.note("shop", &status);
        assert!(matches!(
            news[..],
            [News {
                kind: NewsKind::RoomAnswer,
                ..
            }]
        ));
    }
}
