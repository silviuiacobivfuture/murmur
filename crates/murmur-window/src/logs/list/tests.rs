use murmur_proto::{LogLevel, LogPart};

use super::*;

fn record(number: u64, at: u64) -> LogRecord {
    LogRecord {
        number,
        at,
        level: LogLevel::Info,
        part: LogPart::Files,
        code: String::new(),
        text: format!("event {number}"),
        why: String::new(),
        fix: String::new(),
        about: String::new(),
        room: None,
        peer: None,
        times: 1,
    }
}

fn log(machine: &str, records: Vec<LogRecord>, ahead: i64) -> MachineLog {
    MachineLog {
        machine: machine.parse().unwrap(),
        records,
        ahead,
        why: None,
    }
}

fn away(machine: &str) -> MachineLog {
    let why = Failure {
        code: "net.unreachable".into(),
        message: "m".into(),
        why: "w".into(),
        fix: "f".into(),
    };
    MachineLog {
        why: Some(why),
        ..log(machine, Vec::new(), 0)
    }
}

fn names(list: &List) -> Vec<String> {
    let all = list.shown().iter();
    all.map(|one| format!("{} {}", one.machine, one.record.number))
        .collect()
}

#[test]
fn nothing_is_shown_from_before_what_is_still_missing() {
    let page = |from: u64| (from..from + 100).map(|at| record(at, at * 10)).collect();
    let mut list = List::default();
    // The clock of laptop is five seconds ahead.
    let laptop = || log("laptop", vec![record(1, 5_505)], 5_000);
    list.take(vec![log("desk", page(101), 0), laptop()], None);
    assert!(!list.is_end);
    assert_eq!((list.horizon, list.shown().len()), (1_010, 100));
    assert!(!names(&list).contains(&"laptop 1".into()));

    let until = list.horizon;
    let all: Vec<_> = (1..=101).map(|at| record(at, at * 10)).collect();
    list.take(
        vec![log("desk", all[1..].to_vec(), 0), laptop()],
        Some(until),
    );
    assert_eq!(list.horizon, 20);
    list.take(vec![log("desk", all[..2].to_vec(), 0), laptop()], Some(20));
    assert!(list.is_end);
    let found = names(&list);
    assert_eq!(found.len(), 201, "each of them once");
    let place = found.iter().position(|one| one == "laptop 1").unwrap();
    assert_eq!(
        found[place - 1..=place + 1],
        ["desk 51", "laptop 1", "desk 50"]
    );
}

#[test]
fn more_than_a_page_in_one_moment_has_an_end() {
    let mut list = List::default();
    let same = |from: u64| {
        (from..from + 100)
            .map(|number| record(number, 50))
            .collect()
    };
    list.take(vec![log("desk", same(101), 0)], None);
    assert_eq!(list.horizon, 50);
    list.take(vec![log("desk", same(101), 0)], Some(50));
    assert_eq!(list.horizon, 49);
}

#[test]
fn new_ones_wait_while_somebody_reads() {
    let mut list = List::default();
    list.take(vec![log("desk", vec![record(1, 10)], 0)], None);
    let more = LogRecord {
        times: 3,
        ..record(1, 10)
    };
    let news = || vec![log("desk", vec![more.clone(), record(2, 20)], 0)];
    assert_eq!(list.follow(news(), true), News::Taken);
    assert_eq!((names(&list), list.held()), (vec!["desk 1".into()], 1));
    assert_eq!(list.shown()[0].record.times, 3, "it counts at its place");
    list.show_held();
    assert_eq!((names(&list).len(), list.held()), (2, 0));
    assert_eq!(
        list.follow(vec![log("desk", vec![record(3, 30)], 0)], false),
        News::Taken
    );
    assert_eq!(names(&list)[0], "desk 3");
}

#[test]
fn a_gap_is_never_hidden() {
    let many = || {
        let all = (500..600).map(|number| record(number, number)).collect();
        // Each answer names every machine, also one that is still away.
        vec![log("desk", all, 0), away("laptop")]
    };
    let mut list = List::default();
    list.take(
        vec![log("desk", vec![record(1, 10)], 0), away("laptop")],
        None,
    );
    assert_eq!(list.follow(many(), false), News::Again);
    assert_eq!(list.follow(many(), true), News::Taken);
    assert!(list.is_behind);
    assert_eq!(
        names(&list),
        ["desk 1"],
        "a part without its beginning is not shown"
    );
    let back = vec![log("desk", Vec::new(), 0), log("laptop", Vec::new(), 0)];
    assert_eq!(list.follow(back, false), News::Again);
}
