//! What a machine stores, and its limits.

use crate::common::pair;
use murmur_proto::{Limits, Reply, Request, Secret, Storage};

#[tokio::test(flavor = "multi_thread")]
async fn limits_are_kept_per_machine_and_only_the_user_changes_them() {
    let (mut a, b) = pair().await;
    let limits = Limits {
        messages: Some(5),
        clips: None,
        bytes: Some(1_000_000),
    };
    a.ask(Request::SetLimits { limits }).await.unwrap();
    a.stop().await;
    a.resume().await;
    let used = |reply| match reply {
        Reply::Storage(used) => used,
        other => panic!("{other:?}"),
    };
    let here: Storage = used(a.ask(Request::Storage).await.unwrap());
    assert_eq!(here.limits, limits);
    assert!(here.disk_total >= here.disk_free && here.disk_total > 0);
    let there = used(b.ask(Request::Storage).await.unwrap());
    assert_eq!(there.limits.messages, Some(1000));

    let new = Some(Secret("2468".into()));
    let pin = Request::SetPin { current: None, new };
    a.ask(pin).await.unwrap();
    let code = a.code(Request::SetLimits { limits }).await;
    assert_eq!(code, "control.locked");
}
