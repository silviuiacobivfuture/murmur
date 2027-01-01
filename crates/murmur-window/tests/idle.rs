//! How much the window does while nothing happens. It is alone in its file, so
//! that no other test adds to the processor time of this process.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

use support::{data, stage::Stage};

/// Draws only when something asks for it, as the real event loop does.
fn run(stage: &mut Stage, wake: &Arc<Mutex<Option<Instant>>>, length: Duration) -> u32 {
    let end = Instant::now() + length;
    let mut frames = 0;
    while Instant::now() < end {
        let due = wake.lock().unwrap().is_some_and(|at| at <= Instant::now());
        if due {
            *wake.lock().unwrap() = None;
            stage.window.step();
            frames += 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    frames
}

fn processor_millis() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let after_name = stat.rsplit(')').next().unwrap();
    let fields: Vec<_> = after_name.split_whitespace().collect();
    let ticks: u64 = fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap();
    ticks * 10
}

#[test]
fn an_idle_window_neither_draws_nor_asks_the_daemon() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 740.0));
    stage.ctrl(eframe::egui::Key::Num4);
    let wake = Arc::new(Mutex::new(Some(Instant::now())));
    let shared = wake.clone();
    stage.window.ctx.set_request_repaint_callback(move |info| {
        let at = Instant::now() + info.delay;
        let mut wake = shared.lock().unwrap();
        *wake = Some(wake.map_or(at, |known| known.min(at)));
    });
    let started = run(&mut stage, &wake, Duration::from_secs(2));
    let daemon = stage.daemon.as_ref().unwrap().requests.clone();
    let (requests, busy) = (daemon.load(Ordering::Relaxed), processor_millis());

    let frames = run(&mut stage, &wake, Duration::from_secs(10));

    let requests = daemon.load(Ordering::Relaxed) - requests;
    let busy = processor_millis() - busy;
    println!(
        "starting: {started} frames; idle for 10 s: {frames} frames, {requests} requests, {busy} ms of processor time, including the fake daemon and this loop"
    );
    assert_eq!((frames, requests), (0, 0));
    assert!(busy < 200, "{busy} ms");

    stage.daemon.as_ref().unwrap().change(|state| {
        state.status.machines[0].agents[0].activity = "Something new".into();
    });
    let frames = run(&mut stage, &wake, Duration::from_secs(1));
    assert!((1..10).contains(&frames), "{frames} frames for one change");
    assert!(stage.shows("Something new"));
}
