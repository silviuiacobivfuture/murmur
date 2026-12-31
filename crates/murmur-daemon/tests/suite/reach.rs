//! What a machine tells its screens about the Human's phones in the tailnet, with a
//! stand-in for the Tailscale client.

use std::path::Path;

use murmur_proto::{NearPhone, PageReach, PhoneState, PhoneSystem, Reach, Status};
use murmur_tailnet::Client as Tailscale;

use crate::common::*;

/// Says what the file `tailnet` beside it holds.
const CLIENT: &str = r#"#!/bin/sh
case "$*" in
  "status --json") cat "$(dirname "$0")/tailnet" ;;
  *) exit 1 ;;
esac
"#;

fn tailnet(phone: &str) -> String {
    format!(
        r#"{{"BackendState":"Running","Self":{{"UserID":1,"HostName":"x","OS":"linux",
        "TailscaleIPs":["100.64.0.1"],"Online":true}},"Peer":{{{phone}}}}}"#
    )
}

fn phone(online: bool) -> String {
    format!(
        r#""k":{{"UserID":1,"HostName":"localhost","DNSName":"pocket.net.example.","OS":"iOS",
        "TailscaleIPs":["100.64.0.9"],"Online":{online},"LastSeen":"2026-03-04T05:06:07Z"}}"#
    )
}

fn say(machine: &Machine, tailnet: &str) {
    // Never half written when the daemon reads it.
    let folder = machine.folder.path();
    std::fs::write(folder.join("next"), tailnet).unwrap();
    std::fs::rename(folder.join("next"), folder.join("tailnet")).unwrap();
}

fn install(folder: &Path) -> Tailscale {
    let program = folder.join("tailscale");
    std::fs::write(folder.join("tailnet"), tailnet(&phone(false))).unwrap();
    // Written by another process: while this one has a file open for writing, a
    // program that another test starts would hold it open too.
    let write = r#"printf '%s' "$2" > "$1" && chmod 700 "$1""#;
    let wrote = std::process::Command::new("sh")
        .args(["-c", write, "sh"])
        .args([program.as_os_str(), CLIENT.as_ref()])
        .status();
    assert!(wrote.unwrap().success());
    Tailscale::with_program(program)
}

fn phones(status: &Status) -> Option<&[NearPhone]> {
    status.reach.as_ref()?.phones.as_deref()
}

fn is(state: PhoneState) -> impl Fn(&Status) -> bool {
    move |status| phones(status).is_some_and(|all| all.iter().any(|one| one.state == state))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screens_learn_that_a_phone_left_the_tailnet_and_came_back() {
    let machine = Machine::start_on(&Addresses::default(), install).await;
    assert_eq!(
        machine.status().await.reach,
        None,
        "no page, so no phone needs it"
    );
    machine.create("alpha").await;
    let status = machine
        .until("the phone is away", is(PhoneState::Away))
        .await;
    let [pocket] = phones(&status).unwrap() else {
        panic!("one phone: {status:#?}");
    };
    assert_eq!(
        (pocket.name.as_str(), pocket.system),
        ("pocket", PhoneSystem::Ios)
    );
    assert_eq!(
        pocket.since,
        Some(1_772_600_767_000),
        "when the tailnet last heard of it"
    );
    assert_eq!(
        status.reach.as_ref().unwrap().page,
        None,
        "the page is here"
    );

    // The Human opens the Tailscale app. A screen that waits asks again.
    say(&machine, &tailnet(&phone(true)));
    let status = machine
        .until("the phone is there", is(PhoneState::Idle))
        .await;
    assert_eq!(phones(&status).unwrap()[0].since, None);

    say(&machine, &tailnet(""));
    let none = |status: &Status| phones(status).is_some_and(<[_]>::is_empty);
    machine.until("no phone is in the tailnet", none).await;

    // A client that is logged out knows nothing, which is not "no phone".
    say(&machine, r#"{"BackendState":"NeedsLogin"}"#);
    let unknown = |status: &Status| status.reach.as_ref().is_some_and(|it| it.phones.is_none());
    machine.until("nobody can tell", unknown).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_without_the_page_knocks_at_the_one_that_has_it() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    let b = Machine::start_on(&addresses, install).await;
    b.join("beta", PASSWORD).await.unwrap();
    let answers = |status: &Status| {
        let reach = status.reach.as_ref();
        reach.is_some_and(|it| it.page == Some(PageReach::Answers))
    };
    let status = b.until("the page answers", answers).await;
    assert_eq!(status.web, None, "it is on the other machine");
    // It does not know who opened the page there, and claims nothing.
    assert_eq!(phones(&status).unwrap()[0].state, PhoneState::Away);
    assert_eq!(
        a.status().await.reach,
        None,
        "a machine without a tailnet says nothing"
    );
    let _: Option<Reach> = status.reach;
}
