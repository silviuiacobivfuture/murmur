//! The Human's yes for a machine: what it needs, how long it lasts, and what ends it.

use std::fs;

use murmur_proto::*;

use super::{
    changes,
    proofs::new,
    ssh::{allow, allow_with, code, with_pin},
};
use crate::common::{claude::*, *};

fn beta() -> murmur_core::Label {
    "beta".parse().unwrap()
}

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

fn change(password: &str, current: Option<&str>) -> Request {
    Request::ChangePassword {
        password: secret(password),
        current: current.map(secret),
    }
}

/// A change by the Human reaches the machines that are there. One that was made
/// without the old password does not count for a yes from afar.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_password_counts_where_the_old_one_was_shown() {
    let (a, _b) = with_pin().await;
    let mut client = a.unlocked(changes::PIN).await;
    client
        .request(&change("a new and long one", Some(PASSWORD)))
        .await
        .unwrap();
    let say = |password| allow_with(None, None, Some(password));
    let told = async {
        while client.request(&say("a new and long one")).await.is_err() {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };
    tokio::time::timeout(PATIENCE, told).await.unwrap();
    client
        .request(&change("one more of them", None))
        .await
        .unwrap();
    assert_eq!(
        code(&mut client, say("one more of them")).await,
        "proof.wrong_password"
    );
    client.request(&say("a new and long one")).await.unwrap();
}

/// With an invitation, or after the update of a room from before.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_knows_no_password_is_opened_there() {
    let (a, mut b) = with_pin().await;
    b.stop().await;
    raw::set(&b, "password_proven", &(0_u64, None::<Vec<u8>>));
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let mut client = a.unlocked(changes::PIN).await;
    let refused = client.request(&allow(None)).await.unwrap_err().failure();
    assert_eq!(refused.code, "proof.only_there");
    assert!(
        refused.fix.contains("murmur ssh beta --allow") && refused.fix.contains("on beta itself"),
        "{refused:?}"
    );
    let mut there = b.unlocked(changes::PIN).await;
    there.request(&allow(None)).await.unwrap();
    // After that, the PIN is enough from everywhere.
    client.request(&allow_with(None, None, None)).await.unwrap();
}

/// Gamma was removed, did not know it, and removed beta. That is undone later, but the
/// yes of before does not come back with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_was_removed_and_came_back_has_no_yes() {
    let (mut a, mut b, _claude) = leaderless().await;
    human(&b, allow(None)).await.unwrap();
    let mut c = Machine::start(&a.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
    }
    c.until("the PIN", |status| status.pin_set).await;
    let remove = |name: &str| Request::RemoveMachine {
        machine: name.parse().unwrap(),
    };
    b.stop().await;
    c.stop().await;
    human(&a, remove("gamma")).await.unwrap();
    a.stop().await;
    c.resume().await;
    b.resume().await;
    let two = |s: &Status| s.machines.iter().filter(|m| m.online).count() == 2;
    c.until("beta online", two).await;
    human(&c, remove("beta")).await.unwrap();
    let told = |s: &Status| {
        let codes = ["room.removed", "net.not_member"];
        s.problems
            .iter()
            .any(|one| codes.contains(&one.code.as_str()))
    };
    b.until("removed", told).await;
    c.stop().await;
    a.resume().await;
    b.until("a member again", all_online(2)).await;
    a.until("beta online", all_online(2)).await;

    let look = Request::Ssh(SshAsk::Look { machine: beta() });
    let Reply::Ssh(info) = a.ask(look).await.unwrap() else {
        panic!("no answer");
    };
    assert!(!info.allowed);
    assert_eq!(
        human_code(&a, Request::Start(new())).await,
        "start.not_allowed"
    );
    assert_eq!(
        human_code(&a, allow_with(None, None, None)).await,
        "proof.password"
    );
    human(&a, allow(None)).await.unwrap();
}

/// Problem 7: folders end with the yes for them.
#[tokio::test(flavor = "multi_thread")]
async fn folders_do_not_outlive_the_yes() {
    let (a, b, _claude) = leaderless().await;
    let free = tempfile::tempdir().unwrap();
    let folder = free.path().to_string_lossy().into_owned();
    let allow_starts = |allowed, any: bool| {
        Request::Start(StartAsk::Allow {
            machine: beta(),
            allowed,
            folders: any.then(|| StartFolders {
                list: Vec::new(),
                any: true,
            }),
            pin: secret(PIN),
            before: None,
            password: None,
        })
    };
    let start = Request::Start(StartAsk::New {
        machine: beta(),
        agent: NewAgent {
            folder: Some(folder),
            window: false,
            ..NewAgent::default()
        },
    });
    a.ask(allow_starts(true, true)).await.unwrap();
    a.ask(allow_starts(false, false)).await.unwrap();
    a.ask(allow_starts(true, false)).await.unwrap();
    assert_eq!(human_code(&a, start).await, "start.folder");
    // Nor do they stay for another room when this one is left.
    a.ask(allow_starts(true, true)).await.unwrap();
    let file = || fs::read_to_string(b.folder.path().join("data/starts.json")).unwrap();
    assert!(file().contains("true"), "{}", file());
    human(&b, Request::Leave).await.unwrap();
    b.until_left().await;
    assert!(!file().contains("true"), "{}", file());
}
