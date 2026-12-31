//! The default PIN of a machine, and what protects a new room.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{DefaultsAsk, FirstPin, LoginInfo, LoginReply, Reply, Request, Secret};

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

/// The same of a Human who has a password and is logged in.
fn logged_in(pin: bool) -> impl FnMut(&Request) -> Reply + Send {
    let mut machine = machine(false, pin);
    move |request| match request {
        Request::Login(_) => Reply::Login(LoginReply::State(LoginInfo {
            has_password: true,
            logged_in: true,
            ..LoginInfo::default()
        })),
        other => machine(other),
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
    assert!(text.contains("Default PIN: not set\n"), "{text}");
    let mut world = World::new();
    let line = ["defaults", "--json"];
    assert_eq!(world.run(&line, machine(true, false)).await, 0);
    let expected = serde_json::json!({ "password": true, "pin": false });
    assert_eq!(world.json(), expected);
}

#[tokio::test]
async fn defaults_are_set_changed_and_removed_by_hand() {
    let pin = |new, current| DefaultsAsk::Pin { new, current };
    let old = "the old one";
    let cases: [(&[&str], bool, &[&str], DefaultsAsk); 4] = [
        (&["pin"], false, &[PIN, PIN], pin(secret(PIN), None)),
        (
            &["pin"],
            true,
            &[old, PIN, PIN],
            pin(secret(PIN), secret(old)),
        ),
        (&["pin", "--clear"], true, &[old], pin(None, secret(old))),
        // One from 0.6 can only go.
        (
            &["password", "--clear"],
            true,
            &[old],
            DefaultsAsk::Password {
                new: None,
                current: secret(old),
            },
        ),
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
    let mut world = World::new();
    world.pins(&[]);
    assert_eq!(
        world
            .run(&["defaults", "password"], machine(true, false))
            .await,
        2
    );
    assert!(world.err.text().contains("murmur password"));
    assert_eq!(kept(&world), []);
}

/// Neither an agent, nor a pipe, nor an argument.
#[tokio::test]
async fn defaults_come_from_nowhere_but_a_person() {
    for how in ["claude", "json", "script"] {
        for is_set in [false, true] {
            let mut world = World::new();
            world.stdin("2468\n2468\n");
            if how != "script" {
                world.person(&[]);
                world.pins(&[]);
            }
            world.env.inside_claude = how == "claude";
            let mut line = vec!["defaults", "pin"];
            line.extend((how == "json").then_some("--json"));
            assert_ne!(world.run(&line, machine(false, is_set)).await, 0);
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
async fn a_new_room_wants_a_password_only_if_there_is_none() {
    for (is_known, typed, pins, expected) in [
        // The machine's name, and the default PIN.
        (true, &["", "1"][..], &[][..], (None, FirstPin::Default)),
        (true, &["", "3"], &[], (None, FirstPin::None)),
        (
            false,
            &["", PASSWORD, PASSWORD, "2"],
            &[PIN, PIN],
            (secret(PASSWORD), FirstPin::New(Secret(PIN.into()))),
        ),
    ] {
        let mut world = World::new();
        world.person(typed);
        world.pins(pins);
        let line = ["room", "new", "office"];
        let code = match is_known {
            true => world.run(&line, logged_in(true)).await,
            false => world.run(&line, machine(false, true)).await,
        };
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(created(&world), expected);
        // There is a default, so nothing else is kept.
        assert_eq!(kept(&world), []);
        let text = world.err.text();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            text.contains("the same for all your machines and rooms"),
            !is_known,
            "{text}"
        );
        assert!(text.contains("it is you who decides, and not an agent"));
        assert!(text.contains("not complete protection"));
        assert_hidden(&world);
    }
}

#[tokio::test]
async fn a_pin_that_was_typed_for_a_room_can_become_the_default() {
    let keep = DefaultsAsk::Pin {
        new: secret(PIN),
        current: None,
    };
    for (typed, pins, expected) in [
        (&["", "y", "y"][..], &[PIN, PIN][..], vec![keep]),
        (&["", "y", ""], &[PIN, PIN], vec![]),
        (&["", ""], &[], vec![]),
    ] {
        let mut world = World::new();
        world.person(typed);
        world.pins(pins);
        let line = ["room", "new", "office"];
        let code = world.run(&line, logged_in(false)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(kept(&world), expected);
        assert_hidden(&world);
    }
}

/// A script says what it wants, and gets no default that it did not ask for.
#[tokio::test]
async fn a_script_names_what_protects_a_room() {
    for (line, is_known, expected) in [
        (&["room", "new", "office"][..], true, (None, FirstPin::None)),
        // From before there was one password for all.
        (
            &["room", "new", "office", "--default-password"],
            true,
            (None, FirstPin::None),
        ),
        (
            &["room", "new", "office", "--password-stdin", "--default-pin"],
            false,
            (secret(PASSWORD), FirstPin::Default),
        ),
        (
            &["setup", "--create", "home", "--password-stdin", "--yes"],
            false,
            (secret(PASSWORD), FirstPin::None),
        ),
    ] {
        let mut world = World::new();
        world.stdin("correct horse\n");
        let code = match is_known {
            true => world.run(line, logged_in(true)).await,
            false => world.run(line, machine(false, true)).await,
        };
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(created(&world), expected, "{line:?}");
        assert_eq!(kept(&world), []);
    }
    for (line, code) in [
        (&["room", "new", "office"][..], "cli.needs_input"),
        (
            &["room", "new", "office", "--password-stdin", "--default-pin"],
            "murmur defaults pin",
        ),
    ] {
        let mut world = World::new();
        world.stdin("correct horse\n");
        assert_eq!(world.run(line, machine(false, false)).await, 2, "{line:?}");
        assert!(world.err.text().contains(code), "{}", world.err.text());
        assert_eq!(world.changes(), [], "{line:?}");
    }
}

#[tokio::test]
async fn a_short_password_or_pin_is_asked_for_again_when_a_room_is_created() {
    let mut refusals = vec!["pin.too_short", "pair.password_too_short"];
    let mut others = machine(false, true);
    let daemon = move |request: &Request| match request {
        Request::CreateRoom { .. } if !refusals.is_empty() => {
            refuse(refusals.pop().unwrap_or_default())
        }
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["", "short", "short", "2", PASSWORD, PASSWORD]);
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
