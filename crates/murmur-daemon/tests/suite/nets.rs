//! Rooms that belong to a net, with a stand-in for the Tailscale client.

use std::path::Path;

use murmur_proto::{NetChange, Nets, Reply, Request, Secret, Status};
use murmur_tailnet::Client as Tailscale;

use crate::common::*;

/// Its networks are the profiles `home` and `work`, unless there is a file such as
/// `without-work`. A file holds which one is active, and it is offline while there is another one with that name.
const CLIENT: &str = r#"#!/bin/sh
at="$(dirname "$0")/active"
now="$(cat "$at")"
[ -e "$(dirname "$0")/offline" ] && online=false || online=true
case "$*" in
  "status --json")
    echo "{\"BackendState\":\"Running\",\"Self\":{\"UserID\":1,\"HostName\":\"x\",\"TailscaleIPs\":[\"100.64.0.1\"],\"Online\":$online},\"CurrentTailnet\":{\"Name\":\"$now.example\"}}" ;;
  "debug prefs") echo "{\"ControlURL\":\"https://$now.example\"}" ;;
  "switch --list --json")
    for one in home work; do
      [ -e "$(dirname "$0")/without-$one" ] && continue
      [ "$one" = "$now" ] && on=true || on=false
      echo "{\"id\":\"$one\",\"tailnet\":\"$one.example\",\"selected\":$on}"
    done | paste -sd, - | sed 's/^/[/;s/$/]/' ;;
  "switch home"|"switch work") echo "$2" > "$at"; echo Success. ;;
  *) exit 1 ;;
esac
"#;

pub fn install(folder: &Path) -> Tailscale {
    let program = folder.join("tailscale");
    std::fs::write(folder.join("active"), "home").unwrap();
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

pub async fn start(addresses: &Addresses) -> Machine {
    Machine::start_on(addresses, install).await
}

pub fn active(machine: &Machine) -> String {
    let text = std::fs::read_to_string(machine.folder.path().join("active"));
    text.unwrap().trim().into()
}

pub fn request(change: NetChange) -> Request {
    let password = Secret(PASSWORD.into());
    Request::ChangeNets { change, password }
}

pub async fn change(machine: &Machine, change: NetChange) {
    let reply = machine.ask(request(change)).await;
    assert_eq!(reply.unwrap(), Reply::Done);
}

pub fn name(text: &str) -> murmur_core::Label {
    text.parse().unwrap()
}

pub async fn nets(machine: &Machine) -> Nets {
    match machine.ask(Request::Nets).await.unwrap() {
        Reply::Nets(nets) => nets,
        other => panic!("unexpected {other:?}"),
    }
}

fn has(status: &Status, code: &str) -> bool {
    status.problems.iter().any(|problem| problem.code == code)
}

fn online(status: &Status) -> usize {
    let online = status.machines.iter().filter(|machine| machine.online);
    online.count()
}

/// Two machines in a room on the net `home`, and `work` trusted as well.
pub async fn two() -> (Machine, Machine) {
    let addresses = Addresses::default();
    let (a, b) = (start(&addresses).await, start(&addresses).await);
    a.create("alpha").await;
    b.join("beta", PASSWORD).await.unwrap();
    a.until("both connect", |status| online(status) == 2).await;
    let work = name("work");
    // It must be active to be added, so that it is known to be real.
    std::fs::write(a.folder.path().join("active"), "work").unwrap();
    change(&a, NetChange::Add { name: work }).await;
    std::fs::write(a.folder.path().join("active"), "home").unwrap();
    let listed = nets(&a).await;
    assert_eq!(listed.room, Some(name("home")));
    let trusted: Vec<_> = listed.trusted.iter().map(|net| net.name.as_str()).collect();
    assert_eq!(trusted, ["home", "work"]);
    assert_eq!(listed.trusted[0].machines, [name("alpha"), name("beta")]);
    assert_eq!(listed.trusted[1].machines, [name("alpha")]);
    let found: Vec<_> = listed.found.iter().map(|net| net.trusted.clone()).collect();
    assert_eq!(found, [Some(name("home")), Some(name("work"))]);
    // Beta can be stopped next, and would not know it then.
    for left in (0..600).rev() {
        let known = nets(&b).await.trusted;
        if known.iter().any(|net| net.name.as_str() == "work") {
            break;
        }
        assert!(left > 0, "beta never heard of it: {known:?}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    (a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_moves_and_its_machines_follow() {
    let (mut a, b) = two().await;
    let work = name("work");
    change(&a, NetChange::Move { net: work.clone() }).await;
    // Both are told, and nobody's network changed by itself.
    for machine in [&a, &b] {
        machine
            .until("it says so", |status| has(status, "net.other"))
            .await;
        assert_eq!(active(machine), "home");
    }
    // A restart ends the connection that was still there. They do not connect
    // again on the old net.
    a.stop().await;
    a.resume().await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert_eq!(online(&a.status().await), 1);
    for machine in [&a, &b] {
        change(machine, NetChange::Use { net: work.clone() }).await;
        assert_eq!(active(machine), "work");
    }
    for machine in [&a, &b] {
        let status = machine
            .until("both connect", |status| online(status) == 2)
            .await;
        assert_eq!(status.net, Some(work.clone()));
        assert!(status.problems.is_empty(), "{:?}", status.problems);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_was_off_learns_of_the_move() {
    let (mut a, mut b) = two().await;
    let work = name("work");
    b.stop().await;
    change(&a, NetChange::Move { net: work.clone() }).await;
    change(&a, NetChange::Use { net: work.clone() }).await;
    // On another net it cannot be reached.
    a.stop().await;
    b.resume().await;
    let refused = b.code(request(NetChange::Use { net: work.clone() })).await;
    // It was never registered for that net, as far as it knows.
    assert_eq!(refused, "net.not_registered");
    change(&b, NetChange::Move { net: work.clone() }).await;
    change(&b, NetChange::Use { net: work }).await;
    a.resume().await;
    b.until("both connect", |status| online(status) == 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_taken_off_the_net_is_disconnected() {
    let (a, b) = two().await;
    let (net, machine) = (name("home"), name("beta"));
    let off = |allowed| NetChange::Allow {
        net: net.clone(),
        machine: machine.clone(),
        allowed,
    };
    change(&a, off(false)).await;
    a.until("beta is cut off", |status| online(status) == 1)
        .await;
    b.until("beta is told", |status| has(status, "net.not_registered"))
        .await;
    change(&a, off(true)).await;
    a.until("beta is back", |status| online(status) == 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn every_change_needs_the_room_password() {
    let machine = start(&Addresses::default()).await;
    machine.create("alpha").await;
    let (home, work) = (name("home"), name("work"));
    let changes = [
        NetChange::Add { name: work.clone() },
        NetChange::Rename {
            net: home.clone(),
            name: work,
        },
        NetChange::Use { net: home },
    ];
    let before = nets(&machine).await;
    for change in changes {
        let password = Secret("not the password".into());
        let request = Request::ChangeNets { change, password };
        let code = machine.code(request).await;
        assert!(
            ["pair.rejected", "pair.throttled"].contains(&code.as_str()),
            "{code}"
        );
    }
    assert_eq!(nets(&machine).await, before);
}
