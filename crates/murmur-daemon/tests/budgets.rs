//! What a large room costs: 100,000 messages and 50 agents. Prints lines for
//! `scripts/budgets.py`, which knows the limits from `budgets.json`. Counts of work are the
//! same on every computer, and times have a wide limit. Run it with
//! `cargo test --release -p murmur-daemon --test budgets -- --ignored --nocapture budgets`.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    env, fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use common::{
    Machine, PASSWORD, all_online, items, pair,
    raw::{Raw, engine, entries},
};
use murmur_core::{Entry, Policy};
use murmur_engine::{Engine, RoomId, Words};
use murmur_net::MachineKey;
use murmur_proto::{
    Delivery, EntryId, Event, FindAsk, Message, READS, Reply, Request, Scope, Sender,
};
use murmur_store::Store;

const MESSAGES: u64 = 100_000;
/// On each of the two machines.
const AGENTS: usize = 25;
const ROUNDS: usize = 50;
/// In one message near the beginning.
const RARE: &str = "xylophone";
/// For the process that measures memory: the database, its key and the seed of the machine.
const ALONE: &str = "MURMUR_BUDGET_ROOM";

fn tell(name: &str, value: impl std::fmt::Display) {
    println!("budget {name} {value}");
}

fn middle(mut samples: Vec<Duration>) -> f64 {
    samples.sort_unstable();
    samples[samples.len() / 2].as_secs_f64() * 1000.0
}

/// What gamma wrote to its own agents, with a report about each.
fn said(gamma: &Machine, after: u64) -> Vec<Event> {
    let id = Raw::id_of(gamma);
    let words = ["shop", "basket", "order", "page", "price", "stock", "card"];
    let talk = |n: u64| {
        let text: Vec<_> = (0..30)
            .map(|at| words[(n * 31 + at * at) as usize % 7])
            .collect();
        let extra = if n == 100 { RARE } else { "done" };
        let message = Event::Message(Message {
            from: Sender::User,
            to: format!("agent{}@gamma", n % AGENTS as u64).parse().unwrap(),
            machine: id,
            group: None,
            text: format!("{} {n} {extra}", text.join(" ")),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        });
        let about = EntryId {
            author: id,
            sequence: after + 2 * n + 1,
        };
        let report = Event::Progress {
            message: about,
            state: Delivery::Delivered,
        };
        [message, report]
    };
    (0..MESSAGES).flat_map(talk).collect()
}

/// Two machines with 50 agents, and all that a third one wrote before it went.
async fn room() -> (Machine, Machine) {
    let (mut a, mut b) = pair().await;
    for (machine, letter) in [(&a, "a"), (&b, "b")] {
        for n in 0..AGENTS {
            machine
                .enable(&format!("s{letter}{n}"), &format!("Agent {letter}{n}"))
                .await;
        }
    }
    let auto = Request::SetPolicy {
        scope: Scope::Machine("beta".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    a.loosen(&[&b], &[auto]).await;
    let mut c = Machine::start(&a.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    for machine in [&a, &b] {
        machine.until("all three online", all_online(3)).await;
        machine
            .until("all agents", |status| {
                status
                    .machines
                    .iter()
                    .map(|one| one.agents.len())
                    .sum::<usize>()
                    == 2 * AGENTS
            })
            .await;
    }
    for machine in [&mut c, &mut a, &mut b] {
        machine.stop().await;
    }
    let after = engine(&c).versions().seen(Raw::id_of(&c));
    let written = entries(&c, after, &said(&c, after));
    let written: Vec<Entry> = written.into_iter().map(Entry::from).collect();
    for machine in [&a, &b] {
        let mut state = engine(machine);
        // It may not have heard the last words of gamma.
        let missing = engine(&c).missing_from(state.versions(), 1_000).unwrap();
        state.receive(missing, common::raw::now()).unwrap();
        for part in written.chunks(500) {
            let taken = state.receive(part.to_vec(), common::raw::now()).unwrap();
            assert_eq!(taken, part.len());
        }
    }
    (a, b)
}

fn cost<T>(engine: &Engine, name: &str, act: impl FnOnce() -> T) -> T {
    let before = engine.entries_read();
    let result = act();
    tell(name, engine.entries_read() - before);
    result
}

/// What the state alone reads, without a daemon around it.
fn count(machine: &Machine) {
    let engine = engine(machine);
    let all = engine.storage().unwrap().entries;
    assert!(all >= 2 * MESSAGES);
    tell("start_reads", engine.entries_read() as f64 / all as f64);
    let page = cost(&engine, "history_reads", || engine.history(None, 50));
    assert_eq!(page.unwrap().len(), 50);
    let one = "agent3@gamma".parse().unwrap();
    let page = cost(&engine, "agent_reads", || {
        engine.history_with(&one, None, 50)
    });
    assert_eq!(page.unwrap().len(), 50);
    for (name, word, expected) in [("find_reads", RARE, 1), ("find_common_reads", "basket", 30)] {
        let words = Words::new(word).unwrap();
        let (found, _) = cost(&engine, name, || engine.find(&words, READS, None, 30)).unwrap();
        assert_eq!(found.len(), expected);
    }
}

/// Memory that belongs to this process alone, in MiB.
fn memory() -> f64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("RssAnon:")).unwrap();
    line.split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<f64>()
        .unwrap()
        / 1024.0
}

/// This process keeps memory that it once had, so another one measures.
fn measure_memory(machine: &Machine) {
    let output = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "memory_alone", "--nocapture"])
        .env(ALONE, common::raw::data(machine))
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let value = text.lines().find_map(|line| line.split_once("alone: "));
    tell("memory_mib", value.expect("it did not say").1);
}

#[test]
#[ignore = "used by the other test"]
fn memory_alone() {
    #[derive(serde::Deserialize)]
    struct Stored {
        #[serde(rename = "session")]
        id: [u8; 16],
        founder: murmur_core::MachineId,
        storage_key: [u8; 32],
    }
    let Some(data) = env::var_os(ALONE) else {
        return;
    };
    let data = Path::new(&data);
    let json = fs::read(data.join("session.json")).unwrap();
    let stored: Stored = serde_json::from_slice(&json).unwrap();
    let seed = fs::read(data.join("machine.key")).unwrap();
    let key = MachineKey::from_seed(&seed.try_into().unwrap()).unwrap();
    let before = memory();
    let store = Store::open(&data.join("murmur.db"), &stored.storage_key).unwrap();
    let room = RoomId {
        id: stored.id,
        founder: stored.founder,
    };
    let engine = Engine::open(store, key, room).unwrap();
    println!("alone: {:.1}", memory() - before);
    drop(engine);
}

async fn time(machine: &Machine, name: &str, request: Request) -> Reply {
    let mut client = machine.client().await;
    let mut samples = Vec::new();
    let mut last = None;
    for _ in 0..20 {
        let started = Instant::now();
        last = Some(client.request(&request).await.unwrap());
        samples.push(started.elapsed());
    }
    tell(name, format!("{:.1}", middle(samples)));
    last.unwrap()
}

async fn send_to_delivered(a: &Machine, b: &Machine) {
    let (mut sender, mut receiver) = (a.client().await, b.client().await);
    let mut samples = Vec::new();
    for _ in 0..ROUNDS {
        let wait = Request::Wait {
            claude_session: "sb0".into(),
        };
        let send = Request::Send {
            from: Sender::User,
            to: "agent-b0@beta".parse().unwrap(),
            text: "ping".into(),
            files: vec![],
            reply_to: None,
            next: String::new(),
            together: false,
            why: String::new(),
        };
        let started = Instant::now();
        let (sent, received) = tokio::join!(sender.request(&send), receiver.request(&wait));
        samples.push(started.elapsed());
        sent.unwrap();
        assert_eq!(items(received.unwrap()).len(), 1);
    }
    tell("delivered_ms", format!("{:.1}", middle(samples)));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes, and a job before each release runs it"]
async fn budgets_of_a_large_room() {
    let (mut a, mut b) = room().await;
    count(&a);
    measure_memory(&a);

    let started = Instant::now();
    a.resume().await;
    let status = a.status().await;
    tell(
        "start_seconds",
        format!("{:.2}", started.elapsed().as_secs_f64()),
    );
    tell("status_bytes", serde_json::to_vec(&status).unwrap().len());
    time(&a, "status_ms", Request::Status).await;
    let history = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let page = time(&a, "history_ms", history).await;
    assert_eq!(items(page).len(), 50);
    let find = Request::Find(FindAsk::Words {
        text: RARE.into(),
        before: None,
        limit: 30,
    });
    let Reply::Found(found) = time(&a, "find_ms", find).await else {
        panic!("nothing was found");
    };
    assert_eq!(found.items.len(), 1);

    b.resume().await;
    a.until("beta is back", |status| {
        status.machines.iter().filter(|one| one.online).count() == 2
    })
    .await;
    send_to_delivered(&a, &b).await;
}
