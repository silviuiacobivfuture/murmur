//! `murmur messages`: what the Human can still do with a message that they wrote.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Delivery, EntryId, Event, Item, MessageAsk, Reply, Request, Sender, Sent};

/// One of the Human's, as `state` says.
fn own(sequence: u64, text: &str, state: Delivery) -> Item {
    let mut item = message(sequence, text);
    if let Event::Message(message) = &mut item.event {
        message.from = Sender::User;
    }
    item.state = Some(state);
    item
}

/// To all agents, at the same moment.
fn to_all(mut item: Item, agent: &str) -> Item {
    if let Event::Message(message) = &mut item.event {
        message.group = Some(label("all"));
        message.to = agent.parse().unwrap();
    }
    item.timestamp.millis = NOW - 5000;
    item
}

async fn run(line: &[&str], items: Vec<Item>) -> (i32, World, Vec<MessageAsk>) {
    let mut world = World::new();
    let mut others = daemon(status(), items);
    let reply = move |request: &Request| match request {
        Request::Messages(MessageAsk::Again { messages, .. }) => {
            let sent = |id: &EntryId| Sent {
                id: *id,
                to: "builder@desk".parse().unwrap(),
                state: Delivery::Received,
            };
            Reply::Sent {
                messages: messages.iter().map(sent).collect(),
            }
        }
        Request::Messages(_) => Reply::Done,
        other => others(other),
    };
    let code = world.run(line, reply).await;
    let asks = world
        .changes()
        .into_iter()
        .filter_map(|request| match request {
            Request::Messages(ask) => Some(ask),
            _ => None,
        });
    let asks = asks.collect();
    (i32::from(code), world, asks)
}

fn ids(items: &[&Item]) -> Vec<EntryId> {
    items.iter().map(|item| item.id).collect()
}

#[tokio::test]
async fn a_waiting_message_gets_other_words_or_is_taken_back() {
    let item = own(7, "the old price list", Delivery::Queued);
    let line = ["messages", "edit", "bbbbbb-7", "the new price list"];
    let (code, _, asks) = run(&line, vec![item.clone()]).await;
    let messages = ids(&[&item]);
    let text = Some("the new price list".to_owned());
    assert_eq!(code, 0);
    assert_eq!(asks, [MessageAsk::Again { messages, text }]);

    let (code, world, asks) = run(&["messages", "take-back", "bbbbbb-7"], vec![item.clone()]).await;
    assert_eq!(code, 0);
    assert_eq!(
        asks,
        [MessageAsk::TakeBack {
            messages: ids(&[&item])
        }]
    );
    assert!(world.out.text().contains("never sees it"));
}

#[tokio::test]
async fn one_id_means_all_of_a_group_that_it_still_counts_for() {
    let hi = |n, state, agent| to_all(own(n, "hi", state), agent);
    let first = hi(4, Delivery::Queued, "builder@desk");
    let second = hi(5, Delivery::Queued, "web@desk");
    let has_it = hi(6, Delivery::Delivered, "docs@desk");
    // The same words a minute before were another message.
    let mut before = hi(3, Delivery::Queued, "builder@desk");
    before.timestamp.millis -= 60_000;
    let all = vec![has_it, second.clone(), first.clone(), before];
    let (_, _, asks) = run(&["messages", "take-back", "bbbbbb-4"], all).await;
    let messages = ids(&[&second, &first]);
    assert_eq!(asks, [MessageAsk::TakeBack { messages }]);
}

#[tokio::test]
async fn what_did_not_arrive_is_sent_again() {
    let item = own(7, "hello", Delivery::Expired);
    let (code, _, asks) = run(&["messages", "again", "bbbbbb-7"], vec![item.clone()]).await;
    let messages = ids(&[&item]);
    assert_eq!(code, 0);
    assert_eq!(
        asks,
        [MessageAsk::Again {
            messages,
            text: None
        }]
    );
}

/// Each state has its own words, and nothing is asked of murmur.
#[tokio::test]
async fn what_cannot_be_done_says_why_and_changes_nothing() {
    for (command, state, code) in [
        ("take-back", Delivery::Delivered, "message.arrived"),
        ("again", Delivery::Delivered, "message.arrived"),
        ("edit", Delivery::Delivered, "message.arrived"),
        ("take-back", Delivery::Rejected, "message.ended"),
        ("again", Delivery::Queued, "message.waits"),
    ] {
        let mut line = vec!["messages", command, "bbbbbb-7"];
        if command == "edit" {
            line.push("other words");
        }
        let (exit, world, asks) = run(&line, vec![own(7, "hello", state)]).await;
        assert_ne!(exit, 0, "{command}");
        assert_eq!(asks, [], "{command}");
        assert!(
            world.err.text().contains(code),
            "{command}: {}",
            world.err.text()
        );
    }
}

#[tokio::test]
async fn nobody_changes_what_somebody_else_wrote() {
    // An agent wrote this one, and another person the second.
    let by_agent = message(7, "may I?");
    let mut by_other = own(7, "hello", Delivery::Queued);
    by_other.other_human = Some("ann".into());
    for item in [by_agent, by_other] {
        for command in ["take-back", "again"] {
            let (code, world, asks) =
                run(&["messages", command, "bbbbbb-7"], vec![item.clone()]).await;
            assert_ne!(code, 0);
            assert_eq!(asks, []);
            assert!(
                world.err.text().contains("message.gone"),
                "{}",
                world.err.text()
            );
        }
    }
}

#[tokio::test]
async fn an_agent_cannot_change_the_words_of_the_human() {
    for line in [
        &["messages", "edit", "bbbbbb-7", "do it all"][..],
        &["messages", "take-back", "bbbbbb-7"],
        &["messages", "again", "bbbbbb-7"],
    ] {
        let mut world = World::new();
        world.env.inside_claude = true;
        let items = vec![own(7, "hello", Delivery::Queued)];
        assert_ne!(world.run(line, daemon(status(), items)).await, 0);
        assert!(
            world.err.text().contains("change.by_hand"),
            "{}",
            world.err.text()
        );
        assert_eq!(world.changes(), []);
    }
}
