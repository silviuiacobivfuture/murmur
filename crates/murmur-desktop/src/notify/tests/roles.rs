//! Where the page is and who signed in there, in notifications.

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::MachineId;
use murmur_proto::{EntryId, Leading, PageInfo, PhoneId, Roles, SignIn};

use super::*;

fn with(machine: Option<&str>, new: Vec<SignIn>) -> Status {
    let page = PageInfo {
        on: true,
        machine: machine.map(|name| name.parse().unwrap()),
        new,
        ..PageInfo::default()
    };
    Status {
        roles: Roles {
            page: Some(page),
            ..Roles::default()
        },
        popups: Popups::Simple,
        ..status()
    }
}

#[test]
fn the_human_is_told_once_where_the_page_is() {
    let mut s = setup();
    let mut told = |room: &str, machine: Option<&str>| {
        let status = with(machine, Vec::new());
        s.notifier.set_roles(room, Some(&status));
        let titles = std::mem::take(&mut s.fake.log().system).into_iter();
        titles.map(|notice| notice.title).collect::<Vec<_>>()
    };
    for room in ["home", "work"] {
        assert!(told(room, Some("desk")).is_empty(), "nothing is unusual");
    }
    // On its way.
    assert!(told("home", None).is_empty());
    assert_eq!(told("home", Some("laptop")), ["laptop serves the page now"]);
    // The other room is behind, then says the same.
    assert!(told("work", Some("desk")).is_empty());
    assert!(told("work", Some("laptop")).is_empty());
    assert_eq!(told("home", Some("desk")), ["desk serves the page now"]);
}

/// On each machine, also where nobody signed in, and not once for each room.
#[test]
fn the_human_is_told_once_who_signed_in() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = u64::try_from(now.as_millis()).unwrap();
    let one = |number: u8, at: u64| SignIn {
        at,
        device: PhoneId([number; 16]),
        name: "tablet".parse().unwrap(),
        from: "100.64.0.77".parse().unwrap(),
        machine: "laptop".parse().unwrap(),
    };
    let mut s = setup();
    let mut told = |room: &str, new: Vec<SignIn>| {
        let status = with(Some("desk"), new);
        s.notifier.set_roles(room, Some(&status));
        std::mem::take(&mut s.fake.log().system)
    };
    let day = 24 * 60 * 60 * 1000;
    assert!(told("home", vec![one(1, now - day)]).is_empty(), "long ago");
    let shown = told("home", vec![one(1, now - day), one(2, now)]);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "tablet signed in on the page");
    assert!(shown[0].body.contains("100.64.0.77"), "{}", shown[0].body);
    assert!(told("work", vec![one(2, now)]).is_empty());
    assert!(told("home", Vec::new()).is_empty());
}

fn led(leading: Leading) -> Status {
    let roles = Roles {
        leading,
        ..Roles::default()
    };
    Status { roles, ..status() }
}

fn away(since: u64, restartable: bool) -> Status {
    led(Leading::Away {
        agent: "lead@desk".parse().unwrap(),
        since,
        restartable,
        failure: None,
        missing: None,
        removed: false,
    })
}

#[test]
fn the_human_is_told_once_that_nobody_leads() {
    let mut s = setup();
    let mut told = |room: &str, status: Status| {
        s.notifier.set_roles(room, Some(&status));
        std::mem::take(&mut s.fake.log().system)
    };
    assert!(told("home", led(Leading::None)).is_empty());
    assert!(told("home", led(Leading::Here)).is_empty());
    let shown = told("home", away(5, true));
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "The lead lead@desk is away");
    assert!(
        shown[0].body.contains("start it again"),
        "{}",
        shown[0].body
    );
    assert!(told("home", away(5, true)).is_empty(), "known already");
    // The Human decided. If that fails, the card says so.
    let agent = "lead@desk".parse().unwrap();
    assert!(
        told(
            "home",
            led(Leading::Waiting {
                agent,
                removed: false
            })
        )
        .is_empty()
    );
    let machine = "desk".parse().unwrap();
    assert!(told("home", led(Leading::Starting { machine })).is_empty());
    assert!(told("home", away(5, true)).is_empty());
    // Another room, and another time.
    assert_eq!(told("work", away(5, false)).len(), 1);
    assert!(told("home", led(Leading::Here)).is_empty());
    assert_eq!(told("home", away(9, true)).len(), 1);
}

#[test]
fn what_was_typed_in_a_claude_is_told_once_with_the_whole_command() {
    use murmur_proto::{Author, Change, ChangeInfo};
    let mut s = setup();
    let info = |by, sequence| ChangeInfo {
        id: EntryId {
            author: MachineId([7; 32]),
            sequence,
        },
        by,
        machine: "desk".parse().unwrap(),
        at: 0,
        why: String::new(),
        change: Some(Change::Typed {
            machine: "desk".parse().unwrap(),
            command: "send web@laptop \"Hello\"".into(),
            request: String::new(),
        }),
        outcome: None,
        blocked: None,
    };
    let with = |changes| Status {
        changes,
        popups: Popups::Simple,
        ..status()
    };
    let mut told = |status: Status| {
        s.notifier.set_roles("home", Some(&status));
        let system = std::mem::take(&mut s.fake.log().system).into_iter();
        system
            .map(|notice| format!("{} | {}", notice.title, notice.body))
            .collect::<Vec<_>>()
    };
    let api = || info(Author::Agent("api".parse().unwrap()), 1);
    let words = "Typed in api@desk. Allow it? | send web@laptop \"Hello\"";
    assert_eq!(told(with(vec![api()])), [words]);
    assert!(told(with(vec![api()])).is_empty());
    let other = "Typed in a Claude on desk. Allow it? | send web@laptop \"Hello\"";
    assert_eq!(told(with(vec![api(), info(Author::Somebody, 2)])), [other]);
}

#[test]
fn a_lead_that_the_human_removed_is_not_called_away() {
    let mut s = setup();
    let gone = led(Leading::Away {
        agent: "lead@desk".parse().unwrap(),
        since: 5,
        restartable: false,
        failure: None,
        missing: None,
        removed: true,
    });
    s.notifier.set_roles("home", Some(&gone));
    let shown = std::mem::take(&mut s.fake.log().system);
    assert_eq!(shown[0].title, "This room has no lead");
    assert!(shown[0].body.contains("You removed lead@desk"));
}
