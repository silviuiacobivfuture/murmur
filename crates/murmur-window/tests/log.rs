//! The screen of the log: it asks for the password each time, shows the records of all
//! machines in one list, and says what is not known.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{LogAsk, LogLevel, LogWanted, Request};
use support::{
    State, data,
    logs::record,
    look::{enabled, hides, shows},
    stage::Stage,
};

const WIDE: (f32, f32) = (1280.0, 1_600.0);
const PHONE: (f32, f32) = (400.0, 1_600.0);
const OPEN: &str = "Open the log";

/// At its password.
fn stage(state: State, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.view("Log");
    stage
}

fn opened(state: State, size: (f32, f32)) -> Stage {
    let mut stage = stage(state, size);
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("A file arrived");
    stage
}

fn asks(stage: &Stage) -> Vec<LogAsk> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Log(ask) => Some(ask),
        _ => None,
    })
    .collect()
}

fn pages(stage: &Stage) -> Vec<LogWanted> {
    let all = asks(stage).into_iter();
    all.filter_map(|one| match one {
        LogAsk::Read {
            wanted,
            follow: false,
            ..
        } => Some(wanted),
        _ => None,
    })
    .collect()
}

#[test]
fn it_shows_nothing_before_the_right_password() {
    for size in [WIDE, PHONE] {
        let mut stage = stage(data::busy(), size);
        shows(&stage, &["Machines and Connections need no password."]);
        hides(&stage, &["A file arrived"]);
        assert!(!enabled(&stage, OPEN));
        stage.write("wrong");
        stage.key(Key::Enter);
        stage.wait_for("that is not the password");
        assert_eq!(pages(&stage), []);
        stage.write(data::PASSWORD);
        stage.key(Key::Enter);
        stage.wait_for("A file arrived");
    }
}

#[test]
fn who_leaves_has_to_enter_it_again() {
    let mut stage = opened(data::busy(), WIDE);
    stage.view("Agents");
    stage.settle();
    stage.view("Log");
    hides(&stage, &["A file arrived"]);
    shows(&stage, &["each time that you open it"]);
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("A file arrived");
}

#[test]
fn it_says_when_the_daemon_closed_it() {
    let mut stage = opened(data::busy(), WIDE);
    stage
        .daemon
        .as_ref()
        .unwrap()
        .change(|state| state.logs.is_open = false);
    stage.pick("Severity: Everything", "Only errors");
    stage.wait_for("The log was closed");
    hides(&stage, &["A file arrived"]);
}

#[test]
fn an_event_says_why_and_what_to_do() {
    let mut stage = opened(data::busy(), WIDE);
    stage.click_on("plan.pdf stopped");
    shows(
        &stage,
        &[
            "Why: The connection ended.",
            "What to do: Connect `laptop` to power.",
            "Code net.closed",
            "Copy for an agent",
        ],
    );
    stage.click("Copy for an agent");
    stage.settle();
    let copied = stage.wishes.lock().unwrap().copied.pop().unwrap();
    for one in ["Machine: laptop", "Code: net.closed", "Same case: file:1"] {
        assert!(copied.contains(one), "{one}: {copied}");
    }
    stage.click_on("A file arrived");
    hides(&stage, &["Why: The connection ended."]);
    shows(&stage, &["Why: Not known", "This is only information."]);
}

#[test]
fn around_an_event_all_machines_are_asked_for_all() {
    let mut stage = opened(data::busy(), WIDE);
    stage.pick("Severity: Everything", "Only errors");
    stage.wait_until_gone("A file arrived");
    stage.click_on("plan.pdf stopped");
    stage.click("What happened around it");
    // Thirty seconds after it, and the severity does not count.
    stage.wait_for("A file arrived");
    shows(&stage, &["What all machines did from"]);
    let last = pages(&stage).pop().unwrap();
    assert_eq!(last.level, Some(LogLevel::Detail));
    assert_eq!(last.until - last.since, 60_000);
    stage.click("Back to all events");
    hides(&stage, &["A file arrived"]);
    shows(&stage, &["plan.pdf stopped"]);
}

#[test]
fn an_empty_list_says_why() {
    let mut state = data::busy();
    state.logs.records.clear();
    let mut stage = stage(state, WIDE);
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("Nothing logged yet");
    stage.pick("Severity: Everything", "Only errors");
    stage.wait_for("No record fits");
    stage.click("Show everything");
    stage.wait_for("Severity: Everything");
    shows(&stage, &["Time: All"]);
}

#[test]
fn older_ones_are_read_until_the_first_one() {
    let mut state = data::busy();
    let now = data::now();
    let all = (1..=250).map(|number| {
        let at = now - 400_000 + number * 1_000;
        ("desk", record(number, at, &format!("event {number};")))
    });
    state.logs.records = all.collect();
    let mut stage = stage(state, (1280.0, 30_000.0));
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("event 1;");
    shows(&stage, &["event 250;", "There is nothing older"]);
    assert!(pages(&stage).len() >= 3);
}

#[test]
fn a_machine_that_is_away_is_named() {
    let mut state = data::busy();
    state.logs.is_away = true;
    let mut stage = opened(state, WIDE);
    shows(
        &stage,
        &["laptop does not answer", "which this machine kept"],
    );
    stage.click("Why does laptop not answer?");
    stage.wait_for("What to do: Connect laptop to power.");
}

#[test]
fn machines_need_no_password_and_say_what_is_not_known() {
    for size in [WIDE, PHONE] {
        let mut stage = stage(data::busy(), size);
        stage.click("Machines");
        stage.wait_for("Probably its battery is empty.");
        shows(
            &stage,
            &[
                "It is here.",
                "Away since",
                "Its last signs: battery 4 %.",
                "The values are its last signs",
                "Battery",
                "4 %",
                "61 °C",
            ],
        );
        stage.click("Last day");
        stage.settle();
        assert!(asks(&stage).contains(&LogAsk::Look { day: true }));
        assert_eq!(pages(&stage), []);
    }
}

#[test]
fn connections_say_the_cause_first() {
    for size in [WIDE, PHONE] {
        let mut stage = stage(data::busy(), size);
        stage.click("Connections");
        stage.wait_for("No answer");
        shows(
            &stage,
            &["laptop does not answer", "Not known", "Last: 24 ms"],
        );
        assert_eq!(stage.shows("desk → laptop"), size == PHONE);
    }
}

#[test]
fn the_search_of_the_window_leads_to_it() {
    let mut stage = Stage::new(Some(data::busy()), WIDE);
    stage.ctrl(Key::K);
    stage.write("what murmur did");
    stage.key(Key::Enter);
    stage.wait_for(OPEN);
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("A file arrived");
    stage.press(Modifiers::NONE, Key::Slash);
    stage.write("plan");
    stage.wait_until_gone("A file arrived");
    shows(&stage, &["plan.pdf stopped"]);
}
