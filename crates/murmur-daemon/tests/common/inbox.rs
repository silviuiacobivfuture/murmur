//! Reads the inbox of a machine.

use std::time::Duration;

use murmur_proto::{EntryId, Event, InboxItem, Item, Reply, Request, Waiting};
use tokio::time::timeout;

use super::{Machine, PATIENCE};

pub async fn inbox(machine: &Machine) -> Vec<InboxItem> {
    match machine.ask(Request::Inbox).await.unwrap() {
        Reply::Inbox { items, more: false } => items,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn until(machine: &Machine, what: &str, done: impl Fn(&[InboxItem]) -> bool) {
    let search = async {
        while !done(&inbox(machine).await) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    if timeout(PATIENCE, search).await.is_err() {
        panic!("never happened: {what}; {:#?}", inbox(machine).await);
    }
}

pub fn item(waiting: &InboxItem) -> (&'static str, &Item) {
    match &waiting.what {
        Waiting::Approval { item } => ("approval", item),
        Waiting::Question { item } => ("question", item),
        Waiting::Answer { item } => ("answer", item),
        other => panic!("unexpected {other:?}"),
    }
}

pub fn id(waiting: &InboxItem) -> EntryId {
    item(waiting).1.id
}

/// The kind of each item, its session and its text.
pub fn told(items: &[InboxItem]) -> Vec<(&str, &str, &str)> {
    let mut all = Vec::new();
    for waiting in items {
        let (kind, item) = item(waiting);
        let text = match &item.event {
            Event::Message(message) => &message.text,
            Event::Question(question) => &question.text,
            Event::Answer(answer) => &answer.text,
            other => panic!("unexpected {other:?}"),
        };
        all.push((kind, waiting.session_name.as_str(), text.as_str()));
    }
    all
}

/// The Human read everything that is in the inbox of this machine.
pub async fn read_all(machine: &Machine) {
    let answers = inbox(machine).await.iter().map(id).collect();
    machine.ask(Request::MarkRead { answers }).await.unwrap();
}
