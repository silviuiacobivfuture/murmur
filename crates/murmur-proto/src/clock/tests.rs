#![allow(clippy::unwrap_used)]
use super::*;

fn run(command: &str, commit: &str, at: u64, passed: bool) -> CheckRun {
    CheckRun {
        command: command.into(),
        commit: commit.into(),
        passed,
        at,
        by: None,
        seen: false,
    }
}

#[test]
fn a_check_stays_valid_only_for_the_same_commit() {
    let runs = [
        run("test", "abcdef1234", 1, true),
        run("test", "ffffff1234", 2, false),
        run("lint", "abcdef1234", 3, false),
    ];
    let valid = |command, commit| still_valid(runs.iter(), command, commit).map(|run| run.at);
    assert_eq!(valid("test", "abcdef1"), Some(1));
    assert_eq!(valid(" test ", "ABCDEF1234"), Some(1));
    for (command, commit) in [
        ("test", "ffffff1234"),
        ("lint", "abcdef1234"),
        ("test", "1234567"),
        ("test", "abc"),
        ("test", ""),
    ] {
        assert_eq!(valid(command, commit), None, "{command} {commit}");
    }
    // It failed later on the same commit, so it is no proof any more.
    let again = [
        run("test", "abcdef1", 1, true),
        run("test", "abcdef1", 2, false),
    ];
    assert_eq!(still_valid(again.iter(), "test", "abcdef1"), None);
}

#[test]
fn only_a_commit_is_a_commit() {
    for (text, expected) in [
        ("abcdef1", true),
        ("abcdef", false),
        ("main-branch", false),
        ("", false),
    ] {
        assert_eq!(is_commit(text), expected, "{text}");
    }
}

#[test]
fn the_largest_loss_is_never_the_work() {
    let spent = Spent {
        waiting: 2 * HOUR,
        work: 9 * HOUR,
        review: HOUR,
        ..Spent::default()
    };
    let time = FlowTime::of([spent, Spent::default()].into_iter()).unwrap();
    let loss = time.loss.unwrap();
    assert_eq!(
        (time.tasks, loss.on, loss.percent),
        (1, SpentOn::Waiting, 16)
    );
    assert_eq!(FlowTime::of([Spent::default()].into_iter()), None);
}

#[test]
fn a_task_is_nearly_late_when_the_rest_does_not_fit() {
    let time = TaskTime {
        due: Some(10 * HOUR),
        expect: Some(6 * HOUR),
        now: Some((SpentOn::Work, 0)),
        ..TaskTime::default()
    };
    // 6 hours of work are left, and 10 hours of time.
    assert!(!time.is_nearly_late(0));
    // Nothing is left of the work, but only 2 hours of time.
    assert!(time.is_nearly_late(9 * HOUR));
    assert!(time.is_over(7 * HOUR) && !time.is_over(5 * HOUR));
    assert!(time.is_late(10 * HOUR) && !time.is_nearly_late(10 * HOUR));
}

#[test]
fn days_are_the_same_in_both_directions() {
    for (day, end) in [
        ("1970-01-01", DAY - 1),
        ("2027-01-05", 1_799_193_599_999),
        ("2028-02-29", 1_835_481_599_999),
    ] {
        assert_eq!(day_end(day), Some(end), "{day}");
        assert_eq!(day_of(end), day);
        assert_eq!(day_of(end + 1 - DAY), day);
    }
    assert_eq!(day_end("2027-1-5"), day_end("2027-01-05"));
    for wrong in [
        "2027-02-29",
        "2027-13-01",
        "2027-00-10",
        "tomorrow",
        "",
        "+2027-01-01",
    ] {
        assert_eq!(day_end(wrong), None, "{wrong}");
    }
}

#[test]
fn lengths_are_readable() {
    for (millis, words) in [
        (30_000, "less than a minute"),
        (80 * MINUTE, "1 h 20 min"),
        (2 * HOUR, "2 h"),
        (25 * HOUR, "1 day 1 h"),
        (3 * DAY, "3 days"),
    ] {
        assert_eq!(long(millis), words);
    }
}

#[test]
fn a_length_is_typed_as_people_write_it() {
    for (typed, length) in [
        ("90m", Some(90 * MINUTE)),
        (" 2h ", Some(2 * HOUR)),
        ("1 d", Some(DAY)),
        ("0m", None),
        ("61d", None),
        ("2", None),
        ("h", None),
        ("-1h", None),
        ("", None),
    ] {
        assert_eq!(length_of(typed), length, "{typed}");
    }
    for typed in ["90m", "2h", "1d", "5d"] {
        assert_eq!(length_of(typed).map(length_typed).as_deref(), Some(typed));
    }
}
