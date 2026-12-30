//! The default password and PIN of a machine, and what protects a new room.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{DefaultsAsk, FirstPin, Reply, Request, Secret};

const PASSWORD: &str = "correct horse";
const PIN: &str = "2468";

fn secret(text: &str) -> Option<Secret> {
    Some(Secret(text.into()))
}

/// A machine without a room, that keeps these defaults.
fn machine(password: bool, pin: bool) -> impl FnMut(&Request) -> Reply + Send {
    let mut is_there = false;
    move |request| match request {
        Request::Status if is_there => Reply::Status(status()),
        Request::Status => Reply::Status(empty()),
        Request::Defaults(DefaultsAsk::Show) => Reply::Defaults { password, pin },
        Request::CreateRoom { .. } => {
            is_there = true;
            Reply::Done
        }
        _ => Reply::Done,
    }
}

/// Nothing that was typed is on the screen or in a question.
fn assert_hidden(world: &World) {
    let prompts = world.prompts.lock().unwrap().join("\n");
    let said = world.out.text() + &world.err.text() + &prompts;
    for typed in [PASSWORD, PIN, "the old one"] {
        assert!(!said.contains(typed), "{typed} in {said}");
    }
}

fn created(world: &World) -> (Option<Secret>, FirstPin) {
    let changes = world.changes().into_iter();
    let mut created = changes.filter_map(|request| match request {
        Request::CreateRoom { password, pin, .. } => Some((password, pin)),
        _ => None,
    });
    created
        .next()
        .unwrap_or_else(|| panic!("{}", world.err.text()))
}

fn kept(world: &World) -> Vec<DefaultsAsk> {
    let changes = world.changes().into_iter();
    let kept = changes.filter_map(|request| match request {
        Request::Defaults(ask) => Some(ask),
        _ => None,
    });
    kept.collect()
}

#[tokio::test]
async fn defaults_are_shown_without_what_they_are() {
    let mut world = World::new();
    assert_eq!(world.run(&["defaults"], machine(true, false)).await, 0);
    let text = world.out.text();
    assert!(text.contains("Default password: set\n"), "{text}");
    assert!(text.contains("Default PIN: not set\n"), "{text}");
    let mut world = World::new();
    let line = ["defaults", "--json"];
    assert_eq!(world.run(&line, machine(true, false)).await, 0);
    let expected = serde_json::json!({ "password": true, "pin": false });
    assert_eq!(world.json(), expected);
}

#[tokio::test]
async fn defaults_are_set_changed_and_removed_by_hand() {
    let password = |new, current| DefaultsAsk::Password { new, current };
    let pin = |new, current| DefaultsAsk::Pin { new, current };
    let old = "the old one";
    let cases: [(&[&str], bool, &[&str], DefaultsAsk); 5] = [
        (
            &["password"],
            false,
            &["one", "another", PASSWORD, PASSWORD],
            password(secret(PASSWORD), None),
        ),
        (
            &["password"],
            true,
            &[old, PASSWORD, PASSWORD],
            password(secret(PASSWORD), secret(old)),
        ),
        (
            &["password", "--clear"],
            true,
            &[old],
            password(None, secret(old)),
        ),
        (
            &["pin"],
            true,
            &[old, PIN, PIN],
            pin(secret(PIN), secret(old)),
        ),
        (&["pin", "--clear"], true, &[old], pin(None, secret(old))),
    ];
    for (line, is_set, typed, expected) in cases {
        let mut world = World::new();
        world.pins(typed);
        let line: Vec<_> = ["defaults"].iter().chain(line).copied().collect();
        let code = world.run(&line, machine(is_set, is_set)).await;
        assert_eq!(code, 0, "{line:?} {}", world.err.text());
        assert_eq!(kept(&world), [expected], "{line:?}");
        assert_hidden(&world);
    }
    let mut world = World::new();
    let line = ["defaults", "pin", "--clear"];
    assert_eq!(world.run(&line, machine(false, false)).await, 0);
    assert_eq!(kept(&world), []);
}

/// Neither an agent, nor a pipe, nor an argument.
#[tokio::test]
async fn defaults_come_from_nowhere_but_a_person() {
    for how in ["claude", "json", "script"] {
        for is_set in [false, true] {
            let mut world = World::new();
            world.stdin("correct horse\ncorrect horse\n");
            if how != "script" {
                world.person(&[]);
                world.pins(&[]);
            }
            world.env.inside_claude = how == "claude";
            let mut line = vec!["defaults", "password"];
            line.extend((how == "json").then_some("--json"));
            assert_ne!(world.run(&line, machine(is_set, false)).await, 0);
            assert_eq!(kept(&world), [], "{how}");
        }
    }
    for line in [
        &["defaults", "password", PASSWORD][..],
        &["defaults", "pin", PIN],
    ] {
        let mut world = World::new();
        assert_eq!(world.run(line, machine(false, false)).await, 2);
        assert_hidden(&world);
        assert_eq!(kept(&world), []);
    }
}

#[tokio::test]
async fn one_that_is_too_short_is_asked_for_again() {
    let mut others = machine(false, false);
    let daemon = move |request: &Request| match request {
        Request::Defaults(DefaultsAsk::Pin { new, .. }) if *new == secret("1") => {
            refuse("pin.too_short")
        }
        other => others(other),
    };
    let mut world = World::new();
    world.pins(&["1", "1", PIN, PIN]);
    assert_eq!(world.run(&["defaults", "pin"], daemon).await, 0);
    assert!(world.err.text().contains("pin.too_short"));
    assert_eq!(kept(&world).len(), 2);
}

#[tokio::test]
async fn a_new_room_can_take_the_defaults() {
    for (typed, pins, expected) in [
        // The machine's name, the default password, and the default PIN.
        (&["", "1", "1"][..], &[][..], (None, FirstPin::Default)),
        (
            &["", "2", PASSWORD, PASSWORD, "2"],
            &[PIN, PIN],
            (secret(PASSWORD), FirstPin::New(Secret(PIN.into()))),
        ),
        (&["", "1", "3"], &[], (None, FirstPin::None)),
    ] {
        let mut world = World::new();
        world.person(typed);
        world.pins(pins);
        let line = ["room", "new", "office"];
        let code = world.run(&line, machine(true, true)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(created(&world), expected);
        // There are defaults, so nothing else is kept.
        assert_eq!(kept(&world), []);
        let text = world.err.text();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            text.contains("lets a machine into the room as yours"),
            "{text}"
        );
        assert!(text.contains("it is you who decides, and not an agent"));
        assert!(text.contains("not complete protection"));
        assert_hidden(&world);
    }
}

#[tokio::test]
async fn what_was_typed_for_a_room_can_become_the_default() {
    for (typed, pins, expected) in [
        (
            &["", PASSWORD, PASSWORD, "y", "y"][..],
            &[PIN, PIN][..],
            vec![
                DefaultsAsk::Password {
                    new: secret(PASSWORD),
                    current: None,
                },
                DefaultsAsk::Pin {
                    new: secret(PIN),
                    current: None,
                },
            ],
        ),
        (
            &["", PASSWORD, PASSWORD, "", "y"],
            &[],
            vec![DefaultsAsk::Password {
                new: secret(PASSWORD),
                current: None,
            }],
        ),
        (&["", PASSWORD, PASSWORD, "", ""], &[], vec![]),
    ] {
        let mut world = World::new();
        world.person(typed);
        world.pins(pins);
        let line = ["room", "new", "office"];
        let code = world.run(&line, machine(false, false)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(kept(&world), expected);
        assert_hidden(&world);
    }
}

/// A script says what it wants, and gets no default that it did not ask for.
#[tokio::test]
async fn a_script_names_what_protects_a_room() {
    for (line, expected) in [
        (
            &["room", "new", "office", "--default-password"][..],
            (None, FirstPin::None),
        ),
        (
            &["room", "new", "office", "--password-stdin", "--default-pin"],
            (secret(PASSWORD), FirstPin::Default),
        ),
        (
            &["setup", "--create", "home", "--default-password", "--yes"],
            (None, FirstPin::None),
        ),
    ] {
        let mut world = World::new();
        world.stdin("correct horse\n");
        let code = world.run(line, machine(true, true)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(created(&world), expected, "{line:?}");
        assert_eq!(kept(&world), []);
    }
    for (line, set, code) in [
        (&["room", "new", "office"][..], true, "cli.needs_input"),
        (
            &["room", "new", "office", "--default-password"],
            false,
            "murmur defaults password",
        ),
        (
            &["room", "new", "office", "--password-stdin", "--default-pin"],
            false,
            "murmur defaults pin",
        ),
    ] {
        let mut world = World::new();
        world.stdin("correct horse\n");
        assert_eq!(world.run(line, machine(set, set)).await, 2, "{line:?}");
        assert!(world.err.text().contains(code), "{}", world.err.text());
        assert_eq!(world.changes(), [], "{line:?}");
    }
}

#[tokio::test]
async fn a_short_password_or_pin_is_asked_for_again_when_a_room_is_created() {
    let mut refusals = vec!["pin.too_short", "pair.password_too_short"];
    let mut others = machine(true, true);
    let daemon = move |request: &Request| match request {
        Request::CreateRoom { .. } if !refusals.is_empty() => {
            refuse(refusals.pop().unwrap_or_default())
        }
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["", "2", "short", "short", "2", PASSWORD, PASSWORD]);
    world.pins(&["1", "1", PIN, PIN]);
    let line = ["room", "new", "office"];
    let code = world.run(&line, daemon).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let changes = world.changes();
    let last = changes.iter().rev().find_map(|request| match request {
        Request::CreateRoom { password, pin, .. } => Some((password.clone(), pin.clone())),
        _ => None,
    });
    let expected = (secret(PASSWORD), FirstPin::New(Secret(PIN.into())));
    assert_eq!(last, Some(expected));
}
