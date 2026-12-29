//! How a room with different versions gets back to one, and what goes on until
//! then: the Human is never stuck.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use murmur_proto::{Release, Request, Status, Update, UpdateAnswer, UpdateAsk, Waiting};

use super::{
    humans::office,
    versions::{NEW, OLD, agents, differ, gets, inbox, runs, say},
};
use crate::common::{Machine, all_online};

/// What keeps the room safe does not wait for an update.
#[tokio::test(flavor = "multi_thread")]
async fn removing_and_updating_work_between_versions() {
    let (mut a, mut b) = agents().await;
    runs(&mut a, NEW).await;
    differ(&a).await;
    a.ask(Request::Update {
        machines: Vec::new(),
    })
    .await
    .unwrap();
    let is_updating = |s: &Status| {
        let versions = s.versions.as_ref();
        versions.is_some_and(|v| {
            v.running && v.machines.iter().all(|m| m.update == Some(Update::Running))
        })
    };
    a.until("both are updated", is_updating).await;
    assert_eq!(b.updates.load(Ordering::Relaxed), 1);
    // It fails half way, and `beta` starts again with what it had.
    runs(&mut b, OLD).await;
    let versions = differ(&a).await;
    assert_eq!(versions.target, NEW);

    let say_no = UpdateAsk::Answer {
        version: NEW.into(),
        answer: UpdateAnswer::Later,
    };
    b.ask(Request::Updates(say_no)).await.unwrap();
    for machine in [&a, &b] {
        let is_later = |s: &Status| s.versions.as_ref().is_some_and(|v| v.later);
        machine.until("not now, on both", is_later).await;
        let small = inbox(machine).await;
        assert!(
            matches!(small.last(), Some(Waiting::Versions { .. })),
            "{small:?}"
        );
    }

    say(&b, "one@alpha", "last words").await;
    a.until("it waits", |s| {
        let versions = s.versions.as_ref();
        versions.is_some_and(|v| v.machines.iter().any(|m| m.waiting == 1))
    })
    .await;
    let remove = Request::RemoveMachine {
        machine: "beta".parse().unwrap(),
    };
    a.ask(remove).await.unwrap();
    a.until("one version", |s| s.versions.is_none()).await;
    assert_eq!(gets(&a, "sa", 1).await, ["last words"]);
    b.until("removed", |s| {
        s.problems.iter().any(|p| p.code == "room.removed")
    })
    .await;
}

/// A machine of another Human is shown, but only they can update it.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_updates_their_own_machine() {
    let (mut a, mut b, c) = office().await;
    runs(&mut a, NEW).await;
    runs(&mut b, NEW).await;
    let foreign = |s: &Status, name: &str| {
        let machines = s.versions.iter().flat_map(|v| &v.machines);
        let mut found = machines.filter(|m| m.machine.as_str() == name);
        found.next().and_then(|m| m.human.clone())
    };
    a.until("Bo has to do it", |s| foreign(s, "gamma").is_some())
        .await;
    c.until("it is not theirs", |s| foreign(s, "alpha").is_some())
        .await;
    a.ask(Request::Update {
        machines: Vec::new(),
    })
    .await
    .unwrap();
    a.until("both are updated", |s| {
        let machines = s.versions.iter().flat_map(|v| &v.machines);
        let running = machines.filter(|m| m.update == Some(Update::Running));
        running.count() == 2
    })
    .await;
    let updates = |machine: &Machine| machine.updates.load(Ordering::Relaxed);
    assert_eq!((updates(&a), updates(&b), updates(&c)), (1, 1, 0));
    // Theirs is asked for, and only this one.
    c.ask(Request::Update {
        machines: Vec::new(),
    })
    .await
    .unwrap();
    assert_eq!((updates(&a), updates(&b), updates(&c)), (1, 1, 1));
}

/// Its own build is newer than anything that can be downloaded.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_that_was_never_released_is_said_to_be_so() {
    let (mut a, mut b) = agents().await;
    b.news = Some(Arc::new(|| {
        Ok(Release {
            version: OLD.into(),
            notes: String::new(),
        })
    }));
    b.timing.look = Duration::from_millis(50);
    runs(&mut b, OLD).await;
    runs(&mut a, NEW).await;
    differ(&b).await;
    b.ask(Request::Update {
        machines: Vec::new(),
    })
    .await
    .unwrap();
    let ended = Request::UpdateEnded { failure: None };
    b.ask(ended).await.unwrap();
    for machine in [&a, &b] {
        let is_said = |s: &Status| {
            let machines = s.versions.iter().flat_map(|v| &v.machines);
            let mut failures = machines.filter_map(|m| match &m.update {
                Some(Update::Failed(failure)) => Some(&*failure.code),
                _ => None,
            });
            failures.any(|code| code == "versions.not_released")
        };
        machine.until("it cannot follow", is_said).await;
    }
}

/// The Human started both by hand, at the same time.
#[tokio::test(flavor = "multi_thread")]
async fn two_machines_updated_at_once_lose_nothing() {
    let (mut a, mut b) = agents().await;
    say(&a, "two@beta", "one").await;
    say(&b, "one@alpha", "two").await;
    tokio::join!(runs(&mut a, NEW), runs(&mut b, NEW));
    say(&a, "two@beta", "three").await;
    say(&b, "one@alpha", "four").await;
    assert_eq!(gets(&b, "sb", 2).await, ["one", "three"]);
    assert_eq!(gets(&a, "sa", 2).await, ["two", "four"]);
    a.until("nothing to say", |s| {
        all_online(2)(s) && s.versions.is_none()
    })
    .await;
}
