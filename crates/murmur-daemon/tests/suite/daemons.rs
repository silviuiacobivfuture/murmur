use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

use crate::common::{Addresses, Machine, PASSWORD, all_online, items, pair};
use murmur_core::Policy;
use murmur_proto::{AgentStatus, Delivery, Event, Reply, Request, Scope, Secret, Sender};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

fn message(from: Sender, to: &str, text: &str) -> Request {
    Request::Send {
        from,
        to: to.parse().unwrap(),
        text: text.into(),
        files: vec![],
        reply_to: None,
    }
}

fn agent(name: &str) -> Sender {
    Sender::Agent(name.parse().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_machine_finds_joins_and_needs_the_password_once() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    let mut b = Machine::start(&addresses).await;
    assert_eq!(b.status().await.session, None);
    let nothing = Request::History {
        before: None,
        limit: 1,
    };
    assert_eq!(b.code(nothing).await, "session.none");
    let weak = Request::CreateSession {
        session: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Secret("short".into()),
    };
    assert_eq!(a.code(weak).await, "pair.password_too_short");
    assert_eq!(a.status().await.session, None);

    a.create("alpha").await;
    let wrong = b.join("beta", "wrong horse battery").await.unwrap_err();
    assert_eq!(wrong.failure().code, "pair.rejected");
    assert_eq!(b.status().await.session, None);
    b.join("beta", PASSWORD).await.unwrap();
    b.until("both online", all_online(2)).await;

    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    b.resume().await;
    a.until("beta back", all_online(2)).await;
    assert_eq!(b.status().await.session.unwrap().as_str(), "home");
    for name in ["data/machine.key", "data/session.json", "data/murmur.db"] {
        let mode = fs::metadata(b.folder.path().join(name)).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600, "{name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_wakes_a_waiting_agent_on_another_machine() {
    let (a, b) = pair().await;
    a.enable("sa", "Builder").await;
    b.enable("sb", "Code Review").await;
    let scope = Scope::Agent("code-review@beta".parse().unwrap());
    a.until("beta's agent", |s| {
        s.machines
            .iter()
            .any(|m| !m.is_this && !m.agents.is_empty())
    })
    .await;
    // Set from the other machine on purpose.
    a.ask(Request::SetPolicy {
        scope,
        policy: Some(Policy::Auto),
    })
    .await
    .unwrap();
    a.until("policy applied", |s| {
        let mut agents = s.machines.iter().flat_map(|m| &m.agents);
        agents.any(|agent| agent.policy.policy == Policy::Auto)
    })
    .await;

    let mut waiting = b.client().await;
    let wait = tokio::spawn(async move {
        let request = Request::Wait {
            claude_session: "sb".into(),
        };
        waiting.request(&request).await
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!wait.is_finished());
    let sent = a
        .ask(message(
            agent("builder"),
            "code-review@beta",
            "please review",
        ))
        .await
        .unwrap();
    let Reply::Sent { messages } = sent else {
        panic!("unexpected {sent:?}");
    };
    let reply = timeout(Duration::from_secs(5), wait).await.unwrap();
    let received = items(reply.unwrap().unwrap());
    assert_eq!(received[0].id, messages[0].id);
    assert!(matches!(&received[0].event, Event::Message(m) if m.text == "please review"));

    let delivered = async {
        loop {
            let history = Request::History {
                before: None,
                limit: 50,
            };
            let history = items(a.ask(history).await.unwrap());
            let item = history.iter().find(|item| item.id == messages[0].id);
            if item.unwrap().state == Some(Delivery::Delivered) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(Duration::from_secs(5), delivered).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn messages_wait_for_an_offline_machine() {
    let (mut a, mut b) = pair().await;
    b.enable("sb", "Two").await;
    a.until("beta's agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    a.ask(message(Sender::User, "two@beta", "for later"))
        .await
        .unwrap();
    let queued = |status: &murmur_proto::Status| status.machines.iter().any(|m| m.queued == 1);
    a.until("queued", queued).await;
    // The sender restarts as well before the receiver returns.
    a.stop().await;
    a.resume().await;
    b.resume().await;
    a.until("sent", |s| all_online(2)(s) && !queued(s)).await;
    assert_eq!(b.receive("sb").await.len(), 1);
    assert!(b.receive("sb").await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_arrive_intact_and_can_be_saved() {
    let (a, b) = pair().await;
    let contents: Vec<u8> = (0..5_000_000_u32).map(|i| (i * 7 % 253) as u8).collect();
    let source = a.folder.path().join("photo.png");
    fs::write(&source, &contents).unwrap();
    let missing = Request::CopyFiles {
        files: vec!["/no/such/file".into()],
    };
    assert_eq!(a.code(missing).await, "file.not_a_file");
    a.ask(Request::CopyFiles {
        files: vec![source],
    })
    .await
    .unwrap();
    let hash = async {
        loop {
            let history = Request::History {
                before: None,
                limit: 10,
            };
            for item in items(b.ask(history).await.unwrap()) {
                if let Event::ClipFiles(files) = item.event {
                    return files[0].hash;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let hash = timeout(Duration::from_secs(10), hash).await.unwrap();
    let folder = b.folder.path().to_owned();
    let saved = b.ask(Request::SaveFile { hash, folder }).await.unwrap();
    let Reply::Saved { path } = saved else {
        panic!("unexpected {saved:?}");
    };
    assert!(path.ends_with("photo.png"));
    assert!(fs::read(path).unwrap() == contents);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_third_machine_learns_everything_from_whoever_is_online() {
    let (mut a, b) = pair().await;
    a.ask(Request::CopyText {
        text: "from alpha".into(),
    })
    .await
    .unwrap();
    let rename = Request::RenameMachine {
        machine: "beta".parse().unwrap(),
        name: "tower".parse().unwrap(),
    };
    a.ask(rename).await.unwrap();
    b.until("renamed", |s| s.machines[0].name.as_str() == "tower")
        .await;
    a.stop().await;

    // Alpha is off, so gamma must join through beta and get alpha's entries.
    let c = Machine::start(&b.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    let history = Request::History {
        before: None,
        limit: 50,
    };
    let history = items(c.ask(history).await.unwrap());
    assert!(
        history
            .iter()
            .any(|item| item.event == Event::ClipText("from alpha".into()))
    );

    a.resume().await;
    for machine in [&a, &b, &c] {
        machine.until("all three online", all_online(3)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn removed_and_departed_machines_are_cut_off() {
    let (a, b) = pair().await;
    let remove = Request::RemoveMachine {
        machine: "beta".parse().unwrap(),
    };
    a.ask(remove).await.unwrap();
    a.until("beta gone", all_online(1)).await;
    let copy = || Request::CopyText { text: "x".into() };
    let refused = async {
        while b.ask(copy()).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(Duration::from_secs(5), refused).await.unwrap();
    assert_eq!(b.code(copy()).await, "session.removed");

    // It can come back only by leaving and giving the password again.
    b.ask(Request::Leave).await.unwrap();
    let left = async {
        while b.client().await.request(&Request::Status).await.is_err()
            || b.status().await.session.is_some()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(Duration::from_secs(5), left).await.unwrap();
    b.join("beta", PASSWORD).await.unwrap();
    a.until("beta back", all_online(2)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_claude_instance_goes_offline_but_a_newer_wait_does_not() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    a.enable("sa", "One").await;
    let wait = || Request::Wait {
        claude_session: "sa".into(),
    };
    let mut first = a.client().await;
    let first = tokio::spawn(async move { first.request(&wait()).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut second = a.client().await;
    let second = tokio::spawn(async move { second.request(&wait()).await });
    let replaced = timeout(Duration::from_secs(5), first).await.unwrap();
    assert!(items(replaced.unwrap().unwrap()).is_empty());
    let is = |status: AgentStatus| {
        move |s: &murmur_proto::Status| s.machines[0].agents[0].status == status
    };
    assert!(!is(AgentStatus::Offline)(&a.status().await));
    second.abort();
    a.until("agent offline", is(AgentStatus::Offline)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pin_keeps_other_programs_from_acting_as_the_user() {
    let (a, b) = pair().await;
    b.enable("sb", "Two").await;
    a.until("beta's agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    let secret = |text: &str| Some(Secret(text.into()));
    let set = |current, new| Request::SetPin { current, new };
    a.ask(set(None, secret("4071"))).await.unwrap();
    // It applies on every machine, not only where it was set.
    b.until("PIN known", |s| s.pin_set).await;

    let policy = || Request::SetPolicy {
        scope: Scope::Machine("beta".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    let as_user = || message(Sender::User, "two@beta", "do it");
    for machine in [&a, &b] {
        assert_eq!(machine.code(policy()).await, "control.locked");
        assert_eq!(machine.code(as_user()).await, "control.locked");
    }
    let two = || "two@beta".parse().unwrap();
    let others = [
        Request::Leave,
        Request::DismissAgent { agent: two() },
        Request::RenameMachine {
            machine: "beta".parse().unwrap(),
            name: "gamma".parse().unwrap(),
        },
        Request::SetTeam {
            team: "all".parse().unwrap(),
            agent: two(),
            member: true,
        },
    ];
    for request in others {
        assert_eq!(b.code(request).await, "control.locked");
    }
    assert_eq!(b.code(set(None, None)).await, "control.locked");
    assert_eq!(b.code(set(secret("0000"), None)).await, "pin.wrong");
    // Agents keep working as themselves.
    let claude_session = || "sb".to_owned();
    let find = b.ask(Request::FindAgent {
        claude_session: claude_session(),
    });
    assert!(matches!(find.await, Ok(Reply::Enabled { address }) if address == two()));
    b.ask(Request::AgentOffline {
        claude_session: claude_session(),
    })
    .await
    .unwrap();
    b.ask(message(agent("two"), "two@beta", "note"))
        .await
        .unwrap();

    let mut client = b.client().await;
    let unlock = |pin: &str| Request::Unlock {
        pin: Secret(pin.into()),
    };
    assert!(client.request(&unlock("1234")).await.is_err());
    assert!(client.request(&policy()).await.is_err());
    client.request(&unlock("4071")).await.unwrap();
    client.request(&policy()).await.unwrap();
    client.request(&as_user()).await.unwrap();
    assert_eq!(b.code(policy()).await, "control.locked");

    b.ask(set(secret("4071"), None)).await.unwrap();
    a.until("PIN removed", |s| !s.pin_set).await;
    a.ask(as_user()).await.unwrap();
}

/// The hook that asked for messages was killed before it read them.
#[tokio::test(flavor = "multi_thread")]
async fn messages_nobody_read_are_handed_out_again() {
    let a = Machine::start(&Addresses::default()).await;
    a.create("alpha").await;
    a.enable("sa", "One").await;
    let text = "do not lose this";
    let send = message(Sender::User, "one@alpha", text);
    a.ask(send).await.unwrap();
    for ask in [
        Request::Receive {
            claude_session: "sa".into(),
        },
        Request::Wait {
            claude_session: "sa".into(),
        },
    ] {
        let mut client = tokio::net::UnixStream::connect(a.socket()).await.unwrap();
        let line = serde_json::to_string(&ask).unwrap() + "\n";
        client.write_all(line.as_bytes()).await.unwrap();
        // The reply is there, but the client ends without confirming it.
        let reply = timeout(Duration::from_secs(5), client.readable()).await;
        reply.expect("the message was not handed out").unwrap();
        if matches!(ask, Request::Wait { .. }) {
            client
                .read_buf(&mut Vec::with_capacity(65536))
                .await
                .unwrap();
        }
    }
    let received = async {
        loop {
            let items = a.receive("sa").await;
            if !items.is_empty() {
                return items;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let items = timeout(Duration::from_secs(5), received).await.unwrap();
    assert!(matches!(&items[0].event, Event::Message(m) if m.text == text));
    // This time they were read.
    assert!(a.receive("sa").await.is_empty());
}
