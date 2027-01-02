//! What an agent did, shown on this machine and on the Human's others, and
//! refused to everybody else. All transcripts here are invented.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use murmur_client::Client;
use murmur_proto::{
    Actor, At, BlockAsk, BlockText, Greeting, Reply, Request, Secret, WORK_PROTOCOL, WorkAsk,
    WorkKind, WorkPage, WorkState,
};
use serde_json::json;

use crate::common::{
    Machine, all_online, pair,
    raw::{Raw, hello_as},
};

const PIN: &str = "4711";
pub const UNKNOWN: &str = "agent.unknown";

/// Writes a transcript as Claude Code would, below a machine's own folder.
pub fn write(machine: &Machine, name: &str, texts: &[&str]) -> PathBuf {
    let path = machine.folder.path().join("claude/projects/app").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        texts.iter().map(|text| line(text)).collect::<String>(),
    )
    .unwrap();
    path
}

pub fn line(text: &str) -> String {
    let content = json!([{"type": "text", "text": text}]);
    let line = json!({"type": "assistant", "message": {"content": content}});
    format!("{line}\n")
}

pub fn append(path: &Path, text: &str) {
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(line(text).as_bytes()).unwrap();
}

pub fn transcript(path: &Path) -> Request {
    Request::Transcript {
        claude_session: "sa".into(),
        path: path.into(),
    }
}

/// An agent `one` with some work behind it.
pub async fn work_on(machine: &Machine) -> PathBuf {
    machine.enable("sa", "one").await;
    let path = write(machine, "sa.jsonl", &["first", "second"]);
    machine.ask(transcript(&path)).await.unwrap();
    path
}

pub fn newest(agent: &str) -> WorkAsk {
    WorkAsk {
        agent: agent.parse().unwrap(),
        subagent: None,
        at: At::Newest,
        wait_ms: 0,
    }
}

pub fn after(agent: &str, page: &WorkPage, wait_ms: u32) -> WorkAsk {
    WorkAsk {
        at: At::After(page.newer.clone().unwrap()),
        wait_ms,
        ..newest(agent)
    }
}

pub async fn page(client: &mut Client, ask: WorkAsk) -> WorkPage {
    match client.request(&Request::Work(ask)).await.unwrap() {
        Reply::Work(page) => page,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn code(client: &mut Client, ask: WorkAsk) -> String {
    let answer = client.request(&Request::Work(ask)).await;
    answer.unwrap_err().failure().code
}

pub fn texts(page: &WorkPage) -> Vec<&str> {
    page.entries.iter().map(|e| e.text.as_str()).collect()
}

fn pin() -> Secret {
    Secret(PIN.into())
}

pub async fn set_pin(machine: &Machine) {
    let set = Request::SetPin {
        current: None,
        new: Some(pin()),
        password: crate::common::password(),
    };
    machine.ask(set).await.unwrap();
}

/// A client that gave the PIN, once the machine knows it.
pub async fn unlocked(machine: &Machine) -> Client {
    machine.until("a PIN", |status| status.pin_set).await;
    let mut client = machine.client().await;
    client
        .request(&Request::Unlock { pin: pin() })
        .await
        .unwrap();
    client
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_reads_it_on_any_own_machine() {
    let (a, b) = pair().await;
    let path = work_on(&a).await;
    b.until("the agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;

    // Here, no PIN is needed unless there is one. From elsewhere it always is.
    let here = page(&mut a.client().await, newest("one@alpha")).await;
    assert_eq!(texts(&here), ["first", "second"]);
    let first = &here.entries[0];
    assert_eq!((first.actor, first.kind), (Actor::Agent, WorkKind::Text));
    let mut client = b.client().await;
    let said = code(&mut client, newest("one@alpha")).await;
    assert_eq!(said, "work.pin_needed");

    set_pin(&a).await;
    let mut client = unlocked(&b).await;
    let there = page(&mut client, newest("one@alpha")).await;
    assert_eq!(there, here);
    for machine in [&a, &b] {
        let mut locked = machine.client().await;
        let said = code(&mut locked, newest("one@alpha")).await;
        assert_eq!(said, "control.locked");
    }

    // The rest of a long text.
    let long = "word ".repeat(100_000);
    append(&path, &long);
    let next = page(&mut client, after("one@alpha", &there, 0)).await;
    let mut whole = next.entries[0].text.clone();
    loop {
        let ask = BlockAsk {
            agent: "one@alpha".parse().unwrap(),
            subagent: None,
            cursor: next.entries[0].cursor.clone(),
            block: 0,
            offset: whole.len() as u64,
        };
        let reply = client.request(&Request::Block(ask)).await.unwrap();
        let Reply::Block(BlockText { text, next, .. }) = reply else {
            panic!("unexpected {reply:?}");
        };
        whole += &text;
        if next.is_none() {
            break;
        }
    }
    assert!(whole == long);
    assert_eq!(code(&mut client, newest("two@alpha")).await, UNKNOWN);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_waits_sees_new_work_at_once() {
    let (a, b) = pair().await;
    // The first one leads, and the lead stays.
    a.enable("sl", "first").await;
    let path = work_on(&a).await;
    set_pin(&a).await;
    let mut client = unlocked(&b).await;
    let start = page(&mut client, newest("one@alpha")).await;

    let started = Instant::now();
    let nothing = page(&mut client, after("one@alpha", &start, 700)).await;
    assert_eq!(nothing.entries, []);
    assert!(started.elapsed() >= Duration::from_millis(700));

    let write = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        append(&path, "third");
    };
    let started = Instant::now();
    let ask = after("one@alpha", &nothing, 20_000);
    let (new, ()) = tokio::join!(page(&mut client, ask), write);
    assert_eq!(texts(&new), ["third"]);
    assert!(started.elapsed() < Duration::from_secs(10));

    // Nobody goes on reading once the agent is disabled.
    let disable = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let claude_session = "sa".into();
        let request = Request::DisableAgent { claude_session };
        a.ask(request).await.unwrap();
        append(&path, "fourth");
    };
    let started = Instant::now();
    let ask = after("one@alpha", &new, 20_000);
    let (said, ()) = tokio::join!(code(&mut client, ask), disable);
    assert_eq!(said, UNKNOWN);
    assert!(started.elapsed() < Duration::from_secs(10));
    let mut client = unlocked(&a).await;
    assert_eq!(code(&mut client, newest("one@alpha")).await, UNKNOWN);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_daemon_still_knows_where_to_look() {
    let mut a = Machine::start(&Default::default()).await;
    a.create("alpha").await;
    let path = work_on(&a).await;
    let before = page(&mut a.client().await, newest("one@alpha")).await;
    a.stop().await;
    a.resume().await;
    append(&path, "third");
    let ask = after("one@alpha", &before, 0);
    assert_eq!(texts(&page(&mut a.client().await, ask).await), ["third"]);
    // It was replaced, so all of it has to be read again.
    write(&a, "sa.jsonl", &["other"]);
    let ask = after("one@alpha", &before, 20_000);
    let changed = page(&mut a.client().await, ask).await;
    assert_eq!(
        (changed.state, changed.entries.len()),
        (WorkState::Changed, 0)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn machines_that_are_old_or_away_say_so() {
    let (a, mut b) = pair().await;
    work_on(&b).await;
    a.until("the agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let mut client = a.client().await;
    assert_eq!(code(&mut client, newest("one@beta")).await, "work.away");

    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let newest_protocol = WORK_PROTOCOL - 1;
    let greeting = Greeting {
        oldest: 1,
        newest: newest_protocol,
    };
    let _streams = hello_as(&peer, greeting).await;
    a.until("beta back", all_online(2)).await;
    assert_eq!(code(&mut client, newest("one@beta")).await, "work.outdated");
}
