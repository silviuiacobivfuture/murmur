//! Coming in although connections break, and waiting for the room.

use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

/// Time is simulated here, so nothing really waits.
#[tokio::test(start_paused = true)]
async fn joining_waits_as_long_as_something_arrives() {
    let arrived = Arc::new(AtomicU64::new(0));
    let sender = watch::Sender::new(0);
    let changes = sender.subscribe();
    let count = arrived.clone();
    tokio::spawn(async move {
        for _ in 0..10 {
            tokio::time::sleep(STALLED * 3 / 4).await;
            count.fetch_add(1, Ordering::Relaxed);
            sender.send_modify(|n| *n += 1);
        }
        std::future::pending::<()>().await;
    });
    let started = Instant::now();
    let look = || match arrived.load(Ordering::Relaxed) {
        10 => Ok(Arrival::Complete),
        n => Ok(Arrival::Partial(n)),
    };
    assert_eq!(arrival(changes, look).await, Ok(()));
    assert!(started.elapsed() > STALLED * 7);
}

#[tokio::test(start_paused = true)]
async fn joining_gives_up_when_nothing_more_arrives() {
    let sender = watch::Sender::new(0);
    let changes = sender.subscribe();
    tokio::spawn(async move {
        // Other changes are no progress.
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            sender.send_modify(|n| *n += 1);
        }
    });
    let started = Instant::now();
    let stuck = arrival(changes, || Ok(Arrival::Partial(3))).await;
    assert_eq!(stuck, Err(DaemonError::JoinIncomplete));
    assert!(started.elapsed() < STALLED * 2);
}

#[tokio::test(start_paused = true)]
async fn a_broken_connection_is_tried_once_more_and_a_refusal_is_not() {
    let lost = || Err(NetError::Lost("closed".into()).into());
    let gone = || Err(InvitationError::Gone.into());
    let unreachable = Err(NetError::Unreachable.into());
    let cases = [
        (vec![Ok(1)], Ok(1), 1),
        (vec![lost(), Ok(1)], Ok(1), 2),
        (vec![lost(), gone()], gone(), 2),
        (vec![gone(), Ok(1)], gone(), 1),
        (vec![lost(), lost(), Ok(1)], unreachable, 2),
    ];
    for (answers, expected, tries) in cases {
        let mut tried = 0;
        let knock = || {
            let answer = answers[tried].clone();
            tried += 1;
            async move { answer }
        };
        assert_eq!(persist(knock).await, expected, "{answers:?}");
        assert_eq!(tried, tries, "{answers:?}");
    }
}
