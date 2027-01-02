//! Whether a machine lets others start a Claude is for all of its rooms, so the
//! PIN of one is not enough.

use murmur_proto::*;

use super::rooms::with;
use crate::common::{claude::*, *};

fn allow(allowed: bool) -> Request {
    Request::AllowStart { allowed }
}

fn is_allowed(allowed: bool) -> impl Fn(&Status) -> bool {
    move |status| role_facts(status, "beta").is_some_and(|facts| facts.start_allowed == allowed)
}

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

#[tokio::test(flavor = "multi_thread")]
async fn each_room_with_a_pin_has_to_agree() {
    let (a, b, _claude) = leaderless().await;
    human(&b, allow(false)).await.unwrap();
    a.until("not allowed", is_allowed(false)).await;
    // A program makes a room of its own there.
    let create = Request::CreateRoom {
        room: "own".parse().unwrap(),
        machine: "beta".parse().unwrap(),
        password: password(),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    b.client().await.request(&create).await.unwrap();
    let mut own = with(&b, "own").await;
    let code = async |client: &mut murmur_client::Client, request: Request| {
        let refused = client.request(&request).await.unwrap_err();
        refused.failure().code
    };
    assert_eq!(code(&mut own, allow(true)).await, "start.pin_needed");
    let pin = Request::SetPin {
        current: None,
        new: Some(secret("9999")),
        password: password(),
    };
    own.request(&pin).await.unwrap();
    let unlock = Request::Unlock {
        pin: secret("9999"),
    };
    own.request(&unlock).await.unwrap();
    assert_eq!(code(&mut own, allow(true)).await, "start.other_pin");
    assert!(is_allowed(false)(&a.status().await));

    // The Human gives the PIN of the other one as well.
    human(&b, allow(true)).await.unwrap();
    a.until("allowed", is_allowed(true)).await;
    // One is enough to take it back, and then both are asked again.
    own.request(&allow(false)).await.unwrap();
    a.until("not allowed", is_allowed(false)).await;
    assert_eq!(human_code(&b, allow(true)).await, "start.other_pin");
    own.request(&allow(true)).await.unwrap();
    a.until("allowed", is_allowed(true)).await;
}

/// As after an update from a murmur that did not start leads by itself.
async fn updated(machine: &mut Machine) {
    machine.stop().await;
    std::fs::remove_file(machine.folder.path().join("data/starts_told.json")).unwrap();
    machine.resume().await;
}

async fn is_told(machine: &Machine) -> bool {
    machine.status().await.roles.tells_starts
}

#[tokio::test(flavor = "multi_thread")]
async fn who_allowed_starts_before_is_told_once_that_leads_start_too() {
    let (a, mut b, _claude) = leaderless().await;
    // A new yes says it itself, and a machine without a yes has nothing to tell.
    assert!(!is_told(&b).await && !is_told(&a).await);
    updated(&mut b).await;
    assert!(is_told(&b).await && !is_told(&a).await);

    // Only the Human can put it away. An agent knows no PIN.
    let keep = Request::Start(StartAsk::Keep);
    assert_eq!(b.code(keep.clone()).await, "control.locked");
    assert!(is_told(&b).await);
    human(&b, keep).await.unwrap();
    assert!(!is_told(&b).await);
    a.until("still allowed", is_allowed(true)).await;
    b.stop().await;
    b.resume().await;
    assert!(!is_told(&b).await);

    // To turn it off answers as well, and a later yes does not bring it back.
    updated(&mut b).await;
    human(&b, allow(false)).await.unwrap();
    assert!(!is_told(&b).await);
    a.until("not allowed", is_allowed(false)).await;
    human(&b, allow(true)).await.unwrap();
    assert!(!is_told(&b).await);
}
