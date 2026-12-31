//! Commands that somebody typed after `/murmur` in a Claude, where nobody can log in.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Author, Change, ChangeAsk, ChangeInfo, EntryId, Reply, Request, Sender};

/// `code`: why a login is missing. On some systems murmur cannot see that it is a Claude.
fn daemon(code: &'static str) -> impl FnMut(&Request) -> Reply + Send {
    move |request| match request {
        Request::Status => Reply::Status(status()),
        Request::FindAgent { claude_session } if claude_session == "s1" => Reply::Enabled {
            address: "api@desk".parse().unwrap(),
        },
        Request::FindAgent { .. } => refuse("agent.not_enabled"),
        Request::Change(ChangeAsk::Ask { change, .. }) => Reply::ChangeWaits {
            change: ChangeInfo {
                id: EntryId {
                    author: murmur_core::MachineId([0xaa; 32]),
                    sequence: 9,
                },
                by: Author::Somebody,
                machine: "desk".parse().unwrap(),
                at: NOW,
                why: String::new(),
                change: Some(change.clone()),
                outcome: None,
                blocked: None,
            },
        },
        _ => refuse(code),
    }
}

async fn typed(session: Option<&str>, code: &'static str, line: &[&str]) -> (u8, World) {
    let mut world = World::new();
    world.env.typed_in = session.map(Into::into);
    let exit = world.run(line, daemon(code)).await;
    (exit, world)
}

fn asked(world: &World) -> Option<(Sender, String)> {
    let requests = world.requests.lock().unwrap();
    requests.iter().find_map(|request| match request {
        Request::Change(ChangeAsk::Ask {
            from,
            change: Change::Typed { command, .. },
            ..
        }) => Some((from.clone(), command.clone())),
        _ => None,
    })
}

#[tokio::test]
async fn what_needs_a_login_waits_for_the_human_and_says_where() {
    for code in ["login.agent", "login.needed"] {
        let line = ["send", "api@desk", "Hello"];
        let (exit, world) = typed(Some("s1"), code, &line).await;
        let text = world.out.text();
        assert_eq!(exit, 0, "{text}{}", world.err.text());
        let (from, command) = asked(&world).unwrap();
        assert_eq!(from, Sender::Agent("api".parse().unwrap()));
        assert_eq!(command, r#"send api@desk "Hello""#);
        assert!(text.contains(&command) && text.contains("murmur requests accept aaaaaa-9"));
    }
    // A Claude that takes no part in murmur.
    let (_, world) = typed(Some("s2"), "login.agent", &["send", "api@desk", "Hi"]).await;
    assert_eq!(asked(&world).unwrap().0, Sender::User);
    let line = ["agents", "remove", "api@desk", "--yes"];
    let (exit, world) = typed(Some("s1"), "login.agent", &line).await;
    assert_eq!(
        (exit, asked(&world).unwrap().1.as_str()),
        (0, "agents remove api@desk")
    );
}

#[tokio::test]
async fn an_agent_that_runs_a_command_itself_gets_no_question() {
    let (exit, world) = typed(None, "login.agent", &["send", "api@desk", "Hello"]).await;
    assert!(exit != 0 && asked(&world).is_none());
    assert!(world.err.text().contains("login.agent"));
}

#[tokio::test]
async fn what_needs_the_password_each_time_says_so() {
    let line = ["machines", "remove", "laptop", "--yes"];
    let (exit, world) = typed(Some("s1"), "login.agent", &line).await;
    assert!(exit != 0 && asked(&world).is_none());
    assert!(world.err.text().contains("login.agent"));
}
