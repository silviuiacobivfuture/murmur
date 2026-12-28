//! What a machine stores, and its limits.

use crate::common::{PATIENCE, pair};
use murmur_proto::{FileLimits, Limits, Reply, Request, Secret, Storage};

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
    let pin = Request::SetPin {
        current: None,
        new,
        password: crate::common::password(),
    };
    a.ask(pin).await.unwrap();
    let code = a.code(Request::SetLimits { limits }).await;
    assert_eq!(code, "control.locked");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limits_for_files_are_kept_and_need_the_pin() {
    let (mut a, b) = pair().await;
    let used = |reply| match reply {
        Reply::Storage(used) => used,
        other => panic!("{other:?}"),
    };
    let limits = FileLimits {
        space: 5_000_000,
        automatic: 1000,
    };
    b.ask(Request::SetFileLimits { limits }).await.unwrap();
    assert_eq!(
        used(a.ask(Request::Storage).await.unwrap()).files,
        FileLimits::default()
    );
    let files: Vec<_> = [900, 1100]
        .into_iter()
        .map(|size| {
            let path = a.folder.path().join(format!("{size}.bin"));
            std::fs::write(&path, vec![7; size]).unwrap();
            path
        })
        .collect();
    a.ask(Request::CopyFiles { files }).await.unwrap();
    // The small one comes by itself, the other one only when asked for.
    let received = async || used(b.ask(Request::Storage).await.unwrap()).received;
    let started = std::time::Instant::now();
    while received().await < 900 {
        assert!(started.elapsed() < PATIENCE, "the small file did not come");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(received().await < 1100);

    a.ask(Request::SetFileLimits { limits }).await.unwrap();
    a.stop().await;
    a.resume().await;
    assert_eq!(used(a.ask(Request::Storage).await.unwrap()).files, limits);
    let new = Some(Secret("2468".into()));
    a.ask(Request::SetPin {
        current: None,
        new,
        password: crate::common::password(),
    })
    .await
    .unwrap();
    let code = a.code(Request::SetFileLimits { limits }).await;
    assert_eq!(code, "control.locked");
}
