//! How much the layout herdr asks and draws with many panes, agents and lines,
//! and what stays of it when the window is locked.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use eframe::egui::Key;
use murmur_proto::{Actor, At, WorkAsk};
use support::{
    herdr::{many, opened},
    reading::asked,
    work,
};

#[test]
fn six_panes_ask_no_more_at_once_than_one() {
    let mut stage = opened(many());
    let mut names = stage.panes();
    for name in ["one", "two", "three", "four", "five"] {
        stage.after(Key::V);
        // The sidebar has the same names, with more behind them.
        stage.click(&format!("{name}, {name}@desk, working"));
        names = stage.panes();
    }
    assert_eq!(names.len(), 6);
    let start = Instant::now();
    let is_waiting = |ask: &WorkAsk| ask.wait_ms > 0;
    while start.elapsed() < Duration::from_secs(2) {
        stage.settle();
    }
    let all = asked(&stage);
    let mut who: Vec<_> = all.iter().map(|ask| ask.agent.to_string()).collect();
    who.sort();
    who.dedup();
    assert_eq!(who.len(), 6, "{who:?}");
    // The one with the focus waits for news, and the others never do.
    let last = all.iter().rfind(|ask| is_waiting(ask)).unwrap();
    assert_eq!(last.agent.to_string(), "five@desk");
    assert!(matches!(last.at, At::After(_)));

    // What nobody sees is not asked for.
    stage.after(Key::Z);
    let before = asked(&stage).len();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        stage.settle();
    }
    let since = asked(&stage).split_off(before);
    let is_five = |ask: &WorkAsk| ask.agent.to_string() == "five@desk";
    assert!(since.iter().all(is_five), "{since:?}");
    stage.after(Key::Q);
    let before = asked(&stage).len();
    stage.settle();
    assert_eq!(asked(&stage).len(), before, "nothing goes on after it");
}

#[test]
fn news_appear_by_themselves_in_every_pane() {
    let mut stage = opened(many());
    stage.add_panes(&["one"]);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        let news = work::said(Actor::Agent, "", "Something **new** in `both`");
        work::more(&mut state.work, vec![news]);
    });
    let start = Instant::now();
    while stage.count("Something new in both") < 2 {
        assert!(start.elapsed() < Duration::from_secs(9));
        stage.settle();
    }
}

#[test]
fn a_locked_window_forgets_all_work() {
    let mut state = many();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = opened(state);
    assert!(stage.shows("Locked") && !stage.shows("31 codes"));
    assert!(asked(&stage).is_empty());
    stage.after(Key::V);
    stage.click("one, one@desk, working");
    stage.click("Unlock");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("31 codes");
    for _ in 0..6 {
        stage.settle();
    }
    assert_eq!(stage.names("Ran cargo test").len(), 2);
    stage.ctrl(Key::L);
    assert!(stage.shows("Locked") && !stage.shows("31 codes"));
    // One can have been on its way at that moment. Its answer changes nothing.
    stage.settle();
    let before = asked(&stage).len();
    for _ in 0..10 {
        stage.settle();
        assert!(stage.shows("Locked") && !stage.shows("31 codes"));
    }
    assert_eq!(asked(&stage).len(), before);
}

#[test]
fn many_agents_and_long_histories_stay_quick() {
    let mut state = many();
    let agents = &mut state.status.machines[0].agents;
    let model = agents[5].clone();
    for n in 0..1_500 {
        let mut agent = model.clone();
        agent.name = format!("agent-{n}").parse().unwrap();
        agents.push(agent);
    }
    let text = "A line of what it did. ".repeat(20);
    let lines = (0..2_000).map(|_| work::said(Actor::Agent, "", &text));
    work::more(&mut state.work, lines.collect());
    let mut stage = opened(state);
    stage.add_panes(&["one", "two"]);
    let quickest = (0..20).map(|_| {
        let start = Instant::now();
        stage.window.step();
        start.elapsed()
    });
    let quickest = quickest.min().unwrap();
    println!("a frame takes {quickest:?} without optimizing");
    assert!(quickest < Duration::from_millis(60), "{quickest:?}");
}

#[test]
fn it_draws_only_when_something_changed() {
    let mut stage = opened(many());
    stage.add_panes(&["one"]);
    // A cursor that blinks needs a frame now and then.
    stage.key(Key::Escape);
    let wake = Arc::new(Mutex::new(Some(Instant::now())));
    let shared = wake.clone();
    stage.window.ctx.set_request_repaint_callback(move |info| {
        let at = Instant::now() + info.delay;
        let mut wake = shared.lock().unwrap();
        *wake = Some(wake.map_or(at, |known| known.min(at)));
    });
    let mut run = |length| {
        let end = Instant::now() + length;
        let mut frames = 0;
        while Instant::now() < end {
            if wake
                .lock()
                .unwrap()
                .take_if(|at| *at <= Instant::now())
                .is_some()
            {
                stage.window.step();
                frames += 1;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        frames
    };
    run(Duration::from_secs(2));
    let frames = run(Duration::from_secs(8));
    // The pane beside the one with the focus is asked twice in this time.
    assert!(frames < 30, "{frames} frames");
}
