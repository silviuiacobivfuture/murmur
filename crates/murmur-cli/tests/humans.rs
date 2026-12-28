//! Several sessions, and several Humans in one of them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    HumanInfo, Invitation, InvitationInfo, Reply, Request, Secret, SessionInfo, Status, TeamInfo,
};

fn human(name: Option<&str>, is_owner: bool, is_you: bool, machines: &[&str]) -> HumanInfo {
    HumanInfo {
        name: name.map(label),
        is_owner,
        is_you,
        machines: machines.iter().map(|name| label(name)).collect(),
    }
}

fn session(name: &str, owner: Option<&str>, is_own: bool) -> SessionInfo {
    SessionInfo {
        id: "0123456789abcdef0123456789abcdef".into(),
        name: label(name),
        owner: owner.map(label),
        is_own,
        is_shown: is_own,
        has_page: false,
        machines: 3,
        online: 2,
        waiting: usize::from(!is_own),
        agents: vec![label("builder")],
    }
}

fn alone() -> Status {
    Status {
        humans: vec![human(None, true, true, &["desk", "laptop"])],
        ..status()
    }
}

/// In the session of Ann, as somebody she invited.
fn invited() -> Status {
    let mut status = status();
    status.humans = vec![
        human(Some("ann"), true, false, &["laptop"]),
        human(Some("bo"), false, true, &["desk"]),
    ];
    status.machines[0].human = Some(label("bo"));
    status.machines[1].human = Some(label("ann"));
    status.machines[1].is_foreign = true;
    status.sessions = vec![
        session("mine", None, true),
        session("home", Some("ann"), false),
    ];
    status
}

fn code() -> Secret {
    let invitation = Invitation {
        through: "100.64.0.7:47800".parse().unwrap(),
        session: [1; 16],
        id: [2; 8],
        secret: [3; 16],
        is_own: false,
    };
    invitation.code()
}

fn inviting(status: Status) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut usual = daemon(status, vec![]);
    move |request| match request {
        Request::Invite { .. } => Reply::Invited {
            code: code(),
            expires: NOW + 86_400_000,
        },
        other => usual(other),
    }
}

#[tokio::test]
async fn an_invitation_explains_what_is_shared_before_it_asks() {
    let mut world = World::new();
    world.person(&["y", "ann", "correct horse battery"]);
    assert_eq!(world.run(&["invite", "bo"], inviting(alone())).await, 0);
    assert_eq!(world.out.text().trim(), code().0);
    let shown = world.err.text();
    for part in [
        "only with people you trust",
        "sees of the other",
        "you copy and paste",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let expected = Request::Invite {
        human: Some(label("bo")),
        owner: Some(label("ann")),
        password: Some(Secret("correct horse battery".into())),
    };
    assert_eq!(world.changes(), [expected]);
}

#[tokio::test]
async fn nobody_is_invited_without_the_password_or_against_a_no() {
    let mut world = World::new();
    world.person(&["n"]);
    assert_eq!(world.run(&["invite", "bo"], inviting(alone())).await, 4);
    assert_eq!(world.changes(), []);
    // As an agent would do it.
    let mut world = World::new();
    let line = ["invite", "bo", "--as", "ann", "--yes"];
    assert_eq!(world.run(&line, inviting(alone())).await, 2);
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn an_invitation_is_accepted_after_the_same_explanation() {
    let mut world = World::new();
    world.person(&[&code().0, "y", "desk"]);
    let exit = world.run(&["accept"], daemon(invited(), vec![])).await;
    assert_eq!(exit, 0, "{}", world.err.text());
    assert!(world.err.text().contains("only with people you trust"));
    assert!(world.out.text().contains("desk in session home"));
    let accepted = Request::AcceptInvitation {
        code: code(),
        machine: label("desk"),
        another: true,
        own: false,
    };
    assert_eq!(world.changes(), [accepted]);

    let mut world = World::new();
    let half = &code().0[..40];
    assert_eq!(
        world.run(&["accept", half], daemon(empty(), vec![])).await,
        1
    );
    let shown = world.err.text();
    assert!(
        shown.contains("invite.invalid") && !shown.contains(half),
        "{shown}"
    );
}

#[tokio::test]
async fn it_is_always_clear_whose_something_is() {
    let mut world = World::new();
    world.run(&["status"], daemon(invited(), vec![])).await;
    let shown = world.out.text();
    for part in [
        "Session home of ann, not yours",
        "HUMAN",
        "ann, not you",
        "1 for you",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let mut world = World::new();
    world.run(&["humans"], daemon(invited(), vec![])).await;
    let shown = world.out.text();
    assert!(
        shown.contains("bo (you)") && shown.contains("owner"),
        "{shown}"
    );
    assert!(!shown.contains("murmur invite"), "{shown}");
    // Nothing of it bothers those who are alone.
    let mut world = World::new();
    world.run(&["status"], daemon(alone(), vec![])).await;
    let shown = world.out.text();
    assert!(
        !shown.contains("HUMAN") && !shown.contains("not you"),
        "{shown}"
    );
}

#[tokio::test]
async fn open_invitations_are_listed_and_cancelled() {
    let mut status = alone();
    status.invitations = vec![InvitationInfo {
        human: Some(label("cy")),
        expires: NOW + 1000,
    }];
    let mut world = World::new();
    world.run(&["humans"], daemon(status, vec![])).await;
    let shown = world.out.text();
    assert!(shown.contains("1 invitation not used yet") && shown.contains("cy, until"));
    let mut world = World::new();
    world
        .run(&["invite", "--cancel", "cy"], daemon(alone(), vec![]))
        .await;
    let human = Some(label("cy"));
    assert_eq!(world.changes(), [Request::CancelInvitation { human }]);
}

#[tokio::test]
async fn a_command_goes_to_the_session_that_is_named() {
    let mut world = World::new();
    let line = ["--session", "home", "humans", "name", "bob"];
    assert_eq!(world.run(&line, daemon(invited(), vec![])).await, 0);
    let select = Request::Select {
        session: "home".into(),
    };
    let name = Request::NameHuman { name: label("bob") };
    assert_eq!(world.changes(), [select, name]);
}

#[tokio::test]
async fn one_more_session_is_created_next_to_the_first() {
    let mut world = World::new();
    world.stdin("correct horse battery\n");
    let line = [
        "session",
        "new",
        "work",
        "--machine",
        "desk",
        "--password-stdin",
    ];
    assert_eq!(world.run(&line, daemon(invited(), vec![])).await, 0);
    let create = Request::CreateSession {
        session: label("work"),
        machine: label("desk"),
        password: Secret("correct horse battery".into()),
        another: true,
    };
    assert_eq!(world.changes(), [create]);
    let mut world = World::new();
    world.run(&["session"], daemon(invited(), vec![])).await;
    let shown = world.out.text();
    assert!(
        shown.contains("mine") && shown.contains("--session <name>"),
        "{shown}"
    );
}

#[tokio::test]
async fn whoever_shares_a_team_knows_with_whom_and_how() {
    // In a session of one's own, to which Ann was invited.
    let mut status = invited();
    status.humans[0].is_owner = false;
    status.humans[1].is_owner = true;
    let theirs = format!("{}@laptop", status.machines[1].agents[0].name);
    status.teams = vec![TeamInfo {
        name: label("shop"),
        members: vec![theirs.parse().unwrap()],
    }];
    let mut world = World::new();
    let line = ["teams", "add", "shop", &theirs];
    assert_eq!(world.run(&line, daemon(status.clone(), vec![])).await, 0);
    let shown = world.out.text().replace('\n', " ");
    for part in [
        "belongs to ann",
        "written to @shop",
        "approves what reaches",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let mut world = World::new();
    world.run(&["teams"], daemon(status, vec![])).await;
    let shown = world.out.text();
    assert!(shown.contains(&format!("{theirs} of ann")), "{shown}");
}

#[tokio::test]
async fn a_guest_is_told_how_their_agents_take_part() {
    let mut world = World::new();
    let line = ["accept", &code().0, "--machine", "desk", "--yes"];
    assert_eq!(world.run(&line, daemon(invited(), vec![])).await, 0);
    let shown = world.out.text();
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in [
        "/murmur in home",
        "belongs to ann",
        "ann can put those agents into teams",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("asks for the password"), "{shown}");

    let mut world = World::new();
    world.person(&["y", "ann", "correct horse battery"]);
    world.run(&["invite", "bo"], inviting(alone())).await;
    assert!(world.err.text().contains("`/murmur in home`"));
}
