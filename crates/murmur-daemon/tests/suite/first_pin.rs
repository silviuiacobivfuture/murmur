//! Who chooses the first PIN of a room can then act as the Human on all of its
//! machines. So a program that runs on one of them must not be able to.

use murmur_proto::*;

use crate::common::{
    claude::{PIN, human, leaderless, start_on},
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

const NEW: &str = "completely new words";

#[tokio::test(flavor = "multi_thread")]
async fn it_needs_the_password() {
    // Starting on `beta` is allowed, and only the PIN is missing for that.
    let (a, b, _claude) = leaderless().await;
    a.ask(set(Some(PIN), None, None)).await.unwrap();
    b.until("no PIN", |s| !s.pin_set).await;
    assert_eq!(a.code(start_on("beta", None)).await, "start.pin_needed");

    let choose = |password| set(None, Some("9999"), password);
    assert_eq!(a.code(choose(None)).await, "pin.password_needed");
    let wrong = a.code(choose(Some("a wrong password"))).await;
    assert_eq!(wrong, "pair.rejected");
    // Nor is there a way around it.
    let reset = |password: &str| Request::ResetPin {
        password: Secret(password.into()),
        new: Some(Secret("9999".into())),
    };
    a.ask(change(None, NEW)).await.unwrap();
    assert_eq!(a.code(choose(Some(NEW))).await, "proof.wrong_password");
    assert_eq!(a.code(reset(NEW)).await, "proof.wrong_password");
    let again = a.code(change(Some(NEW), "even newer words")).await;
    assert_eq!(again, "proof.wrong_password");
    // Without a password that was proven here, and after a restart.
    let mut a = a;
    a.stop().await;
    raw::set(&a, "password_proven", &(0_u64, None::<Vec<u8>>));
    a.resume().await;
    assert_eq!(a.code(choose(Some(NEW))).await, "pin.password_replaced");
    assert_eq!(a.code(reset(NEW)).await, "pin.password_replaced");
    // The wrong attempts from before slow this one down.
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    // Changing it once more does not make it better.
    a.ask(change(Some(NEW), PASSWORD)).await.unwrap();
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
    // Somebody who forgot the password can still go on, and on another machine
    // set a PIN.
    a.ask(change(None, PASSWORD)).await.unwrap();
    let there = async {
        while b.ask(set(None, Some(PIN), Some(PASSWORD))).await.is_err() {
            // Wrong attempts are slowed down.
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };
    tokio::time::timeout(PATIENCE, there).await.unwrap();
    a.until("the PIN", |s| s.pin_set).await;
    // With the PIN, nobody asks for the old password.
    human(&a, change(None, NEW)).await.unwrap();
    human(&a, set(Some(PIN), None, None)).await.unwrap();
    a.ask(set(None, Some(PIN), Some(NEW))).await.unwrap();
}
