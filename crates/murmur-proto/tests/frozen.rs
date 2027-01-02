//! What programs, machines and files of other versions rely on. The names in the
//! code may change, but not one byte of what is here. Each line in `frozen` was
//! written by 0.3.0, or by 0.4.0 if it is about something new. Add lines for what is new, and never change one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod frozen_wire;

use std::collections::BTreeSet;

use murmur_proto::{
    AppAsk, AroundAsk, ArrangeAsk, Asked, BackupAsk, BackupReply, Change, ChangeAsk, ContextAsk,
    ContextEvent, ControlAsk, DefaultsAsk, DriveAsk, Event, Facts, FindAsk, Invitation, LimitAsk,
    LocalAsk, LoginAsk, MessageAsk, OldChange, Packed, PageAsk, PeopleAsk, PlaneAsk, Reply,
    Request, RoomAsk, RoomPatch, RouteAsk, ShareAsk, SoundAsk, SshAsk, StartAsk, SubagentAsk,
    TaskAct, TaskAsk, TransferAsk, UpdateAsk, decode, encode,
};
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

/// What later versions may add to is JSON inside of an entry. It is read, and
/// written in the same way again.
#[test]
fn what_is_packed_into_entries_keeps_its_json() {
    fn check<T: Serialize + DeserializeOwned>(packed: &Packed<T>) {
        let value = packed
            .read()
            .unwrap_or_else(|_| panic!("{}", packed.as_str()));
        assert_eq!(Packed::new(&value).unwrap().as_str(), packed.as_str());
    }
    let (mut changes, mut acts, mut olds) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for event in same::<Event>(include_str!("frozen/events.txt")) {
        match &event {
            Event::TeamSet { patch, .. } => check(patch),
            Event::RoomSet { patch, .. } => check(patch),
            Event::ToSubagent { subagent, .. } => check(subagent),
            Event::Template { body, .. } => body.iter().for_each(check),
            Event::ChangeAsked { change, .. } => {
                // About a team, until 0.4.
                let old = Packed::<OldChange>::raw(change.as_str().to_owned());
                match change.read().is_err() {
                    true => {
                        check(&old);
                        olds.extend(tags(change.as_str(), "change"));
                    }
                    false => {
                        check(change);
                        changes.extend(tags(change.as_str(), "change"));
                    }
                }
            }
            Event::Context(ContextEvent::Set(entry)) => check(entry),
            Event::Context(ContextEvent::Wished { wish, .. }) => check(wish),
            Event::Context(ContextEvent::Answered { answer, .. }) => check(answer),
            Event::Shared { share, .. } => share.iter().for_each(check),
            Event::GuestDid { act, .. } => check(act),
            Event::Personal { note, .. } => check(note),
            Event::Bond { bond, .. } => check(bond),
            Event::Task(act) => {
                check(act);
                let act: Value = serde_json::from_str(act.as_str()).unwrap();
                acts.extend(tags(&act["act"].to_string(), "act"));
            }
            _ => {}
        }
    }
    let known = kinds::<Change>(r#"{"change":"?"}"#);
    assert_eq!(known, changes, "each kind needs a line");
    let known = kinds::<OldChange>(r#"{"change":"?"}"#);
    assert_eq!(known, olds, "each kind needs a line");
    let known = kinds::<TaskAct>(r#"{"act":"?"}"#);
    assert_eq!(known, acts, "each kind needs a line");
}

/// The groups of requests have kinds of their own.
#[test]
fn every_kind_in_a_group_of_requests_has_a_line() {
    let lines = include_str!("frozen/requests.txt");
    let asks = |group: &str| {
        let of_group = |line: &Value| line["request"] == group;
        let asks = values(lines).filter(of_group);
        let asks = asks.map(|line| line["ask"].as_str().unwrap().to_owned());
        asks.collect::<BTreeSet<_>>()
    };
    let unknown = r#"{"ask":"?"}"#;
    assert_eq!(kinds::<RoomAsk>(unknown), asks("room"));
    assert_eq!(kinds::<ChangeAsk>(unknown), asks("change"));
    assert_eq!(kinds::<TaskAsk>(unknown), asks("task"));
    assert_eq!(kinds::<PlaneAsk>(unknown), asks("plane"));
    assert_eq!(kinds::<ArrangeAsk>(unknown), asks("arrange"));
    assert_eq!(kinds::<UpdateAsk>(unknown), asks("updates"));
    assert_eq!(kinds::<DefaultsAsk>(unknown), asks("defaults"));
    assert_eq!(kinds::<RouteAsk>(unknown), asks("route"));
    assert_eq!(kinds::<ShareAsk>(unknown), asks("share"));
    assert_eq!(kinds::<PeopleAsk>(unknown), asks("people"));
    assert_eq!(kinds::<LimitAsk>(unknown), asks("limits"));
    let around = values(lines).filter(|line| line["ask"] == "around");
    let around: BTreeSet<_> = around
        .map(|line| line["around"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(kinds::<AroundAsk>(r#"{"around":"?"}"#), around);
    assert_eq!(kinds::<SoundAsk>(unknown), asks("sounds"));
    assert_eq!(kinds::<ContextAsk>(unknown), asks("context"));
    assert_eq!(kinds::<AppAsk>(unknown), asks("app"));
    assert_eq!(kinds::<SubagentAsk>(unknown), asks("subagents"));
    assert_eq!(kinds::<MessageAsk>(unknown), asks("messages"));
    assert_eq!(kinds::<TransferAsk>(unknown), asks("transfers"));
    assert_eq!(kinds::<StartAsk>(unknown), asks("start"));
    assert_eq!(kinds::<SshAsk>(unknown), asks("ssh"));
    assert_eq!(kinds::<ControlAsk>(unknown), asks("control"));
    assert_eq!(kinds::<LocalAsk>(unknown), asks("local"));
    assert_eq!(kinds::<FindAsk>(unknown), asks("find"));
    assert_eq!(kinds::<LoginAsk>(unknown), asks("login"));
    assert_eq!(kinds::<DriveAsk>(unknown), asks("drive"));
    assert_eq!(kinds::<PageAsk>(unknown), asks("page"));
    assert_eq!(kinds::<BackupAsk>(unknown), asks("backup"));
    let replies = tags(include_str!("frozen/replies.txt"), "backup");
    assert_eq!(kinds::<BackupReply>(r#"{"backup":"?"}"#), replies);
}

/// Somebody has to see what they allow.
#[test]
fn a_change_with_something_unknown_in_it_is_not_understood() {
    for text in [
        r#"{"change":"room_tasks","on":true,"also":1}"#,
        r#"{"change":"tasks","team":"shop","on":true}"#,
        r#"{"change":"sell"}"#,
        r#"{"change":"approval","of":{"member":{"team":"shop","agent":{"machine":[],"agent":"a"}}},"policy":"auto"}"#,
        r#"{"change":"approval","of":{"everybody":true},"policy":"auto"}"#,
        "",
    ] {
        assert!(Packed::<Change>::raw(text.into()).read().is_err(), "{text}");
    }
    // Free fields loosen nothing, so what is known of them counts.
    let patch = Packed::<RoomPatch>::raw(r#"{"purpose":"p","colour":"red"}"#.into());
    assert_eq!(patch.read().unwrap().purpose.as_deref(), Some("p"));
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
