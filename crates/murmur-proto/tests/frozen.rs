//! What programs, machines and files of other versions rely on. The names in the
//! code may change, but not one byte of what is here. Each line in `frozen` was
//! written by 0.3.0. Add lines for what is new, and never change one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod frozen_wire;

use std::collections::BTreeSet;

use murmur_proto::{Asked, Event, Facts, Invitation, Reply, Request, decode, encode};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

/// Each line is read, and must be written in the same way again.
fn same<T: Serialize + DeserializeOwned>(lines: &str) -> Vec<T> {
    let one = |line: &str| {
        let value: T = serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"));
        assert_eq!(serde_json::to_string(&value).unwrap(), line);
        value
    };
    lines.lines().map(one).collect()
}

/// What an enum can be, as its reader says when it gets something else.
fn kinds<T: DeserializeOwned>(unknown: &str) -> BTreeSet<String> {
    let error = serde_json::from_str::<T>(unknown).err().unwrap();
    let text = error.to_string();
    let names = text.split('`').skip(3).step_by(2);
    names.map(String::from).collect()
}

fn values(lines: &str) -> impl Iterator<Item = Value> {
    lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
}

/// The field that says of what kind each line is.
fn tags(lines: &str, tag: &str) -> BTreeSet<String> {
    values(lines)
        .filter_map(|line| Some(line.get(tag)?.as_str()?.to_owned()))
        .collect()
}

#[test]
fn requests_keep_their_json() {
    let lines = include_str!("frozen/requests.txt");
    for request in same::<Request>(lines) {
        let asked = serde_json::to_string(&Asked::new(&request)).unwrap();
        // 0.3.0 reads a request with this beside it.
        assert!(asked.starts_with("{\"reads\":"), "{asked}");
        assert_eq!(
            serde_json::from_str::<Asked>(&asked).unwrap().request,
            request
        );
    }
    let known = kinds::<Request>(r#"{"request":"?"}"#);
    assert_eq!(known, tags(lines, "request"), "each kind needs a line");
}

/// Older programs leave out what they do not know of.
#[test]
fn requests_of_earlier_versions_are_still_read() {
    for line in [
        r#"{"request":"create_session","session":"home","machine":"desk","password":"p"}"#,
        r#"{"request":"join","through":"100.64.0.1:47800","machine":"desk","password":"p"}"#,
        r#"{"request":"handover","claude_session":"c"}"#,
        r#"{"request":"enable_agent","claude_session":"c","name":null,"title":null,"folder":"/a"}"#,
        r#"{"request":"history","before":null,"limit":3}"#,
    ] {
        serde_json::from_str::<Request>(line).unwrap_or_else(|error| panic!("{error}: {line}"));
    }
}

#[test]
fn replies_and_facts_keep_their_json() {
    let lines = include_str!("frozen/replies.txt");
    same::<Reply>(lines);
    let known = kinds::<Reply>(r#"{"reply":"?"}"#);
    assert_eq!(known, tags(lines, "reply"), "each kind needs a line");
    same::<Facts>(include_str!("frozen/facts.txt"));
    same::<Invitation>(include_str!("frozen/invitation.txt"));
}

#[test]
fn events_keep_their_json_and_their_bytes() {
    let mut seen = BTreeSet::new();
    let mut bytes = String::new();
    let lines = include_str!("frozen/events.txt");
    for (event, line) in same::<Event>(lines).into_iter().zip(values(lines)) {
        seen.extend(line.as_object().unwrap().keys().cloned());
        let encoded = encode(&event).unwrap();
        assert_eq!(decode::<Event>(&encoded), Ok(event));
        bytes += &format!("{}\n", frozen_wire::hex(&encoded));
    }
    assert_eq!(kinds::<Event>("\"?\""), seen, "each kind needs a line");
    assert_eq!(bytes, include_str!("frozen/event_bytes.txt"));
}
