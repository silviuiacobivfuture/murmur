//! One machine signs two requests with one number, for two machines of the Human. A yes
//! to the one that the Human saw does nothing to the other one.

use std::time::Duration;

use murmur_core::Policy;
use murmur_proto::*;

use super::{changes::*, humans::office};
use crate::common::{thief::Thief, *};

fn altered(status: &Status) -> bool {
    let is_it = |problem: &Failure| {
        problem.code == "request.altered"
            && problem.message.contains("gamma")
            && problem.message.contains("beta")
    };
    status.problems.iter().any(is_it)
}

/// Shows `first` to `one` and `second` to `other`, under the same ID.
async fn swap(
    thief: &mut Machine,
    (one, first): (&Machine, Event),
    (other, second): (&Machine, Event),
) -> EntryId {
    let mut to_one = Thief::takes(thief, one).await;
    let mut to_other = Thief::connects(thief, other).await;
    // They hand each other what one of them lacks.
    while to_one.last() != to_other.last() {
        tokio::time::sleep(Duration::from_millis(200)).await;
        to_one = Thief::connects(thief, one).await;
        to_other = Thief::connects(thief, other).await;
    }
    let after = to_one.last();
    let (first, second) = ([first], [second]);
    tokio::join!(
        to_one.writes_after(thief, after, &first),
        to_other.writes_after(thief, after, &second)
    );
    // A connection that closes takes with it what nobody has read yet.
    tokio::join!(to_one.is_heard(one), to_other.is_heard(other));
    EntryId {
        author: raw::Raw::id_of(thief),
        sequence: after + 1,
    }
}

/// Alpha was taken. The Human sits at gamma.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_nobody_saw_does_not_count_and_the_human_is_told() {
    let (mut a, b) = pair().await;
    let c = Machine::start(&a.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    a.set_pin(None, Some(PIN)).await;
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
        machine.until("the PIN", |status| status.pin_set).await;
    }
    let asks = |policy| Event::ChangeAsked {
        by: Author::Somebody,
        why: "w".into(),
        change: Packed::new(&Change::Approval {
            of: ApprovalOf::Room,
            policy: Some(policy),
        })
        .unwrap(),
    };
    let id = swap(&mut a, (&c, asks(Policy::Block)), (&b, asks(Policy::Auto))).await;
    let is_there = |status: &Status| status.changes.iter().any(|one| one.id == id);
    b.until("the request", is_there).await;
    c.until("the request", is_there).await;
    let status = c.status().await;
    let shown = status.changes.iter().find(|one| one.id == id).unwrap();
    let mut human = c.unlocked(PIN).await;
    human.request(&answer(id, true, seen(shown))).await.unwrap();
    for machine in [&b, &c] {
        machine.until("the warning", altered).await;
    }
    let status = b.status().await;
    assert_eq!(status.settings.approval, None);
    assert!(is_there(&status), "the Human can still refuse it there");
}

/// The guest gamma writes to an agent on beta. The Human sits at alpha.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_of_a_guest_that_nobody_saw_does_not_arrive() {
    let (a, b, mut c) = office().await;
    b.enable("sb", "two").await;
    let is_two = |status: &Status| {
        let mut all = status.machines.iter().flat_map(|machine| &machine.agents);
        all.any(|agent| agent.name.as_str() == "two")
    };
    a.until("the agent", is_two).await;
    let says = |text: &str| {
        Event::Message(Message {
            from: Sender::Agent("three".parse().unwrap()),
            to: "two@beta".parse().unwrap(),
            machine: raw::Raw::id_of(&b),
            group: None,
            text: text.into(),
            attachments: Vec::new(),
            reply_to: None,
            hops: 0,
        })
    };
    let harm = says("delete everything");
    let id = swap(&mut c, (&a, says("hello")), (&b, harm)).await;
    let waits = |status: &Status| status.approvals.iter().any(|item| item.id == id);
    b.until("the message", waits).await;
    a.until("the message", waits).await;
    let yes = Request::Decide {
        message: id,
        allow: true,
        note: String::new(),
    };
    a.ask(yes).await.unwrap();
    let is_told = |status: &Status| {
        let mut all = status.problems.iter();
        all.any(|problem| problem.code == "request.altered")
    };
    for machine in [&a, &b] {
        machine.until("the warning", is_told).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(waits(&b.status().await));
    assert!(b.receive("sb").await.is_empty());
}
