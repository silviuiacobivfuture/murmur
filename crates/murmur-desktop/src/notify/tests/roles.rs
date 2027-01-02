//! Where the page is, in notifications.

use murmur_core::MachineId;
use murmur_proto::{EntryId, Holder, Holding, Leading, Role, RoleRequest, Roles, RoomInfo};

use super::*;

fn with(main: &str, state: Holding, other: Option<&str>) -> Status {
    let main = Holder {
        machine: main.parse().unwrap(),
        is_chosen: true,
        state,
        standing_in: other.map(|name| name.parse().unwrap()),
    };
    Status {
        roles: Roles {
            main: Some(main),
            page_url: Some("http://100.64.0.1:47801/".into()),
            ..Roles::default()
        },
        popups: Popups::Simple,
        ..status()
    }
}

#[test]
fn the_human_is_told_once_where_the_page_is() {
    let mut s = setup();
    let mut told = |room: &str, status: Status| {
        s.notifier.set_roles(room, Some(&status));
        let titles = std::mem::take(&mut s.fake.log().system).into_iter();
        titles.map(|notice| notice.title).collect::<Vec<_>>()
    };
    let desk = || with("desk", Holding::Here, None);
    let laptop = |state| with("desk", state, Some("laptop"));
    for room in ["home", "work"] {
        assert!(told(room, desk()).is_empty(), "nothing is unusual");
    }
    assert!(told("home", with("desk", Holding::Missing, None)).is_empty());
    let on_laptop = ["The page is on laptop now"];
    assert_eq!(told("home", laptop(Holding::Replaced)), on_laptop);
    // The other room is behind, then says the same.
    assert!(told("work", desk()).is_empty());
    assert!(told("work", laptop(Holding::Replaced)).is_empty());
    assert!(told("home", laptop(Holding::Returning)).is_empty());
    assert_eq!(told("home", desk()), ["The page is on desk again"]);

    let moving = with("laptop", Holding::Moving, None);
    assert!(told("home", moving).is_empty());
    let moved = with("laptop", Holding::Here, None);
    assert_eq!(told("home", moved), ["laptop is your main machine now"]);
}

/// The Human may have sat down only now.
#[test]
fn a_page_that_moved_before_is_told_as_well() {
    let mut s = setup();
    let status = with("desk", Holding::Replaced, Some("laptop"));
    s.notifier.set_roles("home", Some(&status));
    let shown = s.fake.log().system.clone();
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0].body,
        "Your main machine desk cannot be reached. laptop stands in for it."
    );
    // Without a page nobody has to know.
    let mut s = setup();
    let mut off = status;
    off.roles.page_url = None;
    s.notifier.set_roles("home", Some(&off));
    assert!(s.fake.log().system.is_empty());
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
    assert!(told("home", led(Leading::Waiting { agent })).is_empty());
    let machine = "desk".parse().unwrap();
    assert!(told("home", led(Leading::Starting { machine })).is_empty());
    assert!(told("home", away(5, true)).is_empty());
    // Another room, and another time.
    assert_eq!(told("work", away(5, false)).len(), 1);
    assert!(told("home", led(Leading::Here)).is_empty());
    assert_eq!(told("home", away(9, true)).len(), 1);
}

fn asked(sequence: u64, role: Role, accepted: bool) -> RoleRequest {
    RoleRequest {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence,
        },
        role,
        from: "laptop".parse().unwrap(),
        holder: "desk".parse().unwrap(),
        to: "laptop".parse().unwrap(),
        at: 0,
        holder_accepted: accepted,
        receiver_accepted: accepted,
        is_side: true,
        is_page: false,
        holder_away: false,
    }
}

/// Also when the policy lets all messages through, and without buttons, since
/// it takes more than a click to see what it means.
#[test]
fn a_request_to_move_a_role_is_told_once() {
    let mut s = setup();
    let mut told = |requests: Vec<RoleRequest>| {
        let room = |name: &str| RoomInfo {
            id: name.into(),
            name: name.parse().unwrap(),
            owner: None,
            is_own: true,
            is_shown: name == "office",
            has_page: false,
            machines: 1,
            online: 1,
            waiting: 0,
            agents: Vec::new(),
            pin_set: None,
            is_ready: None,
            brief: None,
            members: Vec::new(),
        };
        let status = Status {
            room: Some("office".parse().unwrap()),
            rooms: vec![room("home"), room("office")],
            role_requests: requests,
            ..status()
        };
        s.notifier.set_roles("office", Some(&status));
        std::mem::take(&mut s.fake.log().system)
    };
    let shown = told(vec![asked(1, Role::Main, false)]);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "Make laptop the main machine?");
    assert!(shown[0].body.contains("Room: office"));
    assert!(shown[0].approval.is_none());
    let both = vec![asked(1, Role::Main, false), asked(2, Role::Lead, false)];
    let shown = told(both);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "Start new leads on laptop?");
    assert!(told(vec![asked(1, Role::Main, true)]).is_empty());
    assert!(told(Vec::new()).is_empty());
    assert!(
        told(vec![asked(3, Role::Main, true)]).is_empty(),
        "it moves"
    );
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
