//! Several accounts in Plane: which one a room uses, their names and keys, and the
//! projects of the room.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{AccountId, Change, ChangeAsk, PlaneAsk, ProjectRef, Request, Secret};

/// Runs this on a room that has the account `shop`, while `team` is connected too.
async fn with_accounts(line: &[&str], typed: &[&str], code: u8) -> World {
    let mut world = World::new();
    world.person(typed);
    let ended = world.run(line, finds(with_tasks(), found())).await;
    assert_eq!(ended, code, "{line:?}: {}", world.err.text());
    world
}

#[tokio::test]
async fn all_accounts_are_shown_and_which_rooms_use_them() {
    let world = with_accounts(&["plane", "accounts"], &[], 0).await;
    let text = world.out.text();
    for part in [
        "shop, used in this room",
        "Address: https://plane.example.com/team",
        "Rooms: home",
        "Rooms: none on this machine",
        "The key is on: desk, laptop",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let world = with_accounts(&["plane", "accounts", "--json"], &[], 0).await;
    assert_eq!(world.json()["accounts"][1]["name"], "team");
    // Without one there is a way to the first.
    let mut world = World::new();
    world
        .run(&["plane", "accounts"], careful(with_roles()))
        .await;
    assert!(world.out.text().contains("`murmur plane connect`"));
}

#[tokio::test]
async fn a_room_uses_another_account_after_a_yes() {
    let ask = |account: Option<&str>| {
        let account = account.map(|id| AccountId(id.into()));
        Request::Plane(PlaneAsk::Use { account })
    };
    let world = with_accounts(&["plane", "use", "team"], &["y"], 0).await;
    assert_eq!(world.changes(), [ask(Some("a2"))]);
    let text = world.err.text();
    assert!(text.contains("Its agents lose their projects"), "{text}");
    let world = with_accounts(&["plane", "use", "--none"], &["y"], 0).await;
    assert_eq!(world.changes(), [ask(None)]);
    // Without a yes, or without a difference, nothing happens.
    let mut world = World::new();
    world.person(&["n"]);
    let line = ["plane", "use", "team"];
    assert_ne!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(world.changes(), []);
    let world = with_accounts(&["plane", "use", "shop"], &[], 0).await;
    assert_eq!(world.changes(), []);
    let world = with_accounts(&["plane", "use", "nobody"], &[], 1).await;
    assert!(world.err.text().contains("plane.account_unknown"));
}

#[tokio::test]
async fn an_account_gets_another_name_or_goes() {
    let world = with_accounts(&["plane", "rename", "team", "work"], &[], 0).await;
    let rename = PlaneAsk::Rename {
        account: AccountId("a2".into()),
        name: "work".parse().unwrap(),
    };
    assert_eq!(world.changes(), [Request::Plane(rename)]);
    let world = with_accounts(&["plane", "disconnect", "team"], &["y"], 0).await;
    assert_eq!(world.changes(), [disconnect("a2")]);
    // No room here uses that one.
    assert!(!world.err.text().contains("get no more tasks"));
}

/// Whoever gives a new key types nothing but the key, and it is shown nowhere.
#[tokio::test]
async fn a_new_key_is_for_the_account_that_was_named() {
    for (line, id, workspace) in [
        (vec!["plane", "key"], "a1", "shop"),
        (vec!["plane", "key", "team"], "a2", "team"),
    ] {
        let world = with_accounts(&line, &[KEY], 0).await;
        let expected = PlaneAsk::Connect {
            address: "https://plane.example.com".into(),
            workspace: workspace.into(),
            key: Secret(KEY.into()),
            you: None,
            own_account: true,
            name: None,
            account: Some(AccountId(id.into())),
            switch: false,
        };
        assert_eq!(connected(&world), Some(Request::Plane(expected)));
        assert!(world.out.text().contains("Delete the old one in Plane"));
        assert_secret(&world);
    }
}

/// The room keeps what it has, unless the Human says that it changes.
#[tokio::test]
async fn one_more_account_has_a_name_and_can_be_used_at_once() {
    for (more, is_switch, said) in [
        (vec![], false, "You connect a further account"),
        (vec!["--switch"], true, "It changes to the one that you"),
    ] {
        let mut line = vec!["plane", "connect", PAGE, "--name", "work"];
        line.extend(more);
        let world = with_accounts(&line, &["y", "1", "", KEY, "1", "y"], 0).await;
        assert!(world.err.text().contains(said), "{}", world.err.text());
        let Some(Request::Plane(PlaneAsk::Connect { name, switch, .. })) = connected(&world) else {
            panic!("{}", world.err.text());
        };
        assert_eq!(name.unwrap().as_str(), "work");
        assert_eq!(switch, is_switch);
    }
}

#[tokio::test]
async fn the_projects_of_a_room_are_shown_and_chosen() {
    let world = with_accounts(&["plane", "projects"], &[], 0).await;
    let text = world.out.text();
    assert!(
        text.contains("SHOP") && text.contains("builder@desk"),
        "{text}"
    );
    let mut state = with_tasks();
    state.pin_set = true;
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["1234"]);
    let line = ["plane", "projects", "SHOP", "SHOP"];
    let code = world.run(&line, careful(state)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let asked = world.changes().into_iter().find_map(|one| match one {
        Request::Change(ChangeAsk::Ask { change, .. }) => Some(change),
        _ => None,
    });
    let Some(Change::Projects { projects }) = asked else {
        panic!("{:?}", world.changes());
    };
    let keys: Vec<_> = projects.iter().map(|one: &ProjectRef| &one.key).collect();
    assert_eq!(keys, ["SHOP"], "once is enough");
}
