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

/// Shows `first` to `one` and `second` to `other`, under the same ID. `text` is what a
/// machine shows for an ID.
async fn swap(
    thief: &mut Machine,
    (one, first): (&Machine, Event),
    (other, second): (&Machine, Event),
    text: impl Fn(&Status, EntryId) -> Option<String>,
) -> EntryId {
    let mut to_one = Thief::takes(thief, one).await;
    let mut to_other = Thief::connects(thief, other).await;
    let author = raw::Raw::id_of(thief);
    let (first, second) = ([first], [second]);
    loop {
        // They hand each other what one of them lacks.
        while to_one.last() != to_other.last() {
            tokio::time::sleep(Duration::from_millis(200)).await;
            to_one = Thief::connects(thief, one).await;
            to_other = Thief::connects(thief, other).await;
        }
        let after = to_one.last();
        tokio::join!(
            to_one.writes_after(thief, after, &first),
            to_other.writes_after(thief, after, &second)
        );
        // A connection that closes takes with it what nobody has read yet.
        tokio::join!(to_one.is_heard(one), to_other.is_heard(other));
        let sequence = after + 1;
        let id = EntryId { author, sequence };
        let is_there = |status: &Status| text(status, id).is_some();
        let here = one.until("the request", is_there).await;
        let there = other.until("the request", is_there).await;
        if text(&here, id) != text(&there, id) {
            return id;
        }
        // One of them was faster to pass it on than the thief was. Once more.
        to_one = Thief::connects(thief, one).await;
        to_other = Thief::connects(thief, other).await;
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
    let text = |status: &Status, id| {
        let change = status.changes.iter().find(|one| one.id == id)?;
        Some(format!("{:?}", change.change))
    };
    let (block, auto) = (asks(Policy::Block), asks(Policy::Auto));
    let id = swap(&mut a, (&c, block), (&b, auto), text).await;
    let is_there = |status: &Status| status.changes.iter().any(|one| one.id == id);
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
    let text = |status: &Status, id| {
        let item = status.approvals.iter().find(|item| item.id == id)?;
        Some(format!("{:?}", item.event))
    };
    let id = swap(&mut c, (&a, says("hello")), (&b, harm), text).await;
    let waits = |status: &Status| status.approvals.iter().any(|item| item.id == id);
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
