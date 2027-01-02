//! A password that the Human forgot, and the new one that counts after a day.

use std::time::Duration;

use murmur_daemon::Timing;
use murmur_proto::*;

use super::own::{NEW, accepts, info, label, login, secret, together};
use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_password_waits_and_any_machine_stops_it() {
    let addresses = Addresses::default();
    let timing = Timing {
        forgotten: Duration::from_secs(6),
        ..Timing::default()
    };
    let a = Machine::start_timed(&addresses, timing).await;
    let b = Machine::start_timed(&addresses, timing).await;
    a.create("alpha").await;
    let LoginReply::Found { humans, .. } = login(&b, LoginAsk::Find).await else {
        panic!("nothing found");
    };
    b.join_at(humans[0].address, "beta", PASSWORD)
        .await
        .unwrap();
    together(&[&a, &b]).await;
    let forgot = |new: &str| LoginAsk::Forgot { new: secret(new) };
    login(&a, forgot(NEW)).await;
    let waits = |status: &Status| !status.login.as_ref().unwrap().forgotten.is_empty();
    let told = b.until("it is told", waits).await.login.unwrap();
    assert_eq!(told.forgotten[0].machine, label("alpha"));
    assert!(accepts(&a, NEW).await.is_err());
    login(&b, LoginAsk::Stop).await;
    a.until("it is over", |status| !waits(status)).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(accepts(&a, NEW).await.is_err());
    tokio::time::sleep(Duration::from_secs(5)).await;
    accepts(&a, PASSWORD).await.unwrap();
    // Nobody stops the next one.
    login(&a, forgot(NEW)).await;
    b.until("it is told", waits).await;
    for machine in [&a, &b] {
        machine
            .until("its time is over", |status| !waits(status))
            .await;
        accepts(machine, NEW).await.unwrap();
        assert!(!info(machine).await.is_behind);
    }
}

/// Each machine waits its own day. That the day of another one is over stops nothing here,
/// and makes nothing count here.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_password_counts_later_where_it_was_heard_later() {
    let addresses = Addresses::default();
    let after = |seconds| Timing {
        forgotten: Duration::from_secs(seconds),
        ..Timing::default()
    };
    let a = Machine::start_timed(&addresses, after(2)).await;
    let b = Machine::start_timed(&addresses, after(12)).await;
    a.create("alpha").await;
    let LoginReply::Found { humans, .. } = login(&b, LoginAsk::Find).await else {
        panic!("nothing found");
    };
    b.join_at(humans[0].address, "beta", PASSWORD)
        .await
        .unwrap();
    together(&[&a, &b]).await;
    let waits = |status: &Status| !status.login.as_ref().unwrap().forgotten.is_empty();
    login(&a, LoginAsk::Forgot { new: secret(NEW) }).await;
    b.until("it is told", waits).await;
    a.until("its time is over", |status| !waits(status)).await;
    accepts(&a, NEW).await.unwrap();
    // Long enough for beta to hear of it.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!info(&b).await.forgotten.is_empty(), "it waits no more");
    assert!(accepts(&b, NEW).await.is_err());
    b.until("its time is over", |status| !waits(status)).await;
    accepts(&b, NEW).await.unwrap();
    // It does not begin again on alpha, which heard it from beta all the time.
    assert!(info(&a).await.forgotten.is_empty());
    assert!(!info(&b).await.is_behind);
}
