#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, daemon, empty, refuse, status};
use murmur_proto::{Author, ChangeAsk, ChangeInfo, EntryId, Reply, Request, Secret, Status};

const PIN: &str = "2468";

/// Refuses protected requests until the right PIN was sent.
fn guarded() -> impl FnMut(&Request) -> Reply + Send {
    let mut unlocked = false;
    let mut open = daemon(with_pin(), vec![]);
    move |request| match request {
        Request::Unlock { pin } if pin.0 == PIN => {
            unlocked = true;
            Reply::Done
        }
        Request::Unlock { .. } => refuse("pin.wrong"),
        Request::SetPolicy { .. } | Request::Send { .. } if !unlocked => refuse("control.locked"),
        Request::Send { .. } => Reply::Sent { messages: vec![] },
        Request::Change(ChangeAsk::Ask { change, .. }) => Reply::ChangeWaits {
            change: waiting(change.clone()),
        },
        other => open(other),
    }
}

fn waiting(change: murmur_proto::NamedChange) -> ChangeInfo {
    ChangeInfo {
        id: EntryId {
            author: status().machines[0].id,
            sequence: 1,
        },
        by: Author::Somebody,
        machine: "laptop".parse().unwrap(),
        at: 0,
        why: String::new(),
        change: Some(change),
        outcome: None,
        blocked: None,
    }
}

fn with_pin() -> Status {
    Status {
        pin_set: true,
        ..status()
    }
}

fn unlocks(world: &World) -> usize {
    let requests = world.requests.lock().unwrap();
    let unlock = |r: &&Request| matches!(r, Request::Unlock { .. });
    requests.iter().filter(unlock).count()
}

#[tokio::test]
async fn protected_actions_ask_once_and_are_retried() {
    let mut world = World::new();
    world.pins(&[PIN]);
    // The message is piped in, so the PIN must come from somewhere else.
    world.stdin("piped message");
    let code = world.run(&["send", "reviewer@laptop"], guarded()).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert_eq!((unlocks(&world), world.changes().len()), (1, 3));
    let shown = world.err.text() + &world.out.text();
    assert!(!shown.contains(PIN));
}

#[tokio::test]
async fn a_wrong_pin_changes_nothing_and_is_not_asked_again() {
    let mut world = World::new();
    world.pins(&["1111"]);
    assert_eq!(world.run(&["policy", "set", "auto"], guarded()).await, 1);
    assert!(world.err.text().contains("pin.wrong"));
    assert_eq!(unlocks(&world), 1);
}

#[tokio::test]
async fn the_pin_is_never_taken_from_anywhere_but_a_person() {
    // No terminal, but the PIN is offered in the other ways.
    let mut world = World::new();
    world.stdin("2468\n");
    // The Human is asked for the change instead, and nothing else happens.
    let asked = |world: &World| {
        let text = world.out.text();
        let requests = world.requests.lock().unwrap();
        let ask = |request: &Request| matches!(request, Request::Change(ChangeAsk::Ask { .. }));
        text.contains("Nothing has changed yet.") && requests.last().is_some_and(ask)
    };
    assert_eq!(world.run(&["policy", "set", "auto"], guarded()).await, 0);
    assert!(asked(&world), "{}", world.out.text());
    // What is no such change stays refused.
    assert_eq!(world.run(&["send", "a@laptop", "hi"], guarded()).await, 1);
    assert!(world.err.text().contains("control.locked"));
    assert_eq!(
        world.alone(&["policy", "set", "auto", "--pin", PIN]).await,
        2
    );
    assert_eq!(world.alone(&["pin", "set", PIN]).await, 2);

    // Claude Code shares its terminal with the commands it runs.
    world.pins(&[]);
    world.env.inside_claude = true;
    assert_eq!(world.run(&["policy", "set", "auto"], guarded()).await, 0);
    assert!(asked(&world), "{}", world.out.text());
    let line = ["pin", "remove"];
    assert_eq!(world.run(&line, daemon(with_pin(), vec![])).await, 2);
    assert!(world.err.text().contains("pin.needs_terminal"));
    assert_eq!(unlocks(&world), 0);
}

#[tokio::test]
async fn pins_are_set_changed_and_removed() {
    let secret = |text: &str| Some(Secret(text.into()));
    let cases: [(&str, bool, &[&str], Request); 3] = [
        (
            "set",
            false,
            &["words", "1", "2", PIN, PIN],
            Request::SetPin {
                current: None,
                new: secret(PIN),
                password: secret("words"),
            },
        ),
        (
            "change",
            true,
            &["old", PIN, PIN],
            Request::SetPin {
                current: secret("old"),
                new: secret(PIN),
                password: None,
            },
        ),
        (
            "remove",
            true,
            &["old"],
            Request::SetPin {
                current: secret("old"),
                new: None,
                password: None,
            },
        ),
    ];
    for (command, pin_set, typed, expected) in cases {
        let state = Status {
            pin_set,
            ..status()
        };
        let mut world = World::new();
        world.pins(typed);
        let code = world
            .run(&["pin", command], daemon(state.clone(), vec![]))
            .await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(world.changes(), [expected]);

        let opposite = Status {
            pin_set: !pin_set,
            ..state
        };
        assert_eq!(
            world.run(&["pin", command], daemon(opposite, vec![])).await,
            1
        );
    }
}

#[tokio::test]
async fn setup_offers_a_pin_and_says_what_it_cannot_do() {
    for (answer, pins, set) in [("y", &[PIN, PIN][..], 1), ("", &[], 0)] {
        let mut world = World::new();
        world.person(&["", "3", "", "", "long password", "long password", answer]);
        world.pins(pins);
        let mut enrolled = false;
        let reply = move |request: &Request| match request {
            Request::Status if enrolled => Reply::Status(status()),
            Request::Status => Reply::Status(empty()),
            Request::FindRooms => Reply::Rooms {
                rooms: vec![],
                silent: vec![],
            },
            _ => {
                enrolled = true;
                Reply::Done
            }
        };
        assert_eq!(
            world.run(&["setup"], reply).await,
            0,
            "{}",
            world.err.text()
        );
        assert!(world.err.text().contains("not complete protection"));
        let sent = world.changes();
        let set_pin = |r: &&Request| matches!(r, Request::SetPin { .. });
        assert_eq!(sent.iter().filter(set_pin).count(), set);
    }
}

#[tokio::test]
async fn a_forgotten_pin_is_reset_with_the_room_password() {
    for (typed, new) in [(&["", ""][..], None), (&[PIN, PIN], Some(PIN))] {
        let mut world = World::new();
        let answers: Vec<_> = ["the password"].iter().chain(typed).copied().collect();
        world.pins(&answers);
        let code = world
            .run(&["pin", "reset"], daemon(with_pin(), vec![]))
            .await;
        assert_eq!(code, 0, "{}", world.err.text());
        let request = |new: Option<&str>| Request::ResetPin {
            password: Secret("the password".into()),
            new: new.map(|pin| Secret(pin.into())),
        };
        assert_eq!(world.changes(), [request(None), request(new)]);
    }
    // A wrong password is reported before a new PIN is asked for, and an agent
    // cannot give one at all.
    let mut world = World::new();
    world.pins(&["wrong"]);
    let mut open = daemon(with_pin(), vec![]);
    let reply = move |request: &Request| match request {
        Request::ResetPin { .. } => refuse("pair.rejected"),
        other => open(other),
    };
    assert_eq!(world.run(&["pin", "reset"], reply).await, 1);
    assert!(world.err.text().contains("pair.rejected"));
    world.env.inside_claude = true;
    let line = ["pin", "reset"];
    assert_eq!(world.run(&line, daemon(with_pin(), vec![])).await, 2);
}
