//! The viewer: files of messages and of the message that is written, and changing them.
//!
//! It looks into files with a process of its own, which is this program again. So the
//! tests have a `main` of their own, which does that first.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "viewing/changing.rs"]
mod changing;
#[path = "viewing/looking.rs"]
mod looking;
mod support;

use std::panic::AssertUnwindSafe;

use eframe::egui::Key;
use support::{chat, files, stage::Stage};

const WIDE: (f32, f32) = (1120.0, 740.0);
const PHONE: (f32, f32) = (360.0, 740.0);
const SIZES: [(f32, f32); 2] = [WIDE, PHONE];

type Test = (&'static str, fn());

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    if let Some(code) = murmur_view::child::run(&arguments) {
        std::process::exit(code.into());
    }
    let filters: Vec<_> = arguments[1..]
        .iter()
        .filter(|one| !one.starts_with("--"))
        .collect();
    let is_wanted =
        |name: &str| filters.is_empty() || filters.iter().any(|filter| name.contains(*filter));
    let mut failed = 0;
    let all = looking::ALL.iter().chain(&changing::ALL);
    for (name, test) in all.filter(|(name, _)| is_wanted(name)) {
        if arguments.iter().any(|one| one == "--list") {
            println!("{name}: test");
            continue;
        }
        let is_ok = std::panic::catch_unwind(AssertUnwindSafe(test)).is_ok();
        println!("test {name} ... {}", if is_ok { "ok" } else { "FAILED" });
        failed += i32::from(!is_ok);
    }
    std::process::exit(failed.min(1));
}

/// The chat with the files. New files are saved in a folder of the test.
fn chatting(size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(files::chat()), size);
    let saves = stage.folder.path().join("saves");
    let preferences = serde_json::json!({ "folder": saves }).to_string();
    stage.close();
    std::fs::write(stage.folder.path().join("window.json"), preferences).unwrap();
    stage.reopen();
    stage.wait_until_connected();
    stage.ctrl(Key::N);
    stage.write(chat::WITH);
    stage.key(Key::Enter);
    stage
}

/// A file of the message, in the viewer.
fn looking_at(size: (f32, f32), name: &str, until: &str) -> Stage {
    let mut stage = chatting(size);
    stage.reach(&format!("Open {name}"));
    stage.wait_for(until);
    stage.settle();
    stage
}

fn wait_until(stage: &mut Stage, what: &str, is_so: impl Fn(&Stage) -> bool) {
    for _ in 0..600 {
        if is_so(stage) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        stage.window.step();
    }
    panic!("{what}, but there is {:?}", stage.names(""));
}

fn is_closed(stage: &Stage) -> bool {
    stage.window.ctx.memory(|m| m.top_modal_layer().is_none())
}
