#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::World;
use murmur_proto::{Limits, Reply, Request, Storage};

#[tokio::test]
async fn storage_limits_are_shown_and_changed_one_at_a_time() {
    let limits = Limits {
        messages: Some(1000),
        clips: Some(1000),
        bytes: Some(1 << 30),
    };
    let reply = move |request: &Request| match request {
        Request::Storage => Reply::Storage(Storage {
            received: 2_000_000_000,
            files: murmur_proto::FileLimits::default(),
            kept: 12,
            bytes: 34_000,
            disk_free: 5_000_000_000,
            disk_total: 9_000_000_000,
            limits,
        }),
        _ => Reply::Done,
    };
    let mut world = World::new();
    assert_eq!(world.run(&["storage"], reply).await, 0);
    let shown = world.out.text();
    assert!(shown.contains("12 messages and clips, 34.0 kB"), "{shown}");

    let set = |limits| Request::SetLimits { limits };
    let mut world = World::new();
    let more = ["storage", "keep", "--messages", "all"];
    assert_eq!(world.run(&more, reply).await, 0, "{}", world.err.text());
    let expected = set(Limits {
        messages: None,
        ..limits
    });
    assert!(world.changes().contains(&expected));

    // Keeping less deletes history, so it needs a confirmation.
    let less = ["storage", "keep", "--clips", "5"];
    let mut world = World::new();
    assert_ne!(world.run(&less, reply).await, 0);
    let changed = |r: &Request| matches!(r, Request::SetLimits { .. });
    assert!(!world.changes().iter().any(changed));
    let mut world = World::new();
    let line = [&less[..], &["--yes"]].concat();
    assert_eq!(world.run(&line, reply).await, 0, "{}", world.err.text());
    let expected = set(Limits {
        clips: Some(5),
        ..limits
    });
    assert!(world.changes().contains(&expected));

    // Only what changes is asked for.
    let files = |space, automatic| Request::SetFileLimits {
        limits: murmur_proto::FileLimits { space, automatic },
    };
    let mut world = World::new();
    let line = ["storage", "keep", "--files", "12.5GB", "--largest", "0"];
    assert_eq!(world.run(&line, reply).await, 0, "{}", world.err.text());
    assert!(world.changes().contains(&files(12_500_000_000, 0)));
    assert!(!world.changes().iter().any(changed));
    assert!(world.out.text().contains("only when you ask"));
    let less = ["storage", "keep", "--files", "1 GB"];
    let mut world = World::new();
    assert_ne!(world.run(&less, reply).await, 0);
    let mut world = World::new();
    let line = [&less[..], &["--yes"]].concat();
    assert_eq!(world.run(&line, reply).await, 0, "{}", world.err.text());
    assert!(
        world
            .changes()
            .contains(&files(1_000_000_000, 1_000_000_000))
    );
    for wrong in ["5", "x", "1.GB", "-1GB", "99999999999TB", "1EB"] {
        let line = ["storage", "keep", "--files", wrong];
        assert_eq!(World::new().run(&line, reply).await, 2, "{wrong}");
    }
    for wrong in [
        &["storage", "keep"][..],
        &["storage", "keep", "--clips", "0"],
    ] {
        assert_eq!(World::new().run(wrong, reply).await, 2);
    }
}
