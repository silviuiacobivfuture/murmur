//! murmur looks for a new version by itself and asks once for all machines. The
//! releases are a stand-in: nothing is downloaded.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use murmur_daemon::{Checker, Timing, VERSION};
use murmur_proto::{
    Failure, Release, Reply, Request, Status, UpdateAnswer, UpdateAsk, UpdateNotice, Waiting,
};

use crate::common::{Machine, all_online, pair};

/// Says what the newest release is, and counts who asks.
#[derive(Clone, Default)]
struct Releases {
    newest: Arc<Mutex<Option<String>>>,
    asked: Arc<AtomicU32>,
}

impl Releases {
    fn publish(&self, version: &str) {
        *self.newest.lock().unwrap() = Some(version.into());
    }

    fn checker(&self) -> Checker {
        let this = self.clone();
        Arc::new(move || {
            this.asked.fetch_add(1, Ordering::Relaxed);
            let newest = this.newest.lock().unwrap().clone();
            let version = newest.ok_or_else(|| Failure {
                code: "update.offline".into(),
                message: "no network".into(),
                why: String::new(),
                fix: String::new(),
            })?;
            Ok(Release {
                version,
                notes: "faster\u{7}".into(),
            })
        })
    }

    fn asked(&self) -> u32 {
        self.asked.load(Ordering::Relaxed)
    }
}

fn often() -> Timing {
    Timing {
        look: Duration::from_millis(50),
        news: Duration::from_millis(50),
        ..Timing::default()
    }
}

async fn watch(machine: &mut Machine, releases: &Releases, timing: Timing) {
    machine.stop().await;
    machine.news = Some(releases.checker());
    machine.timing = timing;
    machine.resume().await;
}

fn ask(ask: UpdateAsk) -> Request {
    Request::Updates(ask)
}

fn answer(version: &str, answer: UpdateAnswer) -> Request {
    ask(UpdateAsk::Answer {
        version: version.into(),
        answer,
    })
}

async fn notice(machine: &Machine, version: &str, count: usize) -> UpdateNotice {
    let is_there = |s: &Status| {
        s.update.as_ref().is_some_and(|notice| {
            notice.release.version == version && notice.machines.len() == count
        })
    };
    let status = machine.until("a new version", is_there).await;
    status.update.unwrap()
}

async fn questions(machine: &Machine) -> usize {
    let mut client = machine.client().await;
    let Reply::Inbox { items, .. } = client.request(&Request::Inbox).await.unwrap() else {
        panic!("no inbox")
    };
    let updates = items
        .iter()
        .filter(|item| matches!(item.what, Waiting::Update { .. }));
    updates.count()
}

/// Only `alpha` can reach the releases, and the Human answers on `beta`.
#[tokio::test(flavor = "multi_thread")]
async fn one_question_for_all_machines_and_one_answer() {
    let (mut a, b) = pair().await;
    let releases = Releases::default();
    releases.publish("99.0.0");
    watch(&mut a, &releases, often()).await;
    let shown = notice(&a, "99.0.0", 2).await;
    assert_eq!(shown.release.notes, "faster");
    assert_eq!(shown.answer, None);
    notice(&b, "99.0.0", 2).await;
    assert_eq!((questions(&a).await, questions(&b).await), (1, 1));

    b.ask(answer("99.0.0", UpdateAnswer::Skip)).await.unwrap();
    for machine in [&a, &b] {
        let is_skipped = |s: &Status| {
            let notice = s.update.as_ref();
            notice.is_some_and(|notice| notice.answer == Some(UpdateAnswer::Skip))
        };
        machine.until("the answer", is_skipped).await;
        assert_eq!(questions(machine).await, 0);
    }
    // The next version is a new question, and "later" to it changes nothing for
    // the one before.
    releases.publish("99.0.1");
    assert_eq!(notice(&b, "99.0.1", 2).await.answer, None);
    b.ask(answer("99.0.1", UpdateAnswer::Later)).await.unwrap();
    b.until("later", |s| {
        let notice = s.update.as_ref();
        notice.is_some_and(|notice| notice.answer == Some(UpdateAnswer::Later))
    })
    .await;
    assert_eq!(questions(&b).await, 0);
    releases.publish("99.0.0");
    a.until("the one before", |s| {
        let notice = s.update.as_ref();
        notice.is_some_and(|notice| notice.answer == Some(UpdateAnswer::Skip))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_asked_while_all_have_the_newest_or_an_update_runs() {
    let (mut a, b) = pair().await;
    let releases = Releases::default();
    releases.publish(VERSION);
    watch(&mut a, &releases, often()).await;
    a.until("both online", all_online(2)).await;
    while releases.asked() < 3 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(a.status().await.update, None);
    releases.publish("99.0.0");
    notice(&a, "99.0.0", 2).await;
    let update = Request::Update {
        machines: Vec::new(),
    };
    a.ask(update).await.unwrap();
    assert_eq!(questions(&a).await, 0);
    drop(b);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_looks_once_a_day_and_never_if_turned_off() {
    let (mut a, _b) = pair().await;
    let releases = Releases::default();
    releases.publish("99.0.0");
    let daily = Timing {
        look: Duration::from_millis(50),
        ..Timing::default()
    };
    watch(&mut a, &releases, daily).await;
    notice(&a, "99.0.0", 2).await;
    assert_eq!(releases.asked(), 1);
    // A restart is no reason to look again.
    watch(&mut a, &releases, daily).await;
    notice(&a, "99.0.0", 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(releases.asked(), 1);

    a.ask(ask(UpdateAsk::Look { enabled: false }))
        .await
        .unwrap();
    let status = a.status().await;
    assert!(status.update_check_off && status.update.is_none());
    watch(&mut a, &releases, often()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(releases.asked(), 1);
    assert!(a.status().await.update_check_off);
    // Whoever asks gets an answer all the same.
    let Reply::Release { release } = a.ask(ask(UpdateAsk::Check)).await.unwrap() else {
        panic!("no release")
    };
    assert_eq!(release.unwrap().version, "99.0.0");
    a.ask(ask(UpdateAsk::Look { enabled: true })).await.unwrap();
    notice(&a, "99.0.0", 2).await;
}

/// A server that answers never must not keep murmur from ending.
#[tokio::test(flavor = "multi_thread")]
async fn a_look_that_hangs_holds_nothing_up() {
    let (mut a, _b) = pair().await;
    let (started, begun) = std::sync::mpsc::channel();
    let hangs: Checker = Arc::new(move || {
        let _ = started.send(());
        loop {
            std::thread::park();
        }
    });
    a.stop().await;
    a.news = Some(hangs);
    a.timing = often();
    a.resume().await;
    begun.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(a.status().await.update, None);
    a.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn no_network_is_no_problem_and_a_version_that_was_left_is_not_offered() {
    let (mut a, _b) = pair().await;
    let releases = Releases::default();
    watch(&mut a, &releases, often()).await;
    while releases.asked() < 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let status = a.status().await;
    assert!(status.update.is_none() && status.problems.is_empty());
    assert_eq!(a.code(ask(UpdateAsk::Check)).await, "update.offline");

    // `alpha` had this one, and the Human went back.
    a.version = "99.0.0".into();
    releases.publish("99.0.0");
    watch(&mut a, &releases, often()).await;
    a.version = VERSION.into();
    watch(&mut a, &releases, often()).await;
    let only = notice(&a, "99.0.0", 1).await;
    assert_eq!(only.machines[0].as_str(), "beta");
}
