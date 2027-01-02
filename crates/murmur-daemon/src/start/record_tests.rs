#![allow(clippy::unwrap_used)]

use super::*;

const START: u64 = 1_000 * DAY;

/// Looks once a minute for so long.
fn run(book: &mut Book, from: u64, minutes: u64, is_online: bool) -> u64 {
    for minute in 0..=minutes {
        book.look(from + minute * MINUTE, is_online);
    }
    from + minutes * MINUTE
}

#[test]
fn time_without_murmur_or_network_is_no_time_online() {
    let mut book = Book::default();
    let now = run(&mut book, START, 60, true);
    // Asleep for two hours, and then without a network.
    let now = run(&mut book, now + 120 * MINUTE, 30, false);
    let record = book.record(now);
    assert_eq!((record.month.known, record.month.online), (210, 60));
    assert_eq!((record.month.longest, record.run), (60, 0));
    assert!(record.is_sound());
}

/// An update of murmur takes some seconds.
#[test]
fn a_short_restart_counts_but_ends_no_run() {
    let mut book = Book::default();
    book.start(START);
    let now = run(&mut book, START, 60, true);
    book.start(now + MINUTE);
    let now = run(&mut book, now + MINUTE, 60, true);
    let record = book.record(now);
    assert_eq!((record.month.restarts, record.run), (1, 121));
}

#[test]
fn old_days_end_and_the_week_is_a_part_of_the_month() {
    let mut book = Book::default();
    let mut now = START;
    for _ in 0..40 {
        book.lose(now);
        now = run(&mut book, now, 24 * 60, true);
    }
    let record = book.record(now);
    assert!(record.is_sound(), "{record:?}");
    assert!(record.month.known <= MONTH_MINUTES && record.month.known > 28 * 24 * 60);
    assert!(record.week.known < record.month.known);
    assert!((29..=30).contains(&record.month.lost));
}

#[test]
fn a_clock_that_jumps_makes_no_numbers_that_cannot_be() {
    let mut book = Book::default();
    let now = run(&mut book, START, 24 * 60, true);
    let good = book.record(now);
    // A year ahead, and back again.
    let ahead = run(&mut book, now + 365 * DAY, 60, true);
    assert!(book.record(ahead).is_sound());
    assert!(book.record(ahead).month.known < 120);
    let back = run(&mut book, now + MINUTE, 60, true);
    let record = book.record(back);
    assert!(record.is_sound(), "{record:?}");
    assert!(record.month.online >= good.month.online);
    // Far back, before anything was counted.
    let early = run(&mut book, 5 * DAY, 60, true);
    assert!(book.record(early).is_sound());
    assert!(book.days.len() <= KEPT);
}

#[test]
fn what_is_from_the_future_does_not_hide_the_starts_of_this_machine() {
    let hour = Duration::from_secs(3600);
    let ahead = now() + 365 * DAY;
    assert!(ages(&[ahead, ahead], &[], hour).is_empty());
    let own = [tokio::time::Instant::now()];
    assert_eq!(ages(&[ahead], &own, hour).len(), 1);
    assert_eq!(ages(&[now() - 1, now() - 2], &own, hour).len(), 2);
    assert!(ages(&[now() - 2 * 60 * MINUTE], &[], hour).is_empty());
}
