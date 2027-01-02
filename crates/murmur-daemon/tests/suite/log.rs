//! murmur's own log: what it has, and what it must never have.

use std::{fs, time::Duration};

use murmur_proto::*;
use tokio::time::{Instant, sleep};

use crate::common::*;

/// What is copied and written in this test, and the password of the room.
const COPIED: &str = "planted-copied-words";

fn records(machine: &Machine) -> Vec<LogRecord> {
    let text = fs::read_to_string(machine.folder.path().join("data/log/log.jsonl")).unwrap();
    let lines = text.lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn of(records: &[LogRecord], part: LogPart) -> Vec<&LogRecord> {
    records.iter().filter(|one| one.part == part).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn both_machines_log_a_file_and_no_secret() {
    let (mut a, mut b) = pair().await;
    let path = a.folder.path().join("plan.txt");
    fs::write(&path, "planted-words-of-a-file").unwrap();
    let files = vec![path];
    a.ask(Request::CopyFiles { files }).await.unwrap();
    a.ask(Request::CopyText {
        text: COPIED.into(),
    })
    .await
    .unwrap();

    // It is written a moment after it happened.
    let until = Instant::now() + PATIENCE;
    while of(&records(&b), LogPart::Files)
        .iter()
        .all(|one| !one.text.contains("arrived"))
    {
        assert!(Instant::now() < until, "{:#?}", records(&b));
        sleep(Duration::from_millis(50)).await;
    }
    a.stop().await;
    b.stop().await;

    let (at_a, at_b) = (records(&a), records(&b));
    let sent = *of(&at_a, LogPart::Files).last().unwrap();
    let arrived = *of(&at_b, LogPart::Files).last().unwrap();
    assert!(
        sent.text.starts_with("plan.txt was sent: 23 bytes in "),
        "{sent:?}"
    );
    assert!(
        arrived.text.starts_with("plan.txt arrived: 23 bytes in "),
        "{arrived:?}"
    );
    assert_eq!(sent.about, arrived.about);
    assert_eq!(sent.peer.as_ref().map(|it| it.as_str()), Some("beta"));
    assert!(sent.room.is_some());

    for log in [&at_a, &at_b] {
        let texts: Vec<_> = of(log, LogPart::Murmur)
            .iter()
            .map(|one| &one.text)
            .collect();
        assert!(texts[0].starts_with("murmur ") && texts[0].ends_with(" started"));
        assert_eq!(texts.last().unwrap().as_str(), "murmur stopped");
        assert!(!of(log, LogPart::Connections).is_empty());
        assert!(log.iter().map(|one| one.number).is_sorted());
        let all = serde_json::to_string(log).unwrap();
        for secret in ["planted-", PASSWORD] {
            assert!(!all.contains(secret), "{secret} is in the log: {all}");
        }
    }
}
