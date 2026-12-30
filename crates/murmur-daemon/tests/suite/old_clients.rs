//! Windows, `murmur desktop` and tools of Claudes that were started before an
//! update still ask the daemon that came with it.

use murmur_client::{Lines, Stream, connect};
use murmur_core::Label;
use murmur_proto::{
    Answer, Ask, Asked, Closed, Dialog, DialogReply, EntryId, Event, Greeting, Item, Order,
    PeerMessage, Reply, Request,
};
use serde_json::{Value, json};

use crate::common::{
    Machine, all_online, items, pair,
    raw::{Raw, entries, hear, hello_as, say},
};

fn history(before: Option<&Item>, limit: u16, with: Option<&str>) -> Request {
    Request::History {
        before: before.map(|item| item.timestamp),
        limit,
        with: with.map(|agent| agent.parse().unwrap()),
    }
}

/// As 0.2.1 asks: it says nothing about what it can read.
async fn ask(lines: &mut Lines<Stream>, request: &Request) -> Reply {
    lines.write(request).await.unwrap();
    lines.read().await.unwrap().unwrap()
}

/// What 0.2.1 does not know, between two clips. Beta wrote it.
async fn with_news() -> Machine {
    let (a, mut b) = pair().await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let (mut send, mut receive) = hello_as(&peer, Greeting::OWN).await;
    let PeerMessage::Hello { versions, .. } = hear(&mut receive).await.unwrap() else {
        panic!("no greeting")
    };
    let author = Raw::id_of(&b);
    let after = versions.seen(author);
    let dialog = EntryId {
        author,
        sequence: after + 2,
    };
    let from: Label = "two".parse().unwrap();
    let events = [
        Event::ClipText("first".into()),
        Event::Dialog(Dialog {
            from: from.clone(),
            ask: Ask::Questions(vec![]),
        }),
        Event::DialogAnswer {
            dialog,
            reply: DialogReply::Allow(false),
        },
        Event::DialogClosed {
            dialog,
            how: Closed::Terminal,
        },
        Event::Order {
            machine: author,
            order: Order::Start {
                folder: None,
                replaces: None,
            },
        },
        Event::Order {
            machine: author,
            order: Order::Update,
        },
        Event::Answer(Answer {
            from,
            to: dialog,
            group: None,
            text: "second".into(),
        }),
    ];
    let entries = entries(&b, after, &events);
    say(&mut send, &PeerMessage::Entries(entries)).await;
    let mut newest = Vec::new();
    while newest.first() != events.last() {
        let items = items(a.ask(history(None, 1, None)).await.unwrap()).into_iter();
        newest = items.map(|item| item.event).collect();
    }
    a
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_program_is_not_sent_what_it_cannot_read() {
    let a = with_news().await;
    let mut old = Lines::new(connect(&a.socket()).await.unwrap());
    // Pages stay full, since a shorter one would seem to be the last.
    let mut seen: Vec<Item> = Vec::new();
    loop {
        let page = items(ask(&mut old, &history(seen.last(), 2, None)).await);
        let is_last = page.len() < 2;
        seen.extend(page);
        if is_last {
            break;
        }
    }
    let kinds = |items: &[Item]| {
        let kind = |item: &Item| match &item.event {
            Event::Answer(_) => "answer",
            Event::ClipText(_) => "clip",
            Event::Order {
                order: Order::Update,
                ..
            } => "update",
            Event::MachineJoined { .. } => "joined",
            other => panic!("unexpected {other:?}"),
        };
        items.iter().map(kind).collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(&seen),
        ["answer", "update", "clip", "joined", "joined"]
    );
    let two = items(ask(&mut old, &history(None, 9, Some("two@beta"))).await);
    assert_eq!(kinds(&two), ["answer"]);

    // Those of today get everything, also on a connection that began before.
    let all = items(a.ask(history(None, 100, None)).await.unwrap());
    assert_eq!(all.len(), seen.len() + 5);
    let request = Asked::new(history(None, 9, Some("two@beta")));
    old.write(&request).await.unwrap();
    let two = items(old.read().await.unwrap().unwrap());
    assert_eq!(two.len(), 4);
}

/// A page or window of 0.3.0 compares these codes, and the tools of a running
/// Claude show them.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_program_gets_the_codes_that_it_knows() {
    let a = Machine::start(&Default::default()).await;
    let mut old = Lines::new(connect(&a.socket()).await.unwrap());
    let code = async |old: &mut Lines<Stream>, request: Value| {
        old.write(&request).await.unwrap();
        let reply: Value = old.read().await.unwrap().unwrap();
        reply["code"].as_str().unwrap().to_owned()
    };
    for reads in [0, 1] {
        let copy = json!({"reads": reads, "request": "copy_text", "text": "x"});
        assert_eq!(code(&mut old, copy).await, "session.none");
        let select = json!({"reads": reads, "request": "select", "session": "nowhere"});
        assert_eq!(code(&mut old, select).await, "session.unknown");
    }
}
