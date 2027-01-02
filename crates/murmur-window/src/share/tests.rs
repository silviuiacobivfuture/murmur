//! What a guest still sees after each look, and what never just vanishes.
#![allow(clippy::unwrap_used)]

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{
    Ask, Dialog, Event, GuestView, Item, Permission, ShareLevel, SharedState, SharedView,
};

use super::*;

const MACHINE: MachineId = MachineId([2; 32]);
const ROOM: &str = "aa";
const KEY: &str = "shared aa ann";

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

fn asks(sequence: u64) -> Item {
    let permission = Permission {
        tool: "Bash".into(),
        detail: "make".into(),
        is_cut: false,
    };
    Item {
        id: id(sequence),
        machine: label("laptop"),
        timestamp: Timestamp {
            millis: text::now(),
            counter: 0,
        },
        event: Event::Dialog(Dialog {
            from: label("docs"),
            ask: Ask::Permission(permission),
        }),
        state: None,
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

fn id(sequence: u64) -> EntryId {
    EntryId {
        author: MACHINE,
        sequence,
    }
}

fn told(until: u64, state: SharedState) -> Told {
    Told {
        given: Vec::new(),
        got: vec![ShareInfo {
            human: Some(label("ann")),
            level: ShareLevel::Full,
            machines: vec![label("laptop")],
            until: Some(until),
            trusted: Vec::new(),
        }],
        views: vec![SharedView {
            human: Some(label("ann")),
            machine: label("laptop"),
            state,
        }],
        at: text::now(),
    }
}

fn view(until: u64, now: u64, dialogs: Vec<Item>) -> SharedState {
    SharedState::Open(Box::new(GuestView {
        machine: label("laptop"),
        level: ShareLevel::Full,
        until: Some(until),
        now,
        agents: Vec::new(),
        approvals: Vec::new(),
        questions: Vec::new(),
        dialogs,
        history: Vec::new(),
    }))
}

fn look(shares: &mut Shares, told: Told) -> Vec<String> {
    shares.told.insert(ROOM.into(), told);
    shares.settle(|_| "office".into())
}

const HOUR: u64 = 3_600_000;

#[test]
fn the_clock_of_the_owner_counts() {
    let mut shares = Shares::default();
    let now = text::now();
    // There it is two hours later, so one hour from now is over already.
    let late = view(now + HOUR, now + 2 * HOUR, Vec::new());
    look(&mut shares, told(now + HOUR, late));
    assert!(shares.one(KEY).unwrap().is_ended());

    let mut shares = Shares::default();
    let early = view(now - HOUR, now - 2 * HOUR, Vec::new());
    look(&mut shares, told(now - HOUR, early));
    let one = shares.one(KEY).unwrap();
    assert_eq!(one.how, How::Open);
    let state = one.state(text::now());
    assert!(state.starts_with("Full access, "), "{state}");
}

#[test]
fn an_end_is_said_once_and_stays_until_it_was_read() {
    let mut shares = Shares::default();
    let until = text::now() + HOUR;
    let open = |dialogs| told(until, view(until, text::now(), dialogs));
    assert!(look(&mut shares, open(vec![asks(1)])).is_empty());
    assert_eq!(shares.count(), 1);

    // Written for somebody who is not there, it is kept.
    let who: Address = "docs@laptop".parse().unwrap();
    let to = To::Agent(who);
    shares.write(KEY, &to, "Hello".into(), || "Message".into());
    assert_eq!(look(&mut shares, Told::default()), ["ann"]);
    assert!(look(&mut shares, Told::default()).is_empty());
    let one = shares.one(KEY).unwrap().clone();
    assert!(one.is_ended());
    assert_eq!(shares.count(), 0);
    assert_eq!(shares.lost(&one, |_| false)[0].text, "Hello");
    assert_eq!(shares.unsent(), 1);

    shares.drop_text(KEY, &to);
    shares.leave(KEY);
    assert!(shares.one(KEY).is_none());
}

#[test]
fn what_was_answered_waits_no_more_until_it_comes_back() {
    let mut shares = Shares::default();
    let until = text::now() + HOUR;
    let open = |dialogs| told(until, view(until, text::now(), dialogs));
    look(&mut shares, open(vec![asks(1), asks(2)]));
    shares.answered.insert((KEY.into(), id(1)));
    assert_eq!(shares.count(), 1);
    assert!(shares.is_steady());
    // Another card moves up to its place.
    look(&mut shares, open(vec![asks(2)]));
    assert!(!shares.is_steady());
    assert!(shares.answered.is_empty());
}

#[test]
fn a_machine_that_is_away_loses_no_text() {
    let mut shares = Shares::default();
    let until = text::now() + HOUR;
    look(&mut shares, told(until, view(until, text::now(), vec![])));
    let to = To::Question(id(7));
    shares.write(KEY, &to, "Yes".into(), || "Answer".into());
    look(&mut shares, told(until, SharedState::Away));
    let one = shares.one(KEY).unwrap().clone();
    assert!(shares.lost(&one, |_| false).is_empty());
    assert_eq!(one.away(), ["laptop"]);
    // Back, and the question is gone.
    look(&mut shares, told(until, view(until, text::now(), vec![])));
    let one = shares.one(KEY).unwrap().clone();
    assert_eq!(shares.lost(&one, |_| false).len(), 1);
    // While it is sent, it is not lost.
    assert!(shares.lost(&one, |_| true).is_empty());
}
