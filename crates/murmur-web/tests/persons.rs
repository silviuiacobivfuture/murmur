//! Chats with other people, as far as the page asks for them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{people, persons, setup};
use murmur_proto::{AroundAsk, PeopleAsk, Request};
use serde_json::{Value, json};

#[tokio::test]
async fn files_to_a_person_are_uploads_and_never_paths() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let other = setup.pair().await;
    people::share(&mut setup.daemon.world.lock().unwrap());
    // Each of these would send a file of this computer.
    let path = json!({"ask": "write", "to": "bob", "text": "", "files": ["/etc/hostname"]});
    for address in ["/api/asks/people", "/api/person"] {
        let answer = setup.post(address, &cookie, &path.to_string()).await;
        assert_ne!(answer.status, 200, "{address}: {}", answer.text());
    }
    let uploaded = setup.upload(&cookie, "a.txt", b"abc").await;
    let file: Value = serde_json::from_str(&uploaded.text()).unwrap();
    let write = json!({"to": "bob", "text": "Look", "files": [file]}).to_string();
    // It belongs to the phone that sent it.
    let answer = setup.post("/api/person", &other, &write).await;
    assert_eq!(answer.status, 409, "{}", answer.text());
    let answer = setup.post("/api/person", &cookie, &write).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let asked = setup.daemon.asked();
    let written = asked.iter().filter_map(|request| match request {
        Request::People(PeopleAsk::Write { files, .. }) => Some(files.len()),
        _ => None,
    });
    assert_eq!(written.collect::<Vec<_>>(), [1]);
}

#[tokio::test]
async fn the_page_reads_a_chat_and_says_that_it_was_seen() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    {
        let world = &mut *setup.daemon.world.lock().unwrap();
        people::share(world);
        persons::wrote(&mut world.persons, &mut world.status, "bob", "Lunch?");
    }
    let path = "/api/asks/people";
    let talk = r#"{"ask":"talk","with":"bob","limit":50}"#;
    let answer = setup.post(path, &cookie, talk).await;
    let shown: Value = serde_json::from_str(&answer.text()).unwrap();
    assert_eq!(shown["talk"]["lines"][0]["text"], "Lunch?", "{shown}");
    let seen = r#"{"ask":"seen","with":"bob"}"#;
    assert_eq!(setup.post(path, &cookie, seen).await.status, 204);
    let status = setup.daemon.world.lock().unwrap().status.clone();
    assert_eq!(status.humans[1].chat.as_ref().unwrap().unread, 0);
    // Who has no device of the Human gets nothing.
    assert_eq!(setup.post(path, "", talk).await.status, 401);
}

/// The password goes before it, and only for this one thing.
#[tokio::test]
async fn an_agent_is_lent_only_with_what_was_typed_for_it() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let wish = {
        let world = &mut *setup.daemon.world.lock().unwrap();
        people::share(world);
        persons::wish(&mut world.persons, "bob", "a test").id
    };
    let lend = json!({
        "ask": "lend", "wish": wish, "agent": {"agent": "api", "machine": "station"}, "level": "view", "password": common::nets::PASSWORD,
    });
    let path = "/api/asks/people";
    let answer = setup.post(path, &cookie, &lend.to_string()).await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    let asked = setup.daemon.asked();
    let typed = asked
        .iter()
        .position(|one| matches!(one, Request::Login(_)));
    let lent = asked
        .iter()
        .position(|one| matches!(one, Request::People(PeopleAsk::Lend { .. })));
    assert!(typed.unwrap() < lent.unwrap(), "{asked:?}");
}

#[tokio::test]
async fn a_yes_to_somebody_on_the_net_needs_what_was_typed_for_it() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let knock = {
        let world = &mut *setup.daemon.world.lock().unwrap();
        persons::near::knock(&mut world.persons.near, "cleo", None).id
    };
    let yes = json!({
        "ask": "around", "around": "yes", "knock": knock, "password": common::nets::PASSWORD,
    });
    let answer = setup
        .post("/api/asks/people", &cookie, &yes.to_string())
        .await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    let asked = setup.daemon.asked();
    let typed = asked
        .iter()
        .position(|one| matches!(one, Request::Login(_)));
    let agreed = asked.iter().position(|one| {
        matches!(
            one,
            Request::People(PeopleAsk::Around(AroundAsk::Yes { .. }))
        )
    });
    assert!(typed.unwrap() < agreed.unwrap(), "{asked:?}");
}
