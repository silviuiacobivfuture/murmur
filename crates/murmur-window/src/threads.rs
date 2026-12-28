//! Sorts the history into conversations and clipboard items.

use std::{collections::HashMap, sync::Arc};

use murmur_core::{Address, Recipient, Timestamp};
use murmur_proto::{Delivery, EntryId, Event, Item, Message, Sender};

use crate::{history::History, names::Names};

/// A message to a team is stored once for each member. Copies written this
/// close together are shown as one message.
const SAME_SEND_MILLIS: u64 = 2_000;

/// All messages to and from one agent, or to one team.
pub struct Thread {
    pub with: Recipient,
    /// Oldest first.
    pub entries: Vec<Entry>,
}

#[derive(Clone)]
pub struct Entry {
    pub item: Arc<Item>,
    pub copies: Vec<Copy>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Copy {
    pub id: EntryId,
    pub to: Address,
    pub state: Option<Delivery>,
}

#[derive(Default)]
pub struct Sorted {
    version: Option<u64>,
    /// Most recent first.
    pub threads: Vec<Thread>,
    /// Newest first.
    pub clips: Vec<Arc<Item>>,
}

impl Entry {
    pub fn id(&self) -> EntryId {
        self.item.id
    }

    pub fn message(&self) -> Option<&Message> {
        message(&self.item)
    }
}

impl Thread {
    pub fn last(&self) -> Timestamp {
        self.entries
            .last()
            .map_or_else(Timestamp::default, |entry| entry.item.timestamp)
    }
}

pub fn message(item: &Item) -> Option<&Message> {
    match &item.event {
        Event::Message(message) => Some(message),
        _ => None,
    }
}

impl Sorted {
    /// Makes the next update start over, because agents have new names.
    pub fn invalidate(&mut self) {
        self.version = None;
    }

    pub fn update(&mut self, history: &History, names: &Names) {
        if self.version == Some(history.version) {
            return;
        }
        self.version = Some(history.version);
        self.clips = history
            .oldest_first()
            .rev()
            .filter(|item| matches!(item.event, Event::ClipText(_) | Event::ClipFiles(_)))
            .cloned()
            .collect();
        self.threads = threads(history, names);
    }

    pub fn thread(&self, with: &Recipient) -> Option<&Thread> {
        self.threads.iter().find(|thread| thread.with == *with)
    }
}

fn threads(history: &History, names: &Names) -> Vec<Thread> {
    let mut threads: HashMap<Recipient, Vec<Entry>> = HashMap::new();
    for item in history.oldest_first() {
        let item = &as_message(item);
        let Some(message) = message(item) else {
            continue;
        };
        let to = names.receiver(message);
        let entry = Entry {
            item: item.clone(),
            copies: vec![Copy {
                id: item.id,
                to: to.clone(),
                state: item.state,
            }],
        };
        if let Some(team) = &message.team {
            let entries = threads.entry(Recipient::Team(team.clone())).or_default();
            match entries.last_mut() {
                Some(last) if same_send(last, item, message, &to) => {
                    last.copies.extend(entry.copies.iter().cloned());
                }
                _ => entries.push(entry.clone()),
            }
        }
        let author = names.author(item, message);
        if let Some(author) = author.filter(|author| *author != to) {
            threads
                .entry(Recipient::Agent(author))
                .or_default()
                .push(entry.clone());
        }
        threads.entry(Recipient::Agent(to)).or_default().push(entry);
    }
    let mut threads: Vec<_> = threads
        .into_iter()
        .map(|(with, entries)| Thread { with, entries })
        .collect();
    threads
        .sort_by_cached_key(|thread| (std::cmp::Reverse(thread.last()), thread.with.to_string()));
    threads
}

/// What an agent tells or asks the Human is shown like any message of that agent.
pub fn as_message(item: &Arc<Item>) -> Arc<Item> {
    let (from, team, text, reply_to) = match &item.event {
        Event::Answer(answer) => (&answer.from, &answer.team, &answer.text, Some(answer.to)),
        Event::Question(question) => (&question.from, &None, &question.text, None),
        _ => return item.clone(),
    };
    let message = Message {
        from: Sender::Agent(from.clone()),
        // Its own address, so that it appears only in its own conversation.
        to: Address {
            agent: from.clone(),
            machine: item.machine.clone(),
        },
        machine: item.id.author,
        team: team.clone(),
        text: text.clone(),
        attachments: Vec::new(),
        reply_to,
        hops: 0,
    };
    Arc::new(Item {
        event: Event::Message(message),
        ..Item::clone(item)
    })
}

pub fn same_send(last: &Entry, item: &Item, message: &Message, to: &Address) -> bool {
    let close = item
        .timestamp
        .millis
        .saturating_sub(last.item.timestamp.millis)
        <= SAME_SEND_MILLIS;
    close
        && last.item.id.author == item.id.author
        // A second message with the same text goes to somebody it already reached.
        && last.copies.iter().all(|copy| copy.to != *to)
        && last.message().is_some_and(|earlier| {
            earlier.from == message.from
                && earlier.text == message.text
                && earlier.attachments == message.attachments
                && earlier.reply_to == message.reply_to
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::MachineId;

    fn sent(n: u64, from: Option<&str>, to: &str, team: Option<&str>, text: &str) -> Item {
        Item {
            id: EntryId {
                author: MachineId([1; 32]),
                sequence: n,
            },
            machine: "desk".parse().unwrap(),
            timestamp: Timestamp {
                millis: n * 100,
                counter: 0,
            },
            event: Event::Message(Message {
                from: from.map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap())),
                to: to.parse().unwrap(),
                machine: MachineId([if to.ends_with("desk") { 1 } else { 2 }; 32]),
                team: team.map(|name| name.parse().unwrap()),
                text: text.into(),
                attachments: vec![],
                reply_to: None,
                hops: 0,
            }),
            state: Some(Delivery::Delivered),
            reason: None,
            other_human: None,
        }
    }

    fn sorted(items: Vec<Item>) -> Sorted {
        let mut history = History::default();
        history.absorb(None, items);
        let mut sorted = Sorted::default();
        sorted.update(&history, &Names::default());
        sorted
    }

    fn count(sorted: &Sorted, with: &str) -> usize {
        sorted
            .thread(&with.parse().unwrap())
            .map_or(0, |thread| thread.entries.len())
    }

    #[test]
    fn a_message_appears_with_both_agents() {
        let sorted = sorted(vec![
            sent(1, Some("builder"), "reviewer@laptop", None, "done"),
            sent(2, None, "reviewer@laptop", None, "thanks"),
        ]);
        assert_eq!(count(&sorted, "builder@desk"), 1);
        assert_eq!(count(&sorted, "reviewer@laptop"), 2);
        assert_eq!(sorted.threads[0].with.to_string(), "reviewer@laptop");
    }

    #[test]
    fn an_answer_appears_in_the_conversation_and_in_the_team() {
        let mut answer = sent(2, None, "a@desk", None, "");
        answer.state = None;
        answer.event = Event::Answer(murmur_proto::Answer {
            from: "a".parse().unwrap(),
            to: answer.id,
            team: Some("web".parse().unwrap()),
            text: "It works".into(),
        });
        let sorted = sorted(vec![
            sent(1, None, "a@desk", Some("web"), "Test it"),
            answer,
        ]);
        for with in ["a@desk", "@web"] {
            let thread = sorted.thread(&with.parse().unwrap()).unwrap();
            assert_eq!(thread.entries.len(), 2, "{with}");
            let last = thread.entries[1].message().unwrap();
            assert_eq!(last.text, "It works");
            assert_ne!(last.from, Sender::User);
        }
    }

    #[test]
    fn one_send_to_a_team_is_one_entry_with_every_recipient() {
        let sorted = sorted(vec![
            sent(1, None, "a@desk", Some("web"), "stop"),
            sent(2, None, "b@desk", Some("web"), "stop"),
            sent(3, None, "a@desk", Some("web"), "stop"),
        ]);
        let thread = sorted.thread(&"@web".parse().unwrap()).unwrap();
        assert_eq!(thread.entries.len(), 2);
        assert_eq!(thread.entries[0].copies.len(), 2);
        assert_eq!(count(&sorted, "a@desk"), 2);
    }
}
