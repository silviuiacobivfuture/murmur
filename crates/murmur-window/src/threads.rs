//! Sorts the history into conversations and clipboard items.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use murmur_core::{Address, Recipient, Timestamp};
use murmur_proto::{Delivery, EntryId, Event, Item, Message, NamedSubagent, Sender};

use crate::{history::History, names::Names};

/// A message to a group is stored once for each agent in it. Copies written this
/// close together are shown as one message.
const SAME_SEND_MILLIS: u64 = 2_000;
/// Up to so many changes are taken over one by one.
const FEW: usize = 50;

/// All messages to and from one agent, or to one group.
pub struct Thread {
    pub with: Recipient,
    /// Oldest first.
    pub entries: Vec<Entry>,
}

#[derive(Clone)]
pub struct Entry {
    pub item: Arc<Item>,
    pub copies: Vec<Copy>,
    /// It is for this subagent, and its agent does not get it.
    pub subagent: Option<Arc<NamedSubagent>>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Copy {
    pub id: EntryId,
    pub to: Address,
    pub state: Option<Delivery>,
    /// The Human took it back before the agent had it.
    pub taken: bool,
}

#[derive(Default)]
pub struct Sorted {
    version: Option<u64>,
    newest: Option<(Timestamp, EntryId)>,
    /// Most recent first.
    pub threads: Vec<Thread>,
    /// Newest first.
    pub clips: Vec<Arc<Item>>,
    /// Messages of the Human that an agent answered.
    pub answered: HashSet<EntryId>,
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

    pub fn update(&mut self, history: &mut History, names: &Names) {
        let changed = history.take_changed();
        if self.version == Some(history.version) {
            return;
        }
        let is_known = self.version.is_some();
        self.version = Some(history.version);
        // Going through thousands of messages for each new one takes longer
        // than a frame.
        if is_known && self.follow(&changed, names) {
            return;
        }
        self.newest = history.oldest_first().next_back().map(|item| place(item));
        self.clips = history
            .oldest_first()
            .rev()
            .filter(|item| is_clip(item))
            .cloned()
            .collect();
        self.answered.clear();
        for item in history.oldest_first() {
            self.answered.extend(answers(item));
        }
        self.threads = threads(history, names);
    }

    /// Takes over what is newer than everything before, and how messages fare.
    /// Returns whether that was all.
    fn follow(&mut self, changed: &[Arc<Item>], names: &Names) -> bool {
        // Most of a page may be new, and then this would take longer.
        if changed.len() > FEW {
            return false;
        }
        for item in changed {
            if self.newest.is_none_or(|newest| newest < place(item)) {
                self.newest = Some(place(item));
                self.answered.extend(answers(item));
                if is_clip(item) {
                    self.clips.insert(0, item.clone());
                } else if let Some(sent) = Sent::new(item, names) {
                    for (with, is_group) in &sent.with {
                        push(self.entries(with), &sent.entry, *is_group);
                    }
                }
            } else if !self.replace(item, names) {
                return false;
            }
        }
        sort(&mut self.threads);
        true
    }

    fn entries(&mut self, with: &Recipient) -> &mut Vec<Entry> {
        let known = self.threads.iter().position(|thread| thread.with == *with);
        let index = known.unwrap_or_else(|| {
            self.threads.push(Thread {
                with: with.clone(),
                entries: Vec::new(),
            });
            self.threads.len() - 1
        });
        &mut self.threads[index].entries
    }

    /// Only how far a message got ever changes. Returns whether it was there.
    fn replace(&mut self, item: &Arc<Item>, names: &Names) -> bool {
        let Some(sent) = Sent::new(item, names) else {
            return false;
        };
        sent.with.iter().all(|(with, _)| {
            let mut entries = self.entries(with).iter_mut().rev();
            let found = entries.find_map(|entry| {
                let copy = entry.copies.iter().position(|copy| copy.id == item.id)?;
                Some((entry, copy))
            });
            let Some((entry, copy)) = found else {
                return false;
            };
            entry.copies[copy].state = item.state;
            entry.copies[copy].taken = item.taken_back;
            if entry.item.id == item.id {
                entry.item = sent.entry.item.clone();
            }
            true
        })
    }

    pub fn thread(&self, with: &Recipient) -> Option<&Thread> {
        self.threads.iter().find(|thread| thread.with == *with)
    }
}

/// Where an item is in the history.
fn place(item: &Item) -> (Timestamp, EntryId) {
    (item.timestamp, item.id)
}

/// The message that an agent answers with this.
fn answers(item: &Item) -> Option<EntryId> {
    match &item.event {
        Event::Answer(answer) => Some(answer.to),
        Event::Message(message) if message.from != Sender::User => message.reply_to,
        _ => None,
    }
}

fn is_clip(item: &Item) -> bool {
    matches!(item.event, Event::ClipText(_) | Event::ClipFiles(_))
}

/// A message, and the conversations it belongs to.
struct Sent {
    entry: Entry,
    /// With whom, and whether that is a group.
    with: Vec<(Recipient, bool)>,
}

impl Sent {
    fn new(item: &Arc<Item>, names: &Names) -> Option<Self> {
        let subagent = match &item.event {
            // One of a later version still has its message.
            Event::ToSubagent { subagent, .. } => {
                Some(Arc::new(subagent.read().unwrap_or_default()))
            }
            _ => None,
        };
        let item = as_message(item);
        let message = message(&item)?;
        let to = names.receiver(message);
        let group = message.group.clone().map(Recipient::Group);
        let author = names.author(&item, message);
        let author = author.filter(|author| *author != to);
        let mut with: Vec<_> = group.into_iter().map(|group| (group, true)).collect();
        with.extend(author.map(|author| (Recipient::Agent(author), false)));
        with.push((Recipient::Agent(to.clone()), false));
        let copies = vec![Copy {
            id: item.id,
            to,
            state: item.state,
            taken: item.taken_back,
        }];
        Some(Self {
            entry: Entry {
                item,
                copies,
                subagent,
            },
            with,
        })
    }
}

fn push(entries: &mut Vec<Entry>, entry: &Entry, is_group: bool) {
    if is_group
        && let (Some(last), [copy], Some(message)) =
            (entries.last_mut(), &entry.copies[..], entry.message())
        && same_send(last, &entry.item, message, &copy.to)
    {
        last.copies.push(copy.clone());
        return;
    }
    entries.push(entry.clone());
}

fn sort(threads: &mut [Thread]) {
    threads
        .sort_by_cached_key(|thread| (std::cmp::Reverse(thread.last()), thread.with.to_string()));
}

fn threads(history: &History, names: &Names) -> Vec<Thread> {
    let mut threads: HashMap<Recipient, Vec<Entry>> = HashMap::new();
    for item in history.oldest_first() {
        let Some(sent) = Sent::new(item, names) else {
            continue;
        };
        for (with, is_group) in sent.with {
            push(threads.entry(with).or_default(), &sent.entry, is_group);
        }
    }
    let mut threads: Vec<_> = threads
        .into_iter()
        .map(|(with, entries)| Thread { with, entries })
        .collect();
    sort(&mut threads);
    threads
}

/// What an agent tells or asks the Human is shown like any message of that agent.
pub fn as_message(item: &Arc<Item>) -> Arc<Item> {
    let (from, group, text, reply_to) = match &item.event {
        Event::Answer(answer) => (&answer.from, &answer.group, &answer.text, Some(answer.to)),
        Event::Question(question) => (&question.from, &None, &question.text, None),
        // It belongs to the chat with its agent.
        Event::ToSubagent { message, .. } => {
            return Arc::new(Item {
                event: Event::Message(message.clone()),
                ..Item::clone(item)
            });
        }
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
        group: group.clone(),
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
pub(crate) mod tests;
