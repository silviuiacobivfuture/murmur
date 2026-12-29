//! Machines with different versions of murmur do no work together, and nothing of
//! it is lost or done twice.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;
#[path = "common/desk.rs"]
mod desk;

use common::*;
use desk::*;
use murmur_core::Policy;
use murmur_engine::MESSAGE_LIFETIME_MILLIS;
use murmur_proto::{Delivery, Event, Scope};

const DAY: u64 = 24 * 60 * 60 * 1000;

#[test]
fn the_same_version_writes_plain_entries_and_works_at_once() {
    let (mut a, mut b) = both();
    let id = a.say("two@beta", "hi");
    assert!(!is_later(a.get(), id));
    exchange(a.get(), b.get(), 1_000);
    assert_eq!(b.texts("sb"), ["hi"]);
}

/// A machine never hears from itself which version it has.
#[test]
fn agents_of_one_machine_write_to_each_other_at_once() {
    let (mut a, _b) = both();
    a.say("one@alpha", "here");
    assert_eq!(a.texts("sa"), ["here"]);
}

#[test]
fn messages_wait_in_both_directions_and_arrive_once_in_order() {
    let (mut a, mut b) = both();
    a.run(Some(NEW));
    let first = a.say("two@beta", "1");
    assert!(is_later(a.get(), first));
    a.say("two@beta", "2");
    b.say("one@alpha", "b1");
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_000);
    a.say("two@beta", "3");
    b.say("one@alpha", "b2");
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_000);

    assert!(a.texts("sa").is_empty());
    assert!(b.texts("sb").is_empty());
    assert_eq!(a.get().state(first), Some(Delivery::Queued));
    // Both see it, and what it waits for.
    assert_eq!(b.get().state(first), Some(Delivery::Queued));
    assert_eq!(a.get().waiting_for_version(key(2).id()), 5);
    assert_eq!(b.get().waiting_for_version(key(1).id()), 5);

    // Whatever restarts in between.
    a.run(Some(NEW));
    b.run(Some(OLD));
    assert!(a.texts("sa").is_empty() && b.texts("sb").is_empty());

    b.run(Some(NEW));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), 1_000);
    assert_eq!(a.texts("sa"), ["b1", "b2"]);
    assert_eq!(b.texts("sb"), ["1", "2", "3"]);
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), 1_000);
    b.run(Some(NEW));
    assert!(a.texts("sa").is_empty() && b.texts("sb").is_empty());
    assert_eq!(a.get().state(first), Some(Delivery::Delivered));
    assert_eq!(a.get().waiting_for_version(key(2).id()), 0);
}

#[test]
fn a_machine_that_goes_back_gets_what_waited() {
    let (mut a, mut b) = both();
    a.run(Some(NEW));
    a.say("two@beta", "for the new one");
    b.say("one@alpha", "from the old one");
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_000);
    assert!(b.texts("sb").is_empty());
    a.run(Some(OLD));
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    assert_eq!(b.texts("sb"), ["for the new one"]);
    assert_eq!(a.texts("sa"), ["from the old one"]);
}

/// The entries of an updated machine arrive before it says its version.
#[test]
fn an_entry_says_itself_that_it_has_to_wait() {
    let (mut a, mut b) = both();
    a.run(Some(NEW));
    a.say("two@beta", "hi");
    exchange(a.get(), b.get(), 1_000);
    assert!(b.texts("sb").is_empty());
    assert_eq!(b.get().version_of(key(1).id()), Some(NEW));
}

#[test]
fn three_versions_wait_for_each_other_until_all_have_one() {
    let (mut a, mut b) = both();
    let mut c = Desk::new(3, Some(OLD));
    let name = "gamma".parse().unwrap();
    a.get().admit(key(3).id(), name, 1_000).unwrap();
    meet((&mut a, Some(OLD)), (&mut c, Some(OLD)), 1_000);
    c.agent("sc", "three");
    meet((&mut a, Some(OLD)), (&mut c, Some(OLD)), 1_000);
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    meet((&mut b, Some(OLD)), (&mut c, Some(OLD)), 1_000);

    a.run(Some("0.6.0"));
    b.run(Some(NEW));
    c.say("one@alpha", "c to a");
    b.say("three@gamma", "b to c");
    a.say("two@beta", "a to b");
    let versions = |desk: usize| [Some("0.6.0"), Some(NEW), Some(OLD)][desk];
    meet((&mut a, versions(0)), (&mut b, versions(1)), 1_000);
    meet((&mut b, versions(1)), (&mut c, versions(2)), 1_000);
    meet((&mut a, versions(0)), (&mut c, versions(2)), 1_000);
    assert!(a.texts("sa").is_empty());
    assert!(b.texts("sb").is_empty());
    assert!(c.texts("sc").is_empty());

    // One after the other gets the newest one.
    b.run(Some("0.6.0"));
    meet((&mut a, versions(0)), (&mut b, versions(0)), 1_000);
    assert_eq!(b.texts("sb"), ["a to b"]);
    c.run(Some("0.6.0"));
    meet((&mut b, versions(0)), (&mut c, versions(0)), 1_000);
    assert_eq!(c.texts("sc"), ["b to c"]);
    meet((&mut a, versions(0)), (&mut c, versions(0)), 1_000);
    assert_eq!(a.texts("sa"), ["c to a"]);
}

#[test]
fn a_message_that_waits_for_a_version_does_not_expire() {
    let (mut a, mut b) = both();
    a.run(Some(NEW));
    let id = a.say("two@beta", "hi");
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_000);
    let late = 1_000 + 3 * MESSAGE_LIFETIME_MILLIS;
    a.get().clean(late).unwrap();
    b.get().clean(late).unwrap();
    assert_eq!(a.get().state(id), Some(Delivery::Queued));

    b.run(Some(NEW));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), late);
    // It has its whole time from now on.
    b.get().clean(late + DAY).unwrap();
    assert_eq!(b.texts("sb"), ["hi"]);

    // One that waits for nothing but its machine still does.
    let id = a.say("two@beta", "too late");
    a.get().clean(late + 2 * MESSAGE_LIFETIME_MILLIS).unwrap();
    assert_eq!(a.get().state(id), Some(Delivery::Expired));
}

#[test]
fn a_no_passes_and_a_yes_waits() {
    let (mut a, mut b) = both();
    let ask = Scope::Machine("beta".parse().unwrap());
    b.get().set_policy(&ask, Some(Policy::Ask), 1_000).unwrap();
    let ids = [0, 1].map(|_| send(a.get(), Some("one"), "two@beta"));
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    assert!(ids.map(|id| a.get().state(id)) == [Some(Delivery::AwaitingApproval); 2]);

    a.run(Some(NEW));
    a.get().decide(ids[0], false, 1_500).unwrap();
    a.get().decide(ids[1], true, 1_500).unwrap();
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_600);
    assert_eq!(b.get().state(ids[0]), Some(Delivery::Rejected));
    assert_eq!(b.get().state(ids[1]), Some(Delivery::AwaitingApproval));
    b.run(Some(NEW));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), 1_700);
    assert_eq!(b.get().state(ids[1]), Some(Delivery::Ready));
}

#[test]
fn clips_and_questions_of_another_version_wait_too() {
    let (mut a, mut b) = both();
    b.get().copy_text("before".into(), 1_000).unwrap();
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    a.run(Some(NEW));
    b.get().copy_text("after".into(), 1_100).unwrap();
    let why = String::new();
    b.get()
        .ask_human("sb", "which?", &why, vec![], 1_100)
        .unwrap();
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_200);
    let clips = |desk: &mut Desk| {
        let items = pages(desk.get(), 10).into_iter();
        let texts = items.filter_map(|item| match item.event {
            Event::ClipText(text) => Some(text),
            _ => None,
        });
        texts.collect::<Vec<_>>()
    };
    assert_eq!(clips(&mut a), ["before"]);
    assert_eq!(a.get().held_clip().unwrap().1, key(2).id());
    assert!(a.get().questions().is_empty());
    a.run(Some(NEW));
    assert_eq!(clips(&mut a), ["before"]);
    b.run(Some(NEW));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), 1_300);
    assert_eq!(clips(&mut a), ["after", "before"]);
    assert_eq!(a.get().held_clip(), None);
    assert_eq!(a.get().questions().len(), 1);
}

/// An older machine passes an entry that it cannot read on to another Human only
/// as "there is one".
#[test]
fn a_message_that_an_older_machine_withheld_is_sent_again() {
    let (mut a, mut b) = both();
    a.run(Some(NEW));
    let id = a.say("two@beta", "hi");
    let own = key(1).id();
    // As if it had been deleted there before it was updated.
    let mut entries = a.get().missing_from(b.get().versions(), 50).unwrap();
    let later = entries
        .iter_mut()
        .find(|entry| entry.sequence == id.sequence);
    let later = later.unwrap();
    later.body.clear();
    let day = 9 * DAY;
    assert!(b.get().receive_from(Some(own), entries, day).unwrap() > 0);
    b.run(Some(NEW));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), day);
    assert!(b.texts("sb").is_empty());
    assert_eq!(a.get().state(id), Some(Delivery::Queued));

    let known = b.get().versions().clone();
    let other = key(2).id();
    assert_eq!(a.get().send_lost_again(other, &known, day).unwrap(), 1);
    assert_eq!(a.get().state(id), Some(Delivery::Expired));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), day);
    assert_eq!(b.texts("sb"), ["hi"]);
    let known = b.get().versions().clone();
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), day);
    assert_eq!(a.get().send_lost_again(other, &known, day).unwrap(), 0);
}

/// One with 0.3.1 knows no rule, and says its version only after its entries.
#[test]
fn what_an_older_murmur_sent_before_it_said_its_version_waits() {
    let (mut a, mut b) = both();
    // Neither ever had this rule.
    for desk in [&mut a, &mut b] {
        desk.run(None);
        desk.get().set_setting("releases", b"{}").unwrap();
    }
    b.get().copy_text("counts".into(), 1_000).unwrap();
    exchange(a.get(), b.get(), 1_000);
    a.run(Some(NEW));
    let sent = a.say("two@beta", "hi");
    assert!(is_later(a.get(), sent));
    b.say("one@alpha", "old");
    b.get().copy_text("waits".into(), 1_000).unwrap();
    exchange(a.get(), b.get(), 1_000);
    assert!(a.texts("sa").is_empty());
    let own = key(2).id();
    a.get().heard_version(own, Some("0.3.1"), 1_000).unwrap();
    assert_eq!(pages(a.get(), 10).len(), 3);
    assert!(a.texts("sa").is_empty());

    b.run(Some(NEW));
    // It learns from the entries that `alpha` is up to date.
    assert_eq!(b.texts("sb"), ["hi"]);
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), 1_000);
    assert_eq!(a.texts("sa"), ["old"]);
    assert_eq!(pages(a.get(), 10).len(), 4);
}

#[test]
fn a_machine_that_was_removed_blocks_nothing() {
    let (mut a, mut b) = both();
    a.run(Some(NEW));
    let to = a.say("two@beta", "hi");
    b.say("one@alpha", "last words");
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_000);
    a.get().remove(&"beta".parse().unwrap(), 1_000).unwrap();
    a.get().clean(1_100).unwrap();
    assert_eq!(a.get().state(to), Some(Delivery::Expired));
    assert_eq!(a.texts("sa"), ["last words"]);
    assert_eq!(a.get().waiting_for_version(key(2).id()), 0);
}

#[test]
fn a_member_that_floods_versions_changes_nothing_for_others() {
    let (mut a, mut b) = both();
    b.say("one@alpha", "hi");
    for n in 0..200 {
        let version = format!("9.9.{n}");
        a.get()
            .heard_version(key(2).id(), Some(&version), 1_000)
            .unwrap();
    }
    let long = "9".repeat(10_000);
    assert!(
        !a.get()
            .heard_version(key(2).id(), Some(&long), 1_000)
            .unwrap()
    );
    assert!(
        !a.get()
            .heard_version(key(1).id(), Some("1"), 1_000)
            .unwrap()
    );
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    assert_eq!(a.texts("sa"), ["hi"]);
}
