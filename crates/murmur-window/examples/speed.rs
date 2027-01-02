//! How long the window takes for a frame, with 100 agents and 20,000 messages:
//!
//!     cargo run --release -p murmur-window --example speed [part of a name]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../tests/support/mod.rs"]
mod support;

use std::time::{Duration, Instant};

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use murmur_proto::{Actor, AgentInfo};
use support::{State, data, stage::Stage, work};

const SIZE: (f32, f32) = (1280.0, 800.0);
const TALK: &str = "api-refactor@desk";

/// As if it had been used for years, by many agents at once.
fn many() -> State {
    let mut state = data::busy();
    let once = state.history.clone();
    for round in 1..8_u64 {
        state.history.extend(once.iter().cloned().map(|mut item| {
            item.id.sequence += round * 1_000_000;
            item.timestamp.millis -= round * 40 * 24 * 3_600_000;
            item
        }));
    }
    for machine in &mut state.status.machines {
        let model = machine.agents[0].clone();
        let more = (0..32).map(|n| AgentInfo {
            name: format!("agent-{n}").parse().unwrap(),
            title: format!("Task number {n}"),
            ..model.clone()
        });
        machine.agents.extend(more);
    }
    let text = "A line of what it did, with `code` and words. ".repeat(12);
    let lines = (0..2_000).map(|_| work::said(Actor::Agent, "", &text));
    work::more(&mut state.work, lines.collect());
    state
}

/// A frame as the window makes it, up to the triangles for the graphics card.
fn frame(stage: &mut Stage) -> Duration {
    let start = Instant::now();
    stage.window.step();
    let output = stage.window.output();
    let (shapes, scale) = (output.shapes.clone(), output.pixels_per_point);
    std::hint::black_box(stage.window.ctx.tessellate(shapes, scale));
    start.elapsed()
}

fn tell(name: &str, mut all: Vec<Duration>) {
    all.sort_unstable();
    let millis = |place: usize| all[place].as_secs_f64() * 1000.0;
    let (middle, high) = (all.len() / 2, all.len() * 95 / 100);
    println!("{name:<34}{:>8.2}{:>8.2}", millis(middle), millis(high));
}

fn open(stage: &mut Stage, view: &str) {
    match view {
        "Work" => stage.open_work(TALK),
        "Conversation" => {
            stage.ctrl(Key::K);
            stage.write(TALK);
            stage.key(Key::Enter);
            stage.ctrl(Key::Num6);
        }
        "Machine" => {
            stage.machine("desk");
            stage.wait_for("Check and repair");
        }
        name => stage.view(name),
    }
}

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    println!("{:<34}{:>8}{:>8}  ms", "", "middle", "95 %");
    let mut stage = Stage::new(Some(many()), SIZE);
    for _ in 0..20 {
        stage.settle();
    }
    let views = [
        "Inbox",
        "Agents",
        "Conversation",
        "Work",
        "Clipboard",
        "Transfers",
        "Settings",
        "Machines",
        "Machine",
    ];
    for view in views.into_iter().filter(|view| view.contains(&wanted)) {
        let first = (0..9).map(|_| {
            stage.ctrl(if view == "Inbox" {
                Key::Num2
            } else {
                Key::Num1
            });
            let app = stage.window.state_mut().as_mut().unwrap();
            match view {
                "Work" => app.open_work(TALK.parse().unwrap()),
                "Conversation" => stage
                    .window
                    .key_press_modifiers(Modifiers::COMMAND, Key::Num6),
                "Inbox" => stage
                    .window
                    .key_press_modifiers(Modifiers::COMMAND, Key::Num1),
                "Agents" => stage
                    .window
                    .key_press_modifiers(Modifiers::COMMAND, Key::Num2),
                "Clipboard" => stage
                    .window
                    .key_press_modifiers(Modifiers::COMMAND, Key::Num7),
                "Machines" => stage
                    .window
                    .key_press_modifiers(Modifiers::COMMAND, Key::Num4),
                "Machine" => app.open_machine(&"desk".parse().unwrap()),
                "Settings" => stage
                    .window
                    .key_press_modifiers(Modifiers::COMMAND, Key::Num8),
                _ => {}
            }
            // The key counts in the first, and the view is drawn in the next.
            frame(&mut stage) + frame(&mut stage)
        });
        let first = first.collect();
        if view != "Transfers" {
            tell(&format!("{view}, opening"), first);
        }
        open(&mut stage, view);
        stage.settle();
        tell(
            &format!("{view}, resting"),
            (0..200).map(|_| frame(&mut stage)).collect(),
        );
        let scrolled = (0..300).map(|n| {
            stage.turn_wheel(if n < 150 { -60.0 } else { 60.0 });
            frame(&mut stage)
        });
        tell(&format!("{view}, scrolling"), scrolled.collect());
    }
    if "Typing".contains(&wanted) {
        open(&mut stage, "Conversation");
        let typed = (0..200).map(|_| {
            stage.window.event(Event::Text("w".into()));
            frame(&mut stage)
        });
        tell("Conversation, typing", typed.collect());
    }
    if "Map".contains(&wanted) {
        map();
    }
    if "News".contains(&wanted) {
        news(&mut stage);
    }
}

/// 50 agents that all are shown, and messages between them that move along their lines.
fn map() {
    let mut state = data::busy();
    support::crowd::rooms(&mut state.status, 8);
    support::crowd::fill(&mut state.status, 50);
    state.history.clear();
    let mut stage = Stage::new(Some(state), (1280.0, 1_600.0));
    for machine in ["desk", "laptop", "build-box"] {
        let name = format!(" on {machine}");
        stage.window.get_by_label_contains(&name).click();
        stage.settle();
    }
    let resting = (0..200).map(|_| frame(&mut stage)).collect();
    tell("Map, resting", resting);
    let mut moving = Vec::new();
    for n in 0..8_u64 {
        let daemon = stage.daemon.as_ref().unwrap();
        daemon.change(|state| {
            let to = &state.status.machines[1];
            let to = format!("{}@{}", to.agents[n as usize].name, to.name);
            let from = state.status.machines[0].agents[n as usize].name.to_string();
            let letter = data::Letter {
                from: Some(&from),
                on: "desk",
                to: &to,
                group: None,
                text: "The new build is ready.",
                state: murmur_proto::Delivery::Delivered,
            };
            let item = data::letter(90_000_000 + n, 0, &letter);
            state.history.insert(0, item);
        });
        let end = Instant::now() + Duration::from_millis(700);
        while Instant::now() < end {
            moving.push(frame(&mut stage));
        }
    }
    tell("Map, messages", moving);
}

/// From the frame that has a new message to the end of it.
fn news(stage: &mut Stage) {
    open(stage, "Conversation");
    let all = (0..60_u64).map(|n| {
        let daemon = stage.daemon.as_ref().unwrap();
        daemon.change(|state| {
            let letter = data::Letter {
                from: Some("api-refactor"),
                on: "desk",
                to: TALK,
                group: None,
                text: "One more thing that is new.",
                state: murmur_proto::Delivery::Delivered,
            };
            state
                .history
                .insert(0, data::letter(90_000_000 + n, 0, &letter));
        });
        // The slowest frame of those until everything has arrived.
        let end = Instant::now() + Duration::from_millis(80);
        let mut slowest = Duration::ZERO;
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(2));
            slowest = slowest.max(frame(stage));
        }
        slowest
    });
    let all = all.collect();
    tell("Conversation, a new message", all);
}
