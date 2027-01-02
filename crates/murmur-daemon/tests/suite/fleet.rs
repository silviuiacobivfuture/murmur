//! What machines tell about themselves and do for each other.

use std::{sync::atomic::Ordering, time::Duration};

use murmur_core::Popups;
use murmur_daemon::MovingRecord;
use murmur_proto::{
    Facts, Failure, Greeting, MachineInfo, MovedStep, PeerMessage, Reply, Request, Secret, Status,
    StepState, Update, UpdateStep,
};
use tokio::time::timeout;

use crate::common::{
    Machine, all_online, pair,
    raw::{Raw, hear, hello_as, say},
};

fn facts(status: &Status, name: &str) -> Option<Facts> {
    let is_wanted = |machine: &&MachineInfo| machine.name.as_str() == name;
    status.machines.iter().find(is_wanted)?.facts.clone()
}

fn update(machines: &[&str]) -> Request {
    Request::Update {
        machines: machines.iter().map(|name| name.parse().unwrap()).collect(),
    }
}

fn updates(machine: &Machine) -> u32 {
    machine.updates.load(Ordering::Relaxed)
}

#[tokio::test(flavor = "multi_thread")]
async fn every_machine_shows_versions_and_subagents_of_the_others() {
    let (a, b) = pair().await;
    b.enable("sb", "Two").await;
    let subagent = |id: &str, running| Request::Subagent {
        claude_session: "sb".into(),
        id: id.into(),
        kind: "Explore".into(),
        running,
    };
    for id in ["x1", "x2"] {
        b.ask(subagent(id, true)).await.unwrap();
    }
    let shown = |count: usize| {
        move |s: &Status| {
            let facts = facts(s, "beta").unwrap_or_default();
            let all = facts.subagents.values().flatten();
            facts.version == env!("CARGO_PKG_VERSION") && all.count() == count
        }
    };
    a.until("two subagents", shown(2)).await;
    b.ask(subagent("x1", false)).await.unwrap();
    a.until("one subagent", shown(1)).await;
    // They end with the Claude that started them.
    let claude_session = "sb".into();
    b.ask(Request::AgentOffline { claude_session })
        .await
        .unwrap();
    a.until("no subagent", shown(0)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_machine_updates_all_of_them() {
    let (a, b) = pair().await;
    a.ask(update(&["beta"])).await.unwrap();
    let state = |s: &Status| facts(s, "beta").and_then(|facts| facts.update);
    a.until("beta updating", |s| state(s) == Some(Update::Running))
        .await;
    assert_eq!((updates(&a), updates(&b)), (0, 1));

    // Asking again does not start a second one meanwhile. Asked on beta itself,
    // because an order from alpha could arrive after the update ended.
    b.ask(update(&["beta"])).await.unwrap();
    assert_eq!(updates(&b), 1);
    a.ask(update(&["alpha"])).await.unwrap();
    a.until("alpha updating", |s| {
        facts(s, "alpha").is_some_and(|facts| facts.update == Some(Update::Running))
    })
    .await;
    let failure = Failure {
        code: "update.offline".into(),
        message: "no network".into(),
        why: String::new(),
        fix: String::new(),
    };
    let ended = Request::UpdateEnded {
        failure: Some(failure.clone()),
    };
    b.ask(ended).await.unwrap();
    let failed = Some(Update::Failed(failure));
    a.until("the reason", |s| state(s) == failed).await;
    assert_eq!((updates(&a), updates(&b)), (1, 1));

    let pin = Request::SetPin {
        current: None,
        new: Some(Secret("4071".into())),
        password: crate::common::password(),
    };
    a.ask(pin).await.unwrap();
    assert_eq!(a.code(update(&[])).await, "control.locked");
}

/// An order is carried out once, also if the machine was away or restarts.
#[tokio::test(flavor = "multi_thread")]
async fn an_update_reaches_a_machine_that_was_away() {
    let (a, mut b) = pair().await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    a.ask(update(&["beta"])).await.unwrap();
    b.resume().await;
    a.until("beta updating", |s| {
        facts(s, "beta").is_some_and(|facts| facts.update == Some(Update::Running))
    })
    .await;
    b.stop().await;
    b.resume().await;
    b.until("both online", all_online(2)).await;
    assert_eq!(updates(&b), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_restarted_from_another_machine() {
    let (a, b) = pair().await;
    b.enable("sb", "Two").await;
    a.until("the agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    let restart = || Request::RestartAgent {
        agent: "two@beta".parse().unwrap(),
    };
    assert_eq!(a.code(restart()).await, "agent.not_restartable");

    let mut launcher = b.client().await;
    let launch = Request::Launch {
        launcher: "l1".into(),
    };
    let waiting = tokio::spawn(async move { launcher.request(&launch).await });
    let launched = Request::Launched {
        claude_session: "sb".into(),
        launcher: "l1".into(),
    };
    b.ask(launched).await.unwrap();
    let can = |s: &Status| facts(s, "beta").is_some_and(|facts| !facts.restartable.is_empty());
    a.until("it can be restarted", can).await;
    a.ask(restart()).await.unwrap();
    let reply = timeout(Duration::from_secs(5), waiting).await.unwrap();
    let Reply::Restart { claude_session, .. } = reply.unwrap().unwrap() else {
        panic!("not a restart")
    };
    assert_eq!(claude_session.as_deref(), Some("sb"));
    // Until the launcher waits again, there is nothing to restart.
    a.until("it cannot be restarted", |s| !can(s)).await;
}

/// Version 0.1.1 would end the connection over a message it does not know.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_machine_is_not_sent_what_it_cannot_read() {
    for newest in [1, 2] {
        let (a, mut b) = pair().await;
        b.stop().await;
        a.until("beta offline", |s| !all_online(2)(s)).await;
        let raw = Raw::instead_of(&b);
        let address = a.addresses.lock().unwrap()[0];
        let peer = raw.connect(&a, address).await;
        let (_send, mut receive) = hello_as(&peer, Greeting { oldest: 1, newest }).await;
        let mut told = false;
        let listen = async {
            loop {
                let message: PeerMessage = hear(&mut receive).await.unwrap();
                told |= matches!(message, PeerMessage::Facts(_));
            }
        };
        let _ = timeout(Duration::from_millis(500), listen).await;
        assert_eq!(told, newest == 2);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_desktop_has_its_own_notifications() {
    let (a, mut b) = pair().await;
    assert_eq!(b.status().await.popups, Popups::Simple);
    let popups = Popups::Off;
    b.ask(Request::SetPopups { popups }).await.unwrap();
    b.stop().await;
    b.resume().await;
    assert_eq!(b.status().await.popups, Popups::Off);
    assert_eq!(a.status().await.popups, Popups::Simple);
}

/// Each machine says what the last update left. A file from another version says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn every_machine_shows_what_an_update_did_on_the_others() {
    let (a, b) = pair().await;
    let folder = b.folder.path().join("data");
    let mut record = MovingRecord::default();
    record.moved.version = "0.0.1".into();
    let old = MovedStep::new(UpdateStep::Plugin, StepState::Failed, "of another version");
    record.set(UpdateStep::Plugin, Some(old));
    record.write(&folder).unwrap();
    record.moved.version = env!("CARGO_PKG_VERSION").into();
    let now = MovedStep::new(UpdateStep::Plugin, StepState::Failed, "the plugin is old");
    record.set(UpdateStep::Plugin, Some(now));
    record.write(&folder).unwrap();
    let said = |s: &Status| {
        let moved = facts(s, "beta").and_then(|facts| facts.moved);
        moved.is_some_and(|moved| moved.in_short().as_deref() == Some("the plugin is old"))
    };
    a.until("what beta did", said).await;
    b.until("its own", said).await;
}

/// 0.8.1 has the protocol of 0.9, and would end the connection over these. Then no update
/// could be asked for from here.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_0_8_gets_only_messages_that_it_can_read() {
    let (a, mut b) = pair().await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let own = Greeting {
        oldest: 1,
        newest: murmur_proto::PROTOCOL,
    };
    let (mut send, mut receive) = hello_as(&peer, own).await;
    let facts = r#"{"version":"0.8.1","subagents":{},"restartable":[]}"#;
    say(&mut send, &PeerMessage::Facts(facts.into())).await;
    a.until("the other version", |s| s.versions.is_some()).await;
    a.ask(update(&["beta"])).await.unwrap();
    let mut entries = false;
    let listen = async {
        loop {
            let message: PeerMessage = hear(&mut receive).await.unwrap();
            entries |= matches!(message, PeerMessage::Entries(_));
            let is_new = matches!(
                message,
                PeerMessage::Signs(_) | PeerMessage::Accounts(_) | PeerMessage::Secret(_)
            );
            assert!(!is_new, "{message:?}");
        }
    };
    let _ = timeout(Duration::from_secs(3), listen).await;
    assert!(entries, "the order to update arrives");
}
