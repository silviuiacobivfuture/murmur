//! murmur's own log: what it has, and what it must never have.

use std::{fs, time::Duration};

use murmur_client::ClientError;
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

fn typed() -> Request {
    Request::Login(LoginAsk::In {
        password: Secret(PASSWORD.into()),
        once: true,
    })
}

fn read(machines: &[&str]) -> Request {
    let machines = machines.iter().map(|name| name.parse().unwrap());
    Request::Log(LogAsk::Read {
        machines: machines.collect(),
        wanted: LogWanted {
            parts: vec![LogPart::Murmur],
            limit: 50,
            ..LogWanted::default()
        },
        follow: false,
    })
}

fn refused(answer: Result<Reply, ClientError>) -> String {
    match answer {
        Err(ClientError::Refused(failure)) => failure.code,
        other => panic!("unexpected {other:?}"),
    }
}

async fn logs(machine: &Machine, names: &[&str]) -> Vec<MachineLog> {
    match machine.ask_once(&[&typed(), &read(names)]).await {
        Ok(Reply::Log { machines }) => machines,
        other => panic!("unexpected {other:?}"),
    }
}

/// From every machine of the Human, with the password each time.
#[tokio::test(flavor = "multi_thread")]
async fn the_log_of_all_own_machines_needs_the_password_each_time() {
    let (mut a, mut b) = pair().await;
    // They find each other outside of the room a moment later.
    let until = Instant::now() + PATIENCE;
    while logs(&a, &[]).await.len() < 2 {
        assert!(Instant::now() < until, "the machines never came together");
        sleep(Duration::from_millis(100)).await;
    }
    let found = loop {
        let found = logs(&a, &[]).await;
        if found.iter().all(|one| one.why.is_none()) {
            break found;
        }
        assert!(Instant::now() < until, "{found:#?}");
        sleep(Duration::from_millis(100)).await;
    };
    let names: Vec<_> = found.iter().map(|one| one.machine.as_str()).collect();
    assert_eq!(names, ["alpha", "beta"]);
    for one in &found {
        assert!(one.records[0].text.ends_with(" started"), "{one:#?}");
    }

    let twice = [&typed(), &read(&[]), &read(&[])];
    assert_eq!(refused(a.ask_once(&twice).await), "login.password");
    let unknown = a.ask_once(&[&typed(), &read(&["gamma"])]).await;
    assert_eq!(refused(unknown), "machine.unknown");

    b.stop().await;
    a.until("beta is away", |status| {
        status.machines.iter().any(|one| !one.online)
    })
    .await;
    let found = logs(&a, &["beta"]).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].why.as_ref().unwrap().code, "net.unreachable");
    // It sent this before it was gone.
    let texts: Vec<_> = found[0]
        .records
        .iter()
        .map(|one| one.text.as_str())
        .collect();
    assert!(texts[0].ends_with(" started"), "{texts:?}");
    assert_eq!(texts.last(), Some(&"murmur stopped"), "{texts:?}");

    // What happened while nobody could hear it comes later, and nothing twice.
    a.stop().await;
    b.resume().await;
    a.resume().await;
    let copied = || {
        let others = a.folder.path().join("data/log/others");
        let folder = fs::read_dir(others).unwrap().next().unwrap().unwrap();
        let text = fs::read_to_string(folder.path().join("log.jsonl")).unwrap();
        let lines = text.lines().map(|line| serde_json::from_str(line).unwrap());
        lines.collect::<Vec<LogRecord>>()
    };
    let until = Instant::now() + PATIENCE;
    let starts = |all: &[LogRecord]| all.iter().filter(|one| one.about == "run:started").count();
    while starts(&copied()) < 2 {
        assert!(Instant::now() < until, "{:#?}", copied());
        sleep(Duration::from_millis(100)).await;
    }
    let all = copied();
    assert!(
        all.windows(2).all(|two| two[0].number < two[1].number),
        "{all:#?}"
    );
    assert!(
        all.iter()
            .all(|one| one.level >= LogLevel::Warning || one.about.starts_with("run:"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_says_what_was_offered_and_stays_one_line() {
    let (mut a, _b) = pair().await;
    let used = |found: &str, offered: &[&str], failure| {
        Request::Log(LogAsk::Clipboard(ClipboardUse {
            act: "copy".into(),
            found: found.into(),
            through: "Wayland".into(),
            keys: "pressed Ctrl+C in thunar".into(),
            offered: offered.iter().map(|name| (*name).to_owned()).collect(),
            failure,
            ..ClipboardUse::of("copy")
        }))
    };
    let files = ["text/plain", "x-special/gnome-copied-files"];
    a.ask(used("2 files", &files, None)).await.unwrap();
    a.ask(used("text, 1 character", &files, None))
        .await
        .unwrap();
    let why = Failure {
        code: "clipboard.empty".into(),
        message: "the clipboard is empty".into(),
        why: "nothing has been copied yet".into(),
        fix: "copy something, then try again".into(),
    };
    a.ask(used("", &["bad\nname"], Some(why))).await.unwrap();
    let untold = Failure {
        code: "notify.unavailable".into(),
        message: "system notifications are not available".into(),
        why: "no service".into(),
        fix: "install dunst".into(),
    };
    let silent = ClipboardUse {
        found: "1 file".into(),
        told: "in a box of murmur".into(),
        untold: Some(untold),
        ..ClipboardUse::of("paste")
    };
    let silent = Request::Log(LogAsk::Clipboard(silent));
    a.ask(silent).await.unwrap();
    let warned = |status: &Status| {
        let this = status.machines.iter().find(|one| one.is_this).unwrap();
        let all = this.facts.iter().flat_map(|facts| &facts.warnings);
        all.filter(|one| one.kind == WarningKind::NoNotices).count()
    };
    assert_eq!(warned(&a.status().await), 1);
    a.ask(Request::Log(LogAsk::CanShow)).await.unwrap();
    assert_eq!(warned(&a.status().await), 0);
    a.stop().await;

    let all = records(&a);
    let all = of(&all, LogPart::Clipboard);
    let [good, odd, failed, silent] = all[..] else {
        panic!("{all:#?}");
    };
    assert_eq!(silent.code, "notify.unavailable");
    assert_eq!(good.level, LogLevel::Info);
    assert!(good.text.starts_with("Shared from the clipboard: 2 files"));
    assert_eq!(odd.level, LogLevel::Warning, "the files were not seen");
    assert!(odd.why.contains("offered files"), "{odd:?}");
    assert_eq!(failed.code, "clipboard.empty");
    assert!(failed.text.contains("badname"), "{failed:?}");
}
