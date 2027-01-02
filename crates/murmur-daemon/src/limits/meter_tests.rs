#![allow(clippy::unwrap_used)]
use murmur_proto::LimitOf;

use super::*;

fn limit(kind: LimitKind, most: u32) -> Counting {
    Counting {
        kind,
        most,
        of: LimitOf::Room,
    }
}

fn plan(percent: u32, resets: Option<u64>) -> Vec<PlanWindow> {
    vec![PlanWindow {
        kind: "five_hour".into(),
        percent,
        resets,
    }]
}

const NOBODY: fn(LimitKind) -> Option<u64> = |_| None;

#[test]
fn an_agent_stops_at_its_limit_and_goes_on_once() {
    let limits = [limit(LimitKind::Minutes, 60)];
    let mut meter = Meter {
        worked: 59 * MINUTE,
        ..Meter::default()
    };
    meter.judge(&limits, NOBODY, &[], 100);
    assert!(!meter.is_stopped());
    meter.worked = 61 * MINUTE;
    meter.judge(&limits, NOBODY, &[], 200);
    let held = meter.held(LimitKind::Minutes).unwrap();
    assert_eq!((held.most, held.used, held.since), (60, 61, 200));
    // It is the same stop until somebody does something.
    meter.judge(&limits, NOBODY, &[], 300);
    assert_eq!(meter.held(LimitKind::Minutes).unwrap().since, 200);
    meter.told = Some(200);
    meter.judge(&limits, |_| Some(200), &[], 400);
    assert!(!meter.is_stopped() && meter.is_free);
    assert_eq!(meter.worked, 0);
    // That yes counts for no later stop, even if the clock went back.
    meter.worked = 60 * MINUTE;
    meter.judge(&limits, |_| Some(200), &[], 50);
    assert_eq!(meter.held(LimitKind::Minutes).unwrap().since, 201);
    meter.judge(&limits, |_| Some(200), &[], 60);
    assert!(meter.is_stopped() && !meter.is_free);
}

#[test]
fn a_word_of_the_human_starts_the_count_again_but_not_claudes_window() {
    let limits = [limit(LimitKind::Starts, 2), limit(LimitKind::FiveHour, 80)];
    let mut meter = Meter {
        starts: 2,
        ..Meter::default()
    };
    meter.judge(&limits, NOBODY, &plan(85, Some(900)), 10);
    assert_eq!(meter.held.len(), 2);
    meter.word();
    assert_eq!(meter.starts, 0);
    assert!(meter.held(LimitKind::Starts).is_none());
    assert!(meter.held(LimitKind::FiveHour).is_some());
}

#[test]
fn a_window_that_nobody_knows_stops_nobody() {
    let limits = [limit(LimitKind::FiveHour, 80)];
    let mut meter = Meter::default();
    for known in [vec![], plan(99, Some(5))] {
        meter.judge(&limits, NOBODY, &known, 10);
        assert!(!meter.is_stopped());
        assert_eq!(meter.five_hour, None);
    }
}

#[test]
fn going_on_over_a_window_counts_until_it_ends() {
    let limits = [limit(LimitKind::FiveHour, 80)];
    let mut meter = Meter::default();
    meter.judge(&limits, NOBODY, &plan(80, Some(900)), 10);
    assert_eq!(meter.held(LimitKind::FiveHour).unwrap().until, Some(900));
    let yes = |_| Some(10);
    for now in [20, 800] {
        meter.judge(&limits, yes, &plan(95, Some(900)), now);
        assert!(!meter.is_stopped(), "{now}");
    }
    // The next window is another one.
    meter.judge(&limits, yes, &plan(81, Some(2_000)), 950);
    assert!(meter.is_stopped());
}

#[test]
fn an_agent_goes_on_when_the_limit_is_taken_away_or_grows() {
    for limits in [vec![], vec![limit(LimitKind::Starts, 9)]] {
        let mut meter = Meter {
            starts: 3,
            ..Meter::default()
        };
        meter.judge(&[limit(LimitKind::Starts, 3)], NOBODY, &[], 1);
        assert!(meter.is_stopped());
        meter.judge(&limits, NOBODY, &[], 2);
        assert!(!meter.is_stopped());
        // It was not told that it stops, so it need not hear that it goes on.
        assert!(!meter.is_free);
    }
}

#[test]
fn a_computer_that_slept_did_not_work() {
    let mut ticks = HashMap::new();
    let longest = Duration::from_secs(60);
    assert_eq!(worked(&mut ticks, "s", true, longest), Duration::ZERO);
    let Some(before) = Instant::now().checked_sub(Duration::from_secs(4_000)) else {
        return;
    };
    ticks.insert("s".into(), before);
    assert_eq!(worked(&mut ticks, "s", true, longest), longest);
    // What is left of a turn counts when it ends, and then nothing more.
    assert!(worked(&mut ticks, "s", false, longest) < PIECE);
    assert!(ticks.is_empty());
    assert_eq!(worked(&mut ticks, "s", false, longest), Duration::ZERO);
}
