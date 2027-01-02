//! How the accounts of all machines become the same, and who is not believed.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_proto::{PlaneAccount, SharedAccounts};

use super::{
    super::{
        accounts::free,
        kept::{Kept, id_of},
    },
    *,
};
use crate::shared::MAX_AHEAD;

const NOW: u64 = 1_000_000_000;

fn key_of(address: &str, text: &str) -> PlaneKey {
    PlaneKey {
        address: address.into(),
        workspace: "team".into(),
        key: Secret(text.into()),
        account: Some(person(10, "murmur")),
        you: None,
    }
}

fn account(key: PlaneKey, changed: u64) -> PlaneAccount {
    PlaneAccount {
        id: id_of(&key),
        name: "team".parse().unwrap(),
        named: changed,
        changed,
        key: Some(key),
        holders: vec![(MachineId([1; 32]), "alpha".into())],
        rooms: BTreeMap::new(),
        typed: true,
    }
}

fn said(accounts: Vec<PlaneAccount>) -> SharedAccounts {
    SharedAccounts {
        accounts,
        ..SharedAccounts::default()
    }
}

fn merged(all: &[&SharedAccounts]) -> Kept {
    let mut kept = Kept::default();
    for one in all {
        kept.merge(one, NOW);
    }
    kept
}

const HERE: &str = "https://plane.example.com";
const THERE: &str = "https://tasks.example.com";

#[test]
fn a_key_cannot_be_sent_to_another_address() {
    let right = said(vec![account(key_of(HERE, "one"), 10)]);
    let id = right.accounts[0].id.clone();
    let mut kept = merged(&[&right]);
    // It calls its own address by the ID of the account of the Human.
    let mut lie = account(key_of(THERE, "one"), 20);
    lie.id = id.clone();
    // And an address that is not written as murmur writes it.
    let strange = account(key_of("https://plane.example.com/", "two"), 20);
    let before = kept.clone();
    kept.merge(&said(vec![lie, strange]), NOW);
    assert_eq!(kept, before);
    // As another account it is one more, and the first one stays as it is.
    kept.merge(&said(vec![account(key_of(THERE, "one"), 20)]), NOW);
    assert_eq!(kept.accounts.len(), 2);
    assert_eq!(kept.find(&id).unwrap().key, right.accounts[0].key);
}

#[test]
fn the_latest_wins_in_any_order() {
    let old = said(vec![account(key_of(HERE, "old"), 10)]);
    let new = said(vec![account(key_of(HERE, "new"), 20)]);
    let mut gone = account(key_of(HERE, "new"), 20);
    (gone.key, gone.holders) = (None, Vec::new());
    let gone = said(vec![gone]);
    let all = [&old, &new, &gone];
    let expected = merged(&all);
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        assert_eq!(merged(&order.map(|one| all[one])), expected, "{order:?}");
    }
    // At the same moment deleted wins.
    assert_eq!(expected.present().count(), 0);
    // A new key after that connects it again.
    let again = said(vec![account(key_of(HERE, "again"), 30)]);
    assert_eq!(merged(&[&again, &gone, &old]).present().count(), 1);
}

#[test]
fn a_clock_that_is_wrong_does_not_win_for_ever() {
    let good = said(vec![account(key_of(HERE, "good"), NOW)]);
    let ahead = said(vec![account(key_of(HERE, "bad"), NOW + 2 * MAX_AHEAD)]);
    let kept = merged(&[&good, &ahead]);
    assert_eq!(kept, merged(&[&good]));
}

#[test]
fn everybody_who_had_the_key_is_known() {
    let mut beta = account(key_of(HERE, "one"), 10);
    beta.holders = vec![(MachineId([2; 32]), "beta".into())];
    let alpha = account(key_of(HERE, "one"), 10);
    let (alpha, beta) = (said(vec![alpha]), said(vec![beta]));
    let kept = merged(&[&alpha, &beta]);
    assert_eq!(kept.accounts[0].holders.len(), 2);
    // A new key was on nobody yet.
    let mut new = account(key_of(HERE, "new"), 20);
    new.holders.clear();
    let kept = merged(&[&alpha, &beta, &said(vec![new])]);
    assert!(kept.accounts[0].holders.is_empty());
}

/// Until 0.8 a machine that was off kept the key of a room that was disconnected.
#[test]
fn what_was_disconnected_before_does_not_come_back() {
    let room = |name: &str, at| BTreeMap::from([(name.to_owned(), at)]);
    let mut old = account(key_of(HERE, "old"), 10);
    (old.typed, old.rooms) = (false, room("aa", 10));
    let off = SharedAccounts {
        off: room("aa", 20),
        ..SharedAccounts::default()
    };
    let old = said(vec![old]);
    for order in [[&old, &off], [&off, &old]] {
        assert_eq!(merged(&order).present().count(), 0);
    }
    // Another room still has it.
    let mut other = old.clone();
    other.accounts[0].rooms = room("bb", 5);
    assert_eq!(merged(&[&old, &off, &other]).present().count(), 1);
    // The Human typed it since.
    let typed = said(vec![account(key_of(HERE, "old"), 30)]);
    assert_eq!(merged(&[&old, &off, &typed]).present().count(), 1);
}

#[test]
fn two_accounts_never_have_one_name() {
    let name: Label = "team".parse().unwrap();
    assert_eq!(free(&name, |_| true), name);
    let taken = ["team", "team-2"];
    let found = free(&name, |name| !taken.contains(&name.as_str()));
    assert_eq!(found.as_str(), "team-3");
}
