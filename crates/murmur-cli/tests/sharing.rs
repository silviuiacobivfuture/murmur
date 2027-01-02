//! Access to a room for another person, from the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Danger, GuestAct, GuestDone, HumanInfo, Reply, Request, ShareAsk, ShareInfo, ShareLevel,
    ShareReply, Status,
};

const HOUR: u64 = 3_600_000;

fn two_people() -> Status {
    let human = |name, is_you, machines: &[&str]| HumanInfo {
        name: Some(label(name)),
        is_owner: is_you,
        is_you,
        machines: machines.iter().map(|name| label(name)).collect(),
        chat: None,
    };
    Status {
        humans: vec![
            human("bo", true, &["desk", "laptop"]),
            human("ann", false, &["attic"]),
        ],
        ..status()
    }
}

fn sharing(given: Vec<ShareInfo>) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut usual = daemon(two_people(), vec![]);
    move |request| match request {
        Request::Share(ShareAsk::Show) => Reply::Share(ShareReply::State {
            given: given.clone(),
            got: Vec::new(),
            views: Vec::new(),
        }),
        Request::Share(ShareAsk::Done { .. }) => Reply::Share(ShareReply::Done(vec![GuestDone {
            at: murmur_core::Timestamp {
                millis: NOW,
                counter: 0,
            },
            machine: label("desk"),
            act: Some(GuestAct::Write {
                agent: label("api"),
                text: "use\nthis".into(),
            }),
        }])),
        Request::Share(_) => Reply::Done,
        other => usual(other),
    }
}

fn give(level: ShareLevel, machines: &[&str], millis: Option<u64>, t: Vec<Danger>) -> Request {
    Request::Share(ShareAsk::Give {
        with: label("ann"),
        level,
        machines: machines.iter().map(|name| label(name)).collect(),
        millis,
        trusted: t,
    })
}

/// The least that is possible, for a working day.
#[tokio::test]
async fn without_more_words_a_person_may_only_look() {
    let mut world = World::new();
    world.person(&["y"]);
    let exit = world.run(&["room", "share", "ann"], sharing(vec![])).await;
    assert_eq!(exit, 0, "{}", world.err.text());
    let all = give(
        ShareLevel::View,
        &["desk", "laptop"],
        Some(8 * HOUR),
        vec![],
    );
    assert_eq!(world.changes(), [all]);
    let shown = world.err.text();
    for part in ["They can only look", "desk, laptop", "after 8h"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}

#[tokio::test]
async fn full_access_says_what_it_means_and_what_still_asks() {
    let line = [
        "room",
        "share",
        "ann",
        "--level",
        "full",
        "--machines",
        "desk",
        "--for",
        "until-ended",
        "--trust",
        "remove",
    ];
    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(world.run(&line, sharing(vec![])).await, 0);
    let expected = give(ShareLevel::Full, &["desk"], None, vec![Danger::RemoveAgent]);
    assert_eq!(world.changes(), [expected]);
    let shown = world.err.text();
    for part in [
        "trust with your computer",
        "Without asking you, they can remove an agent",
        "You are asked before they start an agent",
        "does not end by itself",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}

#[tokio::test]
async fn a_no_and_a_wrong_line_give_nothing() {
    let mut world = World::new();
    world.person(&["n"]);
    assert_eq!(
        world.run(&["room", "share", "ann"], sharing(vec![])).await,
        4
    );
    assert_eq!(world.changes(), []);
    for line in [
        &["room", "share", "ann", "--trust", "remove", "-y"][..],
        &["room", "share", "ann", "--for", "0h", "-y"],
        &["room", "share", "ann", "--for", "91d", "-y"],
        &["room", "share", "ann", "--for", "long", "-y"],
    ] {
        let mut world = World::new();
        assert_ne!(world.run(line, sharing(vec![])).await, 0, "{line:?}");
        assert_eq!(world.changes(), [], "{line:?}");
    }
}

#[tokio::test]
async fn the_list_says_who_and_until_when_and_ending_it_asks_nothing() {
    let full = ShareInfo {
        human: Some(label("ann")),
        level: ShareLevel::Full,
        machines: vec![label("desk")],
        until: None,
        trusted: vec![Danger::StartUnasked],
    };
    let mut world = World::new();
    assert_eq!(world.run(&["room", "people"], sharing(vec![full])).await, 0);
    let shown = world.out.text();
    for part in ["ann", "full", "desk", "when you end it", "room unshare"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let mut world = World::new();
    assert_eq!(world.run(&["room", "people"], sharing(vec![])).await, 0);
    assert!(world.out.text().contains("nobody"), "{}", world.out.text());

    let mut world = World::new();
    assert_eq!(
        world
            .run(&["room", "unshare", "ann"], sharing(vec![]))
            .await,
        0
    );
    let end = Request::Share(ShareAsk::End { with: label("ann") });
    assert_eq!(world.changes(), [end]);
}

#[tokio::test]
async fn what_a_person_did_is_listed() {
    let mut world = World::new();
    let line = ["room", "people", "ann"];
    assert_eq!(world.run(&line, sharing(vec![])).await, 0);
    let shown = world.out.text();
    assert!(shown.contains("wrote to api: use this"), "{shown}");
}
