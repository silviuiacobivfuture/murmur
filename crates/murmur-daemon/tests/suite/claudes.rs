//! Which Claudes a room can be offered, and that they can be added from outside.

use murmur_proto::*;

use super::rooms::with;
use crate::common::{claude::*, *};

const FREE: &str = "aaaaaaaa-11c1-5252-8f83-b44272c89a39";
const LEADS: &str = "bbbbbbbb-11c1-5252-8f83-b44272c89a39";

fn find() -> Request {
    Request::Arrange(ArrangeAsk::FindClaudes)
}

async fn found(client: &mut murmur_client::Client) -> (Vec<FoundClaude>, Option<Failure>) {
    match client.request(&find()).await.unwrap() {
        Reply::Claudes { claudes, failure } => (claudes, failure),
        other => panic!("unexpected {other:?}"),
    }
}

fn enable(session: &str, folder: &str) -> Request {
    Request::EnableAgent {
        claude_session: session.into(),
        name: None,
        title: Some("Shop".into()),
        folder: folder.into(),
        switch: false,
    }
}

/// `alpha` with the agent `one` that leads, and another, empty room.
async fn two_rooms() -> (Machine, Machine, Claude, murmur_client::Client) {
    let (mut a, b) = pair().await;
    let claude = Claude::install(&mut a, quick()).await;
    a.enable(LEADS, "one").await;
    let create = Request::CreateRoom {
        room: "own".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password(),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    a.client().await.request(&create).await.unwrap();
    let own = with(&a, "own").await;
    (a, b, claude, own)
}

#[tokio::test(flavor = "multi_thread")]
async fn open_claudes_and_agents_of_other_rooms_are_offered() {
    let (_a, _b, claude, mut own) = two_rooms().await;
    let list = format!(
        r#"[{{"pid":7,"cwd":"/shop","sessionId":"{FREE}","name":"Shop","status":"idle"}},
            {{"cwd":"/old","sessionId":"cccccccc-11c1-5252-8f83-b44272c89a39","name":"Ended"}},
            {{"pid":8,"cwd":"/x","sessionId":"--resume","name":"No ID"}},
            {{"pid":9,"cwd":"/one","sessionId":"{LEADS}","name":"One"}}]"#
    );
    claude.set("sessions", &list);
    let (claudes, failure) = found(&mut own).await;
    assert_eq!(failure, None);
    let [free, leads] = claudes.as_slice() else {
        panic!("{claudes:?}");
    };
    assert_eq!((&*free.claude_session, &*free.title), (FREE, "Shop"));
    assert_eq!((&*free.folder, free.is_open), ("/shop", true));
    assert_eq!(free.agent, None);
    assert!(leads.is_open);
    let agent = leads.agent.as_ref().unwrap();
    assert_eq!(agent.name.as_str(), "one");
    assert!(agent.leads);

    // Whoever is in the room is not offered again.
    own.request(&enable(FREE, "/shop")).await.unwrap();
    let (claudes, _) = found(&mut own).await;
    assert_eq!(claudes.len(), 1);
    assert_eq!(claudes[0].claude_session, LEADS);
    // The first one leads.
    let Reply::Status(status) = own.request(&Request::Status).await.unwrap() else {
        panic!("no status");
    };
    assert!(status.lead.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_are_offered_also_if_claude_code_does_not_answer() {
    let (_a, _b, claude, mut own) = two_rooms().await;
    claude.set("sessions", "not a list");
    let (claudes, failure) = found(&mut own).await;
    assert_eq!(claudes.len(), 1);
    assert!(!claudes[0].is_open);
    assert_eq!(claudes[0].claude_session, LEADS);
    assert_eq!(failure.unwrap().code, "start.failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_list_needs_the_pin() {
    let (_a, _b, _claude, mut own) = two_rooms().await;
    let pin = Request::SetPin {
        current: None,
        new: Some(Secret(PIN.into())),
        password: password(),
    };
    own.request(&pin).await.unwrap();
    let refused = own.request(&find()).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.locked");
}
