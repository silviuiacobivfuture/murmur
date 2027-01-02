//! Who chooses the first PIN of a room can then act as the Human on all of its
//! machines. So a program that runs on one of them must not be able to.

use murmur_proto::*;

use crate::common::{
    claude::{PIN, human, human_code, leaderless},
    *,
};

fn set(current: Option<&str>, new: Option<&str>, password: Option<&str>) -> Request {
    let secret = |text: &str| Secret(text.into());
    Request::SetPin {
        current: current.map(secret),
        new: new.map(secret),
        password: password.map(secret),
    }
}

fn change(current: Option<&str>, password: &str) -> Request {
    Request::ChangePassword {
        password: Secret(password.into()),
        current: current.map(|text| Secret(text.into())),
    }
}

fn new_on_beta() -> Request {
    Request::Start(StartAsk::New {
        machine: "beta".parse().unwrap(),
        agent: NewAgent::default(),
    })
}

const NEW: &str = "completely new words";

#[tokio::test(flavor = "multi_thread")]
async fn it_needs_the_password() {
    // Starting on `beta` is allowed, and only the PIN is missing for that.
    let (a, b, _claude) = leaderless().await;
    a.ask(set(Some(PIN), None, None)).await.unwrap();
    b.until("no PIN", |s| !s.pin_set).await;
    assert_eq!(a.code(new_on_beta()).await, "start.pin_needed");

    let choose = |password| set(None, Some("9999"), password);
    assert_eq!(a.code(choose(None)).await, "pin.password_needed");
    let wrong = a.code(choose(Some("a wrong password"))).await;
    assert_eq!(wrong, "pair.rejected");
    // Nor is there a way around it.
    let reset = |password: &str| Request::ResetPin {
        password: Secret(password.into()),
        new: Some(Secret("9999".into())),
    };
    assert_eq!(a.code(change(None, NEW)).await, "password.old_needed");
    // Version 0.6.0 took a new one without the old one, and noted that. The Human
    // cannot tell then who chose it.
    let mut a = a;
    a.stop().await;
    a.as_own = true;
    raw::set(&a, "password_proven", &(0_u64, None::<Vec<u8>>));
    raw::set_unproven(&a, NEW);
    a.resume().await;
    assert_eq!(a.code(choose(Some(NEW))).await, "pin.password_replaced");
    assert_eq!(a.code(reset(NEW)).await, "pin.password_replaced");
    // The wrong attempts from before slow this one down.
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    // It does not lead to another one either. Only the way of 24 hours does.
    let code = a.code(change(Some(NEW), PASSWORD)).await;
    assert_eq!(code, "pin.password_replaced");
    let code = a.code(choose(Some(PASSWORD))).await;
    assert_eq!(code, "pin.password_replaced");
    assert!(!a.status().await.pin_set && !b.status().await.pin_set);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_sets_changes_and_removes_it() {
    let (a, b) = pair().await;
    // The old password shows it, so the new one does too.
    let refused = a.code(change(Some("a wrong password"), NEW)).await;
    assert_eq!(refused, "pair.rejected");
    a.ask(change(Some(PASSWORD), NEW)).await.unwrap();
    a.ask(set(None, Some("1111"), Some(NEW))).await.unwrap();
    b.until("the PIN", |s| s.pin_set).await;
    // From then on the PIN is enough.
    b.ask(set(Some("1111"), Some("2222"), None)).await.unwrap();
    b.ask(set(Some("2222"), None, None)).await.unwrap();
    a.until("no PIN", |s| !s.pin_set).await;
    // The other machine heard of the new one.
    a.ask(change(Some(NEW), PASSWORD)).await.unwrap();
    let there = async {
        while b.ask(set(None, Some(PIN), Some(PASSWORD))).await.is_err() {
            // Wrong attempts are slowed down.
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };
    tokio::time::timeout(PATIENCE, there).await.unwrap();
    a.until("the PIN", |s| s.pin_set).await;
    // Nor does the PIN of a room change the password of all.
    let refused = human_code(&a, change(None, NEW)).await;
    assert_eq!(refused, "password.old_needed");
    human(&a, set(Some(PIN), None, None)).await.unwrap();
    a.ask(set(None, Some(PIN), Some(PASSWORD))).await.unwrap();
}
