//! The Human writes to one subagent of an agent.

use murmur_client::Client;
use murmur_proto::{Delivery, Event, Item, Reply, Request, Sent, SubagentAsk, SubagentEnd};

use crate::common::{Machine, items, pair};

const PIN: &str = "2468";

fn tell(subagent: &str, text: &str, through: bool) -> Request {
    Request::Subagents(SubagentAsk::Tell {
        agent: "one@beta".parse().unwrap(),
        subagent: subagent.into(),
        text: text.into(),
        through,
    })
}

fn take(id: &str) -> Request {
    Request::Subagents(SubagentAsk::Take {
        claude_session: "s1".into(),
        id: id.into(),
        kind: "Explore".into(),
    })
}

fn stop(id: &str, ends: bool) -> Request {
    Request::Subagents(SubagentAsk::Stop {
        claude_session: "s1".into(),
        id: id.into(),
        kind: "Explore".into(),
        said: "All found.".into(),
        ends,
        failed: false,
    })
}

fn sent(reply: Reply) -> Sent {
    match reply {
        Reply::Sent { messages } => messages.into_iter().next().unwrap(),
        other => panic!("unexpected {other:?}"),
    }
}

fn texts(items: &[Item]) -> Vec<&str> {
    let text = |item: &'_ Item| match &item.event {
        Event::ToSubagent { .. } => (),
        other => panic!("unexpected {other:?}"),
    };
    items.iter().for_each(text);
    let words = items.iter().filter_map(|item| match &item.event {
        Event::ToSubagent { message, .. } => Some(message.text.as_str()),
        _ => None,
    });
    words.collect()
}

/// Takes it and says that it arrived, as the hook does.
async fn read(machine: &Machine, request: Request) -> Vec<Item> {
    let mut client = machine.client().await;
    let items = items(client.take(&request).await.unwrap());
    client.received().await;
    // Its answer comes after that was handled.
    client.request(&Request::Status).await.unwrap();
    items
}

async fn state(machine: &Machine, sent: &Sent, wanted: Delivery) {
    for _ in 0..3000 {
        let ask = Request::History {
            limit: 50,
            before: None,
            with: None,
        };
        let all = items(machine.ask(ask).await.unwrap());
        if all
            .iter()
            .any(|item| item.id == sent.id && item.state == Some(wanted))
        {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("never {wanted:?}");
}

async fn runs(a: &Machine, b: &Machine, id: &str) {
    assert!(read(b, take(id)).await.is_empty());
    a.until("the subagent", |status| {
        let facts = status.machines.iter().filter_map(|m| m.facts.as_ref());
        facts
            .flat_map(|facts| facts.subagents.values().flatten())
            .any(|one| one.id == id && one.kind == "Explore")
    })
    .await;
}

async fn say(client: &mut Client, request: Request) -> Sent {
    sent(client.request(&request).await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn it_reaches_only_this_subagent_once_and_after_a_restart() {
    let (a, mut b) = pair().await;
    b.enable("s1", "One").await;
    for id in ["x1", "x2"] {
        runs(&a, &b, id).await;
    }
    a.set_pin(None, Some(PIN)).await;
    assert_eq!(a.code(tell("x1", "hi", false)).await, "control.locked");
    let mut human = a.unlocked(PIN).await;
    let first = say(&mut human, tell("x1", "first", false)).await;
    let second = say(&mut human, tell("x1", "second", false)).await;
    state(&a, &second, Delivery::Ready).await;

    b.stop().await;
    b.resume().await;
    assert!(b.receive("s1").await.is_empty(), "its agent got it");
    assert!(read(&b, take("x2")).await.is_empty());
    // Nobody confirmed this, so it comes again.
    let mut hook = b.client().await;
    let lost = items(hook.take(&take("x1")).await.unwrap());
    assert_eq!(texts(&lost), ["first", "second"]);
    drop(hook);
    let mut again = Vec::new();
    for _ in 0..500 {
        again = read(&b, take("x1")).await;
        if !again.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(texts(&again), ["first", "second"]);
    assert!(read(&b, take("x1")).await.is_empty());
    for one in [&first, &second] {
        state(&a, one, Delivery::Delivered).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_ended_is_reached_through_its_agent() {
    let (a, b) = pair().await;
    b.enable("s1", "One").await;
    runs(&a, &b, "x1").await;
    let mut human = a.client().await;
    // It wants to end, and goes on with this instead.
    let last = say(&mut human, tell("x1", "one more", false)).await;
    state(&a, &last, Delivery::Ready).await;
    assert_eq!(texts(&read(&b, stop("x1", false)).await), ["one more"]);
    state(&a, &last, Delivery::Delivered).await;

    // It may not be held back again, so this one is too late.
    let late = say(&mut human, tell("x1", "too late", false)).await;
    state(&a, &late, Delivery::Ready).await;
    assert!(read(&b, stop("x1", true)).await.is_empty());
    state(&a, &late, Delivery::Expired).await;
    let status = a
        .until("its end", |status| {
            let facts = status.machines.iter().filter_map(|m| m.facts.as_ref());
            facts
                .flat_map(|facts| facts.ended_subagents.values().flatten())
                .any(|one| one.id == "x1")
        })
        .await;
    let facts = status.machines.iter().filter_map(|m| m.facts.as_ref());
    let ended = facts.flat_map(|facts| facts.ended_subagents.values().flatten());
    let ended: Vec<_> = ended.map(|one| (one.how, one.said.as_str())).collect();
    assert_eq!(ended, [(SubagentEnd::Done, "All found.")]);

    assert_eq!(a.code(tell("x1", "hi", false)).await, "subagent.ended");
    assert_eq!(a.code(tell("x9", "hi", false)).await, "subagent.unknown");
    let through = say(&mut human, tell("x1", "wake up", true)).await;
    state(&a, &through, Delivery::Ready).await;
    let got = b.receive("s1").await;
    let Event::Message(message) = &got[0].event else {
        panic!("unexpected {got:?}");
    };
    assert!(message.text.contains("SendMessage"));
    assert!(message.text.ends_with("> wake up"), "{}", message.text);
    assert_eq!(got.len(), 1);
}
