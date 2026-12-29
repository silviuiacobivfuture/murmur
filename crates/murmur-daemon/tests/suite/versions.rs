//! Daemons with different versions in one room: what waits, what passes, and that
//! the Human always has a way out.

use std::time::Duration;

use murmur_core::Policy;
use murmur_proto::{
    At, Delivery, EntryId, Event, Item, Reply, Request, Role, Scope, Sender, Status, Versions,
    Waiting, WorkAsk,
};

use crate::common::{Addresses, Machine, all_online, items, pair};

pub const NEW: &str = "9.1.0";
pub const OLD: &str = "9.0.0";

pub async fn runs(machine: &mut Machine, version: &str) {
    machine.stop().await;
    machine.version = version.into();
    machine.resume().await;
}

/// `alpha` with agent `one` and `beta` with agent `two`, both with `OLD`.
pub async fn agents() -> (Machine, Machine) {
    let (mut a, mut b) = pair().await;
    runs(&mut a, OLD).await;
    runs(&mut b, OLD).await;
    for machine in [&a, &b] {
        machine.until("both online", all_online(2)).await;
    }
    let auto = ["alpha", "beta"].map(|name| Request::SetPolicy {
        scope: Scope::Machine(name.parse().unwrap()),
        policy: Some(Policy::Auto),
    });
    a.loosen(&[&b], &auto).await;
    for (machine, claude, title) in [(&a, "sa", "One"), (&b, "sb", "Two")] {
        machine.enable(claude, title).await;
    }
    for machine in [&a, &b] {
        let seen = |s: &Status| s.machines.iter().all(|m| m.agents.len() == 1);
        machine.until("both agents", seen).await;
        machine.until("one version", |s| s.versions.is_none()).await;
    }
    (a, b)
}

pub async fn say(from: &Machine, to: &str, text: &str) -> EntryId {
    let request = Request::Send {
        from: Sender::User,
        to: to.parse().unwrap(),
        text: text.into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    };
    let Reply::Sent { messages } = from.ask(request).await.unwrap() else {
        panic!("not sent")
    };
    messages[0].id
}

fn texts(items: Vec<Item>) -> Vec<String> {
    let texts = items.into_iter().map(|item| match item.event {
        Event::Message(message) => message.text,
        other => panic!("{other:?}"),
    });
    texts.collect()
}

/// All that an agent gets until it has `count` messages.
pub async fn gets(machine: &Machine, claude: &str, count: usize) -> Vec<String> {
    let mut all = Vec::new();
    for _ in 0..3000 {
        all.extend(texts(machine.receive(claude).await));
        if all.len() >= count {
            return all;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("only {all:?}")
}

pub async fn differ(machine: &Machine) -> Versions {
    let status = machine.until("different versions", |s| {
        s.versions
            .as_ref()
            .is_some_and(|versions| versions.machines.iter().all(|m| m.online))
    });
    status.await.versions.unwrap()
}

pub async fn inbox(machine: &Machine) -> Vec<Waiting> {
    let mut client = machine.client().await;
    match client.request(&Request::Inbox).await.unwrap() {
        Reply::Inbox { items, .. } => items.into_iter().map(|item| item.what).collect(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn messages_wait_in_both_directions_until_both_have_one_version() {
    let (mut a, mut b) = agents().await;
    runs(&mut a, NEW).await;
    say(&a, "two@beta", "early").await;
    let versions = differ(&a).await;
    assert_eq!(versions.target, NEW);
    let row = |name: &str| {
        let mut rows = versions.machines.iter();
        rows.find(|m| m.machine.as_str() == name).unwrap().clone()
    };
    assert_eq!(
        (row("alpha").version.as_deref(), row("alpha").is_newest),
        (Some(NEW), true)
    );
    assert_eq!(
        (row("beta").version.as_deref(), row("beta").is_newest),
        (Some(OLD), false)
    );
    differ(&b).await;

    let last = say(&a, "two@beta", "late").await;
    say(&b, "one@alpha", "back").await;
    for (machine, other) in [(&a, "beta"), (&b, "alpha")] {
        let waits = |s: &Status| {
            let versions = s.versions.as_ref();
            versions.is_some_and(|v| {
                v.machines
                    .iter()
                    .any(|m| m.machine.as_str() == other && m.waiting == 3)
            })
        };
        machine.until("three messages wait", waits).await;
    }
    assert!(a.receive("sa").await.is_empty());
    assert!(b.receive("sb").await.is_empty());

    runs(&mut b, NEW).await;
    assert_eq!(gets(&b, "sb", 2).await, ["early", "late"]);
    assert_eq!(gets(&a, "sa", 1).await, ["back"]);
    for machine in [&a, &b] {
        machine.until("one version", |s| s.versions.is_none()).await;
    }
    // Nothing comes twice, also not after both start again.
    runs(&mut a, NEW).await;
    runs(&mut b, NEW).await;
    b.until("both online", all_online(2)).await;
    assert!(a.receive("sa").await.is_empty() && b.receive("sb").await.is_empty());
    let page = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let items = items(a.ask(page).await.unwrap());
    let sent = items.iter().find(|item| item.id == last).unwrap();
    assert!(sent.state != Some(Delivery::Queued), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_waits_with_its_message() {
    let (mut a, mut b) = agents().await;
    runs(&mut a, NEW).await;
    differ(&a).await;
    differ(&b).await;
    let file = a.folder.path().join("plan.txt");
    std::fs::write(&file, "the plan").unwrap();
    let request = Request::Send {
        from: Sender::User,
        to: "two@beta".parse().unwrap(),
        text: "see".into(),
        files: vec![file],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    };
    a.ask(request).await.unwrap();
    let waits = |s: &Status| {
        let versions = s.versions.as_ref();
        versions.is_some_and(|v| v.machines.iter().any(|m| m.waiting == 1))
    };
    b.until("the message waits", waits).await;
    runs(&mut b, NEW).await;
    let item = loop {
        if let Some(item) = b.receive("sb").await.pop() {
            break item;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let Event::Message(message) = item.event else {
        panic!("no message")
    };
    b.until("both online", all_online(2)).await;
    let save = Request::SaveFile {
        hash: message.attachments[0].hash,
        folder: b.folder.path().into(),
        packed: false,
    };
    let Reply::Saved { path } = b.ask(save).await.unwrap() else {
        panic!("not saved")
    };
    assert_eq!(std::fs::read_to_string(path).unwrap(), "the plan");
}

/// Whoever wants something now is told why it is not possible.
#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_wait_is_refused_at_once() {
    let (mut a, b) = agents().await;
    runs(&mut a, NEW).await;
    differ(&a).await;
    differ(&b).await;
    let copy = Request::CopyText { text: "new".into() };
    b.ask(copy).await.unwrap();
    let waits = |s: &Status| {
        let versions = s.versions.as_ref();
        versions.is_some_and(|v| v.machines.iter().any(|m| m.waiting == 1))
    };
    a.until("the clip waits", waits).await;
    let agent = || "two@beta".parse().unwrap();
    let refused = [
        Request::Paste { resume: false },
        Request::RestartAgent { agent: agent() },
        Request::AskRole {
            role: Role::Lead,
            to: "beta".parse().unwrap(),
        },
        Request::Work(WorkAsk {
            agent: agent(),
            subagent: None,
            at: At::default(),
            wait_ms: 0,
        }),
    ];
    for request in refused {
        let asked = format!("{request:?}");
        assert_eq!(a.code(request).await, "versions.differ", "{asked}");
    }
    // On the machine where it was copied it is no problem.
    b.ask(Request::Paste { resume: false }).await.unwrap();
}

/// One is away, and one goes back.
#[tokio::test(flavor = "multi_thread")]
async fn three_versions_end_in_one_whatever_the_order() {
    let (mut a, mut b) = agents().await;
    let mut c = Machine::start(&a.addresses).await;
    runs(&mut c, "8.0.0").await;
    c.join("gamma", crate::common::PASSWORD).await.unwrap();
    c.enable("sc", "Three").await;
    a.until("three machines", all_online(3)).await;
    c.until("three machines", all_online(3)).await;
    let count = |s: &Status| s.versions.as_ref().map_or(0, |v| v.machines.len());
    a.until("the newest", |s| count(s) == 3).await;
    // A setting of the Human passes between versions, as the PIN does.
    let ask = Request::SetPolicy {
        scope: Scope::Machine("gamma".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    a.loosen(&[&b, &c], &[ask]).await;
    runs(&mut a, NEW).await;
    a.until("three versions", |s| {
        let versions = s.versions.as_ref();
        let all = versions.map(|v| v.machines.iter().filter_map(|m| m.version.clone()));
        let all: std::collections::BTreeSet<_> = all.into_iter().flatten().collect();
        all.len() == 3 && !all.contains("?")
    })
    .await;
    say(&a, "three@gamma", "a to c").await;
    say(&b, "one@alpha", "b to a").await;
    b.stop().await;
    a.until("beta is away", |s| {
        let versions = s.versions.as_ref().unwrap();
        let beta = versions
            .machines
            .iter()
            .find(|m| m.machine.as_str() == "beta")
            .unwrap();
        !beta.online && beta.since > 0
    })
    .await;
    runs(&mut c, NEW).await;
    assert_eq!(gets(&c, "sc", 1).await, ["a to c"]);

    // The other two go back to what `beta` has, and nothing is lost.
    b.resume().await;
    runs(&mut a, OLD).await;
    assert_eq!(gets(&a, "sa", 1).await, ["b to a"]);
    let versions = a.until("one is ahead", |s| {
        s.versions.as_ref().is_some_and(|v| v.target == NEW)
    });
    let versions = versions.await.versions.unwrap();
    let alpha = versions
        .machines
        .iter()
        .find(|m| m.machine.as_str() == "alpha");
    assert!(alpha.unwrap().went_back);
    runs(&mut c, OLD).await;
    for machine in [&a, &b, &c] {
        machine
            .until("one version", |s| all_online(3)(s) && s.versions.is_none())
            .await;
    }
}

/// Everybody starts with the same version, so there is nothing to say.
#[tokio::test(flavor = "multi_thread")]
async fn one_version_shows_nothing() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    assert_eq!(a.status().await.versions, None);
    assert!(inbox(&a).await.is_empty());
}
