//! What is written is there, in order, within its limits, and nobody else can read it.

#![allow(clippy::unwrap_used)]

use std::{fs, io::Write};

use murmur_log::{Limits, Log, Wanted};
use murmur_proto::{LogLevel, LogPart, LogRecord};

fn record(at: u64, text: &str) -> LogRecord {
    LogRecord {
        number: 0,
        at,
        level: LogLevel::Info,
        part: LogPart::Files,
        code: String::new(),
        text: text.into(),
        why: String::new(),
        fix: String::new(),
        about: String::new(),
        room: None,
        peer: None,
        times: 1,
    }
}

fn all() -> Wanted {
    Wanted {
        limit: usize::MAX,
        ..Wanted::default()
    }
}

fn texts(log: &Log, wanted: &Wanted) -> Vec<String> {
    let found = log.read(wanted).unwrap();
    found.into_iter().map(|one| one.text).collect()
}

#[test]
fn records_keep_their_order_and_numbers_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    for text in ["one", "two"] {
        let log = Log::open(folder.path(), Limits::default()).unwrap();
        log.write(record(1, text));
        assert!(texts(&log, &all()).contains(&text.to_owned()));
    }
    let log = Log::open(folder.path(), Limits::default()).unwrap();
    let found = log.read(&all()).unwrap();
    let numbers: Vec<_> = found.iter().map(|one| one.number).collect();
    assert_eq!(numbers[1], numbers[0] + 1);
}

#[test]
fn the_same_again_is_one_record_that_counts() {
    let folder = tempfile::tempdir().unwrap();
    let log = Log::open(folder.path(), Limits::default()).unwrap();
    for at in 0..40 {
        log.write(record(at, "the disk is full"));
    }
    log.write(record(41, "something else"));
    log.write(record(60_000, "something else"));
    let found = log.read(&all()).unwrap();
    let counts: Vec<_> = found.iter().map(|one| one.times).collect();
    assert_eq!(counts, [40, 1, 1]);
}

#[test]
fn only_what_is_wanted_is_found_and_the_newest_first_of_all() {
    let folder = tempfile::tempdir().unwrap();
    let log = Log::open(folder.path(), Limits::default()).unwrap();
    for (at, text) in ["a", "b", "c", "d"].into_iter().enumerate() {
        log.write(record(at as u64 * 10, text));
    }
    let bad = LogRecord {
        level: LogLevel::Error,
        part: LogPart::Nets,
        code: "net.Lost".into(),
        ..record(50, "e")
    };
    log.write(bad);
    let limit = |limit| Wanted { limit, ..all() };
    assert_eq!(texts(&log, &limit(2)), ["d", "e"]);
    let some = |change: &dyn Fn(&mut Wanted)| {
        let mut wanted = all();
        change(&mut wanted);
        texts(&log, &wanted)
    };
    assert_eq!(some(&|w| w.level = Some(LogLevel::Warning)), ["e"]);
    assert_eq!(some(&|w| w.parts = vec![LogPart::Nets]), ["e"]);
    assert_eq!(some(&|w| w.text = "NET.lost".into()), ["e"]);
    assert_eq!(some(&|w| w.since = 20), ["c", "d", "e"]);
    let last = log.read(&limit(2)).unwrap()[0].number;
    assert_eq!(some(&|w| w.after = last), ["e"]);
    assert_eq!(some(&|w| w.critical = true), ["e"]);
}

#[test]
fn it_stays_within_its_limits_and_keeps_the_newest() {
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits {
        file_bytes: 1000,
        files: 3,
        age: u64::MAX / 2,
    };
    let log = Log::open(folder.path(), limits).unwrap();
    for at in 0..500 {
        log.write(record(at, &format!("record {at}")));
    }
    assert_eq!(texts(&log, &all()).last().unwrap(), "record 499");
    let sizes = fs::read_dir(folder.path()).unwrap();
    let sizes: Vec<_> = sizes
        .map(|it| it.unwrap().metadata().unwrap().len())
        .collect();
    assert!(
        sizes.len() <= 4 && sizes.iter().all(|size| *size <= 1000),
        "{sizes:?}"
    );
}

#[test]
fn old_files_go_even_if_there_is_room() {
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits {
        file_bytes: 300,
        files: 100,
        age: 1000,
    };
    let log = Log::open(folder.path(), limits).unwrap();
    for at in 0..20 {
        log.write(record(at, &format!("old {at}")));
    }
    for at in 0..20 {
        log.write(record(90_000 + at, &format!("new {at}")));
    }
    let found = texts(&log, &all());
    // The last old ones can share a file with new ones.
    let old = found.iter().filter(|text| text.starts_with("old")).count();
    assert!(
        old < 3 && found.ends_with(&["new 19".to_owned()]),
        "{found:?}"
    );
}

#[test]
fn a_cut_line_spoils_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let log = Log::open(folder.path(), Limits::default()).unwrap();
    log.write(record(1, "before"));
    log.read(&all()).unwrap();
    drop(log);
    let path = folder.path().join("log.jsonl");
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(b"{\"number\":2,\"at\":5,\"le").unwrap();
    let log = Log::open(folder.path(), Limits::default()).unwrap();
    log.write(record(9, "after"));
    assert_eq!(texts(&log, &all()), ["before", "after"]);
}

#[cfg(unix)]
#[test]
fn nobody_else_can_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let _log = Log::open(folder.path(), Limits::default()).unwrap();
    let file = fs::metadata(folder.path().join("log.jsonl")).unwrap();
    assert_eq!(file.permissions().mode() & 0o777, 0o600);
}

#[test]
fn records_of_another_machine_keep_their_numbers_and_come_once() {
    let folder = tempfile::tempdir().unwrap();
    let log = Log::open_copy(folder.path(), Limits::default()).unwrap();
    let from = |number| LogRecord {
        number,
        ..record(number, "the same words")
    };
    let start = 70;
    for number in [start, start + 5, start, start + 5, start + 6] {
        log.write(from(number));
    }
    let found = log.read(&all()).unwrap();
    let numbers: Vec<_> = found.iter().map(|one| one.number).collect();
    assert_eq!(numbers, [start, start + 5, start + 6]);
}
