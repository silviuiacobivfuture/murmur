//! Two daemons under constant use, then at rest. Shows memory that grows with
//! time instead of with what is stored. `MURMUR_SOAK_SECONDS` makes it longer;
//! CI does that every night. Alone in its file, because it measures the process.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    fs,
    process::Command,
    time::{Duration, Instant},
};

use common::{Machine, all_online, items, pair};
use murmur_core::Policy;
use murmur_proto::{Request, Scope, Sender};
use tokio::time::sleep;

/// Rounds of storing before growth counts, and at least as many after that.
const WARM: u64 = 15;
const REST: Duration = Duration::from_secs(10);
const KIB: u64 = 1024;
/// For each stored entry in both daemons together. The index in memory needs
/// about a third of this.
const PER_ENTRY: u64 = 4 * KIB;
/// The database of each daemon keeps up to 16 MiB of what it read and wrote. It fills
/// with the first few thousand entries, and then stays.
const CACHES: u64 = 2 * 16 * KIB * KIB;
const CACHED_PER_ENTRY: u64 = 8 * KIB;
/// The allocator does not give everything back at once.
const SLACK: u64 = 8 * KIB * KIB;
/// For both daemons and this test.
const TOTAL: u64 = 100 * KIB * KIB;
/// Hundredths of a percent of one core, for both daemons.
const IDLE: u64 = 100;

/// Memory that belongs to this process alone, in bytes.
fn memory() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("RssAnon:")).unwrap();
    let kib: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kib * KIB
}

/// Processor time of the whole process so far, in hundredths of a second.
fn busy() -> u64 {
    let stat = fs::read_to_string("/proc/self/stat").unwrap();
    // The name before the bracket may contain spaces.
    let (_, fields) = stat.rsplit_once(')').unwrap();
    let times = fields.split_whitespace().skip(11).take(2);
    times.map(|time| time.parse::<u64>().unwrap()).sum()
}

struct Use {
    a: Machine,
    b: Machine,
    stored: u64,
    rounds: u64,
}

impl Use {
    /// Messages, clips, a file, and a restart now and then.
    async fn store(&mut self) {
        let Self { a, b, .. } = self;
        for _ in 0..10 {
            let wait = Request::Wait {
                claude_session: "sb".into(),
            };
            let send = Request::Send {
                from: Sender::User,
                to: "two@beta".parse().unwrap(),
                text: "Something an agent could say to another. ".repeat(20),
                files: vec![],
                reply_to: None,
                next: String::new(),
                together: false,
                why: String::new(),
            };
            let (sent, received) = tokio::join!(a.ask(send), b.ask(wait));
            sent.unwrap();
            assert!(!items(received.unwrap()).is_empty());
        }
        let text = format!("clip {}", self.rounds);
        b.ask(Request::CopyText { text }).await.unwrap();
        self.stored += 11;
        if self.rounds.is_multiple_of(10) {
            let path = a.folder.path().join("file");
            fs::write(&path, vec![self.rounds as u8; 300_000]).unwrap();
            let files = vec![path];
            a.ask(Request::CopyFiles { files }).await.unwrap();
            self.stored += 1;
        }
        self.rounds += 1;
    }

    /// Everything that leaves nothing behind.
    async fn pass(&mut self) {
        let Self { a, b, .. } = self;
        for round in 0..20 {
            a.status().await;
            b.client().await.request(&Request::Subscribe).await.unwrap();
            let turn = Request::Turn {
                claude_session: "sb".into(),
                working: round % 2 == 0,
                by_user: true,
                activity: Some(format!("step {round}")),
                title: None,
                answer: None,
                end: None,
            };
            b.ask(turn).await.unwrap();
            let (before, limit) = (None, 50);
            a.ask(Request::History {
                before,
                limit,
                with: None,
            })
            .await
            .unwrap();
        }
        b.stop().await;
        // Here a machine gets a new address each time. Nobody dials the old ones.
        a.addresses.lock().unwrap().truncate(1);
        b.resume().await;
        for machine in [a, b] {
            machine.until("both online", all_online(2)).await;
        }
    }
}

/// A pair in which the receiver has the smaller ID. A start may read the log in
/// the order of the IDs, and then finds reports before their messages, which is
/// the harder case.
async fn reports_first() -> (Machine, Machine) {
    loop {
        let (mut a, mut b) = pair().await;
        let machines = a.status().await.machines;
        let (this, other): (Vec<_>, Vec<_>) = machines.iter().partition(|m| m.is_this);
        if other[0].id < this[0].id {
            return (a, b);
        }
        a.stop().await;
        b.stop().await;
    }
}

/// Runs the real test with the setting that the installed service has.
#[test]
fn long_use_does_not_pile_up_and_rest_costs_nothing() {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "--nocapture", "soak"])
        .env("MALLOC_ARENA_MAX", "1")
        .status();
    assert!(status.unwrap().success());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the test above"]
async fn soak() {
    let seconds = std::env::var("MURMUR_SOAK_SECONDS").ok();
    let seconds = seconds.map_or(20, |s| s.parse().unwrap());
    let phase = Duration::from_secs(seconds) / 2;
    let (a, b) = reports_first().await;
    b.enable("sb", "Two").await;
    let scope = Scope::Machine("beta".parse().unwrap());
    let policy = Some(Policy::Auto);
    a.loosen(&[&b], &[Request::SetPolicy { scope, policy }])
        .await;
    let ready = |s: &murmur_proto::Status| s.machines.iter().any(|m| !m.agents.is_empty());
    a.until("beta's agent", ready).await;
    let mut both = Use {
        a,
        b,
        stored: 0,
        rounds: 0,
    };

    // The first third fills caches and pools, so growth counts from there. A busy
    // computer needs longer for the same.
    let start = Instant::now();
    while start.elapsed() < phase / 3 || both.rounds < WARM {
        both.store().await;
        both.pass().await;
    }
    let (first, stored) = (memory(), both.stored);
    while start.elapsed() < phase || both.rounds < WARM * 2 {
        both.store().await;
    }
    let (second, added) = (memory(), both.stored - stored);
    // Restarts load what is stored once more, so growth counts after a few.
    let start = Instant::now();
    while start.elapsed() < phase / 2 {
        both.pass().await;
    }
    let settled = memory();
    let mut passes = 0;
    let start = Instant::now();
    while start.elapsed() < phase / 2 {
        both.pass().await;
        passes += 1;
    }
    let third = memory();

    sleep(Duration::from_secs(1)).await;
    let (ran, rest) = (busy(), Instant::now());
    sleep(REST).await;
    let idle = (busy() - ran) * 100_000 / rest.elapsed().as_millis() as u64;

    let mib = |bytes: u64| bytes as f64 / (KIB * KIB) as f64;
    println!(
        "memory: {:.1} MiB, {:.1} after {added} more entries, {:.1} after restarts, \
         {:.1} after {passes} more \
         and {} requests; at rest {:.2}% of a core",
        mib(first),
        mib(second),
        mib(settled),
        mib(third),
        passes * 80,
        idle as f64 / 100.0
    );
    let grown = second.saturating_sub(first);
    let cached = CACHES.min(added * CACHED_PER_ENTRY);
    let limit = SLACK + cached + added * PER_ENTRY;
    assert!(grown < limit, "storing grew by {grown}");
    let grown = third.saturating_sub(settled);
    assert!(grown < SLACK, "use without storing grew by {grown}");
    assert!(third < TOTAL + both.stored * PER_ENTRY, "{third} in all");
    assert!(idle < IDLE, "rest takes {idle} hundredths of a percent");
}
