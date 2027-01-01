//! Long lists of what an agent did: what is read never moves, and drawing is quick.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use murmur_proto::{At, WorkAsk};
use support::{
    reading::{add, asked, kept, opened, text, top, with},
    work::used,
};

#[test]
fn new_entries_do_not_move_what_is_read() {
    let mut stage = opened(with((0..60).map(text).collect()));
    assert!(stage.shows("Answer number 59."));
    stage.scroll(-600.0);
    let read = "Answer number 48.";
    let before = top(&stage, read);
    add(&stage, vec![text(60), text(61)]);
    stage.wait_for("2 new below");
    stage.settle();
    assert_eq!(top(&stage, read), before);
    stage.click("2 new below");
    stage.settle();
    assert!(stage.shows("Answer number 61.") && !stage.shows("new below"));
    // At the end, it follows.
    add(&stage, vec![text(62)]);
    stage.wait_for("Answer number 62.");
    assert!(!stage.shows("new below"));
}

#[test]
fn earlier_steps_come_by_themselves_and_without_a_jump() {
    let mut stage = opened(with((0..400).map(text).collect()));
    // Up to where the first 60 begin. More is there then, and nothing moved.
    while !stage.shows("Answer number 343.") {
        stage.scroll(-150.0);
    }
    for _ in 0..4 {
        let before = top(&stage, "Answer number 343.");
        stage.scroll(-50.0);
        assert!((top(&stage, "Answer number 343.") - before - 50.0).abs() < 2.0);
    }
    let is_before = |ask: &WorkAsk| matches!(ask.at, At::Before(_));
    let start = Instant::now();
    while !stage.shows("Answer number 0.") {
        assert!(start.elapsed() < Duration::from_secs(60), "no beginning");
        stage.scroll(-3_000.0);
    }
    assert!(asked(&stage).iter().any(is_before));
    assert!(stage.shows("14 records of a kind that murmur does not know are not shown."));
}

#[test]
fn thousands_of_entries_are_quick_to_draw() {
    let output = "a line of output\n".repeat(1_100);
    let lines = (0..3_000).flat_map(|n| {
        let input = format!("command: run {n}");
        let step = used(&format!("c{n}"), "Bash", &input, &output);
        [vec![text(n)], step.into()].concat()
    });
    let mut stage = opened(with(lines.collect()));
    let start = Instant::now();
    while kept(&stage) < 3_000 {
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "only {}",
            kept(&stage)
        );
        stage.turn_wheel(-20_000.0);
        stage.window.step();
    }
    let entries = kept(&stage);
    // Work of others on the computer slows it down, so the best of three counts.
    let mut tries = (0..3).map(|_| {
        let start = Instant::now();
        for _ in 0..20 {
            stage.window.step();
        }
        start.elapsed() / 20
    });
    let first = tries.next().unwrap();
    let each = tries.fold(first, Duration::min);
    println!("{entries} entries, {each:?} a frame");
    assert!(each < Duration::from_millis(50), "{each:?}");
}
